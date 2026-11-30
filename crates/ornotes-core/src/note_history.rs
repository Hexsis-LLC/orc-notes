//! The desktop app's human-note reads (desktop-app spec FR-014, FR-024): the
//! line diff of an entry's human note between two versions. The CLI never
//! shows a note's text in a comparison, only whether it changed, so this read
//! is the app's alone; the note now or at a version is
//! [`entry::human_note`](crate::entry::human_note).

use crate::entry;
use crate::error::Result;
use crate::workspace::Workspace;
use rusqlite::Connection;

/// A unified line diff of the entry's human note from version `from` to
/// `to`, or `None` when the note is the same. A version without a note
/// counts as an empty one.
pub fn human_note_diff(
    conn: &Connection,
    workspace: &Workspace,
    id: &str,
    from: i64,
    to: i64,
) -> Result<Option<String>> {
    let before = entry::human_note(conn, workspace, id, Some(from))?.human_note;
    let after = entry::human_note(conn, workspace, id, Some(to))?.human_note;
    if before == after {
        return Ok(None);
    }
    let (before, after) = (before.unwrap_or_default(), after.unwrap_or_default());
    Ok(Some(
        similar::TextDiff::from_lines(&before, &after)
            .unified_diff()
            .header(&format!("version {from}"), &format!("version {to}"))
            .to_string(),
    ))
}
