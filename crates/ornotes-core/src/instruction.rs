//! Instructions: global, harness, and workspace layers, each with a cadence
//! that says when it is due, and the instructions view (spec FR-024 to
//! FR-027).

use crate::clock;
use crate::error::{Error, ErrorCode, Result};
use crate::types::{validate_harness, validate_slug};
use crate::workflow_reference::{WorkflowReference, workflow_reference};
use crate::workspace::Workspace;
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ValueRef};
use rusqlite::{Connection, OptionalExtension, Row, ToSql, params};
use serde::{Serialize, Serializer};
use std::fmt;
use std::str::FromStr;

/// The layer an instruction belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    /// Every session on the machine.
    Global,
    /// Every session in one harness.
    Harness,
    /// Every session in one workspace.
    Workspace,
}

impl Layer {
    pub const ALL: [Layer; 3] = [Layer::Global, Layer::Harness, Layer::Workspace];

    /// The stored and JSON form: `global`, `harness`, or `workspace`.
    pub fn as_str(self) -> &'static str {
        match self {
            Layer::Global => "global",
            Layer::Harness => "harness",
            Layer::Workspace => "workspace",
        }
    }
}

impl fmt::Display for Layer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Layer {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        Layer::ALL
            .into_iter()
            .find(|layer| layer.as_str() == text)
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::InvalidInput,
                    format!("'{text}' isn't a layer; use global, harness, or workspace"),
                )
            })
    }
}

impl FromSql for Layer {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        value
            .as_str()?
            .parse()
            .map_err(|error| FromSqlError::Other(Box::new(error)))
    }
}

/// When an instruction is due.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cadence {
    /// When a session starts or resumes.
    Start,
    /// When a session closes, or tries to.
    Close,
    /// Every N writes in a session, for N of at least 1.
    Every(u32),
}

impl Cadence {
    /// Whether this cadence is due at a moment.
    pub fn is_due(self, moment: Moment) -> bool {
        match (self, moment) {
            (Cadence::Start, Moment::Start) | (Cadence::Close, Moment::Close) => true,
            (Cadence::Every(n), Moment::Write { count }) => count >= 1 && count % i64::from(n) == 0,
            _ => false,
        }
    }
}

impl fmt::Display for Cadence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Cadence::Start => f.write_str("start"),
            Cadence::Close => f.write_str("close"),
            Cadence::Every(n) => write!(f, "every:{n}"),
        }
    }
}

impl FromStr for Cadence {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        let every = |count: &str| {
            Some(count)
                .filter(|count| !count.is_empty() && count.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|count| count.parse::<u32>().ok())
                .filter(|n| *n >= 1)
        };
        match text {
            "start" => Ok(Cadence::Start),
            "close" => Ok(Cadence::Close),
            _ => text
                .strip_prefix("every:")
                .and_then(every)
                .map(Cadence::Every)
                .ok_or_else(|| {
                    Error::new(
                        ErrorCode::InvalidInput,
                        format!(
                            "'{text}' isn't a cadence; use start, close, or every:<N> with N of at least 1"
                        ),
                    )
                    .with_details(serde_json::json!({
                        "cadence": text,
                        "valid": ["start", "close", "every:<N>"],
                    }))
                }),
        }
    }
}

impl Serialize for Cadence {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl FromSql for Cadence {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        value
            .as_str()?
            .parse()
            .map_err(|error| FromSqlError::Other(Box::new(error)))
    }
}

/// A moment in a session when instructions can be due.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    /// The session started or resumed.
    Start,
    /// The session made a write, bringing its write count to `count`.
    Write { count: i64 },
    /// The session closed, or tried to.
    Close,
}

/// An instruction as agents see it: `{id, layer, harness, cadence, text}`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Instruction {
    #[serde(skip)]
    pub row_id: i64,
    #[serde(skip)]
    pub workspace_id: Option<i64>,
    /// The ID agents type, such as `i3`.
    pub id: String,
    pub layer: Layer,
    /// The harness, set only for the harness layer.
    pub harness: Option<String>,
    pub cadence: Cadence,
    pub text: String,
}

impl Instruction {
    /// The layer as text output names it: `global`, `harness <name>`, or
    /// `workspace` (ADR 0004).
    pub fn layer_label(&self) -> String {
        match (&self.layer, &self.harness) {
            (Layer::Harness, Some(harness)) => format!("harness {harness}"),
            (layer, _) => layer.as_str().to_owned(),
        }
    }
}

const SELECT: &str = "SELECT id, layer, harness, workspace_id, cadence, text FROM instructions";

const ORDER: &str = "ORDER BY CASE layer WHEN 'global' THEN 0 WHEN 'harness' THEN 1 ELSE 2 END, id";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Instruction> {
    let row_id: i64 = row.get(0)?;
    Ok(Instruction {
        row_id,
        id: format!("i{row_id}"),
        layer: row.get(1)?,
        harness: row.get(2)?,
        workspace_id: row.get(3)?,
        cadence: row.get(4)?,
        text: row.get(5)?,
    })
}

fn query(conn: &Connection, filter: &str, params: &[&dyn ToSql]) -> Result<Vec<Instruction>> {
    let mut stmt = conn.prepare(&format!("{SELECT} WHERE {filter} {ORDER}"))?;
    let rows = stmt.query_map(params, from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Parses an instruction ID such as `i3` into its row ID.
pub fn parse_id(text: &str) -> Result<i64> {
    text.strip_prefix('i')
        .filter(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|number| number.parse::<i64>().ok())
        .filter(|number| *number >= 1)
        .ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidInput,
                format!("'{text}' isn't an instruction ID; use one such as i3"),
            )
        })
}

fn not_found(id: &str) -> Error {
    Error::new(
        ErrorCode::InstructionNotFound,
        format!("no instruction is {id} here; run `ornotes instructions list`"),
    )
}

/// Finds an instruction by ID, treating another workspace's instruction as
/// missing.
pub fn get(conn: &Connection, id: &str, workspace: Option<&Workspace>) -> Result<Instruction> {
    let row_id = parse_id(id)?;
    let instruction = conn
        .query_row(&format!("{SELECT} WHERE id = ?1"), [row_id], from_row)
        .optional()?
        .ok_or_else(|| not_found(id))?;
    if instruction.layer == Layer::Workspace
        && instruction.workspace_id != workspace.map(|workspace| workspace.id)
    {
        return Err(not_found(id));
    }
    Ok(instruction)
}

fn validate_text(text: &str) -> Result<&str> {
    let text = text.trim();
    if text.is_empty() {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            "an instruction's text can't be empty",
        ));
    }
    Ok(text)
}

/// Adds an instruction. The harness layer needs a harness, the workspace
/// layer a workspace, and no other layer takes a harness.
pub fn add(
    conn: &Connection,
    layer: Layer,
    harness: Option<&str>,
    workspace: Option<&Workspace>,
    cadence: Cadence,
    text: &str,
) -> Result<Instruction> {
    let text = validate_text(text)?;
    let (harness, workspace_id) = match layer {
        Layer::Harness => {
            let harness = harness.ok_or_else(|| {
                Error::new(
                    ErrorCode::InvalidInput,
                    "a harness instruction needs a harness; give --harness <harness>",
                )
            })?;
            validate_harness(harness)?;
            (Some(harness), None)
        }
        Layer::Global | Layer::Workspace if harness.is_some() => {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!("a {layer} instruction takes no harness; use --layer harness"),
            ));
        }
        Layer::Global => (None, None),
        Layer::Workspace => {
            let workspace = workspace.ok_or_else(|| {
                Error::new(
                    ErrorCode::InvalidInput,
                    "a workspace instruction needs a workspace; run it in a repository or give --workspace",
                )
            })?;
            (None, Some(workspace.id))
        }
    };
    conn.execute(
        "INSERT INTO instructions (layer, harness, workspace_id, cadence, text, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![
            layer.as_str(),
            harness,
            workspace_id,
            cadence.to_string(),
            text,
            clock::now()
        ],
    )?;
    Ok(conn.query_row(
        &format!("{SELECT} WHERE id = ?1"),
        [conn.last_insert_rowid()],
        from_row,
    )?)
}

/// Changes an instruction's text, cadence, or both.
pub fn edit(
    conn: &Connection,
    id: &str,
    workspace: Option<&Workspace>,
    text: Option<&str>,
    cadence: Option<Cadence>,
) -> Result<Instruction> {
    let instruction = get(conn, id, workspace)?;
    if text.is_none() && cadence.is_none() {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            "give new text, a new cadence, or both",
        ));
    }
    let text = text.map(validate_text).transpose()?;
    conn.execute(
        "UPDATE instructions SET text = COALESCE(?2, text), cadence = COALESCE(?3, cadence),
                updated_at = ?4 WHERE id = ?1",
        params![
            instruction.row_id,
            text,
            cadence.map(|cadence| cadence.to_string()),
            clock::now()
        ],
    )?;
    Ok(conn.query_row(
        &format!("{SELECT} WHERE id = ?1"),
        [instruction.row_id],
        from_row,
    )?)
}

/// Removes an instruction, returning it.
pub fn remove(conn: &Connection, id: &str, workspace: Option<&Workspace>) -> Result<Instruction> {
    let instruction = get(conn, id, workspace)?;
    conn.execute(
        "DELETE FROM instructions WHERE id = ?1",
        [instruction.row_id],
    )?;
    Ok(instruction)
}

/// Lists the global instructions, the harness instructions (all, or only
/// `harness`'s), and `workspace`'s, optionally of one layer; ordered global,
/// harness, workspace, then by ID.
pub fn list(
    conn: &Connection,
    workspace: Option<&Workspace>,
    layer: Option<Layer>,
    harness: Option<&str>,
) -> Result<Vec<Instruction>> {
    if let Some(harness) = harness {
        validate_harness(harness)?;
    }
    query(
        conn,
        "(layer = 'global'
           OR (layer = 'harness' AND (?1 IS NULL OR harness = ?1))
           OR (layer = 'workspace' AND workspace_id = ?2))
         AND (?3 IS NULL OR layer = ?3)",
        &[
            &harness,
            &workspace.map(|workspace| workspace.id),
            &layer.map(Layer::as_str),
        ],
    )
}

/// The instructions that apply to a session in `workspace` and `harness`:
/// the global ones, `harness`'s, and `workspace`'s, ordered by layer then ID.
pub fn applicable(
    conn: &Connection,
    workspace: Option<&Workspace>,
    harness: Option<&str>,
) -> Result<Vec<Instruction>> {
    if let Some(harness) = harness {
        validate_slug(harness, "harness")?;
    }
    query(
        conn,
        "layer = 'global'
         OR (layer = 'harness' AND harness = ?1)
         OR (layer = 'workspace' AND workspace_id = ?2)",
        &[&harness, &workspace.map(|workspace| workspace.id)],
    )
}

/// The instructions due at a moment in a session in `workspace` and
/// `harness` (FR-026).
pub fn due(
    conn: &Connection,
    workspace: &Workspace,
    harness: &str,
    moment: Moment,
) -> Result<Vec<Instruction>> {
    let mut instructions = applicable(conn, Some(workspace), Some(harness))?;
    instructions.retain(|instruction| instruction.cadence.is_due(moment));
    Ok(instructions)
}

/// What `ornotes instructions` prints: the instructions that apply, grouped
/// by layer, and the workspace's live workflow reference (FR-027).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InstructionsView {
    pub global: Vec<Instruction>,
    pub harness: Vec<Instruction>,
    pub workspace: Vec<Instruction>,
    pub workflows: Vec<WorkflowReference>,
}

/// The instructions view for a session, or for a harness when `harness` is
/// given without a session. With no harness, the harness list is empty.
pub fn view(
    conn: &Connection,
    workspace: &Workspace,
    harness: Option<&str>,
) -> Result<InstructionsView> {
    let mut view = InstructionsView {
        global: Vec::new(),
        harness: Vec::new(),
        workspace: Vec::new(),
        workflows: workflow_reference(conn, workspace)?,
    };
    for instruction in applicable(conn, Some(workspace), harness)? {
        match instruction.layer {
            Layer::Global => view.global.push(instruction),
            Layer::Harness => view.harness.push(instruction),
            Layer::Workspace => view.workspace.push(instruction),
        }
    }
    Ok(view)
}
