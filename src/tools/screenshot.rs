//! Where a screenshot is saved, and saving it. Ported from `MCPSafari`'s
//! `filePath` rules: `~` expanded, the name must end in `.png`, and an
//! existing file is replaced only when it is itself a PNG, so a mistyped path
//! can't overwrite a document.

use std::{
    env, fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, bail};
use base64::Engine;

use super::args::{Args, InputError, optional_string};
use crate::paths::create_private_dir;

const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The file a screenshot goes to: `filePath`, or a new file in the temp
/// directory's `tabhand-screenshots` folder.
///
/// # Errors
///
/// A `filePath` that isn't a string, doesn't end in `.png`, or names an
/// existing file that isn't a PNG.
pub fn destination(args: &Args) -> Result<PathBuf, InputError> {
    let Some(requested) = optional_string("filePath", args)? else {
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        return Ok(env::temp_dir()
            .join("tabhand-screenshots")
            .join(format!("screenshot-{millis}.png")));
    };
    let path = expand_home(requested);
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("png"))
    {
        return Err(InputError::new("filePath must end in .png"));
    }
    if path.exists() && !is_png(&path) {
        return Err(InputError::new(format!(
            "{} exists and isn't a PNG, so it wasn't replaced",
            path.display()
        )));
    }
    Ok(path)
}

/// Decodes the extension's base64 PNG and writes it to `path`.
///
/// # Errors
///
/// When the data isn't a base64 PNG, or the file can't be written.
pub fn save(path: &Path, base64_png: &str) -> Result<()> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(base64_png)
        .context("the image isn't base64")?;
    if !bytes.starts_with(PNG_MAGIC) {
        bail!("the image isn't a PNG");
    }
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        if dir.ends_with("tabhand-screenshots") {
            create_private_dir(dir)?;
        } else {
            fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
    }
    fs::write(path, bytes).with_context(|| format!("writing {}", path.display()))
}

fn is_png(path: &Path) -> bool {
    fs::read(path).is_ok_and(|b| b.starts_with(PNG_MAGIC))
}

fn expand_home(path: &str) -> PathBuf {
    let home = || env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    match path.strip_prefix("~") {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => home().map_or_else(
            || PathBuf::from(path),
            |h| PathBuf::from(h).join(rest.trim_start_matches(['/', '\\'])),
        ),
        _ => PathBuf::from(path),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn args(v: &serde_json::Value) -> Args {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn only_png_paths_and_only_over_pngs() {
        let dir = env::temp_dir().join(format!("tabhand-screenshot-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let doc = dir.join("notes.png");
        fs::write(&doc, b"not a png").unwrap();
        let png = dir.join("old.png");
        fs::write(&png, PNG_MAGIC).unwrap();

        assert!(destination(&args(&json!({"filePath": dir.join("a.txt")}))).is_err());
        assert!(destination(&args(&json!({"filePath": doc}))).is_err());
        assert_eq!(destination(&args(&json!({"filePath": png}))).unwrap(), png);
        assert!(
            destination(&args(&json!({})))
                .unwrap()
                .starts_with(env::temp_dir())
        );

        let encoded = base64::engine::general_purpose::STANDARD.encode(PNG_MAGIC);
        save(&dir.join("new.png"), &encoded).unwrap();
        assert!(save(&dir.join("bad.png"), "aGVsbG8=").is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
