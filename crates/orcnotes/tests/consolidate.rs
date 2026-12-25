//! An agent consolidating two linked projects: merging duplicates, and
//! adopting another machine's entries (sync-service FR-065, AC-059).
#![cfg(not(feature = "sharing"))]

mod support;

use serde_json::Value;
use support::Env;
use support::linked::*;
use support::sync_service::SyncService;

const MACS: &str = "orcnotes://mac@repo/entry/e1";
const PCS: &str = "orcnotes://pc@repo/entry/e1";
const WHY: [&str; 2] = ["--reason", "They are the same work."];

/// The mac's `e1` and the pc's `e1` are one piece of work.
mod given_one_piece_of_work_that_two_linked_machines_both_track {
    use super::*;

    fn setup() -> (SyncService, Env, Env) {
        let service = SyncService::start();
        let mac = working(&service, "mac", Some(ORIGIN));
        let pc = working(&service, "pc", Some(ORIGIN));
        linked(&pc);
        mac.ok(&["sync", "now"]);
        (service, mac, pc)
    }

    #[test]
    fn when_each_merges_the_others_offline_then_both_still_show() {
        let (_service, mac, pc) = setup();
        go_offline(&pc);
        merge(&pc, MACS, "e1");
        merge(&mac, PCS, "e1");
        go_online(&pc);
        pc.ok(&["sync", "now"]);
        assert_eq!(listed(&pc), ["Ship mac's parser", "Ship pc's parser"]);
    }

    #[test]
    fn when_an_entry_is_merged_into_one_that_is_merged_then_the_refusal_names_the_kept_one() {
        let (_service, _mac, pc) = setup();
        merge(&pc, MACS, "e1");
        let refused = pc.json(&[&["entry", "merge", "e1", "--into", MACS], &WHY[..]].concat());
        assert!(
            refused["error"]["message"]
                .to_string()
                .contains(&format!("itself merged into {PCS}")),
            "{refused}"
        );
    }

    mod when_the_pc_merges_the_macs_into_its_own {
        use super::*;

        fn setup() -> (SyncService, Env, Env) {
            let (service, mac, pc) = super::setup();
            merge(&pc, MACS, "e1");
            mac.ok(&["sync", "now"]);
            (service, mac, pc)
        }

        #[test]
        fn then_every_machine_lists_only_the_kept_entry() {
            let (_service, mac, pc) = setup();
            assert_eq!(
                (listed(&mac), listed(&pc)),
                (names(&["Ship pc's parser"]), names(&["Ship pc's parser"]))
            );
        }

        #[test]
        fn then_the_kept_entry_names_the_merged_one() {
            let (_service, mac, _pc) = setup();
            let shown = mac.json(&["entry", "show", PCS]);
            assert_eq!(
                shown["data"]["entry"]["merged"][0]["reference"], MACS,
                "{shown}"
            );
        }

        #[test]
        fn then_the_merged_entry_still_opens_and_names_the_kept_one() {
            let (_service, _mac, pc) = setup();
            let shown = pc.json(&["show", MACS]);
            assert_eq!(
                shown["data"]["entry"]["merged_into"]["reference"], PCS,
                "{shown}"
            );
        }

        #[test]
        fn then_a_link_to_the_merged_entry_reads_as_one_to_the_kept_entry() {
            let (_service, mac, _pc) = setup();
            let added = add(&mac, "Release the parser", &["--blocked-by", "e1"]);
            let shown = mac.json(&["entry", "show", &added]);
            assert_eq!(
                shown["data"]["entry"]["blocked_by"],
                serde_json::json!([PCS]),
                "{shown}"
            );
        }

        #[test]
        fn then_the_mac_is_told_once() {
            let (_service, mac, _pc) = setup();
            let told: Vec<usize> = ["First", "Second"]
                .iter()
                .map(|line| news(&mac.write(&["log", "add", line, "--no-promise"])).len())
                .collect();
            assert_eq!(told, [1, 0]);
        }

        #[test]
        fn then_the_command_the_mac_is_told_finishes_its_own_copy() {
            let (_service, mac, _pc) = setup();
            let told = news(&mac.write(&["log", "add", "First", "--no-promise"]));
            let command = told[0].split('`').nth(1).unwrap().to_owned();
            let words = support::shell_words(&command);
            let words: Vec<&str> = words.iter().skip(1).map(String::as_str).collect();
            mac.ok(&words);
            assert_eq!(
                mac.json(&["entry", "show", "e1"])["data"]["entry"]["status_group"],
                "done"
            );
        }

        #[test]
        fn then_the_merged_entry_stays_out_of_the_list_once_it_is_finished() {
            let (_service, mac, pc) = setup();
            mac.write(&["entry", "status", "e1", "dropped", "--reason", "Merged."]);
            pc.ok(&["sync", "now"]);
            assert_eq!(all_listed(&pc), ["Ship pc's parser"]);
        }

        #[test]
        fn then_the_merged_entry_shows_again_once_it_changes_on_its_own_machine() {
            let (_service, mac, pc) = setup();
            mac.write(&["entry", "edit", "e1", "--append", "One more case."]);
            pc.ok(&["sync", "now"]);
            let list = pc.json(&["entry", "list", "--text", "mac's"]);
            assert_eq!(
                list["data"]["entries"][0]["merged_into"]["changed_since"], true,
                "{list}"
            );
        }

        #[test]
        fn then_undoing_it_shows_both() {
            let (_service, _mac, pc) = setup();
            pc.ok(&["entry", "unmerge", MACS, "--reason", "They differ."]);
            assert_eq!(listed(&pc), ["Ship mac's parser", "Ship pc's parser"]);
        }

        #[test]
        fn then_only_the_pc_can_undo_it() {
            let (_service, mac, _pc) = setup();
            let refused = mac.json(&["entry", "unmerge", "e1", "--reason", "They differ."]);
            assert!(
                refused["error"]["message"]
                    .to_string()
                    .contains("only pc takes it back"),
                "{refused}"
            );
        }

        #[test]
        fn then_the_mac_lists_its_own_again_once_it_unlinks() {
            let (_service, mac, _pc) = setup();
            mac.ok(&["workspace", "unlink", "--reason", "Apart."]);
            assert_eq!(listed(&mac), ["Ship mac's parser"]);
        }
    }
}

/// On the mac, `Release the parser` waits for the owner, with a note, a
/// deadline that has passed, a checklist, and a body, and `Ship mac's
/// parser` is blocked by it.
mod given_linked_work_on_the_mac_and_a_session_on_the_pc {
    use super::*;

    fn setup() -> (SyncService, Env, Env, String) {
        let service = SyncService::start();
        let mac = Env::new();
        set_origin(&mac, ORIGIN);
        mac.ok(&["init"]);
        mac.ok(&["session", "start", "s1", "--harness", "claude-code"]);
        mac.ack_pending("s1");
        add(&mac, "Ship mac's parser", &[]);
        let release = add(&mac, "Release the parser", &["--body", "Version 2."]);
        mac.write(&["entry", "status", &release, "doing"]);
        mac.write(&[
            "entry",
            "status",
            &release,
            "needs-human",
            "--human-note",
            &support::noted("Approve the release."),
            "--next-step",
            "Approve it.",
            "--next-by",
            "human",
        ]);
        mac.write(&["entry", "checklist", "add", &release, "Tests", "Notes"]);
        mac.write(&[
            "entry",
            "checklist",
            "tick",
            &release,
            "1",
            "--evidence",
            "All pass.",
        ]);
        mac.write(&["entry", "link", "e1", "--blocked-by", &release]);
        mac.write(&["entry", "deadline", "set", &release, "2099-01-01"]);
        mac.sql(
            "UPDATE entries SET deadline_at = '2026-01-01T00:00:00Z' WHERE title LIKE 'Release%'",
        );
        connect(&mac, &service, "mac");
        mac.ok(&["sync", "now"]);
        let pc = working(&service, "pc", Some(ORIGIN));
        linked(&pc);
        (service, mac, pc, release)
    }

    #[test]
    fn when_a_workflow_the_pc_lacks_is_adopted_then_the_refusal_asks_where_it_starts() {
        let (_service, mac, pc, release) = setup();
        mac.write(&[
            "workflow",
            "status",
            "add",
            "work",
            "review",
            "--group",
            "in_progress",
        ]);
        mac.write(&[
            "workflow",
            "transition",
            "add",
            "work",
            "--from",
            "any",
            "--to",
            "review",
        ]);
        mac.write(&["entry", "status", "e1", "review"]);
        pc.ok(&["sync", "now"]);
        let refused = adopting(&pc, &[MACS]);
        assert!(
            refused["error"]["message"]
                .to_string()
                .contains("--workflow <workflow> --status <status>"),
            "{release} {refused}"
        );
    }

    mod when_the_pc_adopts_both {
        use super::*;

        /// The new entries' JSON, as `entry show` gives them: the parser,
        /// then the release.
        fn setup() -> (SyncService, Env, Env, [Value; 2]) {
            let (service, mac, pc, release) = super::setup();
            let done = adopting(&pc, &[MACS, &reference(&release)]);
            assert_eq!(done["ok"], true, "{done}");
            let shown = [0, 1].map(|at| {
                let id = done["data"]["adopted"][at]["entry"]["id"].as_str().unwrap();
                pc.json(&["entry", "show", id])["data"]["entry"].clone()
            });
            (service, mac, pc, shown)
        }

        #[test]
        fn then_the_release_has_its_originals_title_body_status_and_next_step() {
            let (_service, _mac, _pc, [_, release]) = setup();
            assert_eq!(
                ["title", "body", "status", "next_step", "next_by"].map(|field| &release[field]),
                [
                    "Release the parser",
                    "Version 2.",
                    "needs-human",
                    "Approve it.",
                    "human"
                ],
                "{release}"
            );
        }

        #[test]
        fn then_the_release_has_its_originals_checklist() {
            let (_service, _mac, _pc, [_, release]) = setup();
            let items: Vec<_> = release["checklist"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| {
                    (
                        item["text"].as_str().unwrap(),
                        item["state"].as_str().unwrap(),
                    )
                })
                .collect();
            assert_eq!(items, [("Tests", "ticked"), ("Notes", "open")]);
        }

        #[test]
        fn then_the_release_has_its_originals_human_note() {
            let (_service, _mac, pc, [_, release]) = setup();
            let note = pc.json(&["entry", "human-note", release["id"].as_str().unwrap()]);
            assert_eq!(
                note["data"]["human_note"],
                support::noted("Approve the release.")
            );
        }

        #[test]
        fn then_the_release_has_its_originals_deadline_that_passed() {
            let (_service, _mac, _pc, [_, release]) = setup();
            assert_eq!(release["deadline_at"], "2026-01-01T00:00:00Z");
        }

        #[test]
        fn then_the_link_between_them_comes_along() {
            let (_service, _mac, _pc, [parser, release]) = setup();
            assert_eq!(parser["blocked_by"][0], release["id"]);
        }

        #[test]
        fn then_each_names_its_original() {
            let (_service, _mac, _pc, [parser, _]) = setup();
            assert_eq!(parser["merged"][0]["reference"], MACS, "{parser}");
        }

        #[test]
        fn then_the_mac_lists_the_new_ones_as_the_pcs() {
            let (_service, mac, pc, _) = setup();
            pc.ok(&["sync", "now"]);
            mac.ok(&["sync", "now"]);
            assert_eq!(
                on_machines(&mac),
                [
                    ("Release the parser", "pc"),
                    ("Ship mac's parser", "pc"),
                    ("Ship pc's parser", "pc")
                ]
                .map(|(title, machine)| (title.to_owned(), machine.to_owned()))
            );
        }

        #[test]
        fn then_adopting_one_again_is_refused_as_no_change() {
            let (_service, _mac, pc, _) = setup();
            assert_eq!(adopting(&pc, &[MACS])["error"]["code"], "NO_CHANGE");
        }
    }
}

/// The owner's first case: 8 sessions and 79 finished entries on the Mac,
/// whose remote is SSH, and a checkout with no workspace on the PC, whose
/// remote is HTTPS.
mod given_stilt_rage_on_the_mac_and_a_checkout_with_no_workspace_on_the_pc {
    use super::*;

    fn setup() -> (SyncService, Env, Env) {
        let service = SyncService::start();
        let mac = project(
            "stilt-rage",
            "git@github.com:Hexsis-LLC/stilt-rage.git",
            &[10, 10, 10, 10, 10, 10, 10, 9],
            79,
        );
        connect(&mac, &service, "mac");
        mac.ok(&["sync", "now"]);
        let pc = checkout(
            &service,
            "pc",
            Some("https://github.com/Hexsis-LLC/stilt-rage.git"),
        );
        pc.ok(&["sync", "now"]);
        let made = link(&pc, &["stilt-rage"], &[]);
        assert_eq!(made["ok"], true, "{made}");
        pc.ok(&["session", "start", "s1", "--harness", "claude-code"]);
        pc.ack_pending("s1");
        (service, mac, pc)
    }

    #[test]
    fn when_a_session_starts_on_the_pc_then_it_lists_all_of_the_macs_entries() {
        let (_service, _mac, pc) = setup();
        assert_eq!(all_listed(&pc).len(), 79);
    }

    #[test]
    fn when_a_session_starts_on_the_pc_then_it_lists_the_macs_sessions_with_its_own() {
        let (_service, _mac, pc) = setup();
        let sessions = pc.json(&["session", "list"]);
        assert_eq!(sessions["data"]["sessions"].as_array().unwrap().len(), 9);
    }

    #[test]
    fn when_the_pc_adopts_all_of_them_then_every_machine_lists_each_once_as_the_pcs() {
        let (_service, mac, pc) = setup();
        adopt_all(&pc, &["--all"]);
        mac.ok(&["sync", "now"]);
        assert_eq!(
            [&mac, &pc].map(|env| (all_listed(env).len(), of_machine(env, "pc", &["--all"]))),
            [(79, 79), (79, 79)]
        );
    }
}

/// The owner's second case: hundreds of entries on the Mac, 40 of them
/// finished, and a workspace of its own on the PC with one finished entry.
mod given_orc_notes_on_the_mac_and_one_finished_entry_in_a_workspace_on_the_pc {
    use super::*;

    fn setup() -> (SyncService, Env, Env) {
        const REMOTE: &str = "git@github.com:Hexsis-LLC/orc-notes.git";
        let service = SyncService::start();
        let mac = project("orc-notes", REMOTE, &[60, 60, 60, 60, 60], 40);
        connect(&mac, &service, "mac");
        mac.ok(&["sync", "now"]);
        let pc = project("orc-notes", REMOTE, &[1], 1);
        connect(&pc, &service, "pc");
        pc.ok(&["sync", "now"]);
        let made = link(&pc, &["orc-notes"], &SAID);
        assert_eq!(made["ok"], true, "{made}");
        (service, mac, pc)
    }

    #[test]
    fn when_the_pc_lists_then_it_sees_all_of_the_macs_unfinished_entries() {
        let (_service, _mac, pc) = setup();
        assert_eq!(of_machine(&pc, "mac", &[]), 260);
    }

    #[test]
    fn when_the_pc_merges_its_one_entry_into_the_macs_then_every_machine_lists_it_once() {
        let (_service, mac, pc) = setup();
        merge(&pc, "e1", "orcnotes://mac@orc-notes/entry/e1");
        mac.ok(&["sync", "now"]);
        assert_eq!([&mac, &pc].map(|env| all_listed(env).len()), [300, 300]);
    }

    #[test]
    fn when_the_pc_adopts_what_it_carries_on_then_the_mac_sees_those_as_the_pcs() {
        let (_service, mac, pc) = setup();
        adopt_all(&pc, &["--session", "s5"]);
        mac.ok(&["sync", "now"]);
        assert_eq!(
            (of_machine(&mac, "pc", &[]), of_machine(&mac, "mac", &[])),
            (60, 200)
        );
    }
}

/// The pc adopts the mac's `e1`, and `Release` with six entries inside it.
mod given_eight_of_the_macs_unfinished_entries_adopted_by_the_pc {
    use super::*;

    fn act() -> Vec<String> {
        let service = SyncService::start();
        let mac = working(&service, "mac", Some(ORIGIN));
        let release = add(&mac, "Release", &[]);
        for n in 1..=6 {
            add(&mac, &format!("Step {n}"), &["--part-of", &release]);
        }
        let pc = working(&service, "pc", Some(ORIGIN));
        linked(&pc);
        adopt_all(&pc, &[]);
        mac.ok(&["sync", "now"]);
        let written = mac.write(&["log", "add", "First", "--no-promise"]);
        let notices = written["notices"].as_array().unwrap();
        let text = |notice: &Value| notice.as_str().unwrap().to_owned();
        notices
            .iter()
            .map(text)
            .filter(|notice| notice.contains("merged"))
            .collect()
    }

    #[test]
    fn when_the_mac_writes_then_it_is_told_of_five_that_are_inside_another() {
        let told = act();
        let inside = told.iter().filter(|notice| notice.contains("('Step "));
        assert_eq!(inside.count(), 5, "{told:#?}");
    }

    #[test]
    fn when_the_mac_writes_then_the_last_notice_counts_the_rest() {
        let told = act();
        assert!(
            told.len() == 6 && told[5].starts_with("3 more of this machine's entries"),
            "{told:#?}"
        );
    }
}

fn merge(env: &Env, entry: &str, into: &str) {
    env.ok(&[&["entry", "merge", entry, "--into", into], &WHY[..]].concat());
}

fn adopting(env: &Env, entries: &[&str]) -> Value {
    let head = ["--session", "s1", "entry", "adopt"];
    env.json(&[&head, entries, &["--reason", "The pc carries it on."]].concat())
}

/// Adopts, in one command, each of the mac's entries `entry list` gives
/// with `filter`.
fn adopt_all(env: &Env, filter: &[&str]) {
    let list = env.json(&[&["entry", "list"], filter].concat());
    let references: Vec<&str> = list["data"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["read_only"] == true)
        .map(|entry| entry["reference"].as_str().unwrap())
        .collect();
    let done = adopting(env, &references);
    assert_eq!(done["ok"], true, "{done}");
}

fn reference(id: &str) -> String {
    format!("orcnotes://mac@repo/entry/{id}")
}

/// Adds an entry in `todo` and gives its ID.
fn add(env: &Env, title: &str, more: &[&str]) -> String {
    let head = [
        "entry",
        "add",
        title,
        "--workflow",
        "work",
        "--status",
        "todo",
    ];
    env.write(&[&head, more].concat())["data"]["entry"]["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The notices of `output` that say another machine merged an entry.
fn news(output: &Value) -> Vec<String> {
    output["notices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|notice| notice.as_str().unwrap().to_owned())
        .filter(|notice| notice.contains(" merged this machine's "))
        .collect()
}

fn titles(list: &Value) -> Vec<String> {
    let mut titles: Vec<String> = list["data"]["entries"]
        .as_array()
        .unwrap_or_else(|| panic!("{list}"))
        .iter()
        .map(|entry| entry["title"].as_str().unwrap().to_owned())
        .collect();
    titles.sort();
    titles
}

/// The titles `entry list` gives, in order.
fn listed(env: &Env) -> Vec<String> {
    titles(&env.json(&["entry", "list"]))
}

/// The titles `entry list --all` gives, in order.
fn all_listed(env: &Env) -> Vec<String> {
    titles(&env.json(&["entry", "list", "--all"]))
}

/// Each listed entry's title and machine, in order.
fn on_machines(env: &Env) -> Vec<(String, String)> {
    let list = env.json(&["entry", "list"]);
    let mut found: Vec<_> = list["data"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            let text = |value: &Value| value.as_str().unwrap().to_owned();
            (text(&entry["title"]), text(&entry["machine"]["name"]))
        })
        .collect();
    found.sort();
    found
}

/// How many entries `entry list` with `filter` gives of the machine `name`.
fn of_machine(env: &Env, name: &str, filter: &[&str]) -> usize {
    env.json(&[&["entry", "list"], filter].concat())["data"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["machine"]["name"] == name)
        .count()
}

/// A machine that never connected, with the workspace `name`, a session
/// `s<n>` for each of `sessions` holding that many entries, and the first
/// `finished` of its entries finished.
fn project(name: &str, remote: &str, sessions: &[usize], finished: usize) -> Env {
    let env = Env::new();
    set_origin(&env, remote);
    env.ok(&["init", "--name", name]);
    env.relax_context_check();
    let mut left = finished;
    for (at, count) in sessions.iter().enumerate() {
        let session = format!("s{}", at + 1);
        env.ok(&["session", "start", &session, "--harness", "claude-code"]);
        env.ack_pending(&session);
        let titles: Vec<String> = (1..=*count)
            .map(|n| format!("{session} task {n:02}"))
            .collect();
        let mut line = vec!["--session", &session, "log", "add", "The plan."];
        for title in &titles {
            line.extend([
                "--follow-up",
                title,
                "--follow-up-next",
                "Do it.",
                "--follow-up-by",
                "agent",
            ]);
        }
        line.extend(["--follow-up-workflow", "work", "--follow-up-status", "todo"]);
        env.ok(&line);
        finish(&env, &session, left.min(*count));
        left -= left.min(*count);
    }
    env
}

/// Finishes the first `count` of `session`'s entries.
fn finish(env: &Env, session: &str, count: usize) {
    let list = env.json(&["--session", session, "entry", "list"]);
    for entry in list["data"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .take(count)
    {
        let id = entry["id"].as_str().unwrap();
        env.ack_pending(session);
        env.ok(&[
            "--session",
            session,
            "entry",
            "status",
            id,
            "dropped",
            "--reason",
            "Finished.",
        ]);
    }
}
