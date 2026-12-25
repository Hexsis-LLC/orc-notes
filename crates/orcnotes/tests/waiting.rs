//! `orcnotes waiting`: what waits on the human, with how long and what the
//! human note asks (wake-triggers-deadlines FR-020 to FR-025).

mod support;

use serde_json::Value;
use support::sync_service::SyncService;
use support::{Env, noted};

/// A session `s1` with e1, a question asked of the human, and e2, work in
/// progress.
fn asked() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "Pick a name",
        "--workflow",
        "question",
        "--status",
        "asked",
        "--human-note",
        &noted("Names."),
    ]);
    env.write(&[
        "entry",
        "add",
        "Ship it",
        "--workflow",
        "work",
        "--status",
        "todo",
    ]);
    env
}

fn waiting_ids(envelope: &Value) -> Vec<String> {
    envelope["data"]["waiting_on_human"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["entry"].as_str().unwrap().to_owned())
        .collect()
}

/// The backticked commands in `text` that start with `orcnotes`, without
/// the program name.
fn quoted_commands(text: &str) -> Vec<Vec<String>> {
    text.split('`')
        .skip(1)
        .step_by(2)
        .filter_map(|quoted| quoted.strip_prefix("orcnotes "))
        .map(|command| command.split(' ').map(str::to_owned).collect())
        .collect()
}

mod given_an_entry_asked_of_the_human {
    use super::*;

    mod when_waiting_is_read_as_text {
        use super::*;

        fn act() -> String {
            asked().ok(&["waiting"]).stdout
        }

        #[test]
        fn then_it_counts_what_waits_in_its_heading() {
            assert!(act().contains("Waiting on you (1):"), "{}", act());
        }

        #[test]
        fn then_it_says_how_long_the_entry_has_waited() {
            let stdout = act();
            let line = stdout.lines().find(|line| line.contains("e1")).unwrap();
            assert!(
                line.contains(": waiting ") && line.contains("s, since "),
                "{line}"
            );
        }

        #[test]
        fn then_it_gives_what_the_human_note_needs_from_the_person() {
            assert!(act().contains("What I need from you:\n      An answer."));
        }

        #[test]
        fn then_it_leaves_out_an_entry_that_doesnt_need_the_human() {
            assert!(!act().contains("Ship it"));
        }
    }

    mod when_waiting_is_read_as_json {
        use super::*;

        fn act() -> Value {
            asked().json(&["waiting"])
        }

        #[test]
        fn then_it_lists_the_entry() {
            assert_eq!(waiting_ids(&act()), ["e1"]);
        }

        #[test]
        fn then_the_item_gives_when_it_began_waiting() {
            assert!(act()["data"]["waiting_on_human"][0]["waiting_since"].is_string());
        }

        #[test]
        fn then_the_item_gives_the_notes_need() {
            assert_eq!(act()["data"]["waiting_on_human"][0]["need"], "An answer.");
        }
    }
}

mod given_nothing_waits_on_the_human {
    use super::*;

    #[test]
    fn when_waiting_is_read_then_each_section_says_none() {
        let env = Env::with_session();
        assert_eq!(
            env.ok(&["waiting"]).stdout.trim(),
            "Waiting on you (0): none\n\nParked (0): none\n\nDeadlines (0): none"
        );
    }
}

mod given_an_entry_whose_note_predates_the_shape_rule {
    use super::*;

    fn setup() -> Env {
        let env = asked();
        env.sql("UPDATE entries SET human_note = 'Please decide the name.' WHERE number = 1");
        env
    }

    #[test]
    fn when_waiting_is_read_as_json_then_it_has_a_human_note() {
        assert_eq!(
            setup().json(&["waiting"])["data"]["waiting_on_human"][0]["has_human_note"],
            true
        );
    }

    #[test]
    fn when_waiting_is_read_as_json_then_its_need_is_null() {
        assert!(setup().json(&["waiting"])["data"]["waiting_on_human"][0]["need"].is_null());
    }

    #[test]
    fn when_the_command_its_text_gives_is_run_then_it_prints_the_note() {
        let env = setup();
        let stdout = env.ok(&["waiting"]).stdout;
        let commands = quoted_commands(&stdout);
        assert_eq!(commands.len(), 1, "{stdout}");
        let args: Vec<&str> = commands[0].iter().map(String::as_str).collect();
        assert!(env.ok(&args).stdout.contains("Please decide the name."));
    }
}

mod given_an_entry_waiting_with_no_human_note {
    use super::*;

    fn setup() -> Env {
        let env = asked();
        env.sql("UPDATE entries SET human_note = NULL WHERE number = 1");
        env
    }

    #[test]
    fn when_waiting_is_read_as_text_then_it_says_the_entry_has_no_human_note() {
        assert!(
            setup()
                .ok(&["waiting"])
                .stdout
                .contains("    It has no human note.")
        );
    }

    #[test]
    fn when_waiting_is_read_as_json_then_it_has_no_human_note() {
        assert_eq!(
            setup().json(&["waiting"])["data"]["waiting_on_human"][0]["has_human_note"],
            false
        );
    }
}

mod given_entries_waiting_in_two_sessions {
    use super::*;

    fn setup() -> Env {
        let env = asked();
        env.ok(&["session", "start", "s2", "--harness", "claude-code"]);
        env.ack_pending("s2");
        env.ok(&[
            "--session",
            "s2",
            "entry",
            "add",
            "Another ask",
            "--workflow",
            "question",
            "--status",
            "asked",
            "--human-note",
            &noted("Other."),
        ]);
        env
    }

    #[test]
    fn when_waiting_is_read_for_one_session_then_only_its_entries_are_listed() {
        assert_eq!(
            waiting_ids(&setup().json(&["--session", "s2", "waiting"])),
            ["e3"]
        );
    }

    #[test]
    fn when_waiting_is_read_for_a_session_that_doesnt_exist_then_it_is_refused_as_not_found() {
        let envelope = setup()
            .run(&["--json", "--session", "typo", "waiting"])
            .json();
        assert_eq!(envelope["error"]["code"], "SESSION_NOT_FOUND");
    }
}

mod given_the_macs_asked_entry_held_on_the_pc {
    use super::*;

    /// The Mac's repository workspace `repo`, with e1 asked of the human,
    /// fetched into the PC's copy of the Mac.
    fn setup() -> (SyncService, Env) {
        let service = SyncService::start();
        let (_, mac_token) = service.add_machine("mac");
        let mac = asked();
        mac.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &mac_token,
            "--share-workspaces",
        ]);
        mac.ok(&["sync", "now"]);
        let (_, pc_token) = service.add_machine("pc");
        let pc = Env::new();
        pc.run_with(&pc.outside(), &["init", "--workspace", "notes"], &[]);
        pc.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &pc_token,
            "--share-workspaces",
        ]);
        pc.ok(&["sync", "now"]);
        (service, pc)
    }

    #[test]
    fn when_waiting_is_read_with_machine_then_it_lists_the_macs_entry() {
        let (_service, pc) = setup();
        let envelope = pc
            .run_with(
                &pc.outside(),
                &[
                    "--json",
                    "waiting",
                    "--workspace",
                    "repo",
                    "--machine",
                    "mac",
                ],
                &[],
            )
            .json();
        assert_eq!(waiting_ids(&envelope), ["e1"]);
    }
}

#[cfg(feature = "sharing")]
mod given_a_workspace_linked_by_the_mac_and_the_pc_with_an_entry_asked_on_each_and_one_parked_and_one_due_on_the_mac {
    use super::*;

    const ORIGIN: &str = "git@github.com:Acme/App.git";

    fn set_origin(env: &Env) {
        std::fs::write(
            env.repo.join(".git/config"),
            format!("[core]\n\tbare = false\n[remote \"origin\"]\n\turl = {ORIGIN}\n"),
        )
        .unwrap();
    }

    fn connect(env: &Env, service: &SyncService, token: &str) {
        env.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            token,
            "--share-workspaces",
        ]);
    }

    fn ask(env: &Env, session: &str, title: &str) {
        let run = env.run(&[
            "--json",
            "--session",
            session,
            "entry",
            "add",
            title,
            "--workflow",
            "question",
            "--status",
            "asked",
            "--human-note",
            &noted("Names."),
        ]);
        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }

    /// The mac's workspace `repo`, with "Pick a name" asked in its session
    /// s1, "Ship the parser" parked until "Review the parser" finishes or
    /// three days pass, and "Tell the users", whose deadline passed three
    /// hours ago; and the pc, a checkout of the same repository that links
    /// it, with "Pick a colour" asked in its session p1; both caught up.
    fn setup() -> (SyncService, Env) {
        let service = SyncService::start();
        let (_, token) = service.add_machine("mac");
        let mac = Env::new();
        set_origin(&mac);
        mac.ok(&["init"]);
        mac.ok(&["session", "start", "s1", "--harness", "claude-code"]);
        mac.ack_pending("s1");
        ask(&mac, "s1", "Pick a name");
        for title in ["Ship the parser", "Review the parser", "Tell the users"] {
            mac.write(&[
                "entry",
                "add",
                title,
                "--workflow",
                "work",
                "--status",
                "doing",
            ]);
        }
        mac.write(&[
            "entry",
            "next",
            "e2",
            "--next-step",
            "Ship once reviewed.",
            "--next-by",
            "agent",
            "--wake-on",
            "e3",
            "--revisit",
            "3d",
            "--reason",
            "Waits on the review.",
        ]);
        mac.write(&["entry", "deadline", "set", "e4", "3d"]);
        connect(&mac, &service, &token);
        mac.ok(&["sync", "now"]);
        let (_, token) = service.add_machine("pc");
        let pc = Env::new();
        set_origin(&pc);
        connect(&pc, &service, &token);
        pc.ok(&["sync", "now"]);
        pc.ok(&[
            "workspace",
            "link",
            "repo",
            "--reason",
            "Answer the questions from the pc too.",
        ]);
        pc.ok(&["session", "start", "p1", "--harness", "codex"]);
        pc.ack_pending("p1");
        ask(&pc, "p1", "Pick a colour");
        pc.ok(&["sync", "now"]);
        mac.ok(&["sync", "now"]);
        pc.ok(&["sync", "now"]);
        // A passed deadline can't be set, so the pc's copy moves it back.
        pc.sql(
            "UPDATE entries SET deadline_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-3 hours')
              WHERE title = 'Tell the users';",
        );
        (service, pc)
    }

    /// Each item of `section` of `envelope`'s data, as its title and its
    /// owner's machine.
    fn owners(envelope: &Value, section: &str) -> Vec<(String, String)> {
        let mut owners: Vec<(String, String)> = envelope["data"][section]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| {
                (
                    item["title"].as_str().unwrap().to_owned(),
                    item["owner"]["machine"]["name"]
                        .as_str()
                        .unwrap()
                        .to_owned(),
                )
            })
            .collect();
        owners.sort();
        owners
    }

    #[test]
    fn when_the_pc_reads_waiting_then_it_lists_the_macs_parked_entry_with_its_machine() {
        let (_service, pc) = setup();
        let envelope = pc.run(&["--json", "waiting"]).json();
        assert_eq!(
            owners(&envelope, "parked"),
            [("Ship the parser".to_owned(), "mac".to_owned())]
        );
    }

    #[test]
    fn when_the_pc_reads_waiting_then_it_lists_the_macs_passed_deadline_with_its_machine() {
        let (_service, pc) = setup();
        let envelope = pc.run(&["--json", "waiting"]).json();
        assert_eq!(
            owners(&envelope, "deadlines"),
            [("Tell the users".to_owned(), "mac".to_owned())]
        );
    }

    #[test]
    fn when_the_pc_reads_waiting_then_it_lists_both_machines_entries_each_with_its_machine() {
        let (_service, pc) = setup();
        let envelope = pc.run(&["--json", "waiting"]).json();
        assert_eq!(
            owners(&envelope, "waiting_on_human"),
            [
                ("Pick a colour".to_owned(), "pc".to_owned()),
                ("Pick a name".to_owned(), "mac".to_owned()),
            ]
        );
    }
}

/// [`asked`], then e3, parked until e4 finishes or three days pass with a
/// reason, e4, its trigger, and e5, whose deadline passed three hours ago;
/// e1 and e3 have deadlines a day away.
fn deferred() -> Env {
    let env = asked();
    for title in ["Ship the parser", "Review the parser", "Tell the users"] {
        env.write(&[
            "entry",
            "add",
            title,
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
    }
    env.write(&[
        "entry",
        "next",
        "e3",
        "--next-step",
        "Ship once reviewed.",
        "--next-by",
        "agent",
        "--wake-on",
        "e4",
        "--revisit",
        "3d",
        "--reason",
        "Waits on the review.",
    ]);
    env.sql(
        "UPDATE entries SET deadline_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '+1 day')
          WHERE number IN (1, 3);
         UPDATE entries SET deadline_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-3 hours')
          WHERE number = 5;",
    );
    env
}

fn ids_in(envelope: &Value, section: &str) -> Vec<String> {
    envelope["data"][section]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["entry"].as_str().unwrap().to_owned())
        .collect()
}

/// The lines of `text`'s section headed `heading`, up to the blank line
/// that ends it.
fn section_of(text: &str, heading: &str) -> String {
    text.split("\n\n")
        .find(|section| section.starts_with(heading))
        .unwrap_or_default()
        .to_owned()
}

mod given_a_parked_entry_and_one_past_its_deadline {
    use super::*;

    mod when_waiting_is_read_as_text {
        use super::*;

        fn act() -> String {
            deferred().ok(&["waiting"]).stdout
        }

        #[test]
        fn then_the_waiting_entry_gives_its_deadline() {
            let waiting = section_of(&act(), "Waiting on you");
            assert!(
                waiting.contains("    deadline ") && waiting.contains(", near)"),
                "{waiting}"
            );
        }

        #[test]
        fn then_the_parked_section_counts_the_parked_entry() {
            assert!(act().contains("Parked (1):"), "{}", act());
        }

        #[test]
        fn then_the_parked_entry_says_how_long_it_has_been_parked() {
            let parked = section_of(&act(), "Parked");
            let line = parked.lines().find(|line| line.contains("e3")).unwrap();
            assert!(
                line.contains(": parked ") && line.contains(", since "),
                "{line}"
            );
        }

        #[test]
        fn then_the_parked_entry_gives_its_reason() {
            assert!(
                section_of(&act(), "Parked").contains("    reason: Waits on the review."),
                "{}",
                act()
            );
        }

        #[test]
        fn then_the_parked_entry_gives_its_trigger_and_revisit_time() {
            let parked = section_of(&act(), "Parked");
            assert!(
                parked.contains("    parked until e4 finishes or ")
                    && parked.contains("    trigger: e4 Review the parser (not finished)"),
                "{parked}"
            );
        }

        #[test]
        fn then_the_parked_entry_gives_its_deadline() {
            assert!(
                section_of(&act(), "Parked").contains("    deadline "),
                "{}",
                act()
            );
        }

        #[test]
        fn then_the_parked_entry_gives_its_next_step() {
            assert!(
                section_of(&act(), "Parked").contains("    next (agent): Ship once reviewed."),
                "{}",
                act()
            );
        }

        #[test]
        fn then_the_deadlines_section_gives_the_passed_deadline() {
            let deadlines = section_of(&act(), "Deadlines");
            assert!(
                deadlines.starts_with("Deadlines (1):")
                    && deadlines.contains("e5")
                    && deadlines.contains("(passed 3h ago)"),
                "{deadlines}"
            );
        }
    }

    mod when_waiting_is_read_as_json {
        use super::*;

        fn act() -> Value {
            deferred().json(&["waiting"])
        }

        #[test]
        fn then_the_waiting_item_gives_its_deadline_state() {
            assert_eq!(
                act()["data"]["waiting_on_human"][0]["deadline_state"],
                "near"
            );
        }

        #[test]
        fn then_it_lists_the_parked_entry() {
            assert_eq!(ids_in(&act(), "parked"), ["e3"]);
        }

        #[test]
        fn then_the_parked_item_gives_its_reason() {
            assert_eq!(
                act()["data"]["parked"][0]["park_reason"],
                "Waits on the review."
            );
        }

        #[test]
        fn then_the_parked_item_gives_its_trigger() {
            assert_eq!(
                act()["data"]["parked"][0]["wake_on"],
                serde_json::json!({"entry": "e4", "title": "Review the parser", "finished": false})
            );
        }

        #[test]
        fn then_it_lists_the_passed_deadline() {
            assert_eq!(ids_in(&act(), "deadlines"), ["e5"]);
        }

        #[test]
        fn then_the_deadline_item_gives_its_state() {
            assert_eq!(act()["data"]["deadlines"][0]["deadline_state"], "passed");
        }
    }
}

mod given_a_park_from_before_parks_had_reasons {
    use super::*;

    #[test]
    fn when_waiting_is_read_as_text_then_its_reason_is_none_recorded() {
        let env = deferred();
        env.sql("UPDATE entries SET park_reason = NULL WHERE number = 3;");
        assert!(
            section_of(&env.ok(&["waiting"]).stdout, "Parked")
                .contains("    reason: none recorded"),
        );
    }
}

mod given_parked_entries_and_deadlines_in_two_sessions {
    use super::*;

    /// [`deferred`] in s1, and s2 with e6, parked for a day, and e7, whose
    /// deadline is a day away.
    fn setup() -> Env {
        let env = deferred();
        env.ok(&["session", "start", "s2", "--harness", "codex"]);
        env.ack_pending("s2");
        for title in ["Write the notes", "Plan the next one"] {
            let run = env.run(&env.args_with_next_step(&[
                "--json",
                "--session",
                "s2",
                "entry",
                "add",
                title,
                "--workflow",
                "work",
                "--status",
                "doing",
            ]));
            assert_eq!(run.code, 0, "{}", run.stdout);
        }
        let run = env.run(&[
            "--json",
            "--session",
            "s2",
            "entry",
            "next",
            "e6",
            "--next-step",
            "Write them.",
            "--next-by",
            "agent",
            "--revisit",
            "1d",
            "--reason",
            "Waits on the release.",
        ]);
        assert_eq!(run.code, 0, "{}", run.stdout);
        env.sql(
            "UPDATE entries SET deadline_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '+1 day')
              WHERE number = 7;",
        );
        env
    }

    #[test]
    fn when_waiting_is_read_for_one_session_then_only_its_parked_entries_and_deadlines_are_listed()
    {
        let envelope = setup().json(&["waiting", "--session", "s2"]);
        assert_eq!(
            (ids_in(&envelope, "parked"), ids_in(&envelope, "deadlines")),
            (vec!["e6".to_owned()], vec!["e7".to_owned()])
        );
    }
}

mod given_the_macs_parked_entry_held_on_the_pc {
    use super::*;

    /// The Mac's [`deferred`] workspace `repo`, fetched into the PC's copy
    /// of the Mac.
    fn setup() -> (SyncService, Env) {
        let service = SyncService::start();
        let (_, mac_token) = service.add_machine("mac");
        let mac = deferred();
        mac.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &mac_token,
            "--share-workspaces",
        ]);
        mac.ok(&["sync", "now"]);
        let (_, pc_token) = service.add_machine("pc");
        let pc = Env::new();
        pc.run_with(&pc.outside(), &["init", "--workspace", "notes"], &[]);
        pc.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &pc_token,
            "--share-workspaces",
        ]);
        pc.ok(&["sync", "now"]);
        (service, pc)
    }

    /// What the PC reads as waiting in its copy of the Mac's `repo`.
    fn waiting(pc: &Env) -> Value {
        let read = ["--json", "waiting", "--workspace", "repo"];
        let read = [&read[..], &["--machine", "mac"]].concat();
        pc.run_with(&pc.outside(), &read, &[]).json()
    }

    #[test]
    fn when_waiting_is_read_with_machine_then_it_lists_the_macs_parked_entry_and_deadline() {
        let (_service, pc) = setup();
        let envelope = waiting(&pc);
        assert_eq!(
            (ids_in(&envelope, "parked"), ids_in(&envelope, "deadlines")),
            (vec!["e3".to_owned()], vec!["e5".to_owned()])
        );
    }

    #[test]
    fn when_waiting_is_read_with_machine_then_each_item_names_the_mac_as_its_owners_machine() {
        let (_service, pc) = setup();
        let data = waiting(&pc)["data"].clone();
        let owners = ["waiting_on_human", "parked", "deadlines"]
            .map(|section| data[section][0]["owner"]["machine"]["name"].clone());
        assert_eq!(owners, ["mac", "mac", "mac"]);
    }
}
