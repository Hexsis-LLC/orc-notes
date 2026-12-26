//! The app's commands after a workspace's rename (workspace-rename FR-018,
//! AC-011): every command that takes a workspace's name answers a former
//! name with the core's `WORKSPACE_RENAMED` and its new name, the cards name
//! each workspace's former names, and another machine's renamed workspace
//! shows its new name. No command is added.

mod support;

use orcnotes_core::Store;
use orcnotes_core::types::Reason;
use orcnotes_core::{session, workspace};
use orcnotes_desktop::commands;
use support::{Seeded, every_read, seeded};

/// The seeded workspace `ws`, renamed to `renamed` by its session s1.
fn renamed() -> Seeded {
    let seeded = seeded();
    let mut store = Store::open(seeded.dir.path()).unwrap();
    store
        .write(|tx| {
            let ws = workspace::find_by_name(tx, "ws")?;
            let s1 = session::find(tx, &ws, "s1")?;
            workspace::rename(tx, &ws, &s1, "renamed", &Reason::new("Clearer", "reason")?)
        })
        .unwrap();
    seeded
}

/// The reads that name no workspace.
const UNNAMED: [&str; 4] = [
    "workspaces",
    "waiting_on_you",
    "harnesses",
    "machine_instructions",
];

mod given_ws_renamed_to_renamed {
    use super::*;

    #[test]
    fn when_each_read_names_ws_then_it_is_refused_with_workspace_renamed() {
        let seeded = renamed();
        let answered: Vec<(&str, bool)> = every_read(&seeded.state)
            .into_iter()
            .filter(|(name, _)| !UNNAMED.contains(name))
            .map(|(name, result)| {
                (
                    name,
                    result.is_err_and(|error| error.starts_with("WORKSPACE_RENAMED ")),
                )
            })
            .collect();
        assert!(answered.iter().all(|(_, renamed)| *renamed), "{answered:?}");
    }

    #[test]
    fn when_the_workspace_is_read_as_ws_then_the_refusal_names_its_new_name() {
        let seeded = renamed();
        let error = commands::workspace(&seeded.state, None, "ws").unwrap_err();
        assert_eq!(
            (
                error.code.as_str(),
                error.details.as_ref().map(|details| details["now"].clone())
            ),
            ("WORKSPACE_RENAMED", Some(serde_json::json!("renamed")))
        );
    }

    // The app shows this message in the person's time zone by replacing
    // " on <the UTC date of renamed_at>" in it (apps/desktop/src/lib/api/
    // errors.ts, `inLocalTime`). If the core words the date another way,
    // change errors.ts with it, or a UTC date reaches people again.
    #[test]
    fn when_the_workspace_is_read_as_ws_then_the_message_names_the_utc_date_of_renamed_at() {
        let seeded = renamed();
        let error = commands::workspace(&seeded.state, None, "ws").unwrap_err();
        let at = error.details.as_ref().unwrap()["renamed_at"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(
            error.message.contains(&format!(" on {} (", &at[..10])),
            "{}",
            error.message
        );
    }

    #[test]
    fn when_a_reference_to_ws_is_resolved_then_the_refusal_names_its_new_name() {
        let seeded = renamed();
        let error =
            commands::resolve_reference(&seeded.state, "orcnotes://ws/entry/e1", None).unwrap_err();
        assert_eq!(
            (
                error.code.as_str(),
                error.details.as_ref().map(|details| details["now"].clone())
            ),
            ("WORKSPACE_RENAMED", Some(serde_json::json!("renamed")))
        );
    }

    #[test]
    fn when_the_workspace_is_read_as_renamed_then_it_answers() {
        let seeded = renamed();
        let workspace = commands::workspace(&seeded.state, None, "renamed").unwrap();
        assert_eq!(workspace["workspace"]["name"], "renamed");
    }

    #[test]
    fn when_the_workspaces_are_read_then_its_card_names_its_former_names() {
        let seeded = renamed();
        let cards = commands::workspaces(&seeded.state).unwrap();
        assert_eq!(
            cards["workspaces"][0]["former_names"],
            serde_json::json!(["ws"])
        );
    }
}

mod given_a_copy_of_another_machine_whose_workspace_was_renamed {
    use super::*;

    const MACHINE: &str = "0193a1b2-0000-7000-8000-0000000000c1";

    #[test]
    fn when_the_workspaces_are_read_then_its_card_shows_the_new_name() {
        let seeded = seeded();
        let copy = orcnotes::copies::copy_dir(seeded.dir.path(), MACHINE);
        std::fs::create_dir_all(&copy).unwrap();
        let mut store = Store::open(&copy).unwrap();
        store
            .write(|tx| {
                let theirs = workspace::init(
                    tx,
                    &orcnotes_core::detect::Locator::Named("theirs".to_owned()),
                    None,
                    &workspace::InitSource::Empty,
                )?;
                let s1 = session::start(tx, &theirs, "s1", "claude-code")?;
                workspace::rename(
                    tx,
                    &theirs,
                    &s1,
                    "theirs-renamed",
                    &Reason::new("Clearer", "reason")?,
                )
            })
            .unwrap();
        drop(store);

        // Other machines' workspaces show in the workspace list
        // (sync-service FR-030).
        let cards = commands::workspaces(&seeded.state).unwrap();

        let names: Vec<&str> = cards["workspaces"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|card| card["read_only"] == true)
            .map(|card| card["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["theirs-renamed"]);
    }
}
