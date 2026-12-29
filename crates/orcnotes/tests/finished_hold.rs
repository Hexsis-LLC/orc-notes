//! `FINISHED_ENTRIES_PENDING` through the CLI: the commands its refusal
//! prints clear it, run in the order it gives them, and then the refused
//! command runs; no mix of holds leaves a session with no way on; and what
//! the agent keeps travels as an ordinary log line, so a machine on an
//! earlier release applies it (prune-old-work FR-009, AC-008, NFR-003).

mod support;

use orcnotes::copies::{self, Relayed};
use serde_json::{Value, json};
use std::path::Path;
use support::sync_service::SyncService;
use support::{Env, Run, finished_entries, machine_with_copy, recorded_operations};

mod given_a_session_held_over_212_old_entries {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        hold(&env, 212);
        env
    }

    mod when_a_write_is_refused {
        use super::*;

        fn act() -> Run {
            attempt(&setup(), &WRITE)
        }

        #[test]
        fn then_it_prints_the_list_the_delete_and_the_keep_in_order() {
            assert_eq!(
                advised(&act()),
                [
                    "orcnotes entry list --finished-for 7d --session s1",
                    "orcnotes entry delete <entry>... --reason <text> --session s1",
                    "orcnotes entry keep-finished --reason <text> --session s1",
                ]
            );
        }

        #[test]
        fn then_it_says_how_many_to_delete() {
            let message = error(&act())["message"].as_str().unwrap().to_owned();
            assert!(message.contains("delete at least 13 "), "{message}");
        }

        /// Agents read these fields, so an addition needs review against
        /// ADR 0004.
        #[test]
        fn then_its_details_have_exactly_the_contract_fields() {
            let details = error(&act())["details"].clone();
            let fields: Vec<&String> = details.as_object().unwrap().keys().collect();
            assert_eq!(
                fields,
                ["commands", "count", "limit", "repeated", "session"]
            );
        }
    }

    #[test]
    fn when_the_printed_list_and_delete_run_then_the_refused_write_works() {
        let env = setup();
        let refused = attempt(&env, &WRITE);
        let [list, delete, _] = advised(&refused).try_into().unwrap();

        let listed = follow(&env, &list, &[]);
        follow(&env, &delete, &ids(&listed)[..13]);

        let again = attempt(&env, &WRITE);
        assert_eq!(again.code, 0, "{}", again.stdout);
    }

    #[test]
    fn when_the_printed_list_and_keep_run_then_the_refused_write_works() {
        let env = setup();
        let refused = attempt(&env, &WRITE);
        let [list, _, keep] = advised(&refused).try_into().unwrap();

        follow(&env, &list, &[]);
        follow(&env, &keep, &[]);

        let again = attempt(&env, &WRITE);
        assert_eq!(again.code, 0, "{}", again.stdout);
    }

    #[test]
    fn when_every_old_entry_is_deleted_in_one_command_then_the_refused_write_works() {
        let env = setup();
        let refused = attempt(&env, &WRITE);
        let [list, delete, _] = advised(&refused).try_into().unwrap();

        let listed = follow(&env, &list, &[]);
        follow(&env, &delete, &ids(&listed));

        let again = attempt(&env, &WRITE);
        assert_eq!(again.code, 0, "{}", again.stdout);
    }

    #[test]
    fn when_several_are_deleted_and_another_grows_old_then_the_hold_stays_lifted() {
        let env = setup();
        let refused = attempt(&env, &WRITE);
        let [list, delete, _] = advised(&refused).try_into().unwrap();
        let listed = follow(&env, &list, &[]);
        follow(&env, &delete, &ids(&listed)[..13]);
        finished_entries(&env, "s1", 1);
        age_finished(&env);

        let again = attempt(&env, &WRITE);

        assert_eq!(again.code, 0, "{}", again.stdout);
    }

    #[test]
    fn when_a_write_is_refused_again_then_it_prints_one_line_with_the_commands() {
        let env = setup();
        attempt(&env, &WRITE);

        let again = env.run(&["--session", "s1", "log", "add", "Again."]);

        assert_eq!(
            (
                again.stderr.trim_end().lines().count(),
                again.stderr.contains("orcnotes entry keep-finished"),
            ),
            (1, true),
            "{}",
            again.stderr
        );
    }

    #[test]
    fn when_they_are_kept_then_the_output_is_the_log_line() {
        let kept = setup().write(&["entry", "keep-finished", "--reason", "Audited."]);
        let fields: Vec<&String> = kept["data"].as_object().unwrap().keys().collect();
        assert_eq!(fields, ["log_line"]);
    }
}

mod given_a_held_session_whose_name_has_a_space {
    use super::*;

    const NAME: &str = "Release 0.9";

    fn setup() -> Env {
        let env = Env::with_session();
        env.ok(&["session", "start", NAME, "--harness", "claude-code"]);
        env.ack_pending(NAME);
        hold_in(&env, NAME, 212);
        env
    }

    #[test]
    fn when_the_three_printed_commands_run_then_each_works() {
        let env = setup();
        let refused = env.run(&["--json", "--session", NAME, "log", "add", "Carried on."]);
        let [list, delete, keep] = advised(&refused).try_into().unwrap();

        let listed = follow(&env, &list, &[]);
        follow(&env, &delete, &ids(&listed)[..2]);
        follow(&env, &keep, &[]);
    }

    #[test]
    fn when_a_refused_write_carries_out_an_instruction_then_the_printed_acknowledgement_works() {
        let env = setup();
        env.ok(&["session", "resume", NAME, "--harness", "claude-code"]);
        let pending = env.json(&["--session", NAME, "instructions", "pending"]);
        let mut write = vec!["--json", "--session", NAME];
        for instruction in pending["data"]["pending_instructions"].as_array().unwrap() {
            write.extend(["--for", instruction["id"].as_str().unwrap()]);
        }
        write.extend(WRITE);
        let refused = env.run(&write);

        follow(&env, &advised(&refused)[0], &[]);
    }
}

mod given_every_hold_on_one_session {
    use super::*;

    /// s1 held over old entries, with pending friction, an open checkpoint,
    /// an overdue entry, an instruction due after every write, and its
    /// context check due.
    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&[
            "workflow",
            "status",
            "set",
            "work",
            "doing",
            "--check-within",
            "1d",
        ]);
        env.write(&[
            "entry",
            "add",
            "Late",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
        hold(&env, 201);
        env.ok(&[
            "instructions",
            "add",
            "Say where you are.",
            "--layer",
            "global",
            "--cadence",
            "every:1",
        ]);
        env.ok(&["--session", "s1", "checkpoint", "run"]);
        for _ in 0..3 {
            env.ack_pending("s1");
            env.ok(&[
                "--session",
                "s1",
                "friction",
                "add",
                "shell",
                "--key",
                "shell:quote",
            ]);
        }
        sql(
            &env,
            &format!(
                "UPDATE entries SET checked_at = '{}' WHERE number = 1",
                orcnotes_core::clock::seconds_ago(2 * 86_400)
            ),
        );
        // 60 minutes of writing since its last context check.
        sql(
            &env,
            "UPDATE sessions SET context_active_secs = 3600 WHERE name = 's1'",
        );
        env
    }

    /// What each refusal of `WRITE` was over, following only what each says,
    /// until it works; `clear` picks how to clear the old entries.
    fn way_out(clear: fn(&Env, &Run)) -> Vec<String> {
        let env = setup();
        let mut codes = Vec::new();
        for _ in 0..40 {
            let run = attempt(&env, &WRITE);
            if run.code == 0 {
                return codes;
            }
            let refused = error(&run);
            let code = refused["code"].as_str().unwrap().to_owned();
            match code.as_str() {
                // The refusal counts as the print the answer needs.
                "CONTEXT_CHECK" => {
                    let prove = &refused["details"]["prove"];
                    env.ok(&support::strs(&env.have_all_args("s1", prove)));
                }
                "INSTRUCTIONS_PENDING" => env.ack_pending("s1"),
                "FRICTION_PENDING" => {
                    follow(
                        &env,
                        "orcnotes friction settle shell:quote --outcome surfaced --note <text> --session s1",
                        &[],
                    );
                }
                "CHECKPOINT_PENDING" => {
                    let way = refused["details"]["items"][0]["settle"].as_str().unwrap();
                    follow(&env, way, &[]);
                }
                "ENTRIES_OVERDUE" => {
                    follow(
                        &env,
                        "orcnotes entry touch e1 --note <text> --session s1",
                        &[],
                    );
                }
                "FINISHED_ENTRIES_PENDING" => clear(&env, &run),
                other => panic!("no way on from {other}: {}", run.stdout),
            }
            codes.push(code);
        }
        panic!("still held after 40 steps: {codes:?}");
    }

    const EVERY: [&str; 6] = [
        "CONTEXT_CHECK",
        "INSTRUCTIONS_PENDING",
        "FRICTION_PENDING",
        "CHECKPOINT_PENDING",
        "ENTRIES_OVERDUE",
        "FINISHED_ENTRIES_PENDING",
    ];

    /// Which of `EVERY` the session met on its way out.
    fn met(codes: &[String]) -> Vec<&'static str> {
        EVERY
            .into_iter()
            .filter(|code| codes.iter().any(|met| met == code))
            .collect()
    }

    #[test]
    fn when_each_refusal_is_followed_deleting_the_old_entries_then_the_write_works() {
        let codes = way_out(|env, refused| {
            let [list, delete, _] = advised(refused).try_into().unwrap();
            let listed = follow(env, &list, &[]);
            follow(env, &delete, &ids(&listed)[..2]);
        });
        assert_eq!(met(&codes), EVERY, "{codes:?}");
    }

    #[test]
    fn when_each_refusal_is_followed_keeping_the_old_entries_then_the_write_works() {
        let codes = way_out(|env, refused| {
            let [_, _, keep] = advised(refused).try_into().unwrap();
            follow(env, &keep, &[]);
        });
        assert_eq!(met(&codes), EVERY, "{codes:?}");
    }
}

/// A write that carries out an instruction and is refused over the old
/// entries took nothing off the pending instructions, which hold the delete
/// and the keep: the refusal says to acknowledge them first.
#[test]
fn given_a_held_session_with_an_instruction_due_when_its_refused_write_carries_it_out_then_the_advice_acknowledges_it_first()
 {
    let env = Env::with_session();
    hold(&env, 200);
    env.ok(&["session", "resume", "s1", "--harness", "claude-code"]);
    let pending = env.json(&["--session", "s1", "instructions", "pending"]);
    let due: Vec<&str> = pending["data"]["pending_instructions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|instruction| instruction["id"].as_str().unwrap())
        .collect();
    let mut write: Vec<&str> = due.iter().flat_map(|id| ["--for", id]).collect();
    write.extend(WRITE);

    let refused = attempt(&env, &write);

    assert_eq!(
        (error(&refused)["code"].as_str(), advised(&refused).first()),
        (
            Some("FINISHED_ENTRIES_PENDING"),
            Some(&format!(
                "orcnotes instructions ack {} --session s1",
                due.join(" ")
            ))
        ),
        "{}",
        refused.stdout
    );
}

mod given_a_connected_machine_that_keeps_its_old_entries {
    use super::*;

    /// The machine, its ID, and every operation it recorded, the keep last.
    fn act() -> (SyncService, Env, String, Vec<Relayed>) {
        let service = SyncService::start();
        let (uid, token) = service.add_machine("mac");
        let env = Env::with_session();
        hold(&env, 200);
        env.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
        env.write(&[
            "entry",
            "keep-finished",
            "--reason",
            "The audit reads them.",
        ]);
        let operations = recorded_operations(&env);
        (service, env, uid, operations)
    }

    #[test]
    fn then_it_is_sent_as_a_log_line_that_promises_nothing() {
        let (_service, _env, _, operations) = act();
        let sent = serde_json::to_value(&operations.last().unwrap().envelope).unwrap();
        assert_eq!(
            (
                &sent["kind"],
                &sent["body"]["text"],
                &sent["body"]["no_promise"]
            ),
            (
                &json!("log.add"),
                &json!(
                    "Kept 200 entries that finished more than 7 days ago: The audit reads them."
                ),
                &json!(true)
            )
        );
    }

    #[test]
    fn then_another_machines_copy_holds_the_same_line() {
        let (_service, env, uid, operations) = act();
        let other = machine_with_copy(&operations);
        assert_eq!(
            last_line(&copies::copy_dir(&other.data, &uid)),
            last_line(&env.data)
        );
    }
}

/// The write the tests try again: one every hold holds.
const WRITE: [&str; 3] = ["log", "add", "Carried on."];

/// Gives s1 `count` entries that finished 8 days ago and opens and settles a
/// checkpoint, so its writes are held.
fn hold(env: &Env, count: usize) {
    hold_in(env, "s1", count);
}

/// [`hold`] for `session`.
fn hold_in(env: &Env, session: &str, count: usize) {
    finished_entries(env, session, count);
    age_finished(env);
    let opened = env.json(&["--session", session, "checkpoint", "run"]);
    for item in opened["data"]["checkpoint"]["items"].as_array().unwrap() {
        if item["state"] == "pending" {
            let id = item["id"].as_str().unwrap();
            env.ok(&[
                "--session",
                session,
                "checkpoint",
                "settle",
                id,
                "--outcome",
                "none",
            ]);
        }
    }
}

/// Makes every finished entry one that finished 8 days ago.
fn age_finished(env: &Env) {
    sql(
        env,
        "UPDATE entry_versions SET written_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-8 days')
          WHERE entry_id IN (SELECT e.id FROM entries e JOIN statuses st ON st.id = e.status_id
                              WHERE st.status_group = 'done')",
    );
}

/// Runs a command as s1 with `--json`, whatever its outcome.
fn attempt(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

fn error(run: &Run) -> Value {
    run.json()["error"].clone()
}

/// Each `orcnotes ...` command quoted in a refusal's message, in order.
fn advised(run: &Run) -> Vec<String> {
    error(run)["message"]
        .as_str()
        .unwrap_or_default()
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|quoted| quoted.starts_with("orcnotes "))
        .map(str::to_owned)
        .collect()
}

/// Runs `command` as printed, with a value for each placeholder and
/// `entries` for `<entry>...`, requiring success.
fn follow(env: &Env, command: &str, entries: &[String]) -> Value {
    let printed = support::shell_words(command);
    let mut words = vec!["--json"];
    for word in &printed[1..] {
        match word.as_str() {
            "<entry>..." => words.extend(entries.iter().map(String::as_str)),
            "<text>" => words.push("following the advice"),
            word => words.push(word),
        }
    }
    let run = env.run(&words);
    assert_eq!(
        run.code, 0,
        "`{command}` failed: {}{}",
        run.stdout, run.stderr
    );
    run.json()
}

fn ids(listed: &Value) -> Vec<String> {
    listed["data"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["id"].as_str().unwrap().to_owned())
        .collect()
}

fn sql(env: &Env, sql: &str) {
    open(&env.data).execute_batch(sql).unwrap();
}

fn open(dir: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(dir.join("orcnotes.db")).unwrap()
}

/// The latest log line of the database in `dir`, and s1's write count.
fn last_line(dir: &Path) -> (String, i64) {
    open(dir)
        .query_row(
            "SELECT l.text, s.write_count FROM log_lines l JOIN sessions s ON s.id = l.session_id
              ORDER BY l.id DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap()
}
