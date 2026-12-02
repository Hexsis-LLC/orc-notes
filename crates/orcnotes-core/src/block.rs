//! The instruction block: a marked, hash-checked block Orc Notes keeps in
//! each harness's user-level instruction file, so an agent starting a
//! conversation, or one whose context was compacted, reads the rule to
//! resume, its machine's open sessions, and their `start` instructions
//! (retro-findings FR-080 to FR-088, ADR 0022).
//!
//! The files are `<claude-config>/CLAUDE.md` for Claude Code and
//! `<codex-home>/AGENTS.md` for Codex, or `AGENTS.override.md` there when
//! it isn't empty, the file Codex reads then. Orc Notes changes only the
//! lines between its markers, never writes into a repository, and refuses to
//! touch a block whose lines no longer match the hash its start marker
//! records.

use crate::error::{Error, ErrorCode, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The longest block, markers included, in characters (FR-082).
pub const LIMIT: usize = 6_000;

/// The longest line an instruction gets in the block, in characters.
const LINE_LIMIT: usize = 200;

const START_PREFIX: &str = "<!-- orcnotes:block:start";
const END: &str = "<!-- orcnotes:block:end -->";

/// The rule the block opens with (FR-082).
pub const RULE: &str = "After compaction or any lost context, run `orcnotes session resume <name>` before your next write.";

/// A harness whose user-level instruction file holds a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Harness {
    #[serde(rename = "claude-code")]
    ClaudeCode,
    #[serde(rename = "codex")]
    Codex,
}

impl Harness {
    pub const ALL: [Harness; 2] = [Harness::ClaudeCode, Harness::Codex];

    pub fn as_str(self) -> &'static str {
        match self {
            Harness::ClaudeCode => "claude-code",
            Harness::Codex => "codex",
        }
    }

    /// The session harnesses whose agents read this harness's file: its
    /// own, and T3 Code, which runs over either.
    fn session_harnesses(self) -> [&'static str; 2] {
        [self.as_str(), "t3-code"]
    }
}

/// One harness's instruction file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct File {
    pub harness: Harness,
    pub path: PathBuf,
}

/// The harness's folder: `CLAUDE_CONFIG_DIR` or `CODEX_HOME` when set and
/// non-empty, else `~/.claude` or `~/.codex`.
fn folder(harness: Harness) -> Result<PathBuf> {
    let (variable, default) = match harness {
        Harness::ClaudeCode => (crate::skill::CONFIG_DIR_ENV, ".claude"),
        Harness::Codex => (crate::skill::CODEX_HOME_ENV, ".codex"),
    };
    if let Some(dir) = std::env::var_os(variable).filter(|dir| !dir.is_empty()) {
        return Ok(PathBuf::from(dir));
    }
    std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(|home| PathBuf::from(home).join(default))
        .ok_or_else(|| {
            Error::new(
                ErrorCode::Io,
                format!(
                    "can't find {}'s folder: set {variable} or HOME",
                    harness.as_str()
                ),
            )
        })
}

/// The file Codex reads in `folder`: `AGENTS.override.md` when it holds
/// more than white space, else `AGENTS.md` (FR-080).
pub fn codex_file_in(folder: &Path) -> PathBuf {
    let over = folder.join("AGENTS.override.md");
    let used = std::fs::read_to_string(&over).is_ok_and(|text| !text.trim().is_empty());
    if used { over } else { folder.join("AGENTS.md") }
}

/// Each harness's instruction file on this machine.
pub fn files() -> Result<Vec<File>> {
    Harness::ALL
        .into_iter()
        .map(|harness| {
            let folder = folder(harness)?;
            let path = match harness {
                Harness::ClaudeCode => folder.join("CLAUDE.md"),
                Harness::Codex => codex_file_in(&folder),
            };
            Ok(File { harness, path })
        })
        .collect()
}

/// What a file's block is, compared with what the CLI would write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// The file has no block, or no file is there.
    Missing,
    /// The block holds exactly what the CLI would write.
    Current,
    /// The block is intact but holds other content or another version.
    Outdated,
    /// The block's lines don't match its hash, it has no end marker, or the
    /// file holds two blocks: someone edited it by hand (FR-084).
    Edited,
}

/// Where a file's block sits.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Found {
    None,
    /// The byte range of the block, from its start marker's first byte to
    /// the end of its end marker's line (its newline included when it has
    /// one), its recorded version and hash, and its inner text.
    One {
        start: usize,
        end: usize,
        version: String,
        hash: String,
        inner: String,
    },
    Broken,
}

/// The block in `text`, from its markers.
fn find(text: &str) -> Found {
    let mut starts = Vec::new();
    let mut ends = Vec::new();
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\n', '\r']);
        if trimmed.starts_with(START_PREFIX) {
            starts.push((offset, offset + line.len(), trimmed.to_owned()));
        } else if trimmed == END {
            ends.push((offset, offset + line.len()));
        }
        offset += line.len();
    }
    match (starts.as_slice(), ends.as_slice()) {
        ([], []) => Found::None,
        ([(start, inner_start, marker)], [(inner_end, end)]) if inner_end >= inner_start => {
            let Some((version, hash)) = parse_marker(marker) else {
                return Found::Broken;
            };
            Found::One {
                start: *start,
                end: *end,
                version,
                hash,
                inner: text[*inner_start..*inner_end].to_owned(),
            }
        }
        _ => Found::Broken,
    }
}

/// The version and hash a start marker records.
fn parse_marker(marker: &str) -> Option<(String, String)> {
    let inner = marker.strip_prefix(START_PREFIX)?.strip_suffix("-->")?;
    let mut version = None;
    let mut hash = None;
    for part in inner.split_whitespace() {
        if let Some(value) = part.strip_prefix("v=") {
            version = Some(value.to_owned());
        } else if let Some(value) = part.strip_prefix("sha256=") {
            hash = Some(value.to_owned());
        }
    }
    Some((version?, hash?))
}

/// The SHA-256 of `text` as 64 lowercase hex digits.
fn sha256(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The block for `inner`, the lines between the markers, each ending in a
/// newline: the start marker with the CLI's version and the lines' hash, the
/// lines, and the end marker (FR-081).
pub fn render(inner: &str) -> String {
    format!(
        "{START_PREFIX} v={} sha256={} -->\n{inner}{END}\n",
        crate::VERSION,
        sha256(inner)
    )
}

/// What the block in the file holding `text` is, against `inner`.
pub fn state_of(text: &str, inner: &str) -> State {
    match find(text) {
        Found::None => State::Missing,
        Found::Broken => State::Edited,
        Found::One {
            version,
            hash,
            inner: found,
            ..
        } => {
            if sha256(&found) != hash {
                State::Edited
            } else if version == crate::VERSION && found == inner {
                State::Current
            } else {
                State::Outdated
            }
        }
    }
}

/// What the block at `path` is, against `inner`; a file that doesn't exist
/// has none.
pub fn state(path: &Path, inner: &str) -> Result<State> {
    Ok(match read(path)? {
        Some(text) => state_of(&text, inner),
        None => State::Missing,
    })
}

fn read(path: &Path) -> Result<Option<String>> {
    match std::fs::read(path) {
        Ok(bytes) => String::from_utf8(bytes).map(Some).map_err(|_| {
            Error::new(
                ErrorCode::Io,
                format!(
                    "{} isn't UTF-8 text, so Orc Notes won't change it",
                    path.display()
                ),
            )
        }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Error::new(
            ErrorCode::Io,
            format!("can't read {}: {error}", path.display()),
        )),
    }
}

/// The `INSTRUCTION_BLOCK_EDITED` refusal for the block at `path` (FR-084).
pub fn edited_error(path: &Path) -> Error {
    Error::new(
        ErrorCode::InstructionBlockEdited,
        format!(
            "the Orc Notes block in {} was edited by hand (its lines don't match the hash its start marker records, it has no end marker, or the file holds two blocks), so Orc Notes won't change it: move any text you want to keep outside the markers, delete the block from `{START_PREFIX} ... -->` through `{END}`, then run `orcnotes skills install`",
            path.display()
        ),
    )
    .with_details(serde_json::json!({ "path": path }))
}

/// Held while a block is written or removed, so two changes in one process
/// run one after the other.
static WRITES: Mutex<()> = Mutex::new(());

/// The text of the file holding `text` (or none) with its block set to
/// `inner`: the block replaced in place, or added at the end after a line
/// break when the file doesn't end in one, or the file's only content when
/// there is no file. Returns `None` when the block is already current, and
/// refuses an edited block.
fn with_block(path: &Path, text: Option<&str>, inner: &str) -> Result<Option<Change>> {
    let block = render(inner);
    let Some(text) = text else {
        return Ok(Some(Change {
            text: block,
            created: true,
            added_newline: false,
        }));
    };
    match find(text) {
        Found::Broken => Err(edited_error(path)),
        Found::One {
            start,
            end,
            hash,
            inner: found,
            version,
        } => {
            if sha256(&found) != hash {
                return Err(edited_error(path));
            }
            if version == crate::VERSION && found == inner {
                return Ok(None);
            }
            // The end marker's line may have had no newline at the end of
            // the file; keep it that way.
            let had_newline = text[..end].ends_with('\n');
            let block = if had_newline {
                block
            } else {
                block.trim_end_matches('\n').to_owned()
            };
            Ok(Some(Change {
                text: format!("{}{block}{}", &text[..start], &text[end..]),
                created: false,
                added_newline: false,
            }))
        }
        Found::None => {
            let added_newline = !text.is_empty() && !text.ends_with('\n');
            Ok(Some(Change {
                text: format!("{text}{}{block}", if added_newline { "\n" } else { "" }),
                created: false,
                added_newline,
            }))
        }
    }
}

/// A file's new text, and what writing the block added besides it.
struct Change {
    text: String,
    /// The file didn't exist: Orc Notes created it.
    created: bool,
    /// A line break added before the block, the file not ending in one.
    added_newline: bool,
}

/// How a block was added to a file, which removal undoes, kept on this
/// machine (FR-085).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Added {
    pub created: bool,
    pub added_newline: bool,
}

/// Records how the block was added to the file at `path`, on this
/// machine only: no operation or snapshot carries it.
pub fn record_added(conn: &Connection, path: &Path, added: Added) -> Result<()> {
    conn.execute(
        "INSERT INTO instruction_blocks (path, created, added_newline, written_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (path) DO UPDATE SET created = ?2, added_newline = ?3, written_at = ?4",
        params![
            path.to_string_lossy(),
            added.created,
            added.added_newline,
            crate::clock::system_now()
        ],
    )?;
    Ok(())
}

/// How the block was added to the file at `path`, as recorded; nothing
/// added besides the block when there is no record.
pub fn added(conn: &Connection, path: &Path) -> Result<Added> {
    Ok(conn
        .query_row(
            "SELECT created, added_newline FROM instruction_blocks WHERE path = ?1",
            [path.to_string_lossy()],
            |row| {
                Ok(Added {
                    created: row.get(0)?,
                    added_newline: row.get(1)?,
                })
            },
        )
        .optional()?
        .unwrap_or_default())
}

/// Forgets how the block was added to the file at `path`, once it's gone.
pub fn forget(conn: &Connection, path: &Path) -> Result<()> {
    conn.execute(
        "DELETE FROM instruction_blocks WHERE path = ?1",
        [path.to_string_lossy()],
    )?;
    Ok(())
}

/// What a write did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrote {
    /// The block was already current.
    Nothing,
    /// It wrote the block, which the file didn't hold before when `added`
    /// is `Some`.
    Written { added: Option<Added> },
}

/// Sets the block at `path` to `inner`, writing only when it would change
/// (FR-083), and refusing an edited block with `INSTRUCTION_BLOCK_EDITED`
/// (FR-084) or a symbolic link with `IO`, which may point into a
/// repository. The write is atomic and keeps the file's permissions
/// (NFR-007).
pub fn write(path: &Path, inner: &str) -> Result<Wrote> {
    let _held = WRITES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    refuse_link(path)?;
    let text = read(path)?;
    let Some(change) = with_block(path, text.as_deref(), inner)? else {
        return Ok(Wrote::Nothing);
    };
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|error| io_error(path, error))?;
    }
    replace_keeping_permissions(path, change.text.as_bytes())
        .map_err(|error| io_error(path, error))?;
    let fresh = text
        .as_deref()
        .is_none_or(|text| matches!(find(text), Found::None));
    Ok(Wrote::Written {
        added: fresh.then_some(Added {
            created: change.created,
            added_newline: change.added_newline,
        }),
    })
}

/// Takes the block out of the file at `path`, leaving the rest byte for
/// byte: the line break `added` records is taken out with it, and a file
/// Orc Notes created that holds nothing else is deleted (FR-085). Returns
/// whether there was a block. An edited block is refused.
pub fn remove(path: &Path, added: Added) -> Result<bool> {
    let _held = WRITES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    refuse_link(path)?;
    let Some(text) = read(path)? else {
        return Ok(false);
    };
    let (start, end) = match find(&text) {
        Found::None => return Ok(false),
        Found::Broken => return Err(edited_error(path)),
        Found::One {
            start,
            end,
            hash,
            inner,
            ..
        } => {
            if sha256(&inner) != hash {
                return Err(edited_error(path));
            }
            (start, end)
        }
    };
    let before = &text[..start];
    let before = if added.added_newline && end == text.len() {
        before.strip_suffix('\n').unwrap_or(before)
    } else {
        before
    };
    let rest = format!("{before}{}", &text[end..]);
    if rest.is_empty() && added.created {
        std::fs::remove_file(path).map_err(|error| io_error(path, error))?;
    } else {
        replace_keeping_permissions(path, rest.as_bytes())
            .map_err(|error| io_error(path, error))?;
    }
    Ok(true)
}

fn io_error(path: &Path, error: std::io::Error) -> Error {
    Error::new(
        ErrorCode::Io,
        format!("can't write {}: {error}", path.display()),
    )
}

/// Refuses a file that is a symbolic link: it may point into a repository,
/// such as a dotfiles checkout, and Orc Notes writes into none.
fn refuse_link(path: &Path) -> Result<()> {
    let linked = std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink());
    if linked {
        return Err(Error::new(
            ErrorCode::Io,
            format!(
                "{} is a symbolic link, which may point into a repository, so Orc Notes won't write its block through it; replace it with a real file to let `orcnotes skills install` keep the block",
                path.display()
            ),
        )
        .with_details(serde_json::json!({ "path": path })));
    }
    Ok(())
}

/// Replaces the file at `path` whole, through a temporary file beside it,
/// giving the new file the old one's permissions, or the usual `0644` for a
/// new one (NFR-007).
fn replace_keeping_permissions(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let folder = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let permissions = std::fs::metadata(path).map(|meta| meta.permissions()).ok();
    let mut temporary = tempfile::Builder::new()
        .prefix(".orcnotes-")
        .suffix(".tmp")
        .tempfile_in(folder)?;
    temporary.write_all(contents)?;
    temporary.as_file().sync_all()?;
    match permissions {
        Some(permissions) => temporary.as_file().set_permissions(permissions)?,
        None => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                temporary
                    .as_file()
                    .set_permissions(std::fs::Permissions::from_mode(0o644))?;
            }
        }
    }
    temporary.persist(path).map_err(|error| error.error)?;
    Ok(())
}

/// One open session the block lists.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Listed {
    workspace_id: i64,
    workspace: String,
    root: Option<String>,
    session: String,
    harness: String,
}

/// The lines between the markers for `harness`'s file (FR-082, FR-087):
/// the rule, this machine's open sessions in the harnesses that read the
/// file, grouped by workspace with its repository path, and the global, the
/// harness's, and each listed workspace's `start` instructions, one line of
/// at most 200 characters each; what doesn't fit in [`LIMIT`] is left out
/// and counted. `machine` is this machine's global ID when it is connected
/// to a sync service, so sessions other machines started are left out.
pub fn content(conn: &Connection, harness: Harness, machine: Option<&str>) -> Result<String> {
    let this: Option<i64> = match machine {
        Some(gid) => conn
            .query_row("SELECT id FROM machines WHERE gid = ?1", [gid], |row| {
                row.get(0)
            })
            .optional()?,
        None => None,
    };
    let [own, t3] = harness.session_harnesses();
    let mut stmt = conn.prepare(
        "SELECT w.id, w.name, w.repo_root, s.name, s.harness FROM sessions s
           JOIN workspaces w ON w.id = s.workspace_id
          WHERE s.closed_at IS NULL AND s.deleted_at IS NULL
            AND s.harness IN (?1, ?2)
            AND (s.machine_id IS NULL OR s.machine_id = ?3)
          ORDER BY w.name, s.name",
    )?;
    let sessions: Vec<Listed> = stmt
        .query_map(params![own, t3, this], |row| {
            Ok(Listed {
                workspace_id: row.get(0)?,
                workspace: row.get(1)?,
                root: row.get(2)?,
                session: row.get(3)?,
                harness: row.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;

    let mut session_lines = Vec::new();
    let mut workspaces: Vec<(i64, String)> = Vec::new();
    for listed in &sessions {
        let place = workspace_label(&listed.workspace, listed.root.as_deref());
        session_lines.push(format!(
            "- {place}: session {}, {}",
            listed.session, listed.harness
        ));
        if !workspaces.iter().any(|(id, _)| *id == listed.workspace_id) {
            workspaces.push((listed.workspace_id, place));
        }
    }

    let mut instruction_lines = Vec::new();
    let mut shared = conn.prepare(
        "SELECT number, layer, harness, text FROM instructions
          WHERE removed_at IS NULL AND cadence = 'start'
            AND (layer = 'global' OR (layer = 'harness' AND harness IN (?1, ?2)))
          ORDER BY CASE layer WHEN 'global' THEN 0 ELSE 1 END, id",
    )?;
    let rows: Vec<(i64, String, Option<String>, String)> = shared
        .query_map(params![own, t3], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    for (number, layer, on, text) in rows {
        let scope = match on {
            Some(on) => format!("{layer} {on}"),
            None => layer,
        };
        instruction_lines.push(format!("- i{number} ({scope}): {}", one_line(&text)));
    }
    let mut own_ws = conn.prepare(
        "SELECT number, text FROM instructions
          WHERE removed_at IS NULL AND cadence = 'start' AND layer = 'workspace'
            AND workspace_id = ?1
          ORDER BY id",
    )?;
    for (id, place) in &workspaces {
        let rows: Vec<(i64, String)> = own_ws
            .query_map([id], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (number, text) in rows {
            instruction_lines.push(format!("- i{number} ({place}): {}", one_line(&text)));
        }
    }

    Ok(fit(session_lines, instruction_lines, sessions.first()))
}

/// Builds the lines between the markers, leaving out the last instruction
/// lines, then the last session lines, until the block fits in [`LIMIT`].
fn fit(mut sessions: Vec<String>, mut instructions: Vec<String>, first: Option<&Listed>) -> String {
    let mut left_out = 0;
    loop {
        let inner = compose(&sessions, &instructions, left_out, first);
        if render(&inner).chars().count() <= LIMIT
            || (sessions.is_empty() && instructions.is_empty())
        {
            return inner;
        }
        if instructions.pop().is_none() {
            sessions.pop();
        }
        left_out += 1;
    }
}

fn compose(
    sessions: &[String],
    instructions: &[String],
    left_out: usize,
    first: Option<&Listed>,
) -> String {
    let mut lines = vec![
        "## Orc Notes".to_owned(),
        String::new(),
        "Orc Notes writes this block from its database and refreshes it as sessions and instructions change; edits inside the markers are refused, so keep your own text outside them. Remove it with `orcnotes skills remove`.".to_owned(),
        String::new(),
        RULE.to_owned(),
        String::new(),
    ];
    if sessions.is_empty() {
        lines.push(
            "Open sessions on this machine: none; start one with `orcnotes session start <name> --harness <harness>`."
                .to_owned(),
        );
    } else {
        lines.push("Open sessions on this machine, by the folder each workspace is in:".to_owned());
        lines.extend(sessions.iter().cloned());
    }
    lines.push(String::new());
    if instructions.is_empty() {
        lines.push("Start instructions: none.".to_owned());
    } else {
        lines.push("Start instructions:".to_owned());
        lines.extend(instructions.iter().cloned());
    }
    if left_out > 0 {
        let name = first.map_or("<name>", |listed| listed.session.as_str());
        lines.push(String::new());
        lines.push(format!(
            "{left_out} more left out to keep this block short; run `orcnotes instructions --session {name}` for the rest."
        ));
    }
    let mut inner = lines.join("\n");
    inner.push('\n');
    inner
}

/// A workspace as the block names it: its repository path, with the home
/// folder as `~`, and its name (`~/dev/or_notes (workspace or_notes)`).
fn workspace_label(name: &str, root: Option<&str>) -> String {
    match root {
        Some(root) => format!("{} (workspace {name})", tilde(root)),
        None => format!("workspace {name}"),
    }
}

fn tilde(path: &str) -> String {
    let Some(home) = std::env::var_os("HOME").filter(|home| !home.is_empty()) else {
        return path.to_owned();
    };
    let home = home.to_string_lossy();
    let home = home.trim_end_matches('/');
    match path.strip_prefix(home) {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("~{rest}"),
        _ => path.to_owned(),
    }
}

/// An instruction's text on one line of at most [`LINE_LIMIT`] characters:
/// its white space collapsed, and cut with `…` when longer.
fn one_line(text: &str) -> String {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if joined.chars().count() <= LINE_LIMIT {
        return joined;
    }
    let cut: String = joined.chars().take(LINE_LIMIT - 1).collect();
    format!("{}…", cut.trim_end())
}
