//! Connected machines whose work is compared: one that wrote it, and others
//! that hold it in their copies.

use super::linked::{connect_with, go_online};
use super::sync_service::SyncService;
use super::{Env, full_copy};
use orcnotes::copies;
use orcnotes_core::sync::{group, snapshot};
use orcnotes_core::workspace;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Has no checkpoint, context check, or drift interrupt a workspace.
pub const RARELY: [&str; 10] = [
    "workspace",
    "set",
    "--checkpoint-every",
    "1000000",
    "--drift-after",
    "1000000",
    "--context-check-every",
    "1000000",
    "--user-said",
    "Rarely.",
];

/// A connected machine.
pub struct Machine {
    pub env: Env,
    pub uid: String,
}

impl Machine {
    /// One with a workspace `repo`, its session `s1` and the entry `e1`,
    /// that no checkpoint, context check, or drift interrupts.
    pub fn working(service: &SyncService, name: &str) -> Machine {
        let mut machine = Machine::alone();
        machine.connect(service, name);
        machine
    }

    /// [`Machine::working`] on no sync service.
    pub fn alone() -> Machine {
        let env = Env::with_session();
        env.write(&RARELY);
        let add = [
            "entry",
            "add",
            "Ship it",
            "--workflow",
            "work",
            "--status",
            "todo",
        ];
        env.write(&add);
        Machine {
            env,
            uid: String::new(),
        }
    }

    /// One that only reads the others' work.
    pub fn reading(service: &SyncService, name: &str) -> Machine {
        let mut machine = Machine {
            env: Env::new(),
            uid: String::new(),
        };
        machine.connect(service, name);
        machine
    }

    /// Connects one on no sync service, as the machine `name`.
    pub fn connect(&mut self, service: &SyncService, name: &str) {
        let (uid, token) = service.add_machine(name);
        connect_with(&self.env, service, &token);
        // Settling a new session's first checkpoint for it records nothing.
        self.env.settle_first_checkpoints = false;
        self.uid = uid;
    }

    /// Sends and receives everything, and stops no copy.
    pub fn sync(&self) -> Value {
        let synced = self.env.json(&["sync", "now"]);
        assert_eq!(synced["data"]["stopped"], json!([]), "{synced}");
        synced
    }

    /// Records a full copy of its work, sends it, and asks the service to
    /// drop what it replaces: what it asked, and how many operations went.
    pub fn replace_its_changes(&self) -> (Value, i64) {
        let asked = full_copy::record(&self.env);
        self.sync();
        let dropped = full_copy::ask(&self.env, &asked);
        (asked, dropped)
    }

    /// The admin removes it and adds it again under `name`, so it connects
    /// afresh under a new identity.
    pub fn remove_and_add_again(&mut self, service: &SyncService, name: &str) {
        service.remove(&self.uid);
        self.add_again(service, name);
    }

    /// The rest of [`Machine::remove_and_add_again`], once it's removed.
    pub fn add_again(&mut self, service: &SyncService, name: &str) {
        go_online(&self.env);
        self.env.ok(&["sync", "status"]);
        self.env
            .ok(&["sync", "disconnect", "--reason", "Removed from sync."]);
        let (uid, token) = service.add_machine(name);
        connect_with(&self.env, service, &token);
        self.uid = uid;
    }

    /// Makes `count` changes with the CLI's own commands, in this process,
    /// so thousands take seconds. They wait to be sent.
    pub fn make_changes(&self, count: usize) {
        use clap::Parser;
        use orcnotes_core::sync::settings::{Files, writer};
        let mut store = orcnotes_core::Store::open(&self.env.data).unwrap();
        store.set_writer(writer(&Files::in_dir(&self.env.data)).unwrap());
        let quick = "PRAGMA synchronous = OFF";
        store.connection().execute_batch(quick).unwrap();
        for change in 0..count {
            let text = format!("Made-up change {change}: the parser drops a quote.");
            let args = match change % 5 {
                0 => vec!["entry", "edit", "e1", "--title", &text],
                1 => vec![
                    "entry",
                    "next",
                    "e1",
                    "--next-step",
                    &text,
                    "--next-by",
                    "agent",
                ],
                _ => vec!["log", "add", &text],
            };
            let all = [&["orcnotes", "--session", "s1"][..], &args].concat();
            let mut cli = orcnotes::cli::Cli::parse_from(all);
            let mut ctx = orcnotes::context::Context::new(&cli, String::new())
                .with_store(store)
                .with_cwd(self.env.repo.clone());
            let prepared = orcnotes::operations::prepare(&mut cli.command).unwrap();
            ctx.record_as(cli.command.clone(), prepared);
            if let Err(failure) = orcnotes::commands::run(&cli.command, &mut ctx) {
                panic!("change {change}: {}", failure.error.message);
            }
            store = ctx.into_store();
        }
    }

    /// Makes `count` changes at once: one line logged with the CLI, then
    /// the same again with its own IDs and text, as `log add` leaves it.
    pub fn repeat_a_line(&self, count: usize) {
        self.env.write(&["log", "add", "A line of its own."]);
        let new_gid = orcnotes_core::sync::scope::new_gid;
        let mut store = orcnotes_core::Store::open(&self.env.data).unwrap();
        store
            .write(|tx| {
                let last: String = tx.query_row(
                    "SELECT envelope FROM sync_outbox ORDER BY machine_seq DESC LIMIT 1",
                    [],
                    |row| row.get(0),
                )?;
                let mut line: Value = serde_json::from_str(&last)?;
                let repeated = line["op"].as_str().unwrap().to_owned();
                let logged = line["body"]["new"]["gids"][0].as_str().unwrap().to_owned();
                let machine_seq = line["machine_seq"].as_i64().unwrap();
                for seq in (machine_seq + 1..).take(count - 1) {
                    let (op, gid) = (new_gid(), new_gid());
                    let text = format!("Made-up change {seq}: the parser drops a quote.");
                    line["op"] = json!(op);
                    line["machine_seq"] = json!(seq);
                    line["body"]["text"] = json!(text);
                    line["body"]["new"]["gids"][0] = json!(gid);
                    tx.prepare_cached(
                        "INSERT INTO log_lines (session_id, text, written_at, gid, applied_at)
                         SELECT session_id, ?2, written_at, ?3, applied_at
                           FROM log_lines WHERE gid = ?1",
                    )?
                    .execute([&logged, &text, &gid])?;
                    tx.prepare_cached(
                        "INSERT INTO sync_outbox
                             (op, machine, machine_seq, workspace, kind, envelope, recorded_at)
                         SELECT ?2, machine, ?3, workspace, kind, ?4, recorded_at
                           FROM sync_outbox WHERE op = ?1",
                    )?
                    .execute(rusqlite::params![
                        repeated,
                        op,
                        seq,
                        line.to_string()
                    ])?;
                }
                let made = i64::try_from(count - 1).unwrap();
                tx.execute(
                    "UPDATE sessions SET write_count = write_count + ?1 WHERE name = 's1'",
                    [made],
                )?;
                tx.execute(
                    "UPDATE sync_state SET value = ?1 WHERE key LIKE 'machine_seq:%'",
                    [(machine_seq + made).to_string()],
                )?;
                Ok(())
            })
            .unwrap();
    }

    /// Has 2,000 changes to its workspace `repo` sent already, so a round
    /// of full copies is due: one of its own again and again. They leave
    /// nothing in its database, so a machine that reads one ends with the
    /// same work only once it reads the copy that replaces it.
    pub fn have_a_round_due(&self, service: &SyncService) {
        self.env.sql(
            "INSERT INTO sync_outbox
                 (op, machine, machine_seq, workspace, kind, envelope, recorded_at)
             WITH RECURSIVE nth(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM nth WHERE n < 2000)
             SELECT '0193a1b2-0000-7000-8000-' || lower(hex(randomblob(6))), machine,
                    (SELECT MAX(machine_seq) FROM sync_outbox) + n, workspace, kind, envelope,
                    recorded_at
               FROM nth, (SELECT * FROM sync_outbox
                           WHERE kind IN ('log.add', 'entry.add', 'session.start')
                             AND workspace = (SELECT gid FROM workspaces WHERE received_at IS NULL
                                               ORDER BY id LIMIT 1)
                           ORDER BY id DESC LIMIT 1);
             UPDATE sync_outbox
                SET envelope = json_set(envelope, '$.op', op, '$.machine_seq', machine_seq,
                                        '$.body.new.gids[0]', op)
              WHERE sent_at IS NULL;
             UPDATE sync_state SET value = (SELECT MAX(machine_seq) FROM sync_outbox)
              WHERE key LIKE 'machine_seq:%';",
        );
        self.hand_over(service);
    }

    /// Puts everything unsent in the service's database, as sending it in
    /// pages leaves it, since thousands of operations take a minute to send
    /// in a debug build.
    pub fn hand_over(&self, service: &SyncService) {
        let outbox = self.env.data.join("orcnotes.db");
        service.execute(&format!(
            "ATTACH '{}' AS sender;
             INSERT INTO operations
               (op, machine_id, machine_seq, workspace, kind, envelope, size, received_at)
             SELECT op, (SELECT id FROM machines WHERE uid = machine), machine_seq, workspace,
                    kind, envelope, length(CAST(envelope AS BLOB)), recorded_at
               FROM sender.sync_outbox WHERE sent_at IS NULL ORDER BY machine_seq;
             UPDATE sender.sync_outbox SET sent_at = recorded_at,
                    seq = (SELECT o.seq FROM main.operations o WHERE o.op = sync_outbox.op)
              WHERE sent_at IS NULL;
             DETACH sender;",
            outbox.display()
        ));
    }

    /// Every operation it recorded under the identity it has now, in order.
    pub fn recorded(&self) -> Vec<Value> {
        let store = orcnotes_core::Store::open(&self.env.data).unwrap();
        let sql = "SELECT envelope FROM sync_outbox WHERE machine = ?1 ORDER BY machine_seq";
        let mut recorded = store.connection().prepare(sql).unwrap();
        let recorded = recorded.query_map([&self.uid], |row| row.get::<_, String>(0));
        recorded
            .unwrap()
            .map(|envelope| serde_json::from_str(&envelope.unwrap()).unwrap())
            .collect()
    }

    pub fn work(&self) -> Work {
        work_in(&self.env.data)
    }

    /// The other machine's work, as this one's copy holds it.
    pub fn work_of(&self, other: &Machine) -> Work {
        work_in(&self.copy_of(other))
    }

    pub fn copy_of(&self, other: &Machine) -> PathBuf {
        copies::copy_dir(&self.env.data, &other.uid)
    }
}

/// The mac with a little over 2,000 changes the service holds, so a round of
/// full copies is due, and the box, which last reported `version`.
pub fn enough_changes(version: &str) -> (SyncService, Machine, Machine) {
    let service = SyncService::start();
    let mac = Machine::working(&service, "mac");
    let other = Machine::reading(&service, "box");
    other.sync();
    mac.make_changes(10);
    mac.repeat_a_line(2_000);
    mac.hand_over(&service);
    reports(&service, version);
    (service, mac, other)
}

impl Machine {
    /// `sync now` ends at `point`, as a kill ends it.
    pub fn end_at(&self, point: &str) {
        let env = &self.env;
        let ends = [("ORCNOTES_TEST_END_AT", point)];
        let killed = env.run_with(&env.repo, &["sync", "now"], &ends);
        assert_eq!(killed.code, copies::ENDED_IN_A_TEST, "{killed:?}");
    }

    /// Its last round of full copies is over a day old.
    pub fn a_day_later(&self) {
        let yesterday = orcnotes_core::clock::seconds_ago(25 * 60 * 60);
        self.env.sql(&format!(
            "UPDATE sync_state
                SET value = json_set(value, '$.recorded_at', '{yesterday}',
                                     '$.confirmed_at', '{yesterday}')
              WHERE key LIKE 'full_copies:%'"
        ));
    }
}

/// Every machine last reported `version`, as one on that release does.
pub fn reports(service: &SyncService, version: &str) {
    service.execute(&format!("UPDATE machines SET version = '{version}'"));
}

/// How many operations the service holds.
pub fn held(service: &SyncService) -> i64 {
    number(service, "SELECT COUNT(*) FROM operations")
}

/// What `sql` counts in the service's database.
pub fn number(service: &SyncService, sql: &str) -> i64 {
    let store = rusqlite::Connection::open(service.database()).unwrap();
    store.query_row(sql, [], |row| row.get(0)).unwrap()
}

/// The service's last operation of `machine`'s.
pub fn last_seq_of(service: &SyncService, machine: &Machine) -> i64 {
    let uid = &machine.uid;
    let sql = format!(
        "SELECT MAX(o.seq) FROM operations o JOIN machines m ON m.id = o.machine_id
          WHERE m.uid = '{uid}'"
    );
    number(service, &sql)
}

/// The one text `sql` finds in the database in `dir`.
pub fn a_text(dir: &Path, sql: &str) -> String {
    let store = orcnotes_core::Store::open(dir).unwrap();
    let conn = store.connection();
    conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

/// Every row a machine's work is made of, by its workspace, or `machine`
/// for what belongs to none, and its table.
pub type Work = BTreeMap<(String, String), Vec<String>>;

/// The work in the database in `dir`: what its full copies carry, with each
/// row named by its place in its table, since two databases number the same
/// rows differently, and without when each arrived; and where each workspace
/// lives and what it's linked to, which follow a copy.
pub fn work_in(dir: &Path) -> Work {
    let store = orcnotes_core::Store::open(dir).unwrap();
    let conn = store.connection();
    let own: Vec<(i64, String, String)> = conn
        .prepare("SELECT id, gid, name FROM workspaces ORDER BY gid")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let mut work = Work::new();
    for (id, gid, name) in own {
        let tables = snapshot::take(conn, id).unwrap().tables;
        add_tables(conn, &gid, &tables, &mut work);
        let place = workspace::find_by_name(conn, &name).unwrap();
        let place = workspace::location(conn, &place).unwrap();
        let of = |what: &str| (gid.clone(), what.to_owned());
        work.insert(of("location"), vec![format!("{place:?}")]);
        let group = group::read(conn, &gid).unwrap();
        work.insert(of("group"), vec![format!("{group:?}")]);
    }
    let share = snapshot::take_machine(conn).unwrap().tables;
    add_tables(conn, "machine", &share, &mut work);
    work
}

fn add_tables(
    conn: &rusqlite::Connection,
    of: &str,
    tables: &[orcnotes_core::sync::operation::SnapshotTable],
    work: &mut Work,
) {
    let places: BTreeMap<&str, BTreeMap<i64, String>> = tables
        .iter()
        .filter_map(|table| {
            let id = table.columns.iter().position(|column| column == "id")?;
            // A machine share leaves a row the copy holds where it is, so
            // only its global ID names it in both.
            let gid = table.columns.iter().position(|column| column == "gid");
            let gid = gid.filter(|_| of == "machine");
            let ids = table.rows.iter().enumerate();
            let ids = ids.map(|(place, row)| {
                let name = gid.and_then(|gid| row[gid].as_str());
                let name = name.map_or(place.to_string(), str::to_owned);
                (row[id].as_i64().unwrap(), name)
            });
            Some((table.table.as_str(), ids.collect()))
        })
        .collect();
    for table in tables {
        let mut names: BTreeMap<String, String> = conn
            .prepare("SELECT \"from\", \"table\" FROM pragma_foreign_key_list(?1)")
            .unwrap()
            .query_map([&table.table], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        names.insert("id".to_owned(), table.table.clone());
        let rows = table.rows.iter().map(|row| {
            let columns = table.columns.iter().zip(row);
            columns
                .filter(|(column, _)| !column.ends_with("applied_at"))
                // A machine share brings no operation of its rows.
                .filter(|(column, _)| {
                    of != "machine" || !["id", "op", "written_on"].contains(&column.as_str())
                })
                // When a machine's database first met another connected one.
                .filter(|(column, _)| (&*table.table, column.as_str()) != ("machines", "added_at"))
                .map(|(column, value)| {
                    let place = names
                        .get(column)
                        .and_then(|target| places.get(target.as_str()))
                        .zip(value.as_i64())
                        .and_then(|(places, id)| places.get(&id));
                    match place {
                        Some(place) => format!("{column}=#{place}"),
                        None => format!("{column}={}", without_rows(value)),
                    }
                })
                .collect::<Vec<_>>()
                .join(" ")
        });
        let mut rows: Vec<String> = rows.collect();
        if of == "machine" {
            rows.sort();
        }
        work.insert((of.to_owned(), table.table.clone()), rows);
    }
}

/// A column's `value` without what names rows by their numbers in the
/// writer's own database, which only the writer reads: how far each session
/// was when a rule was added, and the log lines an acknowledgement's
/// evidence quotes.
fn without_rows(value: &Value) -> Value {
    let details = value.as_str().filter(|text| text.starts_with('{'));
    let Some(Ok(mut details)) = details.map(serde_json::from_str::<Value>) else {
        return value.clone();
    };
    details["session_write_counts"].take();
    for line in details["log_lines"].as_array_mut().into_iter().flatten() {
        line["row"].take();
    }
    details
}

/// `held` is the work `written` is, showing the first rows that differ when
/// it isn't.
pub fn assert_same(held: &Work, written: &Work) {
    let places: Vec<_> = held.keys().collect();
    assert_eq!(places, written.keys().collect::<Vec<_>>());
    for (table, rows) in written {
        let differs = rows
            .iter()
            .map(Some)
            .chain(std::iter::repeat(None))
            .zip(held[table].iter().map(Some).chain(std::iter::repeat(None)))
            .take(rows.len().max(held[table].len()))
            .find(|(written, held)| written != held);
        assert_eq!(differs, None, "{table:?}: (written, held)");
    }
}

/// The word in every text of the work [`Machine::delete_work`] deletes, and in
/// no other.
pub const DELETED: &str = "zebra";

impl Machine {
    /// Adds an entry and the session `zebra-lane`, whose every text holds
    /// [`DELETED`], in rows of many sizes, and deletes both. Returns the
    /// entry's ID.
    pub fn delete_work(&self) -> String {
        let as_s1 = |args: &[&str]| {
            self.env
                .in_process(&[&["--session", "s1"][..], args].concat());
        };
        as_s1(&[
            "entry",
            "add",
            "zebra plan",
            "--workflow",
            "work",
            "--status",
            "doing",
            "--next-step",
            "zebra step",
            "--next-by",
            "agent",
        ]);
        let entries = self.env.json(&["entry", "list"]);
        let entries = entries["data"]["entries"].as_array().unwrap();
        let added = entries.iter().find(|entry| entry["title"] == "zebra plan");
        let added = added.unwrap()["id"].as_str().unwrap().to_owned();
        for size in 1..=40 {
            as_s1(&[
                "entry",
                "edit",
                &added,
                "--body",
                &"zebra crossing. ".repeat(size * 7),
            ]);
        }
        as_s1(&["entry", "link", &added, "--related-to", "e1"]);
        as_s1(&["entry", "status", &added, "done"]);
        as_s1(&["entry", "delete", &added, "--reason", "zebra shipped"]);
        self.env
            .ok(&["session", "start", "zebra-lane", "--harness", "claude-code"]);
        self.env.settle_first_checkpoint("zebra-lane");
        self.env.ack_pending("zebra-lane");
        for size in 1..=40 {
            let text = "a zebra line. ".repeat(size * 3);
            self.env
                .in_process(&["--session", "zebra-lane", "log", "add", &text]);
        }
        self.env.ack_close("zebra-lane");
        self.env.ok(&["session", "close", "zebra-lane"]);
        let words = [
            "--user-said",
            "Delete the zebra lane.",
            "--reason",
            "zebra done",
        ];
        self.env
            .ok(&[&["session", "delete", "zebra-lane"][..], &words].concat());
        added
    }

    /// What it deleted was deleted `ago` seconds ago.
    pub fn deleted_since(&self, ago: i64) {
        let at = orcnotes_core::clock::seconds_ago(ago);
        self.env.sql(&format!(
            "UPDATE entries SET deleted_at = '{at}' WHERE deleted_at IS NOT NULL;
             UPDATE sessions SET deleted_at = '{at}' WHERE deleted_at IS NOT NULL;"
        ));
    }
}

/// What the file at `path` holds, or `None` for two that are left out by name,
/// since Windows keeps a file locked by another handle from being read:
/// SQLite's `-shm`, which holds page numbers only, and the `sync-live.lock`
/// that [`Env`] holds as a live app does, which has to be empty. Any other
/// file that can't be read fails the test.
#[track_caller]
pub fn held_in(path: &Path) -> Option<Vec<u8>> {
    if path.to_string_lossy().ends_with("-shm") {
        return None;
    }
    if path.file_name().unwrap() == copies::LIVE_LOCK {
        assert_eq!(path.metadata().unwrap().len(), 0, "{path:?}");
        return None;
    }
    Some(std::fs::read(path).unwrap_or_else(|error| panic!("{path:?}: {error}")))
}

/// How many times the files in `dir`, write-ahead logs included, hold `text`,
/// wherever SQLite left it, but for the two [`held_in`] leaves out.
pub fn times_in_files(dir: &Path, text: &str) -> usize {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|file| file.unwrap().path())
        .filter(|path| path.is_file())
        .filter_map(|path| held_in(&path))
        .map(|bytes| {
            let found = bytes.windows(text.len());
            found.filter(|bytes| *bytes == text.as_bytes()).count()
        })
        .sum()
}

/// `now` is what was read `before`, showing the first lines that differ when
/// it isn't.
#[track_caller]
pub fn assert_reads_as(now: &str, before: &str) {
    let lines = now.lines().zip(before.lines());
    let differs: Vec<_> = lines
        .filter(|(now, before)| now != before)
        .take(5)
        .collect();
    assert_eq!(differs, [], "(now, before)");
    assert_eq!(now.len(), before.len());
}

/// How often what is removed stands in the service's own files.
pub fn times_in_the_services_files(service: &SyncService) -> usize {
    times_in_files(service.database().parent().unwrap(), DELETED)
}

/// A machine that joins now ends with the work `mac` has.
#[track_caller]
pub fn assert_a_new_machine_holds_the_work_of(service: &SyncService, mac: &Machine) {
    let new = Machine::reading(service, "new");
    new.sync();
    assert_same(&new.work_of(mac), &mac.work());
}
