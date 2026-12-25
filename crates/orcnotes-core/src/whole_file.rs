//! Replacing a file whole: the new text goes to a temporary file of its own
//! beside it, which is then renamed over it, so a reader never sees half a
//! file and two writers never share a temporary file.

use std::io::Write;
use std::path::Path;
use std::time::Duration;

/// Replaces the file at `path` with `contents`, in `path`'s folder, which
/// must exist.
pub fn replace(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    let folder = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temporary = tempfile::Builder::new()
        .prefix(".orcnotes-")
        .suffix(".tmp")
        .tempfile_in(folder)?;
    temporary.write_all(contents)?;
    temporary.as_file().sync_all()?;
    for &wait in WAITS {
        match temporary.persist(path) {
            Ok(_) => return Ok(()),
            Err(error) if error.error.kind() == std::io::ErrorKind::PermissionDenied => {
                temporary = error.file;
                std::thread::sleep(wait);
            }
            Err(error) => return Err(error.error),
        }
    }
    temporary.persist(path).map_err(|error| error.error)?;
    Ok(())
}

/// Windows refuses to replace a file while another program, such as a virus
/// scanner, has it open, which lasts a moment. Elsewhere a refusal is final.
const WAITS: &[Duration] = if cfg!(windows) {
    &[
        Duration::from_millis(10),
        Duration::from_millis(50),
        Duration::from_millis(200),
        Duration::from_millis(500),
    ]
} else {
    &[]
};

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;

    /// A file another program has open, letting nobody replace it.
    fn held(path: &Path) -> std::fs::File {
        std::fs::write(path, "old").unwrap();
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1) // FILE_SHARE_READ
            .open(path)
            .unwrap()
    }

    #[test]
    fn given_a_file_held_for_a_moment_when_it_is_replaced_then_it_waits_and_replaces_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let holder = held(&path);
        std::thread::scope(|scope| {
            scope.spawn(move || {
                std::thread::sleep(Duration::from_millis(100));
                drop(holder);
            });
            replace(&path, b"new").unwrap();
        });
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
    }

    #[test]
    fn given_a_file_that_stays_held_when_it_is_replaced_then_it_fails_leaving_the_old_text() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let holder = held(&path);
        let refused = replace(&path, b"new");
        drop(holder);
        assert!(refused.is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "old");
    }
}
