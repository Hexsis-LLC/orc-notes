//! The Baseline: the workflows and workspace instructions `ornotes init`
//! creates by default (spec FR-006). The skill describes it, so a change here
//! changes the skill.

use crate::types::StatusGroup;

/// One baseline status: name, group, and whether it needs the human.
pub struct BaselineStatus {
    pub name: &'static str,
    pub group: StatusGroup,
    pub needs_human: bool,
}

/// One baseline workflow. A transition's `from` of `None` means from any
/// status.
pub struct BaselineWorkflow {
    pub name: &'static str,
    pub statuses: &'static [BaselineStatus],
    pub transitions: &'static [(Option<&'static str>, &'static str)],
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
            status("dropped", StatusGroup::Done, false),
        ],
        transitions: &[
            (Some("todo"), "doing"),
            (Some("doing"), "waiting"),
            (Some("waiting"), "doing"),
            (Some("doing"), "needs-human"),
            (Some("needs-human"), "doing"),
            (Some("doing"), "done"),
            (Some("done"), "doing"),
            (None, "dropped"),
        ],
    },
    BaselineWorkflow {
        name: "question",
        statuses: &[
            status("open", StatusGroup::Todo, false),
            status("asked", StatusGroup::Waiting, true),
            status("answered", StatusGroup::Done, false),
            status("dropped", StatusGroup::Done, false),
        ],
        transitions: &[
            (Some("open"), "asked"),
            (Some("asked"), "answered"),
            (Some("open"), "answered"),
            (Some("asked"), "open"),
            (None, "dropped"),
        ],
    },
    BaselineWorkflow {
        name: "check",
        statuses: &[
            status("todo", StatusGroup::Todo, false),
            status("doing", StatusGroup::InProgress, false),
            status("done", StatusGroup::Done, false),
            status("dropped", StatusGroup::Done, false),
        ],
        transitions: &[
            (Some("todo"), "doing"),
            (Some("doing"), "todo"),
            (Some("doing"), "done"),
            (None, "dropped"),
        ],
    },
];

/// The baseline workspace instructions, in order.
pub const INSTRUCTIONS: &[BaselineInstruction] = &[
    BaselineInstruction {
        text: "Record every commitment as an entry before you act on it: work, a question you owe the user, or something to check, test, research, or prototype.",
        cadence: "start",
    },
    BaselineInstruction {
        text: "List the unfinished entries and the open fog, and pick up anything that has slipped.",
        cadence: "every:10",
    },
    BaselineInstruction {
        text: "Before you close the session, move or abandon every unfinished entry and resolve every fog item.",
        cadence: "close",
    },
];
