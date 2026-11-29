//! A temporary data folder seeded through the core, for the command tests.
#![allow(dead_code)]

use ornotes_core::detect::Locator;
use ornotes_core::entry::{self, NewEntry};
use ornotes_core::instruction::{self, Cadence, Layer};
use ornotes_core::types::{HumanNote, Reason};
use ornotes_core::workspace::{self, InitSource};
use ornotes_core::{Store, fog, log, session};
use ornotes_desktop::state::AppState;
use tempfile::TempDir;

/// The note e1 is asked with, then the note it's changed to.
pub const FIRST_NOTE: &str = "Pick a design.\n";
pub const SECOND_NOTE: &str = "Pick a design, A or B.\n";

/// A data folder holding workspace `ws` with session `s1`:
/// - e1, a question asked with a human note, changed once (versions 1, 2);
/// - e2, work to do blocked by e1, holding open fog f1;
/// - e3, part of e2;
/// - session fog f2, dismissed as "answered";
/// - a log line naming e1;
/// - a global instruction, `global`.
pub struct Seeded {
    pub dir: TempDir,
    pub state: AppState,
    pub global: String,
}

pub fn seeded() -> Seeded {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    let global = store
        .write(|tx| {
            let ws = workspace::init(
                tx,
                &Locator::Named("ws".to_owned()),
                None,
                &InitSource::Baseline,
            )?;
            let s1 = session::start(tx, &ws, "s1", "claude-code")?;
            let add = |new: NewEntry| entry::add(tx, &ws, &s1, &new);
            add(NewEntry {
                title: "Pick a design".to_owned(),
                workflow: "question".to_owned(),
                status: "asked".to_owned(),
                human_note: Some(HumanNote::new(FIRST_NOTE)?),
                ..Default::default()
            })?;
            entry::set_human_note(tx, &ws, &s1, "e1", &HumanNote::new(SECOND_NOTE)?)?;
            add(NewEntry {
                title: "Build it".to_owned(),
                workflow: "work".to_owned(),
                status: "todo".to_owned(),
                blocked_by: vec!["e1".to_owned()],
                ..Default::default()
            })?;
            add(NewEntry {
                title: "Part of it".to_owned(),
                workflow: "work".to_owned(),
                status: "todo".to_owned(),
                parent: Some("e2".to_owned()),
                ..Default::default()
            })?;
            fog::add(tx, &ws, &s1, "Does it scale?", Some("e2"))?;
            fog::add(tx, &ws, &s1, "Which font?", None)?;
            fog::dismiss(tx, &ws, &s1, "f2", &Reason::new("answered", "reason")?)?;
            log::add(tx, &ws, &s1, "Asked the owner.", &["e1".to_owned()])?;
            Ok(instruction::add(
                tx,
                Layer::Global,
                None,
                None,
                Cadence::Start,
                "Read the plan.",
                None,
            )?
            .id)
        })
        .unwrap();
    let state = AppState::new(dir.path());
    Seeded { dir, state, global }
}
