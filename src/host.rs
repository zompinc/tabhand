//! The native messaging host. The browser starts one per profile when the
//! extension calls `runtime.connectNative`, talks to it over stdin and stdout,
//! and stops it by closing stdin. It relays between that extension and every
//! server that connects to its pipe or socket.
//!
//! Messages carry a `type`. From the extension: `hello` (once, first),
//! `response` (tagged with the `server` it answers) and `event`. From a server:
//! `hello` (once, first) and `request`. The host adds or strips the `server`
//! tag and otherwise passes messages through unchanged.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use anyhow::{Context, Result, bail};
use interprocess::local_socket::tokio::{Stream, prelude::*};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{
    io::Stdout,
    sync::{Mutex, mpsc},
};

use crate::{
    ipc, paths,
    protocol::{MAX_FRAME_TO_BROWSER, read_frame, write_frame},
};

/// What a host publishes in the runtime directory so servers can find it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostRecord {
    /// The host's process id; also the record's file name.
    pub pid: u32,
    /// Pipe name or socket path to connect to.
    pub endpoint: String,
    /// The profile's short handle, such as `b1`, which prefixes tab handles.
    pub handle: String,
    /// `chrome`, `edge`, `brave`, `chromium` or `firefox`, as the extension
    /// reported it.
    pub browser: String,
    /// The browser's version, as the extension reported it.
    pub browser_version: String,
    /// A name the user gave this profile in the extension, if any.
    pub profile_name: Option<String>,
    /// The extension's version.
    pub extension_version: String,
    /// This binary's version.
    pub host_version: String,
    /// The browser's process: the host's parent, since the browser starts it.
    /// Firefox's trusted input checks the window in front belongs to it.
    /// Absent in records from hosts older than this field.
    #[serde(default)]
    pub browser_pid: Option<u32>,
}

/// What the extension says first.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExtensionHello {
    browser: String,
    #[serde(default)]
    browser_version: String,
    extension_version: String,
    profile_id: String,
    profile_name: Option<String>,
}

type ServerId = u64;

struct Server {
    info: Value,
    to_server: mpsc::UnboundedSender<Value>,
}

struct Shared {
    to_browser: Mutex<Stdout>,
    servers: Mutex<HashMap<ServerId, Server>>,
    next_id: AtomicU64,
}

impl Shared {
    async fn send_to_browser(&self, message: &Value) -> Result<()> {
        // A frame the browser would refuse disconnects the whole port, so
        // refuse it here instead; the sender gets nothing back and times out.
        let size = serde_json::to_vec(message)?.len();
        if size > MAX_FRAME_TO_BROWSER {
            bail!("a {size} byte message is over the browser's 1 MiB limit");
        }
        let mut out = self.to_browser.lock().await;
        write_frame(&mut *out, message)
            .await
            .context("writing to the browser")
    }

    /// Tells the extension which servers are connected, for its popup.
    async fn announce_servers(&self) -> Result<()> {
        let list: Vec<Value> = {
            let servers = self.servers.lock().await;
            let mut ids: Vec<_> = servers.keys().copied().collect();
            ids.sort_unstable();
            ids.iter()
                .map(|id| {
                    let mut info = servers[id].info.clone();
                    info["id"] = json!(id);
                    info
                })
                .collect()
        };
        self.send_to_browser(&json!({"type": "servers", "servers": list}))
            .await
    }
}

/// Runs the host until the browser closes stdin.
///
/// # Errors
///
/// When the extension's first message is not a valid `hello`, or the pipe
/// cannot be created.
pub async fn run(launched_by: &[String]) -> Result<()> {
    tracing::info!(?launched_by, "native host starting");
    let mut from_browser = tokio::io::stdin();
    let hello = read_frame(&mut from_browser)
        .await
        .context("reading the extension's hello")?
        .context("the browser closed the port before saying hello")?;
    if hello["type"] != "hello" {
        bail!("expected hello from the extension, got {hello}");
    }
    let hello: ExtensionHello =
        serde_json::from_value(hello).context("reading the extension's hello")?;
    let handle = paths::profile_handle(&hello.profile_id)?;

    let hosts_dir = paths::hosts_dir()?;
    let endpoint = ipc::new_endpoint_name(&hosts_dir);
    let listener = ipc::listen(&endpoint).with_context(|| format!("listening on {endpoint}"))?;
    let record = HostRecord {
        pid: std::process::id(),
        endpoint,
        handle: handle.clone(),
        browser: hello.browser,
        browser_version: hello.browser_version,
        profile_name: hello.profile_name,
        extension_version: hello.extension_version,
        host_version: env!("TABHAND_VERSION").to_owned(),
        browser_pid: crate::native::parent_pid(),
    };
    let record_path = hosts_dir.join(format!("{}.json", record.pid));
    paths::write_atomically(&record_path, &serde_json::to_vec_pretty(&record)?)?;
    let _cleanup = RemoveOnDrop(record_path, record.endpoint.clone());

    let shared = Arc::new(Shared {
        to_browser: Mutex::new(tokio::io::stdout()),
        servers: Mutex::new(HashMap::new()),
        next_id: AtomicU64::new(1),
    });
    shared
        .send_to_browser(&json!({
            "type": "hello",
            "handle": handle,
            "hostVersion": record.host_version,
        }))
        .await?;
    shared.announce_servers().await?;

    loop {
        tokio::select! {
            frame = read_frame(&mut from_browser) => {
                match frame.context("reading from the browser")? {
                    Some(message) => route_from_browser(&shared, message).await,
                    None => break,
                }
            }
            conn = listener.accept() => {
                match conn {
                    Ok(conn) => {
                        tokio::spawn(serve_server(Arc::clone(&shared), conn));
                    }
                    Err(e) => tracing::warn!("accepting a server: {e}"),
                }
            }
        }
    }
    tracing::info!("browser closed the port; host exiting");
    Ok(())
}

async fn route_from_browser(shared: &Shared, mut message: Value) {
    let Some(server) = message.get("server").and_then(Value::as_u64) else {
        tracing::debug!("message from the browser for no server: {message}");
        return;
    };
    if let Some(obj) = message.as_object_mut() {
        obj.remove("server");
    }
    if let Some(s) = shared.servers.lock().await.get(&server) {
        // A closed channel means the server just left; nothing to do.
        let _ = s.to_server.send(message);
    }
}

async fn serve_server(shared: Arc<Shared>, stream: Stream) {
    // `&Stream` reads and writes, so the reader below and the writer task
    // share one stream rather than splitting it.
    let stream = Arc::new(stream);
    let mut recv = &*stream;
    let writer_stream = Arc::clone(&stream);
    let hello = match read_frame(&mut recv).await {
        Ok(Some(hello)) if hello["type"] == "hello" => hello,
        other => {
            tracing::warn!("a server connected without a hello: {other:?}");
            return;
        }
    };
    let id = shared.next_id.fetch_add(1, Ordering::Relaxed);
    let (to_server, mut outbox) = mpsc::unbounded_channel();
    let info = json!({
        "name": hello["name"],
        "folder": hello["folder"],
        "client": hello["client"],
        "version": hello["version"],
    });
    shared
        .servers
        .lock()
        .await
        .insert(id, Server { info, to_server });
    if let Err(e) = shared.announce_servers().await {
        tracing::warn!("telling the extension about a server: {e:#}");
    }
    let writer = tokio::spawn(async move {
        let mut send = &*writer_stream;
        let _ = write_frame(&mut send, &json!({"type": "welcome", "server": id})).await;
        while let Some(message) = outbox.recv().await {
            if write_frame(&mut send, &message).await.is_err() {
                break;
            }
        }
    });

    loop {
        match read_frame(&mut recv).await {
            Ok(Some(mut message)) => {
                if message["type"] != "request" {
                    continue;
                }
                message["server"] = json!(id);
                if let Err(e) = shared.send_to_browser(&message).await {
                    tracing::warn!("forwarding a request: {e:#}");
                }
            }
            Ok(None) => break,
            Err(e) => {
                tracing::warn!("reading from server {id}: {e}");
                break;
            }
        }
    }
    shared.servers.lock().await.remove(&id);
    writer.abort();
    if let Err(e) = shared.announce_servers().await {
        tracing::warn!("telling the extension a server left: {e:#}");
    }
}

/// Removes the host record, and on Unix the socket file, when the host stops.
struct RemoveOnDrop(PathBuf, String);

impl Drop for RemoveOnDrop {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        if cfg!(unix) {
            let _ = std::fs::remove_file(&self.1);
        }
    }
}

/// Whether the command line is one a browser uses to start a native host:
/// Chromium passes the caller's origin, `chrome-extension://<id>/`, and
/// Firefox passes the host manifest's path and the extension's id.
#[must_use]
pub fn is_browser_launch(args: &[String]) -> bool {
    match args {
        [first, ..] if first.starts_with("chrome-extension://") => true,
        [manifest, id] => {
            std::path::Path::new(manifest)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
                && id.contains('@')
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn recognises_browser_launches() {
        assert!(is_browser_launch(&args(&[
            "chrome-extension://abcdefghijklmnopabcdefghijklmnop/",
            "--parent-window=0"
        ])));
        assert!(is_browser_launch(&args(&[
            "C:\\Users\\u\\AppData\\Local\\tabhand\\firefox.json",
            "tabhand@zomp.com"
        ])));
        assert!(!is_browser_launch(&args(&[])));
        assert!(!is_browser_launch(&args(&["doctor"])));
        assert!(!is_browser_launch(&args(&["--name", "x"])));
    }
}
