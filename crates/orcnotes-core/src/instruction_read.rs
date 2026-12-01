//! The desktop app's instruction reads (desktop-app spec FR-028 to FR-030):
//! the machine's instructions and a workspace's, each with its reference,
//! and the instruction reference itself (ADR 0009). Removed instructions are
//! left out. They only read, apart from the instruction write paths.

use crate::error::{Error, ErrorCode, Result};
use crate::instruction::{self, Instruction, Layer};
use crate::reference::{Reference, Target};
use crate::workflow_reference::{WorkflowReference, workflow_reference};
use crate::workspace::{self, Workspace};
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;

/// An instruction with its reference.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InstructionView {
    #[serde(flatten)]
    pub instruction: Instruction,
    pub reference: String,
}

/// One harness's instructions.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HarnessInstructions {
    pub harness: String,
    pub instructions: Vec<InstructionView>,
}

/// The machine's instructions: the global ones, then each harness's.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MachineInstructions {
    pub global: Vec<InstructionView>,
    pub harness: Vec<HarnessInstructions>,
}

/// A workspace's own instructions and its workflows as the generated
/// reference shows them.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WorkspaceInstructions {
    pub instructions: Vec<InstructionView>,
    pub workflows: Vec<WorkflowReference>,
}

fn view(instruction: Instruction, workspace: &str) -> InstructionView {
    let reference = Reference::new(workspace, Target::Instruction(instruction.id.clone()));
    InstructionView {
        reference: reference.to_string(),
        instruction,
    }
}

/// The live global instructions, then the live harness instructions grouped
/// by harness in name order, each by ID.
pub fn machine_instructions(conn: &Connection) -> Result<MachineInstructions> {
    let mut machine = MachineInstructions {
        global: Vec::new(),
        harness: Vec::new(),
    };
    for found in instruction::list(conn, None, None, None, false)? {
        match (found.layer, found.harness.clone()) {
            (Layer::Global, _) => machine.global.push(view(found, "")),
            (Layer::Harness, Some(harness)) => {
                let item = view(found, "");
                match machine.harness.iter_mut().find(|g| g.harness == harness) {
                    Some(group) => group.instructions.push(item),
                    None => machine.harness.push(HarnessInstructions {
                        harness,
                        instructions: vec![item],
                    }),
                }
            }
            _ => {}
        }
    }
    machine.harness.sort_by(|a, b| a.harness.cmp(&b.harness));
    Ok(machine)
}

/// The workspace's live instructions, by ID, and its workflow reference.
pub fn workspace_instructions(
    conn: &Connection,
    workspace: &Workspace,
) -> Result<WorkspaceInstructions> {
    let instructions =
        instruction::list(conn, Some(workspace), Some(Layer::Workspace), None, false)?
            .into_iter()
            .map(|found| view(found, &workspace.name))
            .collect();
    Ok(WorkspaceInstructions {
        instructions,
        workflows: workflow_reference(conn, workspace)?,
    })
}

/// The workspace a live instruction belongs to, or `None` for a global or
/// harness one; a removed or missing instruction is `INSTRUCTION_NOT_FOUND`.
fn find(conn: &Connection, id: &str) -> Result<(Instruction, Option<Workspace>)> {
    let row = instruction::parse_id(id)?;
    let workspace_row: Option<Option<i64>> = conn
        .query_row(
            "SELECT workspace_id FROM instructions WHERE number = ?1",
            [row],
            |r| r.get(0),
        )
        .optional()?;
    let workspace = match workspace_row.flatten() {
        Some(workspace_row) => workspace::list(conn)?
            .into_iter()
            .find(|workspace| workspace.id == workspace_row),
        None => None,
    };
    let found = instruction::get(conn, id, workspace.as_ref())?;
    Ok((found, workspace))
}

/// The reference of a live instruction, in the form its layer takes.
pub fn reference_of(conn: &Connection, id: &str) -> Result<Reference> {
    let (found, workspace) = find(conn, id)?;
    let host = workspace.map(|w| w.name).unwrap_or_default();
    Ok(Reference::new(host, Target::Instruction(found.id)))
}

/// The live instruction an instruction reference names, refusing one whose
/// form doesn't match its layer: a workspace instruction must name its own
/// workspace, and a global or harness one none.
pub fn resolve(conn: &Connection, reference: &Reference) -> Result<Instruction> {
    let Target::Instruction(id) = &reference.target else {
        return Err(Error::new(
            ErrorCode::InvalidReference,
            format!("'{reference}' doesn't name an instruction"),
        ));
    };
    let (found, workspace) = find(conn, id)?;
    let expected = workspace.map(|w| w.name).unwrap_or_default();
    if expected != reference.workspace {
        return Err(Error::new(
            ErrorCode::InstructionNotFound,
            format!(
                "no instruction is {id} at '{reference}'; its reference is '{}'",
                Reference::new(expected, Target::Instruction(found.id.clone()))
            ),
        ));
    }
    Ok(found)
}
