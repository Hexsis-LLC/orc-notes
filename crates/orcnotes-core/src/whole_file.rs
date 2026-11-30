//! Replacing a file whole: the new text goes to a temporary file of its own
//! beside it, which is then renamed over it, so a reader never sees half a
//! file and two writers never share a temporary file.

use std::io::Write;
use std::path::Path;

/// Replaces the file at `path` with `contents`, in `path`'s folder, which
/// must exist.
pub(crate) fn replace(path: &Path, contents: &[u8]) -> std::io::Result<()> {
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
    temporary.persist(path).map_err(|error| error.error)?;
    Ok(())
}
