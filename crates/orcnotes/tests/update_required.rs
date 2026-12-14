//! A machine stops at the first operation it can't read, with
//! `SYNC_UPDATE_REQUIRED`, and goes on once it's updated (sync-service
//! FR-021, FR-050, AC-018; T6.10), through the in-process sync service: the
//! mac, whose workspace `repo` is, with the session s1; the pc, which links
//! it, with the session p1; and the box, which holds the mac's copy.
//!
//! An operation this build can't read is one of a kind it doesn't know, or
//! one whose body is at a version newer than this build reads for its kind.
//! The version is worked out from this build, one past what it reads, so a
//! kind's next body version doesn't change what these tests check.

mod support;

use orcnotes_core::sync::operation::Envelope;
use serde_json::Value;
use support::Env;
use support::sync_service::SyncService;

const ORIGIN: &str = "git@github.com:Acme/App.git";
const UNREADABLE: &str = "The mac's line no build here reads.";
const AFTER: &str = "The mac's line after it.";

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

/// The three machines.
struct Machines {
    service: SyncService,
    mac: Env,
    pc: Env,
    bx: Env,
}

/// The mac, with the workspace `repo` and its session s1; the pc, linked
/// to it, with its session p1; and the box; all caught up.
fn setup() -> Machines {
    let service = SyncService::start();
    let (_, token) = service.add_machine("mac");
    let mac = Env::new();
    set_origin(&mac);
    mac.ok(&["init"]);
    mac.ok(&["session", "start", "s1", "--harness", "claude-code"]);
    mac.ack_pending("s1");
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
        "Work on the parser from the pc too.",
    ]);
    pc.ok(&["session", "start", "p1", "--harness", "codex"]);
    pc.ack_pending("p1");
    pc.ok(&["sync", "now"]);
    let (_, token) = service.add_machine("box");
    let bx = Env::new();
    connect(&bx, &service, &token);
    for env in [&mac, &pc, &bx, &mac] {
        env.ok(&["sync", "now"]);
    }
    Machines {
        service,
        mac,
        pc,
        bx,
    }
}

/// How the mac's first line is made unreadable at the service.
#[derive(Clone, Copy)]
enum Unreadable {
    /// Its kind is one no build here knows.
    Kind,
    /// Its body is one version past what this build reads for its kind.
    BodyVersion,
}

/// Runs a write in `session` with `--json`, requiring success.
fn write_in(env: &Env, session: &str, args: &[&str]) -> Value {
    let mut all = vec!["--json", "--session", session];
    all.extend_from_slice(args);
    let run = env.run(&all);
    assert_eq!(run.code, 0, "{all:?} failed: {}{}", run.stdout, run.stderr);
    run.json()
}

/// The ID of `env`'s latest operation in its outbox.
fn last_op(env: &Env) -> String {
    rusqlite::Connection::open(env.data.join("orcnotes.db"))
        .unwrap()
        .query_row(
            "SELECT op FROM sync_outbox ORDER BY id DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .unwrap()
}

/// The operation `op` as the service holds it: its envelope and `seq`.
fn held_at_service(service: &SyncService, op: &str) -> (String, i64) {
    rusqlite::Connection::open(service.database())
        .unwrap()
        .query_row(
            "SELECT envelope, seq FROM operations WHERE op = ?1",
            [op],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap()
}

/// One past the body version this build reads for the operation
/// `envelope` holds.
fn unread_version(envelope: &str) -> u32 {
    Envelope::from_json(envelope)
        .unwrap()
        .operation
        .readable_body_version()
        + 1
}

/// The mac logs two lines in s1 and sends them; the service then makes
/// the first unreadable, as `how` says. Returns the machines, the first
/// line's envelope as the mac wrote it, its operation, and its `seq`.
fn act(how: Unreadable) -> (Machines, String, String, i64) {
    let machines = setup();
    write_in(&machines.mac, "s1", &["log", "add", UNREADABLE]);
    let op = last_op(&machines.mac);
    write_in(&machines.mac, "s1", &["log", "add", AFTER]);
    machines.mac.ok(&["sync", "now"]);
    let (envelope, seq) = held_at_service(&machines.service, &op);
    match how {
        Unreadable::Kind => machines.service.execute(&format!(
            "UPDATE operations SET kind = 'entry.teleport',
                    envelope = json_set(envelope, '$.kind', 'entry.teleport')
              WHERE op = '{op}';"
        )),
        Unreadable::BodyVersion => machines.service.execute(&format!(
            "UPDATE operations SET envelope = json_set(envelope, '$.body.v', {})
              WHERE op = '{op}';",
            unread_version(&envelope)
        )),
    }
    (machines, envelope, op, seq)
}

/// Puts the mac's first line back as the mac wrote it, as a build that
/// reads it would read it: the machine is updated.
fn update(machines: &Machines, envelope: &str, op: &str) {
    rusqlite::Connection::open(machines.service.database())
        .unwrap()
        .execute(
            "UPDATE operations SET kind = 'log.add', envelope = ?2 WHERE op = ?1",
            [op, envelope],
        )
        .unwrap();
}

/// Runs a command with `--json`, whatever its outcome, and returns its
/// envelope.
fn envelope(env: &Env, args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    env.run(&all).json()
}

/// The texts of the log lines `env` holds of the workspace `repo`.
fn log_texts(env: &Env) -> Vec<String> {
    texts(&envelope(env, &["--workspace", "repo", "log"]))
}

/// The texts of the log lines the box's copy of the mac holds.
fn copy_texts(machines: &Machines) -> Vec<String> {
    texts(&envelope(
        &machines.bx,
        &["--machine", "mac", "--workspace", "repo", "log"],
    ))
}

fn texts(read: &Value) -> Vec<String> {
    read["data"]["log_lines"]
        .as_array()
        .unwrap_or_else(|| panic!("{read}"))
        .iter()
        .map(|line| line["text"].as_str().unwrap().to_owned())
        .collect()
}

/// The `seq` of the last operation `env` applied, its cursor.
fn cursor(env: &Env) -> i64 {
    orcnotes::copies::cursor(&env.data).unwrap()
}

mod given_the_macs_line_is_of_a_kind_no_build_here_knows {
    use super::*;

    #[test]
    fn when_the_pc_syncs_now_then_it_is_refused_as_sync_update_required() {
        let (machines, ..) = act(Unreadable::Kind);

        let synced = envelope(&machines.pc, &["sync", "now"]);

        assert_eq!(synced["error"]["code"], "SYNC_UPDATE_REQUIRED", "{synced}");
    }

    #[test]
    fn when_the_pc_syncs_now_then_its_cursor_stays_before_it() {
        let (machines, _, _, seq) = act(Unreadable::Kind);

        machines.pc.run(&["sync", "now"]);

        assert!(
            cursor(&machines.pc) < seq,
            "{} >= {seq}",
            cursor(&machines.pc)
        );
    }

    #[test]
    fn when_the_box_syncs_now_then_it_is_refused_as_sync_update_required() {
        let (machines, ..) = act(Unreadable::Kind);

        let synced = envelope(&machines.bx, &["sync", "now"]);

        assert_eq!(synced["error"]["code"], "SYNC_UPDATE_REQUIRED", "{synced}");
    }

    #[test]
    fn when_the_pc_syncs_now_twice_then_the_second_is_refused_as_sync_update_required_too() {
        let (machines, ..) = act(Unreadable::Kind);
        machines.pc.run(&["sync", "now"]);

        let again = envelope(&machines.pc, &["sync", "now"]);

        assert_eq!(again["error"]["code"], "SYNC_UPDATE_REQUIRED", "{again}");
    }

    #[test]
    fn when_the_pc_is_updated_then_its_sync_now_holds_both_lines() {
        let (machines, written, op, _) = act(Unreadable::Kind);
        machines.pc.run(&["sync", "now"]);
        update(&machines, &written, &op);

        machines.pc.ok(&["sync", "now"]);

        let texts = log_texts(&machines.pc);
        assert!(
            texts.contains(&UNREADABLE.to_owned()) && texts.contains(&AFTER.to_owned()),
            "{texts:?}"
        );
    }

    #[test]
    fn when_the_box_is_updated_then_its_copy_holds_both_lines() {
        let (machines, written, op, _) = act(Unreadable::Kind);
        machines.bx.run(&["sync", "now"]);
        update(&machines, &written, &op);

        machines.bx.ok(&["sync", "now"]);

        let texts = copy_texts(&machines);
        assert!(
            texts.contains(&UNREADABLE.to_owned()) && texts.contains(&AFTER.to_owned()),
            "{texts:?}"
        );
    }

    #[test]
    fn when_the_pc_syncs_now_then_the_refusal_names_the_operation_and_the_sync_after_the_update() {
        let (machines, _, _, seq) = act(Unreadable::Kind);

        let synced = envelope(&machines.pc, &["sync", "now"]);

        let message = synced["error"]["message"].as_str().unwrap_or_default();
        assert!(
            message.contains(&format!("operation {seq}"))
                && message.contains("then run `orcnotes sync now`"),
            "{synced}"
        );
    }
}

mod given_the_macs_line_is_at_a_body_version_no_build_here_reads {
    use super::*;

    #[test]
    fn when_the_pc_syncs_now_then_it_is_refused_as_sync_update_required() {
        let (machines, ..) = act(Unreadable::BodyVersion);

        let synced = envelope(&machines.pc, &["sync", "now"]);

        assert_eq!(synced["error"]["code"], "SYNC_UPDATE_REQUIRED", "{synced}");
    }

    #[test]
    fn when_the_pc_syncs_now_then_it_lists_no_conflict() {
        let (machines, ..) = act(Unreadable::BodyVersion);

        machines.pc.run(&["sync", "now"]);

        let shown = envelope(&machines.pc, &["sync", "show"]);
        assert_eq!(shown["data"]["conflicts"], serde_json::json!([]), "{shown}");
    }

    #[test]
    fn when_the_box_syncs_now_then_it_is_refused_as_sync_update_required() {
        let (machines, ..) = act(Unreadable::BodyVersion);

        let synced = envelope(&machines.bx, &["sync", "now"]);

        assert_eq!(synced["error"]["code"], "SYNC_UPDATE_REQUIRED", "{synced}");
    }

    #[test]
    fn when_the_pc_is_updated_then_its_sync_now_holds_both_lines() {
        let (machines, written, op, _) = act(Unreadable::BodyVersion);
        machines.pc.run(&["sync", "now"]);
        update(&machines, &written, &op);

        machines.pc.ok(&["sync", "now"]);

        let texts = log_texts(&machines.pc);
        assert!(
            texts.contains(&UNREADABLE.to_owned()) && texts.contains(&AFTER.to_owned()),
            "{texts:?}"
        );
    }

    #[test]
    fn when_the_box_is_updated_then_its_copy_holds_both_lines() {
        let (machines, written, op, _) = act(Unreadable::BodyVersion);
        machines.bx.run(&["sync", "now"]);
        update(&machines, &written, &op);

        machines.bx.ok(&["sync", "now"]);

        let texts = copy_texts(&machines);
        assert!(
            texts.contains(&UNREADABLE.to_owned()) && texts.contains(&AFTER.to_owned()),
            "{texts:?}"
        );
    }
}
