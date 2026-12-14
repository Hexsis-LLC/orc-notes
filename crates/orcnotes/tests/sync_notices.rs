//! A session's next write gets a `notice:` when another machine's change
//! moves or regroups its entries, changes a threshold or rule it counts
//! against, or edits or removes an instruction pending in it, given once
//! and never a refusal (sync-service FR-021, AC-018; T6.10), through the
//! in-process sync service: the mac, whose workspace `repo` is, with the
//! session s1, and the pc, which links it, with the session p1.

mod support;

use serde_json::Value;
use support::Env;
use support::sync_service::SyncService;

const ORIGIN: &str = "git@github.com:Acme/App.git";
const REASON: &str = "The board needs it.";

fn set_origin(env: &Env) {
    std::fs::write(
        env.repo.join(".git/config"),
        format!("[core]\n\tbare = false\n[remote \"origin\"]\n\turl = {ORIGIN}\n"),
    )
    .unwrap();
}

fn connect(env: &Env, service: &SyncService, name: &str) {
    let (_, token) = service.add_machine(name);
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
}

/// The mac, with the workspace `repo` and its session s1, and the pc,
/// linked to it, with its session p1; both caught up.
fn setup() -> (SyncService, Env, Env) {
    let service = SyncService::start();
    let mac = Env::new();
    set_origin(&mac);
    mac.ok(&["init"]);
    mac.ok(&["session", "start", "s1", "--harness", "claude-code"]);
    mac.ack_pending("s1");
    connect(&mac, &service, "mac");
    mac.ok(&["sync", "now"]);
    let pc = Env::new();
    set_origin(&pc);
    connect(&pc, &service, "pc");
    pc.ok(&["sync", "now"]);
    pc.ok(&[
        "workspace",
        "link",
        "repo",
        "--reason",
        "Work on the parser from the pc too.",
    ]);
    pc.ok(&["session", "start", "p1", "--harness", "codex"]);
    pc.ack_pending("p1");
    for env in [&pc, &mac] {
        env.ok(&["sync", "now"]);
    }
    (service, mac, pc)
}

/// Runs `args` in `session` with `--json`, requiring success.
fn write_in(env: &Env, session: &str, args: &[&str]) -> Value {
    let mut all = vec!["--json", "--session", session];
    all.extend_from_slice(args);
    let run = env.run(&all);
    assert_eq!(run.code, 0, "{all:?} failed: {}{}", run.stdout, run.stderr);
    run.json()
}

/// The pc's change, sent, and the mac caught up with it.
fn the_pc_then_the_mac_syncs(mac: &Env, pc: &Env) {
    pc.ok(&["sync", "now"]);
    mac.ok(&["sync", "now"]);
}

/// Whether one of `written`'s notices contains `text`.
fn noticed(written: &Value, text: &str) -> bool {
    written["notices"].as_array().is_some_and(|notices| {
        notices
            .iter()
            .any(|notice| notice.as_str().is_some_and(|notice| notice.contains(text)))
    })
}

/// A line the mac logs in s1, its next write.
fn log_in_s1(mac: &Env, text: &str) -> Value {
    write_in(mac, "s1", &["log", "add", text])
}

/// The pc moves every entry at `work:todo` to `work:doing`, the mac's
/// entry in s1 among them.
mod given_the_pc_moved_the_macs_entry {
    use super::*;

    fn act() -> (SyncService, Env, Env) {
        let (service, mac, pc) = setup();
        write_in(
            &mac,
            "s1",
            &[
                "entry",
                "add",
                "Test the parser",
                "--workflow",
                "work",
                "--status",
                "todo",
            ],
        );
        mac.ok(&["sync", "now"]);
        pc.ok(&["sync", "now"]);
        write_in(
            &pc,
            "p1",
            &[
                "workflow",
                "move-entries",
                "--from",
                "work:todo",
                "--to",
                "work:doing",
                "--reason",
                REASON,
            ],
        );
        the_pc_then_the_mac_syncs(&mac, &pc);
        (service, mac, pc)
    }

    #[test]
    fn when_the_mac_next_writes_in_s1_then_it_gets_a_notice_of_the_pcs_move() {
        let (_service, mac, _pc) = act();

        let written = log_in_s1(&mac, "After the move.");

        assert!(
            noticed(&written, "pc's `workflow.move-entries`"),
            "{written}"
        );
    }

    #[test]
    fn when_the_mac_writes_in_s1_twice_then_only_the_first_write_gets_the_notice() {
        let (_service, mac, _pc) = act();

        let first = log_in_s1(&mac, "After the move.");
        let second = log_in_s1(&mac, "Later still.");

        assert_eq!(
            [
                noticed(&first, "`workflow.move-entries`"),
                noticed(&second, "`workflow.move-entries`")
            ],
            [true, false],
            "{first}\n{second}"
        );
    }
}

/// The pc changes the workspace's checkpoint threshold, which s1 counts
/// against.
mod given_the_pc_changed_a_threshold {
    use super::*;

    #[test]
    fn when_the_mac_next_writes_in_s1_then_it_gets_a_notice_of_the_pcs_change() {
        let (_service, mac, pc) = setup();
        write_in(
            &pc,
            "p1",
            &[
                "workspace",
                "set",
                "--checkpoint-every",
                "40",
                "--user-said",
                "Checkpoint every 40 writes.",
            ],
        );
        the_pc_then_the_mac_syncs(&mac, &pc);

        let written = log_in_s1(&mac, "After the threshold.");

        assert!(noticed(&written, "pc's `workspace.set`"), "{written}");
    }
}

/// The pc gives `work:todo` a time limit, a status rule s1's entries count
/// against.
mod given_the_pc_changed_a_status_rule {
    use super::*;

    #[test]
    fn when_the_mac_next_writes_in_s1_then_it_gets_a_notice_of_the_pcs_change() {
        let (_service, mac, pc) = setup();
        write_in(
            &pc,
            "p1",
            &[
                "workflow",
                "status",
                "set",
                "work",
                "todo",
                "--check-within",
                "2d",
            ],
        );
        the_pc_then_the_mac_syncs(&mac, &pc);

        let written = log_in_s1(&mac, "After the rule.");

        assert!(noticed(&written, "pc's `workflow.status.set`"), "{written}");
    }
}

/// A workspace instruction the mac added, pending in its session s2, which
/// started after it; the pc, which received the instruction but not yet s2,
/// then edits or removes it: a pc that knew it was pending would be refused
/// with `INSTRUCTIONS_PENDING`.
mod given_an_instruction_pending_in_the_macs_session {
    use super::*;

    /// The mac's instruction, pending in s2, and its ID.
    fn pending() -> (SyncService, Env, Env, String) {
        let (service, mac, pc) = setup();
        let added = write_in(
            &mac,
            "s1",
            &[
                "instructions",
                "add",
                "Read the parser's notes first.",
                "--layer",
                "workspace",
                "--cadence",
                "start",
            ],
        );
        let id = added["data"]["instruction"]["id"]
            .as_str()
            .unwrap_or_else(|| panic!("{added}"))
            .to_owned();
        mac.ok(&["sync", "now"]);
        pc.ok(&["sync", "now"]);
        // It's pending in the pc's session too, which then can't write.
        pc.ack_pending("p1");
        mac.ok(&["session", "start", "s2", "--harness", "claude-code"]);
        mac.ok(&["sync", "now"]);
        (service, mac, pc, id)
    }

    /// The mac acknowledges what's pending in s2, its next command there.
    fn ack_in_s2(mac: &Env) -> Value {
        let listed = mac.json(&["--session", "s2", "instructions", "pending"]);
        let ids: Vec<String> = listed["data"]["pending_instructions"]
            .as_array()
            .unwrap_or_else(|| panic!("{listed}"))
            .iter()
            .map(|pending| pending["id"].as_str().unwrap().to_owned())
            .collect();
        let mut all = vec!["--json", "--session", "s2", "instructions", "ack"];
        all.extend(ids.iter().map(String::as_str));
        mac.run(&all).json()
    }

    #[test]
    fn when_the_pc_edits_it_then_the_macs_next_command_in_s2_gets_a_notice_of_the_edit() {
        let (_service, mac, pc, id) = pending();
        write_in(
            &pc,
            "p1",
            &[
                "instructions",
                "edit",
                &id,
                "--text",
                "Read the parser's notes and its tests first.",
            ],
        );
        the_pc_then_the_mac_syncs(&mac, &pc);

        let acked = ack_in_s2(&mac);

        assert!(noticed(&acked, "pc's `instructions.edit`"), "{acked}");
    }

    #[test]
    fn when_the_pc_removes_it_then_the_macs_next_command_in_s2_gets_a_notice_of_the_removal() {
        let (_service, mac, pc, id) = pending();
        write_in(
            &pc,
            "p1",
            &["instructions", "remove", &id, "--reason", REASON],
        );
        the_pc_then_the_mac_syncs(&mac, &pc);

        let acked = ack_in_s2(&mac);

        assert!(noticed(&acked, "pc's `instructions.remove`"), "{acked}");
    }
}
