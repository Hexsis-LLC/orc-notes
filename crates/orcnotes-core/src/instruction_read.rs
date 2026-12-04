//! The desktop app's instruction reads (desktop-app spec FR-028 to FR-030):
//! the machine's instructions and a workspace's, each with its reference,
//! and the instruction reference itself (ADR 0009). Removed instructions are
//! left out. They only read, apart from the instruction write paths.

use crate::error::{Error, ErrorCode, Result};
use crate::instruction::{self, Instruction, Layer};
use crate::reference::{Reference, Target};
use crate::workflow_reference::{WorkflowReference, workflow_reference};
use crate::workspace::{self, Workspace};
use rusqlite::Connection;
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

/// The machine's instructions: the global and machine ones, then each
/// harness's, this machine's own and other machines' kept here.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MachineInstructions {
    pub global: Vec<InstructionView>,
    pub harness: Vec<HarnessInstructions>,
    /// This machine, once it has connected, so the app can tell its own
    /// instructions and its scope from another machine's (sync-service
    /// phase 5, FR-036).
    pub this_machine: Option<crate::machine::MachineRef>,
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
        this_machine: instruction::this_machine_named(conn)?
            .map(|(id, name)| crate::machine::MachineRef { id, name }),
    };
    for found in instruction::list(conn, None, None, None, false)? {
        match (found.layer, found.harness.clone()) {
            // A machine instruction applies in every harness, so it's
            // listed with the global ones, its scope saying its machine
            // (sync-service FR-036).
            (Layer::Global | Layer::Machine, _) => machine.global.push(view(found, "")),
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
/// Workspace instructions are numbered per workspace, so `i<N>` is looked up
/// in the workspace `within` names first, then among global and harness
/// instructions; with no workspace, a number only one instruction has. A
/// short ID (`exact` false) whose instruction connecting renumbered is
/// refused with `INSTRUCTION_RENUMBERED`; a full reference (`exact` true)
/// names whatever holds the number now.
fn find(
    conn: &Connection,
    id: &str,
    within: Option<i64>,
    exact: bool,
) -> Result<(Instruction, Option<Workspace>)> {
    let number = instruction::parse_id(id)?;
    if !exact {
        instruction::ensure_current(conn, number, within)?;
    }
    let holders: Vec<Option<i64>> = {
        let mut stmt = conn.prepare("SELECT workspace_id FROM instructions WHERE number = ?1")?;
        stmt.query_map([number], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?
    };
    let holder = match within {
        Some(workspace) if holders.contains(&Some(workspace)) => Some(workspace),
        _ if holders.contains(&None) => None,
        _ if holders.len() == 1 => holders[0],
        _ if holders.is_empty() => None,
        _ => {
            return Err(Error::new(
                ErrorCode::InstructionNotFound,
                format!(
                    "{id} names an instruction in more than one workspace; run the command in the repository of the workspace you mean, or use its full reference"
                ),
            ));
        }
    };
    let workspace = match holder {
        Some(workspace_row) => workspace::list(conn)?
            .into_iter()
            .find(|workspace| workspace.id == workspace_row),
        None => None,
    };
    let found = instruction::get_number(conn, number, workspace.as_ref())?;
    Ok((found, workspace))
}

/// The reference of a live instruction, in the form its layer takes.
pub fn reference_of(conn: &Connection, id: &str) -> Result<Reference> {
    reference_of_in(conn, id, None)
}

/// [`reference_of`], looking `id` up in the workspace `within` first.
pub fn reference_of_in(conn: &Connection, id: &str, within: Option<i64>) -> Result<Reference> {
    let (found, workspace) = find(conn, id, within, false)?;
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
    let within = if reference.workspace.is_empty() {
        None
    } else {
        let live = workspace::list(conn)?
            .into_iter()
            .find(|workspace| workspace.name == reference.workspace)
            .map(|workspace| workspace.id);
        // A workspace's former name answers with a pointer, as every other
        // lookup by name does (workspace-rename FR-008).
        if live.is_none()
            && let Some(rename) = workspace::former_rename(conn, &reference.workspace)?
        {
            return Err(workspace::renamed(
                &rename,
                &format!("use '{}' from now on", rename.workspace.name),
            ));
        }
        live
    };
    let (found, workspace) = find(conn, id, within, true)?;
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
