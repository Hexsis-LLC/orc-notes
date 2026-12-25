//! A machine stops at the first operation it can't read, with
//! `SYNC_UPDATE_REQUIRED`, and goes on once it's updated (sync-service
//! FR-021, FR-050, AC-018; T6.10), through the in-process sync service: the
//! mac, with its workspace `repo` and the session s1; the pc, with a workspace
//! `repo` of its own, the session p1, and the mac's copy; and the box, which
//! only holds copies.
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

/// The mac, with its workspace `repo` and the session s1; the pc, with its
/// own `repo` and the session p1; and the box; all caught up.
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
    pc.ok(&["init"]);
    pc.ok(&["session", "start", "p1", "--harness", "codex"]);
    pc.ack_pending("p1");
    connect(&pc, &service, &token);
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

/// The texts of the log lines `env`'s copy of the mac holds.
fn log_texts(env: &Env) -> Vec<String> {
    texts(&envelope(
        env,
        &["--machine", "mac", "--workspace", "repo", "log"],
    ))
}

/// The texts of the log lines the box's copy of the mac holds.
fn copy_texts(machines: &Machines) -> Vec<String> {
    log_texts(&machines.bx)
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

/// The global ID of `env`'s machine at its service.
fn machine_id(env: &Env) -> String {
    orcnotes_core::sync::settings::Files::in_dir(&env.data)
        .connection()
        .unwrap()
        .unwrap()
        .machine
        .id
}

/// The rows of the service's operations whose envelope holds `text`.
fn held_with(service: &SyncService, text: &str) -> i64 {
    rusqlite::Connection::open(service.database())
        .unwrap()
        .query_row(
            "SELECT count(*) FROM operations WHERE instr(envelope, ?1) > 0",
            [text],
            |row| row.get(0),
        )
        .unwrap()
}

/// Review round 1 of PR #240, L6: what the stop promises, pinned.
mod given_the_pc_stopped_at_the_macs_line {
    use super::*;

    const OWN: &str = "The stopped pc's own line.";

    fn stopped() -> (Machines, i64) {
        let (machines, _, _, seq) = act(Unreadable::Kind);
        machines.pc.run(&["sync", "now"]);
        (machines, seq)
    }

    #[test]
    fn when_the_pc_syncs_now_then_it_doesnt_hold_the_line_after_it() {
        let (machines, _) = stopped();

        machines.pc.run(&["sync", "now"]);

        assert!(
            !log_texts(&machines.pc).contains(&AFTER.to_owned()),
            "{:?}",
            log_texts(&machines.pc)
        );
    }

    #[test]
    fn when_the_pc_logs_a_line_and_syncs_now_then_the_service_holds_it() {
        let (machines, _) = stopped();
        write_in(&machines.pc, "p1", &["log", "add", OWN]);

        machines.pc.run(&["sync", "now"]);

        assert_eq!(held_with(&machines.service, OWN), 1);
    }

    // Review round 1 of PR #240, M1: an app is live on the pc, as `Env`
    // holds `sync-live.lock`, so no catch-up runs before its commands.
    #[test]
    fn when_the_pc_reads_its_log_while_its_app_is_live_then_a_notice_names_sync_update_required() {
        let (machines, _) = stopped();

        let read = envelope(&machines.pc, &["--workspace", "repo", "log"]);

        assert!(
            read["notices"]
                .as_array()
                .is_some_and(|notices| notices.iter().any(|notice| notice
                    .as_str()
                    .is_some_and(|notice| notice.contains("SYNC_UPDATE_REQUIRED")))),
            "{read}"
        );
    }

    #[test]
    fn when_the_pc_shows_sync_status_then_its_json_names_the_operation_it_stopped_at() {
        let (machines, seq) = stopped();

        let status = envelope(&machines.pc, &["sync", "status"]);

        assert_eq!(status["data"]["update_required"]["seq"], seq, "{status}");
    }

    #[test]
    fn when_the_pc_shows_sync_status_then_its_text_names_the_operation_it_stopped_at() {
        let (machines, seq) = stopped();

        let status = machines.pc.run(&["sync", "status"]);

        assert!(
            status
                .stdout
                .contains(&format!("stopped at the sync service's operation {seq}")),
            "{}",
            status.stdout
        );
    }
}

/// Review round 1 of PR #240, M3: a stop recorded at or below the cursor
/// is stale, as when an older app's stream hands over an operation a newer
/// CLI already applied during an update.
mod given_the_pc_applied_the_macs_line {
    use super::*;

    const NEXT: &str = "The mac's next line.";

    fn applied() -> (Machines, String) {
        let machines = setup();
        write_in(&machines.mac, "s1", &["log", "add", UNREADABLE]);
        let op = last_op(&machines.mac);
        machines.mac.ok(&["sync", "now"]);
        machines.pc.ok(&["sync", "now"]);
        (machines, op)
    }

    /// The mac's line as an older build's stream hands it over: of a kind
    /// it doesn't know.
    fn relayed_unreadable(service: &SyncService, op: &str) -> Value {
        let (envelope, seq): (String, i64) = held_at_service(service, op);
        let received_at: String = rusqlite::Connection::open(service.database())
            .unwrap()
            .query_row(
                "SELECT received_at FROM operations WHERE op = ?1",
                [op],
                |row| row.get(0),
            )
            .unwrap();
        let mut envelope: Value = serde_json::from_str(&envelope).unwrap();
        envelope["kind"] = "entry.teleport".into();
        serde_json::json!({"seq": seq, "received_at": received_at, "envelope": envelope})
    }

    #[test]
    fn when_a_stream_hands_it_over_unreadable_then_the_pc_records_no_stop() {
        let (machines, op) = applied();
        let raw = relayed_unreadable(&machines.service, &op);
        let seen = cursor(&machines.pc);

        orcnotes::copies::apply_relayed(&machines.pc.data, &machine_id(&machines.pc), &[raw], seen)
            .unwrap();

        assert_eq!(
            orcnotes::copies::update_required(&machines.pc.data).unwrap(),
            None
        );
    }

    #[test]
    fn when_a_stop_is_recorded_at_its_cursor_and_it_syncs_now_then_it_holds_the_macs_next_line() {
        let (machines, _) = applied();
        let stale = serde_json::json!({
            "seq": cursor(&machines.pc),
            "op": "0193a1b2-0000-7000-8000-000000000001",
            "machine": machine_id(&machines.mac),
            "kind": "entry.teleport",
            "why": "an older build stopped here",
            "version": "0.5.0",
        });
        machines.pc.sql(&format!(
            "INSERT INTO sync_state (key, value) VALUES ('{}', '{stale}')",
            orcnotes::copies::UPDATE_REQUIRED
        ));
        write_in(&machines.mac, "s1", &["log", "add", NEXT]);
        machines.mac.ok(&["sync", "now"]);

        machines.pc.run(&["sync", "now"]);

        assert!(
            log_texts(&machines.pc).contains(&NEXT.to_owned()),
            "{:?}",
            log_texts(&machines.pc)
        );
    }
}

/// Review round 1 of PR #240, M2: the mac's entry, too big for one
/// operation, sent in parts, whose joined whole is of a kind no build here
/// knows, though each part reads.
mod given_the_macs_entry_sent_in_parts_is_of_a_kind_no_build_here_knows {
    use super::*;

    const BIG: usize = 300 * 1024;
    const TITLE: &str = "Big from the mac";

    /// The machines, the first part's envelope as the mac sent it, and its
    /// `seq`.
    fn act_parts() -> (Machines, String, i64) {
        let machines = setup();
        let before = machines.service.last_seq();
        let path = machines.mac.root.path().join("big.md");
        std::fs::write(&path, "x".repeat(BIG)).unwrap();
        write_in(
            &machines.mac,
            "s1",
            &[
                "entry",
                "add",
                TITLE,
                "--workflow",
                "work",
                "--status",
                "todo",
                "--body-file",
                path.to_str().unwrap(),
            ],
        );
        machines.mac.ok(&["sync", "now"]);
        let (first, seq): (String, i64) = rusqlite::Connection::open(machines.service.database())
            .unwrap()
            .query_row(
                "SELECT envelope, seq FROM operations
                  WHERE kind = 'operation.part' AND seq > ?1
                    AND json_extract(envelope, '$.body.part') = 1",
                [before],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert!(first.contains(r#"\"kind\":\"entry.add\""#), "{first}");
        machines.service.execute(&format!(
            r#"UPDATE operations
                  SET envelope = json_set(envelope, '$.body.text',
                        replace(json_extract(envelope, '$.body.text'),
                                '"kind":"entry.add"', '"kind":"entry.teleport"'))
                WHERE seq = {seq};"#
        ));
        (machines, first, seq)
    }

    /// Puts the first part back as the mac sent it, at the service and as
    /// the pc keeps it until the last part joins it, as a build that reads
    /// it would read it: the machine is updated.
    fn update_parts(machines: &Machines, first: &str, seq: i64) {
        rusqlite::Connection::open(machines.service.database())
            .unwrap()
            .execute(
                "UPDATE operations SET envelope = ?2 WHERE seq = ?1",
                rusqlite::params![seq, first],
            )
            .unwrap();
        let text = serde_json::from_str::<Value>(first).unwrap()["body"]["text"]
            .as_str()
            .unwrap()
            .to_owned();
        let copy = orcnotes::copies::copy_dir(&machines.pc.data, &machine_id(&machines.mac));
        rusqlite::Connection::open(copy.join("orcnotes.db"))
            .unwrap()
            .execute(
                "UPDATE sync_state SET value = json_set(value, '$.text', ?1)
                  WHERE key LIKE 'part:%:1'",
                [text],
            )
            .unwrap();
    }

    /// The titles of the entries `env`'s copy of the mac holds.
    fn titles(env: &Env) -> Vec<String> {
        let read = envelope(
            env,
            &["--machine", "mac", "--workspace", "repo", "entry", "list"],
        );
        read["data"]["entries"]
            .as_array()
            .unwrap_or_else(|| panic!("{read}"))
            .iter()
            .map(|entry| entry["title"].as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn when_the_pc_syncs_now_then_it_is_refused_as_sync_update_required() {
        let (machines, ..) = act_parts();

        let synced = envelope(&machines.pc, &["sync", "now"]);

        assert_eq!(synced["error"]["code"], "SYNC_UPDATE_REQUIRED", "{synced}");
    }

    #[test]
    fn when_the_pc_is_updated_then_its_sync_now_holds_the_entry() {
        let (machines, first, seq) = act_parts();
        machines.pc.run(&["sync", "now"]);
        update_parts(&machines, &first, seq);

        machines.pc.ok(&["sync", "now"]);

        assert!(
            titles(&machines.pc).contains(&TITLE.to_owned()),
            "{:?}",
            titles(&machines.pc)
        );
    }

    #[test]
    fn when_the_box_syncs_now_then_it_is_refused_as_sync_update_required() {
        let (machines, ..) = act_parts();

        let synced = envelope(&machines.bx, &["sync", "now"]);

        assert_eq!(synced["error"]["code"], "SYNC_UPDATE_REQUIRED", "{synced}");
    }
}

/// The machine stopped at the mac's line on this service leaves it for
/// another, which holds no such line, and comes back to it.
mod given_the_pc_stopped_at_the_macs_line_moves_to_another_service {
    use super::*;

    const THERE: &str = "The pc's line on the other service.";

    /// The pc stops at the mac's line, moves to another service, where the
    /// box reads it too, and logs a line there. Returns the machines, the
    /// mac's line as it wrote it, its operation, and the other service.
    fn moved() -> (Machines, String, String, SyncService) {
        let (machines, written, op, _) = act(Unreadable::Kind);
        let other = SyncService::start();
        for (env, name) in [(&machines.pc, "pc"), (&machines.bx, "box")] {
            env.run(&["sync", "now"]);
            pause(env);
            let (_, token) = other.add_machine(name);
            connect(env, &other, &token);
        }
        write_in(&machines.pc, "p1", &["log", "add", THERE]);
        (machines, written, op, other)
    }

    /// The pc comes back to the first service as the machine it was there.
    fn come_back(machines: &Machines, pc: &str) {
        pause(&machines.pc);
        let token = machines.service.new_token(pc);
        connect(&machines.pc, &machines.service, &token);
    }

    fn pause(env: &Env) {
        env.ok(&["sync", "disconnect", "--reason", "It moves."]);
    }

    #[test]
    fn when_it_syncs_there_then_it_syncs() {
        let (machines, _, _, _other) = moved();

        let synced = envelope(&machines.pc, &["sync", "now"]);

        assert_eq!(synced["ok"], true, "{synced}");
    }

    #[test]
    fn when_it_writes_there_then_the_boxs_copy_holds_its_line() {
        let (machines, _, _, _other) = moved();
        machines.pc.ok(&["sync", "now"]);

        machines.bx.ok(&["sync", "now"]);

        let read = ["--machine", "pc", "--workspace", "repo", "log"];
        assert_eq!(texts(&envelope(&machines.bx, &read)), [THERE]);
    }

    #[test]
    fn when_it_comes_back_then_its_sync_is_refused_as_sync_update_required_again() {
        let (machines, _, _, _other) = moved();
        come_back(&machines, &machine_on(&machines, "pc"));

        let synced = envelope(&machines.pc, &["sync", "now"]);

        assert_eq!(synced["error"]["code"], "SYNC_UPDATE_REQUIRED", "{synced}");
    }

    #[test]
    fn when_it_comes_back_and_is_updated_then_its_sync_now_holds_both_lines() {
        let (machines, written, op, _other) = moved();
        come_back(&machines, &machine_on(&machines, "pc"));
        update(&machines, &written, &op);

        machines.pc.ok(&["sync", "now"]);

        assert_eq!(log_texts(&machines.pc), [UNREADABLE, AFTER]);
    }

    /// The ID the first service gave the machine `name`.
    fn machine_on(machines: &Machines, name: &str) -> String {
        rusqlite::Connection::open(machines.service.database())
            .unwrap()
            .query_row("SELECT uid FROM machines WHERE name = ?1", [name], |row| {
                row.get(0)
            })
            .unwrap()
    }
}

/// Review round 1 of PR #240, L2: the pc's line, at the service, is of a
/// kind no build here knows and names no workspace, so it would apply into
/// the box's copy of the pc; the mac's line after it would apply into the
/// box's copy of the mac. The box stopped at the pc's line, so a rebuild or
/// a pull again of its copy of the mac applies nothing after it.
mod given_the_box_stopped_at_the_pcs_line_before_the_macs {
    use super::*;

    fn stopped() -> Machines {
        let machines = setup();
        write_in(&machines.pc, "p1", &["log", "add", UNREADABLE]);
        let op = last_op(&machines.pc);
        machines.pc.ok(&["sync", "now"]);
        write_in(&machines.mac, "s1", &["log", "add", AFTER]);
        machines.mac.ok(&["sync", "now"]);
        machines.service.execute(&format!(
            "UPDATE operations
                SET kind = 'entry.teleport', workspace = NULL,
                    envelope = json_remove(json_set(envelope, '$.kind', 'entry.teleport'),
                                           '$.workspace')
              WHERE op = '{op}';"
        ));
        machines.bx.run(&["sync", "now"]);
        machines
    }

    /// The box's database of its copy of the mac.
    fn mac_copy(machines: &Machines) -> rusqlite::Connection {
        let dir = orcnotes::copies::copy_dir(&machines.bx.data, &machine_id(&machines.mac));
        rusqlite::Connection::open(dir.join("orcnotes.db")).unwrap()
    }

    #[test]
    fn when_the_boxs_copy_of_the_mac_is_rebuilt_then_it_doesnt_hold_the_macs_line_after_it() {
        let machines = stopped();
        let older = serde_json::json!({
            "machine": machine_id(&machines.mac),
            "seq": 1,
            "why": "an older build stopped it",
            "version": "0.5.0",
        });
        mac_copy(&machines)
            .execute(
                "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [orcnotes::copies::STOPPED, &older.to_string()],
            )
            .unwrap();

        machines.bx.run(&["sync", "now"]);

        assert!(
            !copy_texts(&machines).contains(&AFTER.to_owned()),
            "{:?}",
            copy_texts(&machines)
        );
    }

    #[test]
    fn when_the_box_pulls_its_copy_of_the_mac_again_then_it_doesnt_hold_the_macs_line_after_it() {
        let machines = stopped();
        let copy = mac_copy(&machines);
        let at: String = copy
            .query_row(
                "SELECT value FROM sync_state WHERE key = 'copy_cursor'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        copy.execute(
            "INSERT INTO sync_state (key, value) VALUES ('copy_repull_after', ?1)",
            [&at],
        )
        .unwrap();
        let files = orcnotes_core::sync::settings::Files::in_dir(&machines.bx.data);
        let url = orcnotes_sync_client::ServiceUrl::parse(&machines.service.url()).unwrap();
        let client = orcnotes_sync_client::Client::new(&url, orcnotes_sync_client::INTERACTIVE);

        orcnotes::copies::repull(
            &machines.bx.data,
            &client,
            &files.token().unwrap().unwrap(),
            &[],
        )
        .unwrap();

        assert!(
            !copy_texts(&machines).contains(&AFTER.to_owned()),
            "{:?}",
            copy_texts(&machines)
        );
    }
}

/// Records on `env` a stop at its own cursor, stale: as when an older
/// app's stream records one at an operation a newer CLI's `sync now` has
/// applied but not yet moved the cursor past.
fn record_stale_stop(env: &Env, machine: &str) {
    let stale = serde_json::json!({
        "seq": cursor(env),
        "op": "0193a1b2-0000-7000-8000-000000000001",
        "machine": machine,
        "kind": "entry.teleport",
        "why": "an older build stopped here",
        "version": "0.5.0",
    });
    env.sql(&format!(
        "INSERT INTO sync_state (key, value) VALUES ('{}', '{stale}')
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        orcnotes::copies::UPDATE_REQUIRED
    ));
}

/// Review round 2 of PR #240, M: a stop at or below the cursor is stale
/// wherever it's read, not only where operations apply.
mod given_a_stale_stop_on_the_pc {
    use super::*;

    fn stale() -> Machines {
        let machines = setup();
        record_stale_stop(&machines.pc, &machine_id(&machines.mac));
        machines
    }

    // An app is live on the pc, as `Env` holds `sync-live.lock`, so nothing
    // catches up to clear it first.
    #[test]
    fn when_the_pc_reads_its_log_then_no_notice_names_sync_update_required() {
        let machines = stale();

        let read = envelope(&machines.pc, &["--workspace", "repo", "log"]);

        assert!(
            !read["notices"]
                .as_array()
                .is_some_and(|notices| notices.iter().any(|notice| notice
                    .as_str()
                    .is_some_and(|notice| notice.contains("SYNC_UPDATE_REQUIRED")))),
            "{read}"
        );
    }

    #[test]
    fn when_the_pc_shows_sync_status_then_its_json_names_no_stop() {
        let machines = stale();

        let status = envelope(&machines.pc, &["sync", "status"]);

        assert_eq!(status["data"]["update_required"], Value::Null, "{status}");
    }

    #[test]
    fn when_the_pc_shows_sync_status_then_its_text_names_no_stop() {
        let machines = stale();

        let status = machines.pc.run(&["sync", "status"]);

        assert!(
            !status
                .stdout
                .contains("stopped at the sync service's operation"),
            "{}",
            status.stdout
        );
    }
}

/// Review round 2 of PR #240, M: the box applied the pc's line and the
/// mac's line after it, then a stale stop was recorded at the pc's line.
mod given_a_stale_stop_on_the_box_at_the_pcs_line_before_the_macs {
    use super::*;

    fn stale() -> Machines {
        let machines = setup();
        write_in(&machines.pc, "p1", &["log", "add", UNREADABLE]);
        machines.pc.ok(&["sync", "now"]);
        write_in(&machines.mac, "s1", &["log", "add", AFTER]);
        machines.mac.ok(&["sync", "now"]);
        machines.bx.ok(&["sync", "now"]);
        record_stale_stop(&machines.bx, &machine_id(&machines.pc));
        let seq = held_at_service(&machines.service, &last_op(&machines.pc)).1;
        machines.bx.sql(&format!(
            "UPDATE sync_state SET value = json_set(value, '$.seq', {seq})
              WHERE key = '{}'",
            orcnotes::copies::UPDATE_REQUIRED
        ));
        machines
    }

    #[test]
    fn when_the_boxs_copy_of_the_mac_is_rebuilt_then_it_holds_the_macs_line_after_it() {
        let machines = stale();
        let older = serde_json::json!({
            "machine": machine_id(&machines.mac),
            "seq": 1,
            "why": "an older build stopped it",
            "version": "0.5.0",
        });
        let dir = orcnotes::copies::copy_dir(&machines.bx.data, &machine_id(&machines.mac));
        rusqlite::Connection::open(dir.join("orcnotes.db"))
            .unwrap()
            .execute(
                "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [orcnotes::copies::STOPPED, &older.to_string()],
            )
            .unwrap();

        machines.bx.run(&["sync", "now"]);

        assert!(
            copy_texts(&machines).contains(&AFTER.to_owned()),
            "{:?}",
            copy_texts(&machines)
        );
    }
}

/// The mac, with `repo`, and the pc, which links it and sends the link;
/// the mac hasn't received it yet.
#[cfg(feature = "sharing")]
fn linked_unreceived() -> (SyncService, Env, Env) {
    let service = SyncService::start();
    let (_, token) = service.add_machine("mac");
    let mac = Env::new();
    set_origin(&mac);
    mac.ok(&["init"]);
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
    pc.ok(&["sync", "now"]);
    (service, mac, pc)
}

/// The envelope of the pc's link of `repo` as the service holds it.
#[cfg(feature = "sharing")]
fn held_link(service: &SyncService) -> Value {
    let envelope: String = rusqlite::Connection::open(service.database())
        .unwrap()
        .query_row(
            "SELECT envelope FROM operations WHERE kind = 'workspace.link'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    serde_json::from_str(&envelope).unwrap()
}

/// The pc's link of `repo` is at a body version past what this build reads
/// for `workspace.link`, as a link naming the pc's former identities, at 2,
/// is to a build that reads only 1 (sync-service FR-041).
#[cfg(feature = "sharing")]
mod given_the_pcs_link_of_repo_is_at_a_body_version_no_build_here_reads {
    use super::*;

    #[test]
    fn when_the_mac_syncs_now_then_it_is_refused_as_sync_update_required() {
        let (service, mac, _pc) = linked_unreceived();
        let link = held_link(&service);
        let version = unread_version(&link.to_string());
        service.execute(&format!(
            "UPDATE operations SET envelope = json_set(envelope, '$.body.v', {version})
              WHERE kind = 'workspace.link';"
        ));

        let synced = envelope(&mac, &["sync", "now"]);

        assert_eq!(synced["error"]["code"], "SYNC_UPDATE_REQUIRED", "{synced}");
    }
}

/// The pc links `repo` for the first time, with no former identity.
#[cfg(feature = "sharing")]
mod given_the_pcs_first_link_of_repo {
    use super::*;

    #[test]
    fn then_its_body_has_no_former_key() {
        let (service, ..) = linked_unreceived();

        let link = held_link(&service);

        assert!(link["body"].is_object(), "{link}");
        assert!(link["body"].get("former").is_none(), "{link}");
    }
}
