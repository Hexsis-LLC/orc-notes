//! The Baseline: the workflows and workspace instructions `orcnotes init`
//! creates by default (spec FR-006). The skill describes it, so a change here
//! changes the skill.

use crate::types::StatusGroup;

/// One baseline status: name, group, whether it needs the human, and
/// whether moving an entry into it needs a reason.
pub struct BaselineStatus {
    pub name: &'static str,
    pub group: StatusGroup,
    pub needs_human: bool,
    pub requires_reason: bool,
}

/// One baseline transition: a `from` of `None` means from any status.
pub struct BaselineTransition {
    pub from: Option<&'static str>,
    pub to: &'static str,
    /// Moving an entry along it needs a reason.
    pub requires_reason: bool,
}

/// One baseline workflow.
pub struct BaselineWorkflow {
    pub name: &'static str,
    pub statuses: &'static [BaselineStatus],
    pub transitions: &'static [BaselineTransition],
}

/// One baseline workspace instruction.
pub struct BaselineInstruction {
    pub text: &'static str,
    pub cadence: &'static str,
}

const fn status(name: &'static str, group: StatusGroup, needs_human: bool) -> BaselineStatus {
    BaselineStatus {
        name,
        group,
        needs_human,
        requires_reason: false,
    }
}

/// A done-group status that drops an entry: moving into it needs a reason
/// (spec FR-025).
const fn dropped() -> BaselineStatus {
    BaselineStatus {
        name: "dropped",
        group: StatusGroup::Done,
        needs_human: false,
        requires_reason: true,
    }
}

const fn transition(from: Option<&'static str>, to: &'static str) -> BaselineTransition {
    BaselineTransition {
        from,
        to,
        requires_reason: false,
    }
}

/// A transition that needs a reason, such as reopening a done entry.
const fn reasoned(from: Option<&'static str>, to: &'static str) -> BaselineTransition {
    BaselineTransition {
        from,
        to,
        requires_reason: true,
    }
}

/// The baseline workflows, in order.
pub const WORKFLOWS: &[BaselineWorkflow] = &[
    BaselineWorkflow {
        name: "work",
        statuses: &[
            status("todo", StatusGroup::Todo, false),
            status("doing", StatusGroup::InProgress, false),
            status("waiting", StatusGroup::Waiting, false),
            status("needs-human", StatusGroup::Waiting, true),
            status("done", StatusGroup::Done, false),
            dropped(),
        ],
        transitions: &[
            transition(Some("todo"), "doing"),
            transition(Some("doing"), "waiting"),
            transition(Some("waiting"), "doing"),
            transition(Some("doing"), "needs-human"),
            transition(Some("needs-human"), "doing"),
            transition(Some("doing"), "done"),
            reasoned(Some("done"), "doing"),
            transition(None, "dropped"),
        ],
    },
    BaselineWorkflow {
        name: "question",
        statuses: &[
            status("open", StatusGroup::Todo, false),
            status("asked", StatusGroup::Waiting, true),
            status("answered", StatusGroup::Done, false),
            dropped(),
        ],
        transitions: &[
            transition(Some("open"), "asked"),
            transition(Some("asked"), "answered"),
            transition(Some("open"), "answered"),
            transition(Some("asked"), "open"),
            transition(None, "dropped"),
        ],
    },
    BaselineWorkflow {
        name: "check",
        statuses: &[
            status("todo", StatusGroup::Todo, false),
            status("doing", StatusGroup::InProgress, false),
            status("done", StatusGroup::Done, false),
            dropped(),
        ],
        transitions: &[
            transition(Some("todo"), "doing"),
            transition(Some("doing"), "todo"),
            transition(Some("doing"), "done"),
            transition(None, "dropped"),
        ],
    },
];

/// The baseline workspace instructions, in order. The routine check for
/// anything that slipped is the checkpoint now, which Orc Notes runs itself,
/// so the baseline has no every-10 instruction for it (spec FR-041).
pub const INSTRUCTIONS: &[BaselineInstruction] = &[
    BaselineInstruction {
        text: "Record every commitment as an entry before you act on it: work, a question you owe the user, or something to check, test, research, or prototype.",
        cadence: "start",
    },
    BaselineInstruction {
        text: "Before you close the session, move or abandon every unfinished entry and resolve every fog item.",
        cadence: "close",
    },
];
