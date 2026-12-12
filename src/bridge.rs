//! The server's side of the hosts: finding them from their records, keeping a
//! connection to each, and matching requests to responses.

use std::{
    collections::HashMap,
    fs,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use interprocess::local_socket::tokio::Stream;
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::{Mutex, oneshot};

use crate::{
    host::HostRecord,
    ipc, paths,
    protocol::{read_frame, write_frame},
};

/// How this server introduces itself to hosts, which show it in the
/// extension's popup. A label for the user, not proof of identity.
#[derive(Debug, Clone, Serialize)]
pub struct ServerIdentity {
    /// `--name`, if given.
    pub name: Option<String>,
    /// The folder the server was started in.
    pub folder: String,
    /// The MCP client, such as `claude-code 2.1.0`, once known.
    pub client: Option<String>,
}

/// A failure a tool reports to the agent, with what to do about it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolError {
    /// Stable machine-readable code.
    pub code: String,
    /// What went wrong, for the agent and the user.
    pub message: String,
    /// One of the recovery actions listed in `docs/design.md`.
    pub recovery_action: String,
}

impl ToolError {
    /// Builds an error.
    pub fn new(code: &str, message: impl Into<String>, recovery_action: &str) -> Self {
        Self {
            code: code.to_owned(),
            message: message.into(),
            recovery_action: recovery_action.to_owned(),
        }
    }
}

struct HostConn {
    record: HostRecord,
    stream: Arc<Stream>,
    /// Held while writing a frame, so two requests never interleave bytes.
    write_lock: Mutex<()>,
    pending: Mutex<HashMap<u64, oneshot::Sender<Value>>>,
    next_id: AtomicU64,
    alive: AtomicBool,
}

/// Every host this server is connected to, keyed by host pid.
pub struct Bridge {
    identity: Mutex<ServerIdentity>,
    hosts: Mutex<HashMap<u32, Arc<HostConn>>>,
}

/// A connected host, as `status` reports it.
pub type HostSummary = HostRecord;

impl Bridge {
    /// A bridge with no connections yet; [`Bridge::refresh`] makes them.
    #[must_use]
    pub fn new(identity: ServerIdentity) -> Self {
        Self {
            identity: Mutex::new(identity),
            hosts: Mutex::new(HashMap::new()),
        }
    }

    /// Records the MCP client's name for hosts connected from now on.
    pub async fn set_client(&self, client: String) {
        self.identity.lock().await.client = Some(client);
    }

    /// Reads the host records, connects to hosts not yet connected, and drops
    /// connections and records of hosts that have gone. Returns the connected
    /// hosts, sorted by handle.
    pub async fn refresh(&self) -> Vec<HostSummary> {
        let records = read_records();
        let mut hosts = self.hosts.lock().await;
        hosts.retain(|_, h| h.alive.load(Ordering::Relaxed));
        for (path, record) in records {
            if hosts.contains_key(&record.pid) {
                continue;
            }
            match self.connect(record.clone()).await {
                Ok(conn) => {
                    hosts.insert(record.pid, conn);
                }
                Err(e) => {
                    // Nothing listens there: the host died without cleaning up.
                    tracing::info!(
                        "removing the record of host {} ({}): {e}",
                        record.pid,
                        record.handle
                    );
                    let _ = fs::remove_file(path);
                }
            }
        }
        let mut list: Vec<_> = hosts.values().map(|h| h.record.clone()).collect();
        list.sort_by(|a, b| a.handle.cmp(&b.handle));
        list
    }

    async fn connect(&self, record: HostRecord) -> std::io::Result<Arc<HostConn>> {
        let stream = Arc::new(ipc::connect(&record.endpoint).await?);
        let mut send = &*stream;
        let identity = self.identity.lock().await.clone();
        write_frame(
            &mut send,
            &json!({
                "type": "hello",
                "name": identity.name,
                "folder": identity.folder,
                "client": identity.client,
                "version": env!("TABHAND_VERSION"),
            }),
        )
        .await?;
        match read_frame(&mut &*stream).await? {
            Some(w) if w["type"] == "welcome" => {}
            other => {
                return Err(std::io::Error::other(format!(
                    "expected welcome, got {other:?}"
                )));
            }
        }
        let conn = Arc::new(HostConn {
            record,
            stream: Arc::clone(&stream),
            write_lock: Mutex::new(()),
            pending: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(1),
            alive: AtomicBool::new(true),
        });
        let reader_conn = Arc::clone(&conn);
        tokio::spawn(async move {
            let mut recv = &*stream;
            while let Ok(Some(message)) = read_frame(&mut recv).await {
                if message["type"] != "response" {
                    continue;
                }
                let Some(id) = message["id"].as_u64() else {
                    continue;
                };
                if let Some(tx) = reader_conn.pending.lock().await.remove(&id) {
                    let _ = tx.send(message);
                }
            }
            reader_conn.alive.store(false, Ordering::Relaxed);
            // Dropping the senders fails every call still waiting.
            reader_conn.pending.lock().await.clear();
        });
        Ok(conn)
    }

    /// Sends `method` to the host with handle `handle` and waits for the
    /// extension's answer.
    ///
    /// # Errors
    ///
    /// A [`ToolError`] when the host is unknown or gone, the call times out,
    /// or the extension reports a failure.
    pub async fn request(
        &self,
        handle: &str,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, ToolError> {
        let conn = {
            let hosts = self.hosts.lock().await;
            hosts
                .values()
                .find(|h| h.record.handle == handle && h.alive.load(Ordering::Relaxed))
                .cloned()
        }
        .ok_or_else(|| {
            ToolError::new(
                "browser_not_connected",
                format!("No browser profile {handle} is connected."),
                "call_status",
            )
        })?;
        let id = conn.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        conn.pending.lock().await.insert(id, tx);
        let sent = {
            let _guard = conn.write_lock.lock().await;
            write_frame(
                &mut &*conn.stream,
                &json!({"type": "request", "id": id, "method": method, "params": params}),
            )
            .await
        };
        if let Err(e) = sent {
            conn.pending.lock().await.remove(&id);
            conn.alive.store(false, Ordering::Relaxed);
            return Err(ToolError::new(
                "browser_disconnected",
                format!("Lost the connection to {handle}: {e}"),
                "call_status",
            ));
        }
        let reply = match tokio::time::timeout(timeout, rx).await {
            Ok(Ok(reply)) => reply,
            Ok(Err(_)) => {
                return Err(ToolError::new(
                    "browser_disconnected",
                    format!("{handle} disconnected before answering."),
                    "call_status",
                ));
            }
            Err(_) => {
                conn.pending.lock().await.remove(&id);
                return Err(ToolError::new(
                    "timeout",
                    format!("{handle} did not answer within {} s.", timeout.as_secs()),
                    "retry",
                ));
            }
        };
        if let Some(error) = reply.get("error") {
            return Err(ToolError::new(
                error["code"].as_str().unwrap_or("extension_error"),
                error["message"].as_str().unwrap_or("The extension failed."),
                error["recoveryAction"].as_str().unwrap_or("inspect_error"),
            ));
        }
        Ok(reply.get("result").cloned().unwrap_or(Value::Null))
    }
}

fn read_records() -> Vec<(std::path::PathBuf, HostRecord)> {
    let Ok(dir) = paths::hosts_dir() else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .filter_map(|p| {
            let record = serde_json::from_slice(&fs::read(&p).ok()?).ok()?;
            Some((p, record))
        })
        .collect()
}
