//! The app's own log file in the app-data folder (NFR-007): a few lines
//! about starting, the database's state, deep links, and skill changes. It's
//! one of the three things the app writes (ADR 0007), and it never holds an
//! entry's text.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The log's file name in the app-data folder.
pub const FILE: &str = "orcnotes-desktop.log";

/// The size past which the log starts over, keeping one older copy.
const MAX_BYTES: u64 = 1024 * 1024;

static LOG: Mutex<Option<File>> = Mutex::new(None);

/// Opens the log in `dir`, creating the folder for the user alone when it's
/// missing, and moving a full log aside first.
pub fn open(dir: &Path) -> std::io::Result<PathBuf> {
    if !dir.exists() {
        std::fs::create_dir_all(dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
    }
    let path = dir.join(FILE);
    if std::fs::metadata(&path).is_ok_and(|meta| meta.len() > MAX_BYTES) {
        std::fs::rename(&path, dir.join(format!("{FILE}.old")))?;
    }
    let file = OpenOptions::new().create(true).append(true).open(&path)?;
    *LOG.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(file);
    Ok(path)
}

/// Appends one line with the time, when the log is open.
pub fn line(message: impl AsRef<str>) {
    let mut guard = LOG.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(file) = guard.as_mut() {
        let _ = writeln!(file, "{} {}", orcnotes_core::clock::now(), message.as_ref());
    }
}
