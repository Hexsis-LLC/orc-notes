//! A session's next write gets a `notice:` when another machine's change
//! moves or regroups its entries, or changes a threshold or rule it counts
//! against, given once and never a refusal (sync-service FR-021, AC-018;
//! T6.10), through the
//! in-process sync service: the mac, whose workspace `repo` is, with the
//! session s1, and the pc, which links it, with the session p1.
//!
//! Another machine's edit or removal of an instruction pending in a session
//! here gets its notice from the instructions kept here (phase 5, FR-033),
//! for a global, harness, or machine instruction; in a linked workspace,
//! replay refuses to change a workspace instruction that's pending, as the
//! acknowledgement model does (ADR 0006), so it's a sync conflict of the
//! writer's session and changes nothing here to give a notice of.
// Most of these tests, and their helpers, need a shared workspace.
#![cfg_attr(not(feature = "sharing"), allow(dead_code))]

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
#[cfg(feature = "sharing")]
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
#[cfg(feature = "sharing")]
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
#[cfg(feature = "sharing")]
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

/// Review round 1 of PR #240, L3: a notice kept for s1 that its next write
/// can't take, because the database refuses to delete it.
mod given_a_notice_for_s1_that_cant_be_taken {
    use super::*;

    const LINE: &str = "A line while the notices are held.";

    fn held() -> Env {
        let env = Env::with_session();
        env.sql(
            "INSERT INTO sync_state (key, value)
             SELECT 'sync_notice:' || id || ':000000000001:000',
                    'the pc''s `entry.move` moved or regrouped its entry 1 in this session'
               FROM sessions WHERE name = 's1';
             CREATE TRIGGER hold_notices BEFORE DELETE ON sync_state
               WHEN old.key LIKE 'sync_notice:%'
               BEGIN SELECT RAISE(ABORT, 'the notices are held'); END;",
        );
        env
    }

    #[test]
    fn when_s1_logs_a_line_then_the_write_succeeds() {
        let env = held();

        let run = env.run(&["--json", "--session", "s1", "log", "add", LINE]);

        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    }

    #[test]
    fn when_s1_logs_a_line_then_a_notice_says_its_sync_notices_wait() {
        let env = held();

        let run = env.run(&["--json", "--session", "s1", "log", "add", LINE]);

        let logged = run.json();
        assert!(
            logged["notices"]
                .as_array()
                .is_some_and(|notices| notices.iter().any(|notice| notice
                    .as_str()
                    .is_some_and(|notice| notice.contains("couldn't take"))),),
            "{logged}"
        );
    }
}
