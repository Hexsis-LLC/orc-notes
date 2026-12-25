mod support;

use orcnotes_core::ErrorCode;
use orcnotes_core::friction::KeyState;
use serde_json::Value;
use support::{Env, noted};

/// Describes a JSON value's structure: object keys (sorted) with the shape of
/// each value, the shape of an array's first item, and `_` for a scalar.
fn shape(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let parts: Vec<String> = keys
                .iter()
                .map(|key| format!("{key}:{}", shape(&map[*key])))
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        Value::Array(items) => format!("[{}]", items.first().map(shape).unwrap_or_default()),
        _ => "_".to_owned(),
    }
}

/// Runs every command once in a scenario and records the shape of each
/// envelope's `data` (or the whole envelope for the envelope rows).
fn shapes() -> Vec<(String, String)> {
    let env = Env::new();
    let mut rows = Vec::new();
    let mut record = |name: &str, envelope: Value| {
        assert_eq!(envelope["ok"], true, "{name} failed: {envelope}");
        rows.push((name.to_owned(), shape(&envelope["data"])));
    };
    record("init", env.json(&["init"]));
    record(
        "session start",
        env.json(&["session", "start", "s1", "--harness", "claude-code"]),
    );
    record(
        "instructions pending",
        env.json(&["--session", "s1", "instructions", "pending"]),
    );
    record(
        "instructions ack",
        env.json(&[
            "--session",
            "s1",
            "instructions",
            "ack",
            "i1",
            "--note",
            "Recorded.",
        ]),
    );
    record("workspace list", env.json(&["workspace", "list"]));
    record("workspace show", env.json(&["workspace", "show"]));
    record(
        "entry add",
        env.write(&[
            "entry",
            "add",
            "Parent",
            "--workflow",
            "work",
            "--status",
            "todo",
            "--body",
            "one\n",
        ]),
    );
    record(
        "entry add child",
        env.write(&[
            "entry",
            "add",
            "Child",
            "--workflow",
            "work",
            "--status",
            "todo",
            "--part-of",
            "e1",
        ]),
    );
    record(
        "entry edit",
        env.write(&["entry", "edit", "e1", "--body", "two\n"]),
    );
    record(
        "entry status",
        env.write(&["entry", "status", "e1", "doing"]),
    );
    record(
        "entry transitions",
        env.json(&["entry", "transitions", "e1"]),
    );
    record(
        "entry workflow",
        env.write(&["entry", "workflow", "e2", "check", "--status", "todo"]),
    );
    record("entry show", env.json(&["entry", "show", "e1"]));
    record(
        "entry show --version",
        env.json(&["entry", "show", "e1", "--version", "1"]),
    );
    record("entry list", env.json(&["entry", "list"]));
    record("entry history", env.json(&["entry", "history", "e1"]));
    record("entry diff", env.json(&["entry", "diff", "e1", "1", "3"]));
    record(
        "entry human-note set",
        env.write(&[
            "entry",
            "human-note",
            "set",
            "e1",
            "--text",
            &noted("For a person."),
        ]),
    );
    record("entry human-note", env.json(&["entry", "human-note", "e1"]));
    record(
        "entry checklist add",
        env.write(&[
            "entry",
            "checklist",
            "add",
            "e1",
            "Run the tests",
            "Read the log",
        ]),
    );
    record(
        "entry checklist tick",
        env.write(&[
            "entry",
            "checklist",
            "tick",
            "e1",
            "1",
            "--evidence",
            "Ran them.",
        ]),
    );
    record(
        "entry checklist waive",
        env.write(&[
            "entry",
            "checklist",
            "waive",
            "e1",
            "2",
            "--reason",
            "Not needed.",
        ]),
    );
    record(
        "entry deadline set",
        env.write(&["entry", "deadline", "set", "e1", "3d"]),
    );
    record(
        "entry deadline clear",
        env.write(&[
            "entry",
            "deadline",
            "clear",
            "e1",
            "--reason",
            "No date any more.",
        ]),
    );
    record(
        "entry link",
        env.write(&["entry", "link", "e2", "--related-to", "e1"]),
    );
    record(
        "entry unlink",
        env.write(&[
            "entry",
            "unlink",
            "e2",
            "--related-to",
            "e1",
            "--reason",
            "not related",
        ]),
    );
    record(
        "fog add",
        env.write(&["fog", "add", "Unknown", "--entry", "e1"]),
    );
    record("fog list", env.json(&["fog", "list"]));
    record(
        "fog edit",
        env.write(&["fog", "edit", "f1", "--title", "Known unknown"]),
    );
    record(
        "fog edit (unchanged)",
        env.write(&["fog", "edit", "f1", "--title", "Known unknown"]),
    );
    record(
        "fog promote",
        env.write(&[
            "fog",
            "promote",
            "f1",
            "--workflow",
            "question",
            "--status",
            "open",
        ]),
    );
    record("fog add top level", env.write(&["fog", "add", "Later"]));
    record("entry list with fog", env.json(&["entry", "list"]));
    record("map", env.json(&["map"]));
    record("map --entry", env.json(&["map", "--entry", "e1"]));
    record("changes", env.json(&["changes", "--since", "1h"]));
    // e3, a question, now waits on the human, so the summary lists it.
    env.write(&[
        "entry",
        "status",
        "e3",
        "asked",
        "--human-note",
        &noted("Please answer."),
    ]);
    record("waiting", env.json(&["waiting"]));
    // A second workspace, so `waiting`'s parked and deadline items have a
    // shape: e1 parked until e2 finishes or three days pass, and e3 past
    // its deadline (wake-triggers-deadlines FR-025).
    let deferred = Env::with_session();
    for title in ["Ship the parser", "Review the parser", "Tell the users"] {
        deferred.write(&[
            "entry",
            "add",
            title,
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
    }
    deferred.write(&[
        "entry",
        "next",
        "e1",
        "--next-step",
        "Ship once reviewed.",
        "--next-by",
        "agent",
        "--wake-on",
        "e2",
        "--revisit",
        "3d",
        "--reason",
        "Waits on the review.",
    ]);
    deferred.sql(
        "UPDATE entries SET deadline_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-3 hours')
          WHERE number = 3;",
    );
    record(
        "waiting with parked and deadlines",
        deferred.json(&["waiting"]),
    );
    // The line creates a follow-up, so its `follow_ups` holds an item.
    record(
        "log add",
        env.write(&[
            "log",
            "add",
            "Approved e1; will check CI",
            "--entry",
            "e1",
            "--follow-up",
            "Check CI",
            "--follow-up-next",
            "Read the CI run",
            "--follow-up-by",
            "agent",
            "--follow-up-workflow",
            "check",
            "--follow-up-status",
            "todo",
        ]),
    );
    record("log", env.json(&["log"]));
    record(
        "session resume",
        env.json(&["session", "resume", "s1", "--harness", "claude-code"]),
    );
    record(
        "session resume --harness",
        env.json(&["session", "resume", "s1", "--harness", "t3-code"]),
    );
    // After the resumes, so its pending instructions hold the start
    // instruction they made pending.
    record("session show", env.json(&["session", "show", "s1"]));
    record("session list", env.json(&["session", "list"]));
    record(
        "instructions",
        env.json(&["--session", "s1", "instructions"]),
    );
    record(
        "instructions add",
        env.json(&[
            "instructions",
            "add",
            "Chore.",
            "--layer",
            "global",
            "--cadence",
            "start",
        ]),
    );
    record(
        "instructions edit",
        env.json(&["instructions", "edit", "i3", "--cadence", "close"]),
    );
    record("instructions list", env.json(&["instructions", "list"]));
    record(
        "instructions remove",
        env.json(&["instructions", "remove", "i3", "--reason", "Done with it."]),
    );
    record(
        "instructions list --removed",
        env.json(&["instructions", "list", "--removed"]),
    );
    // The resumes made the start instruction pending again.
    env.ack_pending("s1");
    record("workflow list", env.json(&["workflow", "list"]));
    record("workflow show", env.json(&["workflow", "show", "work"]));
    record(
        "workflow status add",
        env.write(&[
            "workflow",
            "status",
            "add",
            "work",
            "review",
            "--group",
            "in_progress",
        ]),
    );
    record(
        "workflow move-entries",
        env.write(&[
            "workflow",
            "move-entries",
            "--from",
            "work:doing",
            "--to",
            "work:review",
            "--reason",
            "reshaping the workflow",
        ]),
    );
    record(
        "workflow status set",
        env.write(&[
            "workflow", "status", "set", "work", "review", "--group", "waiting",
        ]),
    );
    record(
        "workflow status merge",
        env.write(&[
            "workflow",
            "status",
            "merge",
            "work",
            "review",
            "--into",
            "doing",
            "--reason",
            "reshaping the workflow",
        ]),
    );
    env.ack_pending("s1");
    env.write(&[
        "workflow", "status", "add", "work", "parked", "--group", "waiting",
    ]);
    env.write(&[
        "workflow",
        "move-entries",
        "--from",
        "work:doing",
        "--to",
        "work:parked",
        "--reason",
        "reshaping the workflow",
    ]);
    env.ack_pending("s1");
    record(
        "workflow status remove",
        env.write(&[
            "workflow",
            "status",
            "remove",
            "work",
            "parked",
            "--move-to",
            "doing",
            "--reason",
            "reshaping the workflow",
        ]),
    );
    record(
        "workflow delete",
        env.write(&[
            "workflow",
            "delete",
            "check",
            "--move-to",
            "work:todo",
            "--reason",
            "reshaping the workflow",
        ]),
    );
    env.ack_pending("s1");
    record("link", env.json(&["link", "entry", "e1"]));
    record(
        "link --human-note",
        env.json(&["link", "entry", "e1", "--human-note"]),
    );
    record(
        "show entry",
        env.json(&["show", "orcnotes://repo/entry/e1"]),
    );
    record(
        "show human note",
        env.json(&["show", "orcnotes://repo/entry/e1/human-note"]),
    );
    record(
        "show session",
        env.json(&["show", "orcnotes://repo/session/s1"]),
    );
    record("show workspace", env.json(&["show", "orcnotes://repo"]));
    record(
        "show view",
        env.json(&["show", "orcnotes://repo/entries?all=true"]),
    );
    // e3 and f2 move to s2, so s2 writes to them from then on.
    let in_s2 = |args: &[&str]| {
        let mut all = vec!["--json", "--session", "s2"];
        all.extend_from_slice(args);
        env.run(&all).json()
    };
    record("entry move", {
        env.ok(&["session", "start", "s2", "--harness", "codex"]);
        env.ack_pending("s2");
        env.write(&[
            "entry",
            "move",
            "e3",
            "--to-session",
            "s2",
            "--reason",
            "s2 owns the question",
        ])
    });
    record(
        "fog move",
        env.write(&[
            "fog",
            "move",
            "f2",
            "--to-session",
            "s2",
            "--reason",
            "s2 owns it",
        ]),
    );
    record(
        "fog dismiss",
        in_s2(&["fog", "dismiss", "f2", "--reason", "answered"]),
    );
    record("fog history", env.json(&["fog", "history", "f2"]));
    // Only a finished entry can be deleted.
    in_s2(&["entry", "status", "e3", "answered"]);
    record(
        "entry delete",
        in_s2(&["entry", "delete", "e3", "--reason", "answered"]),
    );
    record(
        "entry restore",
        in_s2(&["entry", "restore", "e3", "--reason", "still needed"]),
    );
    // An entry in a status with a check-within rule, aged past it.
    in_s2(&[
        "workflow",
        "status",
        "set",
        "work",
        "todo",
        "--check-within",
        "1d",
    ]);
    let stale = in_s2(&[
        "entry",
        "add",
        "Stale",
        "--workflow",
        "work",
        "--status",
        "todo",
    ]);
    let stale_id = stale["data"]["entry"]["id"].as_str().unwrap().to_owned();
    let two_days_ago = orcnotes_core::clock::seconds_ago(2 * 86_400);
    env.sql(&format!(
        "UPDATE entries SET updated_at = '{two_days_ago}', checked_at = '{two_days_ago}' WHERE number = {}",
        &stale_id[1..]
    ));
    record(
        "entry list --overdue",
        env.json(&["entry", "list", "--overdue"]),
    );
    record(
        "entry touch",
        in_s2(&["entry", "touch", &stale_id, "--note", "still going"]),
    );
    record(
        "entry next",
        in_s2(&[
            "entry",
            "next",
            &stale_id,
            "--next-step",
            "Ship it.",
            "--next-by",
            "agent",
        ]),
    );
    record(
        "entry next (unchanged)",
        in_s2(&[
            "entry",
            "next",
            &stale_id,
            "--next-step",
            "Ship it.",
            "--next-by",
            "agent",
        ]),
    );
    // e3, finished and restored above, with another finished entry.
    in_s2(&[
        "entry",
        "status",
        &stale_id,
        "dropped",
        "--reason",
        "done with",
    ]);
    record(
        "entry delete (several)",
        in_s2(&["entry", "delete", "e3", &stale_id, "--reason", "answered"]),
    );
    record(
        "workspace set",
        in_s2(&["workspace", "set", "--idle-after", "3d"]),
    );
    record(
        "workspace set --drift-after",
        in_s2(&[
            "workspace",
            "set",
            "--drift-after",
            "5",
            "--user-said",
            "let entries drift for five lines",
        ]),
    );
    record(
        "workspace show (thresholds set)",
        env.json(&["workspace", "show"]),
    );
    // s3 records friction, so no earlier hold of s1 or s2 is in its way.
    env.ok(&["session", "start", "s3", "--harness", "claude-code"]);
    env.ack_pending("s3");
    let in_s3 = |args: &[&str]| {
        let mut all = vec!["--json", "--session", "s3"];
        all.extend_from_slice(args);
        env.run(&all).json()
    };
    let friction_add = [
        "friction",
        "add",
        "shell",
        "--key",
        "shell:quote",
        "--note",
        "quote broke",
    ];
    in_s3(&friction_add);
    in_s3(&friction_add);
    record("friction add", in_s3(&friction_add));
    record("friction list", env.json(&["friction", "list"]));
    record(
        "friction settle",
        in_s3(&[
            "friction",
            "settle",
            "shell:quote",
            "--outcome",
            "surfaced",
            "--note",
            "proposed a quoting helper",
        ]),
    );
    record(
        "friction show",
        env.json(&["friction", "show", "shell:quote"]),
    );
    record(
        "friction policy set",
        in_s3(&[
            "friction",
            "policy",
            "set",
            "shell",
            "fix",
            "--scope",
            "workspace",
            "--user-said",
            "fix shell friction",
        ]),
    );
    record("friction policy", env.json(&["friction", "policy"]));
    record(
        "friction policy clear",
        in_s3(&[
            "friction",
            "policy",
            "clear",
            "shell",
            "--scope",
            "workspace",
            "--user-said",
            "surface it again",
        ]),
    );
    record(
        "friction policy history",
        env.json(&["friction", "policy", "history"]),
    );
    record(
        "changes (friction)",
        env.json(&["--session", "s3", "changes", "--since", "1h"]),
    );
    record("checkpoint run", in_s3(&["checkpoint", "run"]));
    record(
        "checkpoint show",
        env.json(&["--session", "s3", "checkpoint", "show"]),
    );
    record(
        "checkpoint settle",
        in_s3(&["checkpoint", "settle", "c2.1", "--outcome", "none"]),
    );
    record(
        "checkpoint list",
        env.json(&["--session", "s3", "checkpoint", "list"]),
    );
    record(
        "changes (checkpoints)",
        env.json(&["--session", "s3", "changes", "--since", "1h"]),
    );
    record("retro", env.json(&["--session", "s3", "retro"]));
    let recorded = in_s3(&[
        "retro",
        "record",
        "--summary",
        "Settled the shell quoting.",
        "--instruction",
        "i1",
        "--issue",
        "https://github.com/o/r/issues/1",
    ]);
    assert_eq!(recorded["ok"], true, "{recorded}");
    record("retro record", recorded);
    record(
        "retro (after a retro)",
        env.json(&["--session", "s3", "retro"]),
    );
    record(
        "retro list",
        env.json(&["--session", "s3", "retro", "list"]),
    );
    record(
        "changes (retros)",
        env.json(&["--session", "s3", "changes", "--since", "1h"]),
    );
    // A finished entry of s3, reopened.
    let added = in_s3(&[
        "entry",
        "add",
        "Recheck",
        "--workflow",
        "work",
        "--status",
        "doing",
        "--next-step",
        "Check it.",
        "--next-by",
        "agent",
    ]);
    let recheck = added["data"]["entry"]["id"].as_str().unwrap().to_owned();
    in_s3(&["entry", "status", &recheck, "done"]);
    let reopened = in_s3(&[
        "entry",
        "reopen",
        &recheck,
        "--reason",
        "It failed after all.",
        "--next-step",
        "Fix it.",
        "--next-by",
        "agent",
    ]);
    assert_eq!(reopened["ok"], true, "{reopened}");
    record("entry reopen", reopened);
    // s1 has been idle past the rule.
    env.sql(&format!(
        "UPDATE sessions SET last_activity_at = '{}' WHERE name = 's1'",
        orcnotes_core::clock::seconds_ago(4 * 86_400)
    ));
    record(
        "session keep",
        env.json(&["session", "keep", "s1", "--reason", "parked for review"]),
    );
    record(
        "session check",
        env.json(&["--session", "s1", "session", "check", "--reload"]),
    );
    record(
        "workspace rename",
        env.json(&[
            "--session",
            "s1",
            "workspace",
            "rename",
            "contract-renamed",
            "--reason",
            "For the contract.",
        ]),
    );
    record("skills install", env.json(&["skills", "install"]));
    // The environment acknowledged this skill already; forget that, so
    // `skills ack` records it again.
    env.sql("DELETE FROM skill_acks");
    record("skills ack", env.json(&["skills", "ack"]));
    record("skills status", env.json(&["skills", "status"]));
    let service = support::sync_service::SyncService::start();
    let (_, token) = service.add_machine("mac");
    record(
        "sync connect",
        env.json(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]),
    );
    record(
        "machine add",
        env.json(&["machine", "add", "buildbox", "--reason", "The build box."]),
    );
    record(
        "harness add",
        env.json(&["harness", "add", "pi-agent", "--name", "Pi Agent"]),
    );
    record("harness list", env.json(&["harness", "list"]));
    if orcnotes_core::sync::SHARING {
        // A workspace another machine made, as replay leaves it, linked from a
        // checkout of its own.
        env.sql(
            "INSERT INTO workspaces (gid, name, created_at, received_at)
             VALUES ('0193b000-0000-7000-8000-000000000002', 'received', 't', 't')",
        );
        let checkout = env.root.path().join("checkout");
        std::fs::create_dir_all(checkout.join(".git")).unwrap();
        record(
            "workspace link",
            env.run_with(
                &checkout,
                &[
                    "--json",
                    "workspace",
                    "link",
                    "received",
                    "--reason",
                    "Shared",
                ],
                &[],
            )
            .json(),
        );
    }
    record("sync status", env.json(&["sync", "status"]));
    if !orcnotes_core::sync::SHARING {
        // A project of two other machines.
        use support::linked::{ORIGIN, linked_to, working};
        working(&service, "pc", Some(ORIGIN));
        let other = working(&service, "omarchy", Some(ORIGIN));
        let again = |args: &[&str]| other.json(args);
        linked_to(&other, "pc");
        record(
            "workspace link (already linked)",
            again(&["workspace", "link", "repo", "--reason", "Again."]),
        );
        record("workspace show (linked)", again(&["workspace", "show"]));
        record("entry list (linked)", again(&["entry", "list"]));
        let pcs = "orcnotes://pc@repo/entry/e1";
        let why = ["--reason", "The same work."];
        record(
            "entry merge",
            again(&[&["entry", "merge", pcs, "--into", "e1"], &why[..]].concat()),
        );
        record("entry list (merged)", again(&["entry", "list"]));
        record("entry show (kept)", again(&["entry", "show", "e1"]));
        record("entry show (merged)", again(&["entry", "show", pcs]));
        record(
            "entry unmerge",
            again(&[&["entry", "unmerge", pcs], &why[..]].concat()),
        );
        record(
            "entry adopt",
            other.write(&[&["entry", "adopt", pcs], &why[..]].concat()),
        );
        record(
            "workspace unlink",
            again(&["workspace", "unlink", "--reason", "Two projects."]),
        );
    }
    // A copy waiting to apply its machine's delete again, as one whose
    // write to this machine's own database failed holds it
    // (workspace-delete FR-011).
    let copy = orcnotes::copies::copy_dir(&env.data, "0193b000-0000-7000-8000-000000000009");
    std::fs::create_dir_all(&copy).unwrap();
    let retrying = orcnotes::copies::Retrying {
        machine: "0193b000-0000-7000-8000-000000000009".to_owned(),
        seq: 7,
        tries: 1,
        why: "the database refused".to_owned(),
    };
    orcnotes_core::Store::open(&copy)
        .unwrap()
        .connection()
        .execute(
            "INSERT INTO sync_state (key, value) VALUES ('copy_delete_retrying', ?1)",
            [serde_json::to_string(&retrying).unwrap()],
        )
        .unwrap();
    record(
        "sync status (a copy retrying a delete)",
        env.json(&["sync", "status"]),
    );
    std::fs::remove_dir_all(&copy).unwrap();
    record(
        "sync disconnect",
        env.json(&["sync", "disconnect", "--reason", "Done."]),
    );
    record("sync status (not connected)", env.json(&["sync", "status"]));
    rows
}

// Agents parse these JSON fields (ADR 0004, NFR-005). Each command's `data`
// shape is pinned exactly so an added, renamed, or removed field is reviewed
// as a contract change, not just updated here.
mod given_every_command {
    use super::*;

    #[test]
    fn then_each_commands_json_data_has_exactly_the_contract_fields() {
        let actual = shapes();
        let expected: Vec<(String, String)> = PINNED_SHAPES
            .iter()
            .filter(|(name, _)| match *name {
                "workspace link" => orcnotes_core::sync::SHARING,
                "workspace link (already linked)"
                | "workspace show (linked)"
                | "entry list (linked)"
                | "entry merge"
                | "entry list (merged)"
                | "entry show (kept)"
                | "entry show (merged)"
                | "entry unmerge"
                | "entry adopt"
                | "workspace unlink" => !orcnotes_core::sync::SHARING,
                _ => true,
            })
            .map(|(name, shape)| ((*name).to_owned(), (*shape).to_owned()))
            .collect();
        assert_eq!(actual, expected);
    }
}

mod given_the_envelopes {
    use super::*;

    // The envelope keys are the contract every agent parses first; `sync`
    // joined them with sync's phase 3 (sync-service FR-017), and `held_on`
    // with its phase 4 (FR-028).
    #[test]
    fn then_a_success_envelope_has_exactly_ok_data_instructions_friction_due_checkpoint_notices_session_data_moved_sync_and_held_on()
     {
        let env = Env::with_session();

        let envelope = env.json(&["session", "resume", "s1", "--harness", "claude-code"]);

        let mut keys: Vec<&String> = envelope.as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(
            keys,
            [
                "checkpoint",
                "data",
                "data_moved",
                "friction_due",
                "held_on",
                "instructions",
                "notices",
                "ok",
                "session",
                "sync"
            ]
        );
    }

    // A write's `sync` field is part of the envelope contract (sync-service
    // FR-017).
    #[test]
    fn then_a_writes_sync_field_has_exactly_state_seq_waiting_and_reason() {
        let env = Env::with_session();

        let envelope = env.json(&["machine", "add", "box", "--reason", "A build box."]);

        assert_eq!(
            shape(&envelope["sync"]),
            "{reason:_,seq:_,state:_,waiting:_}"
        );
    }

    // The error envelope's shape is the contract agents branch on.
    #[test]
    fn then_an_error_envelope_has_exactly_the_contract_fields() {
        let env = Env::with_session();

        let envelope = env.json(&["session", "resume", "missing", "--harness", "claude-code"]);

        assert_eq!(
            shape(&envelope),
            "{checkpoint:_,data_moved:_,error:{code:_,details:_,message:_},friction_due:[],instructions:[],notices:[],ok:_,session:_}"
        );
    }

    // A due instruction's fields are part of the envelope contract.
    #[test]
    fn then_a_due_instruction_has_exactly_id_layer_harness_cadence_text_scope_and_owner() {
        let env = Env::with_session();

        let envelope = env.json(&["session", "resume", "s1", "--harness", "claude-code"]);

        assert_eq!(
            shape(&envelope["instructions"][0]),
            "{cadence:_,harness:_,id:_,layer:_,owner:_,scope:{harness:_,layer:_,machine:_},text:_}"
        );
    }
}

mod given_a_new_session_with_no_checkpoint {
    use super::*;

    // `checkpoint` is part of the envelope contract beside `instructions` and
    // `friction_due` (ADR 0004): agents settle each item it names.
    #[test]
    fn when_its_first_write_opens_a_checkpoint_then_the_envelopes_checkpoint_has_exactly_the_contract_fields()
     {
        let mut env = Env::new();
        env.settle_first_checkpoints = false;
        env.ok(&["init"]);
        env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
        env.ack_pending("s1");

        let envelope = env.write(&["log", "add", "First line."]);

        assert_eq!(
            shape(&envelope["checkpoint"]),
            "{id:_,items:[{alternatives:[_],id:_,kind:_,settle:_,subject:_,text:_}],opened_reason:_}"
        );
    }
}

mod given_a_friction_key_recorded_twice_in_s1 {
    use super::*;

    // `friction_due` is part of the envelope contract beside `instructions`
    // (ADR 0004): agents settle each key it names.
    #[test]
    fn when_a_third_occurrence_makes_it_due_then_the_due_key_has_exactly_the_contract_fields() {
        let env = Env::with_session();
        let add = [
            "friction",
            "add",
            "shell",
            "--key",
            "shell:quote",
            "--note",
            "quote broke",
        ];
        env.write(&add);
        env.write(&add);

        let envelope = env.write(&add);

        assert_eq!(
            shape(&envelope["friction_due"][0]),
            "{count:_,key:_,kind:_,notes:[_],policy:{mode:_,source:_},settle:_,threshold:_}"
        );
    }
}

/// Session s1 with three keys and friction after lowered from 3 to 2:
/// `shell:b` recorded twice before the change, `shell:a` once after it, and
/// `shell:c` twice after it, which makes it pending.
mod given_a_friction_key_in_each_state {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        let add = |key: &str| env.write(&["friction", "add", "shell", "--key", key]);
        add("shell:b");
        add("shell:b");
        env.write(&[
            "workspace",
            "set",
            "--friction-after",
            "2",
            "--user-said",
            "bring friction back after two",
        ]);
        add("shell:a");
        add("shell:c");
        add("shell:c");
        env
    }

    // Agents branch on a key's `state` (ADR 0010), so its values are
    // pinned exactly; `contract_state` fails to compile on a new state, so
    // the addition is reviewed.
    #[test]
    fn then_friction_list_gives_their_states_as_the_contract_names() {
        let env = setup();

        let listed = env.json(&["friction", "list"]);

        let states: Vec<&str> = listed["data"]["keys"]
            .as_array()
            .unwrap()
            .iter()
            .map(|key| key["state"].as_str().unwrap())
            .collect();
        let expected = [
            KeyState::BelowThreshold,
            KeyState::ThresholdReached,
            KeyState::Pending,
        ]
        .map(contract_state);
        assert_eq!(states, expected);
    }
}

/// Session s1 holding e1 and e2 in `work`/`doing`, each named by three log
/// lines since its next step changed, so each is drifting.
mod given_two_drifting_entries {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        for title in ["ship", "test"] {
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
        for n in 1..=3 {
            let text = format!("Line {n}.");
            env.write(&["log", "add", &text, "--entry", "e1", "--entry", "e2"]);
        }
        env
    }

    // Agents read the entry, its next step, its count and threshold, and the
    // lines that counted from `ENTRY_DRIFTING` (FR-015, ADR 0010), so the
    // details' shape is pinned exactly for one entry and for several.
    #[test]
    fn when_one_is_touched_then_the_refusals_details_have_exactly_the_contract_fields() {
        let env = setup();

        let envelope = env.json(&["--session", "s1", "entry", "touch", "e1", "--note", "going"]);

        assert_eq!(
            shape(&envelope["error"]["details"]),
            "{drift_count:_,entry:_,lines:[{row:_,text:_,written_at:_}],next_by:_,next_step:_,owners:[_],session:_,threshold:_,title:_}"
        );
    }

    #[test]
    fn when_a_log_line_names_both_then_the_refusals_details_have_exactly_the_contract_fields() {
        let env = setup();

        let envelope = env.json(&[
            "--session",
            "s1",
            "log",
            "add",
            "Both.",
            "--entry",
            "e1",
            "--entry",
            "e2",
        ]);

        assert_eq!(
            shape(&envelope["error"]["details"]),
            "{entries:[{drift_count:_,id:_,lines:[{row:_,text:_,written_at:_}],next_by:_,next_step:_,session:_,threshold:_,title:_}],owners:[_]}"
        );
    }
}

/// Session s1 holding e1 and e2 in `work`/`doing`, each with its next step
/// cleared, as data from before schema version 5 leaves it.
mod given_two_entries_with_no_next_step {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        for title in ["ship", "test"] {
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
        env.sql("UPDATE entries SET next_step = NULL, next_by = NULL");
        env
    }

    // Agents read the entry or entries, and who can take a next step, from
    // `NEXT_STEP_REQUIRED` as they do from `ENTRY_DRIFTING` (FR-012, ADR
    // 0010), so the details' shape is pinned exactly for one entry and for
    // several.
    #[test]
    fn when_one_is_edited_then_the_refusals_details_have_exactly_the_contract_fields() {
        let env = setup();

        let envelope = env.json(&[
            "--session",
            "s1",
            "entry",
            "edit",
            "e1",
            "--title",
            "Ship it",
        ]);

        assert_eq!(
            shape(&envelope["error"]["details"]),
            "{entry:_,owners:[_],session:_,title:_}"
        );
    }

    #[test]
    fn when_a_log_line_names_both_then_the_refusals_details_have_exactly_the_contract_fields() {
        let env = setup();

        let envelope = env.json(&[
            "--session",
            "s1",
            "log",
            "add",
            "Both.",
            "--entry",
            "e1",
            "--entry",
            "e2",
        ]);

        assert_eq!(
            shape(&envelope["error"]["details"]),
            "{entries:[{id:_,session:_,title:_}],owners:[_]}"
        );
    }
}

/// Session s1 with an open checkpoint, c2 from `checkpoint run`, and the
/// friction key `shell:quote` pending, recorded three times after it
/// opened.
mod given_an_open_checkpoint_and_a_pending_friction_key {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.write(&["checkpoint", "run"]);
        for _ in 0..3 {
            env.write(&[
                "friction",
                "add",
                "shell",
                "--key",
                "shell:quote",
                "--note",
                "quote broke",
            ]);
        }
        env
    }

    // The resume summary is where an agent finds what holds its writes after
    // compaction (FR-038, FR-051), so the shapes of its open checkpoint and
    // pending friction are pinned exactly, not only when they're empty.
    mod when_the_session_is_shown {
        use super::*;

        fn act() -> Value {
            let env = setup();
            env.json(&["session", "show", "s1"])
        }

        #[test]
        fn then_its_checkpoint_has_exactly_the_contract_fields() {
            assert_eq!(
                shape(&act()["data"]["checkpoint"]),
                "{id:_,items:[{alternatives:[_],id:_,kind:_,note:_,outcome:_,settle:_,settled_at:_,settled_by:_,state:_,subject:_,text:_}],opened_at:_,opened_reason:_,session:_,settled_at:_}"
            );
        }

        #[test]
        fn then_its_pending_friction_has_exactly_the_contract_fields() {
            assert_eq!(
                shape(&act()["data"]["pending_friction"][0]),
                "{count:_,key:_,kind:_,notes:[_],policy:{mode:_,source:_},settle:_,threshold:_}"
            );
        }
    }

    // Agents settle a hold from its refusal's details (the actionable-refusals
    // pattern), so each new refusal's details are pinned exactly.
    #[test]
    fn when_a_log_line_is_written_then_the_friction_pending_details_have_exactly_the_contract_fields()
     {
        let env = setup();

        let envelope = env.json(&["--session", "s1", "log", "add", "A line."]);

        assert_eq!(
            shape(&envelope["error"]["details"]),
            "{friction:[{count:_,key:_,kind:_,notes:[_],policy:{mode:_,source:_},settle:_,threshold:_}],repeated:_}"
        );
    }

    #[test]
    fn when_it_is_settled_as_filed_then_the_outcome_not_allowed_details_have_exactly_the_contract_fields()
     {
        let env = setup();

        let envelope = env.json(&[
            "--session",
            "s1",
            "friction",
            "settle",
            "shell:quote",
            "--outcome",
            "filed",
            "--link",
            "#40",
        ]);

        assert_eq!(
            shape(&envelope["error"]["details"]),
            "{allowed:[_],dismiss:_,key:_,kind:_,outcome:_,policy:{mode:_,source:_},settle:_}"
        );
    }

    #[test]
    fn when_a_log_line_is_written_after_settling_the_key_then_the_checkpoint_pending_details_have_exactly_the_contract_fields()
     {
        let env = setup();
        env.write(&[
            "friction",
            "settle",
            "shell:quote",
            "--outcome",
            "dismissed",
            "--reason",
            "rare",
        ]);

        let envelope = env.json(&["--session", "s1", "log", "add", "A line."]);

        assert_eq!(
            shape(&envelope["error"]["details"]),
            "{checkpoint:_,items:[{alternatives:[_],id:_,kind:_,settle:_,subject:_,text:_}],repeated:_,session:_}"
        );
    }
}

mod given_the_tracking_health_refusals {
    use super::*;

    // Each new refusal's details are pinned exactly, as agents read them.
    #[test]
    fn when_an_entry_moves_into_doing_without_a_next_step_then_the_details_have_exactly_the_contract_fields()
     {
        let mut env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "Ship",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        env.fill_next_steps = false;

        let envelope = env.json(&["--session", "s1", "entry", "status", "e1", "doing"]);

        assert_eq!(
            shape(&envelope["error"]["details"]),
            "{entry:_,owners:[_],session:_,status:_,title:_}"
        );
    }

    #[test]
    fn when_a_settled_item_is_settled_again_then_the_details_have_exactly_the_contract_fields() {
        let env = Env::with_session();

        let envelope = env.json(&[
            "--session",
            "s1",
            "checkpoint",
            "settle",
            "c1.1",
            "--outcome",
            "none",
        ]);

        assert_eq!(
            shape(&envelope["error"]["details"]),
            "{items:[{id:_,kind:_,outcome:_,outcomes:[_],state:_}]}"
        );
    }

    #[test]
    fn when_a_key_below_its_threshold_is_settled_then_the_details_have_exactly_the_contract_fields()
    {
        let env = Env::with_session();
        env.write(&["friction", "add", "shell", "--key", "shell:quote"]);

        let envelope = env.json(&[
            "--session",
            "s1",
            "friction",
            "settle",
            "shell:quote",
            "--outcome",
            "dismissed",
            "--reason",
            "rare",
        ]);

        assert_eq!(
            shape(&envelope["error"]["details"]),
            "{count:_,key:_,kind:_,threshold:_}"
        );
    }

    #[test]
    fn when_an_unknown_kind_is_recorded_then_the_details_have_exactly_the_contract_fields() {
        let env = Env::with_session();

        let envelope = env.json(&[
            "--session",
            "s1",
            "friction",
            "add",
            "teleport",
            "--key",
            "x",
        ]);

        assert_eq!(shape(&envelope["error"]["details"]), "{kind:_,kinds:[_]}");
    }

    #[test]
    fn when_two_instructions_are_acknowledged_and_one_isnt_pending_then_the_details_have_exactly_the_contract_fields()
     {
        let env = Env::new();
        env.ok(&["init"]);
        env.ok(&["session", "start", "s1", "--harness", "claude-code"]);

        let envelope = env.json(&["--session", "s1", "instructions", "ack", "i1", "i2"]);

        assert_eq!(shape(&envelope["error"]["details"]), "{not_pending:[_]}");
    }
}

/// Two deleted sessions named `a1`, which only a database from before
/// `session start` refused a deleted session's name can hold.
// The settle commands that create something return it, and agents read
// its ID from there, so the shape of what each returns is pinned exactly.
mod given_the_tracking_health_settlements {
    use super::*;

    #[test]
    fn when_a_log_line_item_is_settled_with_a_follow_up_then_each_follow_up_has_exactly_the_contract_fields()
     {
        let env = Env::with_session();
        env.write(&["log", "add", "Will check CI later."]);
        env.write(&["checkpoint", "run"]);

        let settled = env.write(&[
            "checkpoint",
            "settle",
            "c2.1",
            "--outcome",
            "follow-up",
            "--follow-up",
            "Check CI",
            "--follow-up-next",
            "Read the CI run",
            "--follow-up-by",
            "agent",
            "--follow-up-workflow",
            "check",
            "--follow-up-status",
            "todo",
        ]);

        assert_eq!(
            shape(&settled["data"]["follow_ups"][0]),
            "{blocked_by:[],body:_,checklist:[],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}"
        );
    }

    #[test]
    fn when_a_key_is_settled_with_an_instruction_then_the_instruction_has_exactly_the_contract_fields()
     {
        let env = Env::with_session();
        env.ok(&[
            "friction",
            "policy",
            "set",
            "all",
            "instruct",
            "--scope",
            "global",
            "--user-said",
            "make yourself an instruction",
        ]);
        for _ in 0..3 {
            env.write(&["friction", "add", "shell", "--key", "shell:quote"]);
        }

        let settled = env.write(&[
            "friction",
            "settle",
            "shell:quote",
            "--outcome",
            "instruction",
            "--add-instruction",
            "Quote log text with single quotes",
            "--layer",
            "global",
            "--cadence",
            "start",
        ]);

        assert_eq!(
            shape(&settled["data"]["instruction"]),
            "{cadence:_,harness:_,id:_,layer:_,owner:_,scope:{harness:_,layer:_,machine:_},text:_}"
        );
    }
}

/// A baseline workspace with the session s1 just started, so its start
/// instruction i1 is pending, and the global `every:1` instruction i3.
mod given_a_pending_start_instruction_and_an_every_write_instruction {
    use super::*;

    fn setup() -> Env {
        let env = Env::new();
        env.ok(&["init"]);
        env.ok(&[
            "instructions",
            "add",
            "Say where you are.",
            "--layer",
            "global",
            "--cadence",
            "every:1",
        ]);
        env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
        env
    }

    // Agents and the app read what a `--for` write did from its
    // acknowledgement's evidence (FR-052, ADR 0010), so the evidence of
    // each friction write is pinned exactly.
    #[test]
    fn when_friction_is_recorded_for_i1_then_the_evidence_has_exactly_the_contract_fields() {
        let env = setup();
        env.ok(&[
            "--session",
            "s1",
            "friction",
            "add",
            "shell",
            "--key",
            "shell:quote",
            "--for",
            "i1",
        ]);

        assert_eq!(
            shape(&latest_evidence(&env)),
            "{command:_,friction:[{key:_,occurrence:_}]}"
        );
    }

    #[test]
    fn when_a_policy_is_set_for_i1_and_cleared_for_i3_then_each_evidence_has_exactly_the_contract_fields()
     {
        let env = setup();
        env.ok(&[
            "--session",
            "s1",
            "friction",
            "policy",
            "set",
            "shell",
            "fix",
            "--scope",
            "workspace",
            "--user-said",
            "fix shell friction",
            "--for",
            "i1",
        ]);
        let set = shape(&latest_evidence(&env));
        env.ok(&[
            "--session",
            "s1",
            "friction",
            "policy",
            "clear",
            "shell",
            "--scope",
            "workspace",
            "--user-said",
            "surface it again",
            "--for",
            "i3",
        ]);
        let cleared = shape(&latest_evidence(&env));

        let expected = "{command:_,friction_policies:[{kind:_,mode:_,scope:_}]}";
        assert_eq!((set.as_str(), cleared.as_str()), (expected, expected));
    }

    /// The evidence of the latest acknowledgement, from the database, since
    /// no command prints it.
    fn latest_evidence(env: &Env) -> Value {
        let conn = rusqlite::Connection::open(env.data.join("orcnotes.db")).unwrap();
        let evidence: String = conn
            .query_row(
                "SELECT evidence FROM instruction_acks WHERE evidence IS NOT NULL ORDER BY id DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        serde_json::from_str(&evidence).unwrap()
    }
}

mod given_two_deleted_sessions_sharing_a_name {
    use super::*;

    // Agents branch on `details.deleted` and pick a session to restore from
    // `details.deleted_sessions` (issue #36), so the details' shape is pinned
    // exactly: `deleted` stays a scalar whether or not the name is shared.
    #[test]
    fn when_a_session_starts_under_the_name_then_the_refusals_details_have_exactly_the_contract_fields()
     {
        let env = Env::new();
        env.ok(&["init"]);
        env.ok(&["session", "start", "a1", "--harness", "codex"]);
        env.ok(&["session", "start", "b1", "--harness", "claude-code"]);
        env.sql(
            "UPDATE sessions SET closed_at = '2026-01-01T00:00:00.000Z', deleted_at = '2026-01-01T00:00:00.000Z' WHERE name = 'a1';
             UPDATE sessions SET name = 'a1', closed_at = '2026-02-01T00:00:00.000Z', deleted_at = '2026-02-01T00:00:00.000Z' WHERE name = 'b1';",
        );

        let envelope = env.json(&["session", "start", "a1", "--harness", "codex"]);

        assert_eq!(
            shape(&envelope["error"]["details"]),
            "{deleted:_,deleted_sessions:[{deleted_at:_,entry_count:_,session:_}],session:_}"
        );
    }
}

/// Two deleted sessions named `t` that were deleted in the same millisecond.
mod given_two_deleted_sessions_sharing_a_deletion_time {
    use super::*;

    // An agent can't pick between tied sessions by time, so it reports
    // `details.tied_sessions` to the user (PR #39); the shape is pinned
    // exactly.
    #[test]
    fn when_one_is_restored_by_that_time_then_the_refusals_details_have_exactly_the_contract_fields()
     {
        let env = Env::new();
        env.ok(&["init"]);
        env.ok(&["session", "start", "t", "--harness", "codex"]);
        env.ok(&["session", "start", "u", "--harness", "claude-code"]);
        env.sql(
            "UPDATE sessions SET name = 't', closed_at = '2026-01-01T00:00:00.000Z', deleted_at = '2026-01-01T00:00:00.000Z' WHERE name IN ('t', 'u');",
        );

        let envelope = env.json(&[
            "session",
            "restore",
            "t",
            "--deleted-at",
            "2026-01-01T00:00:00.000Z",
            "--reason",
            "back",
        ]);

        assert_eq!(
            shape(&envelope["error"]["details"]),
            "{deleted_at:_,session:_,tied_sessions:[{created_at:_,deleted_at:_,entry_count:_,harness:_,session:_}]}"
        );
    }
}

mod given_an_entry {
    use super::*;

    // A person asks for a human note through this reference, and the desktop
    // app opens it (FR-043, FR-049), so its form is pinned exactly.
    #[test]
    fn when_its_human_note_link_is_built_then_it_has_the_contract_reference_form() {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "Ship",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);

        let envelope = env.json(&["link", "entry", "e1", "--human-note"]);

        assert_eq!(
            envelope["data"]["reference"],
            "orcnotes://repo/entry/e1/human-note"
        );
    }
}

mod given_the_error_codes {
    use super::*;

    // Agents branch on error codes (ADR 0004). The list is pinned exactly so a
    // new code is reviewed and recorded in the ADR. The codes from
    // NOT_INSTALLED_CLI to STALE_SESSIONS are the reviewed set the strict-CLI
    // track adds for issue #26 (ADR 0004's 2026-11-29 note), with the
    // tracking-health codes from NEXT_STEP_REQUIRED to FRICTION_KIND_UNKNOWN
    // (ADR 0010, spec FR-005) inside that range, and the rename track's codes
    // from ENV_VAR_RENAMED to REFERENCE_SCHEME_RENAMED (ADR 0012), and the
    // release track's UPDATES_OFF and NOT_BUNDLED_CLI, and the Linux release
    // track's UPDATES_FROM_PACKAGE_MANAGER (ADR 0004's 2026-11-30 notes),
    // and the sync-service track's SYNC_ codes (ADR 0004's 2026-12-01 note),
    // and the workspace-delete track's six codes from HUMAN_ONLY to
    // SYNC_DELETE_UNSENT (ADR 0004's 2026-12-03 note), and the sync-service
    // track's SYNC_LINKED_UNSENT after it (ADR 0004's 2026-12-15 note), and
    // its MACHINE_UPDATE_REQUIRED after that (ADR 0004's 2026-12-16 note).
    #[test]
    fn then_they_are_exactly_the_contract_codes() {
        let codes: Vec<&str> = ErrorCode::ALL.iter().map(|code| code.as_str()).collect();
        assert_eq!(
            codes,
            [
                "USAGE",
                "NOT_IN_WORKSPACE",
                "WORKSPACE_NOT_FOUND",
                "WORKSPACE_NOT_INITIALISED",
                "WORKSPACE_EXISTS",
                "INVALID_NAME",
                "SESSION_REQUIRED",
                "SESSION_NOT_FOUND",
                "SESSION_EXISTS",
                "SESSION_CLOSED",
                "SESSION_OPEN",
                "SESSION_NOT_EMPTY",
                "WORKFLOW_NOT_FOUND",
                "WORKFLOW_EXISTS",
                "STATUS_NOT_FOUND",
                "STATUS_EXISTS",
                "TRANSITION_NOT_ALLOWED",
                "TRANSITION_EXISTS",
                "TRANSITION_NOT_FOUND",
                "ENTRY_NOT_FOUND",
                "ENTRY_DELETED",
                "ENTRY_NOT_DELETED",
                "ENTRY_HOLDS_FOG",
                "VERSION_NOT_FOUND",
                "LINK_SELF",
                "LINK_LOOP",
                "LINK_EXISTS",
                "LINK_NOT_FOUND",
                "FOG_NOT_FOUND",
                "INSTRUCTION_NOT_FOUND",
                "NOT_INSTALLED_CLI",
                "ENV_VAR_RENAMED",
                "DATA_MOVE_FAILED",
                "DATA_FOLDERS_CONFLICT",
                "LEGACY_INSTALL_FOUND",
                "REFERENCE_SCHEME_RENAMED",
                "SKILL_MISSING",
                "SKILL_REFRESH_FAILED",
                "SKILL_NEWER_THAN_CLI",
                "SKILL_PROJECT_COPY_OUTDATED",
                "SKILL_ACK_REQUIRED",
                "HARNESS_UNKNOWN",
                "NOT_IN_ACTING_SESSION",
                "WORKSPACE_MISMATCH",
                "GIT_LAYOUT_INVALID",
                "WORKSPACE_NAME_TAKEN",
                "INSTRUCTIONS_PENDING",
                "INSTRUCTION_NOT_PENDING",
                "NEXT_STEP_REQUIRED",
                "ENTRY_DRIFTING",
                "CHECKPOINT_PENDING",
                "CHECKPOINT_ITEM_NOT_PENDING",
                "FRICTION_PENDING",
                "FRICTION_NOT_PENDING",
                "FRICTION_OUTCOME_NOT_ALLOWED",
                "FRICTION_KIND_UNKNOWN",
                "ENTRY_BLOCKED",
                "ENTRY_HAS_UNFINISHED_CHILDREN",
                "STATUS_DONE_NOT_ALLOWED",
                "ENTRY_UNFINISHED",
                "ENTRY_HAS_CHILDREN",
                "ENTRY_HAS_DEPENDENTS",
                "REASON_REQUIRED",
                "HUMAN_NOTE_REQUIRED",
                "HUMAN_NOTE_INVALID",
                "NO_CHANGE",
                "REGROUP_CHANGES_DONE",
                "NO_PATH_TO_DONE",
                "ENTRIES_OVERDUE",
                "UPDATES_OFF",
                "NOT_BUNDLED_CLI",
                "UPDATES_FROM_PACKAGE_MANAGER",
                "SYNC_URL_NOT_HTTPS",
                "SYNC_TOKEN_INVALID",
                "SYNC_SERVICE_UNREACHABLE",
                "SYNC_ALREADY_CONNECTED",
                "SYNC_MACHINE_REMOVED",
                "SYNC_SHARE_UNCONFIRMED",
                "SYNC_NOT_CONNECTED",
                "SYNC_OPERATION_REFUSED",
                "WORKSPACE_NOT_LINKED",
                "WORKSPACE_LINKED",
                "WORKSPACE_AMBIGUOUS",
                "SYNC_COPY_STOPPED",
                "SYNC_CONFLICT_PENDING",
                "SYNC_CONFLICT_NOT_FOUND",
                "SYNC_WORKSPACE_STOPPED",
                "WORKSPACE_SHARED_FIRST",
                "SYNC_UPDATE_REQUIRED",
                "MACHINE_UNKNOWN",
                "INSTRUCTION_RENUMBERED",
                "INSTRUCTION_ON_OTHER_MACHINE",
                "REFERENCE_AMBIGUOUS",
                "CHECKLIST_OPEN",
                "CHECKLIST_ITEM_NOT_FOUND",
                "CHECKLIST_ITEM_NOT_OPEN",
                "REOPEN_NOT_ALLOWED",
                "HUMAN_STEP_NEEDS_HUMAN_STATUS",
                "CONTEXT_CHECK",
                "WORKSPACE_RENAMED",
                "WORKSPACE_ON_OTHER_MACHINE",
                "SESSION_ON_OTHER_MACHINE",
                "ENTRY_ON_OTHER_MACHINE",
                "HUMAN_ONLY",
                "DELETE_NOT_CONFIRMED",
                "WORKSPACE_DELETED",
                "WORKSPACE_COPY_SOURCE",
                "SYNC_DELETE_UNSENT",
                "SYNC_LINKED_UNSENT",
                "MACHINE_UPDATE_REQUIRED",
                "HARNESS_REQUIRED",
                "HARNESS_EXISTS",
                "WAKE_ON_FINISHED",
                "ENTRIES_NOT_DELETABLE",
                "FINISHED_ENTRIES_PENDING",
                "STALE_SESSIONS",
                "INVALID_INPUT",
                "INVALID_REFERENCE",
                "DATABASE_BUSY",
                "DATABASE_TOO_NEW",
                "STORAGE",
                "IO",
            ]
        );
    }
}

const PINNED_SHAPES: &[(&str, &str)] = &[
    (
        "init",
        "{workspace:{created_at:_,idle_after:_,last_activity_at:_,name:_,repo_root:_}}",
    ),
    (
        "session start",
        "{session:{closed_at:_,created_at:_,fog_count:_,harness:_,last_activity_at:_,machine:_,name:_,state:_,unfinished_count:_,write_count:_}}",
    ),
    (
        "instructions pending",
        "{pending_instructions:[{cadence:_,due_at:_,harness:_,id:_,layer:_,moment:_,owner:_,scope:{harness:_,layer:_,machine:_},text:_,write_count:_}]}",
    ),
    (
        "instructions ack",
        "{acknowledgement:{acked_at:_,due_at:_,instruction:{cadence:_,harness:_,id:_,layer:_,owner:_,scope:{harness:_,layer:_,machine:_},text:_},moment:_,note:_,session:_},acknowledgements:[{acked_at:_,due_at:_,instruction:{cadence:_,harness:_,id:_,layer:_,owner:_,scope:{harness:_,layer:_,machine:_},text:_},moment:_,note:_,session:_}],pending_instructions:[]}",
    ),
    (
        "workspace list",
        "{workspaces:[{created_at:_,former_names:[],idle_after:_,last_activity_at:_,location:{kind:_,path:_},name:_,repo_root:_}]}",
    ),
    (
        "workspace show",
        "{idle_after:{default:_,value:_},linked:_,renames:[],settings:{checkpoint_every:{default:_,last_change:_,value:_},checkpoint_min_interval_secs:{default:_,last_change:_,value:_},context_check_after_secs:{default:_,last_change:_,value:_},context_check_every:{default:_,last_change:_,value:_},deadline_warning_secs:{default:_,last_change:_,value:_},drift_after:{default:_,last_change:_,value:_},friction_after:{default:_,last_change:_,value:_}},workspace:{created_at:_,idle_after:_,last_activity_at:_,name:_,repo_root:_}}",
    ),
    (
        "entry add",
        "{entry:{blocked_by:[],body:_,checklist:[],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}}",
    ),
    (
        "entry add child",
        "{entry:{blocked_by:[],body:_,checklist:[],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}}",
    ),
    (
        "entry edit",
        "{changed:_,entry:{blocked_by:[],body:_,checklist:[],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}}",
    ),
    (
        "entry status",
        "{changed:_,entry:{blocked_by:[],body:_,checklist:[],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}}",
    ),
    (
        "entry transitions",
        "{allowed:[_],entry:_,requires_reason:[_],status:_}",
    ),
    (
        "entry workflow",
        "{changed:_,entry:{blocked_by:[],body:_,checklist:[],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}}",
    ),
    (
        "entry show",
        "{deleted_links:[],entry:{blocked_by:[],body:_,checklist:[],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_},fog:[]}",
    ),
    (
        "entry show --version",
        "{version:{changed:[_],entry:_,final:_,has_human_note:_,human_note_unchanged:_,reason:_,session:_,snapshot:{blocked_by:[],body:_,checklist:[],deadline_at:_,deleted:_,needs_human:_,next_by:_,next_step:_,parent:_,park_reason:_,related_to:[],revisit_at:_,session:_,status:_,status_group:_,title:_,wake_on:_,workflow:_},version:_,written_at:_,written_on:_}}",
    ),
    (
        "entry list",
        "{entries:[{checklist:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,revisit_at:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}],fog:[]}",
    ),
    (
        "entry history",
        "{entry:_,versions:[{changed:[_],final:_,has_human_note:_,human_note_unchanged:_,reason:_,session:_,version:_,written_at:_,written_on:_}]}",
    ),
    (
        "entry diff",
        "{diff:{body_diff:_,entry:_,fields:[{after:_,before:_,field:_}],from:_,has_human_note:_,human_note_changed:_,reasons:[{reason:_,version:_}],to:_}}",
    ),
    (
        "entry human-note set",
        "{changed:_,entry:{blocked_by:[],body:_,checklist:[],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}}",
    ),
    ("entry human-note", "{entry:_,human_note:_,version:_}"),
    (
        "entry checklist add",
        "{entry:{blocked_by:[],body:_,checklist:[{added_at:_,evidence:_,number:_,reason:_,settled_at:_,state:_,text:_}],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}}",
    ),
    (
        "entry checklist tick",
        "{entry:{blocked_by:[],body:_,checklist:[{added_at:_,evidence:_,number:_,reason:_,settled_at:_,state:_,text:_}],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}}",
    ),
    (
        "entry checklist waive",
        "{entry:{blocked_by:[],body:_,checklist:[{added_at:_,evidence:_,number:_,reason:_,settled_at:_,state:_,text:_}],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}}",
    ),
    (
        "entry deadline set",
        "{entry:{blocked_by:[],body:_,checklist:[{added_at:_,evidence:_,number:_,reason:_,settled_at:_,state:_,text:_}],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}}",
    ),
    (
        "entry deadline clear",
        "{entry:{blocked_by:[],body:_,checklist:[{added_at:_,evidence:_,number:_,reason:_,settled_at:_,state:_,text:_}],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}}",
    ),
    (
        "entry link",
        "{entry:{blocked_by:[],body:_,checklist:[],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[_],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}}",
    ),
    (
        "entry unlink",
        "{entry:{blocked_by:[],body:_,checklist:[],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}}",
    ),
    (
        "fog add",
        "{fog_item:{created_at:_,entry:_,id:_,reason:_,resolution:_,session:_,title:_,updated_at:_}}",
    ),
    (
        "fog list",
        "{fog:[{created_at:_,entry:_,id:_,reason:_,resolution:_,session:_,title:_,updated_at:_}]}",
    ),
    (
        "fog edit",
        "{changed:_,fog_item:{created_at:_,entry:_,id:_,reason:_,resolution:_,session:_,title:_,updated_at:_}}",
    ),
    (
        "fog edit (unchanged)",
        "{changed:_,fog_item:{created_at:_,entry:_,id:_,reason:_,resolution:_,session:_,title:_,updated_at:_}}",
    ),
    (
        "fog promote",
        "{entry:{blocked_by:[],body:_,checklist:[],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}}",
    ),
    (
        "fog add top level",
        "{fog_item:{created_at:_,entry:_,id:_,reason:_,resolution:_,session:_,title:_,updated_at:_}}",
    ),
    (
        "entry list with fog",
        "{entries:[{checklist:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,revisit_at:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}],fog:[{created_at:_,entry:_,id:_,reason:_,resolution:_,session:_,title:_,updated_at:_}]}",
    ),
    (
        "map",
        "{entry:_,scope:_,sessions:[{entries:[{blocked_by:[],children:[{blocked_by:[],children:[],drifting:_,fog:[],has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,rollup:_,session:_,status:_,status_group:_,title:_}],drifting:_,fog:[],has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,rollup:{done:_,open_fog:_,total:_,waiting_on_human:_},session:_,status:_,status_group:_,title:_}],fog:[{entry:_,id:_,reason:_,resolution:_,title:_}],session:_}]}",
    ),
    (
        "map --entry",
        "{entry:{blocked_by:[],children:[{blocked_by:[],children:[],drifting:_,fog:[],has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,rollup:_,session:_,status:_,status_group:_,title:_}],drifting:_,fog:[],has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,rollup:{done:_,open_fog:_,total:_,waiting_on_human:_},session:_,status:_,status_group:_,title:_},scope:_,sessions:[]}",
    ),
    (
        "changes",
        "{changes:[{changed:[_],deleted:_,drifting:_,final:_,has_human_note:_,id:_,next_by:_,next_step:_,next_step_changed_at:_,reasons:[{reason:_,version:_}],session:_,status:_,title:_,version:_,written_at:_}],checkpoints:{opened:[{id:_,items:_,opened_at:_,opened_reason:_,pending:_,session:_,settled_at:_}],settled:[{alternatives:[],id:_,kind:_,note:_,outcome:_,session:_,settle:_,settled_at:_,settled_by:_,state:_,subject:_,text:_}]},fog_events:[{at:_,details:{entry:_,session:_,title:_},fog:_,kind:_,reason:_,session:_,title:_}],friction:{occurrences:[],policy_events:[],settlements:[]},retros:[],session_events:[{acting_session:_,at:_,details:_,kind:_,reason:_,session:_}],since:_,workspace_renames:[]}",
    ),
    (
        "waiting",
        "{deadlines:[],parked:[],waiting_on_human:[{deadline_at:_,deadline_state:_,entry:_,has_human_note:_,need:_,owner:{harness:_,machine:_,session:_},session:_,status:_,title:_,waiting_secs:_,waiting_since:_}]}",
    ),
    (
        "waiting with parked and deadlines",
        "{deadlines:[{deadline_at:_,deadline_state:_,entry:_,next_by:_,next_step:_,owner:{harness:_,machine:_,session:_},session:_,title:_}],parked:[{deadline_at:_,deadline_state:_,entry:_,next_by:_,next_step:_,owner:{harness:_,machine:_,session:_},park_reason:_,parked_since:_,revisit_at:_,session:_,title:_,wake_on:{entry:_,finished:_,title:_}}],waiting_on_human:[]}",
    ),
    (
        "log add",
        "{log_line:{entries:[_],follow_ups:[_],no_promise:_,session:_,text:_,written_at:_}}",
    ),
    (
        "log",
        "{log_lines:[{entries:[_],follow_ups:[_],no_promise:_,session:_,text:_,written_at:_}],omitted:_}",
    ),
    (
        "session resume",
        "{checkpoint:_,context_check:{active_secs:_,after_secs:_,every:_,writes_since:_},deadlines:[],events:[{acting_session:_,at:_,details:_,kind:_,reason:_,session:_}],fog:[{created_at:_,entry:_,id:_,reason:_,resolution:_,session:_,title:_,updated_at:_}],harness_changed:_,log_lines:[{entries:[_],follow_ups:[_],no_promise:_,session:_,text:_,written_at:_}],pending_friction:[],pending_instructions:[{cadence:_,due_at:_,harness:_,id:_,layer:_,moment:_,owner:_,scope:{harness:_,layer:_,machine:_},text:_,write_count:_}],recent:[{changed:[_],entry:_,session:_,title:_,version:_,written_at:_}],session:{closed_at:_,created_at:_,fog_count:_,harness:_,last_activity_at:_,machine:_,name:_,state:_,unfinished_count:_,write_count:_},unfinished:[{checklist:{open:_,ticked:_,waived:_},deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,revisit_at:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}],waiting_on_human:[{checklist:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,revisit_at:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}]}",
    ),
    (
        "session resume --harness",
        "{checkpoint:_,context_check:{active_secs:_,after_secs:_,every:_,writes_since:_},deadlines:[],events:[{acting_session:_,at:_,details:_,kind:_,reason:_,session:_}],fog:[{created_at:_,entry:_,id:_,reason:_,resolution:_,session:_,title:_,updated_at:_}],harness_changed:{from:_,to:_},log_lines:[{entries:[_],follow_ups:[_],no_promise:_,session:_,text:_,written_at:_}],pending_friction:[],pending_instructions:[{cadence:_,due_at:_,harness:_,id:_,layer:_,moment:_,owner:_,scope:{harness:_,layer:_,machine:_},text:_,write_count:_}],recent:[{changed:[_],entry:_,session:_,title:_,version:_,written_at:_}],session:{closed_at:_,created_at:_,fog_count:_,harness:_,last_activity_at:_,machine:_,name:_,state:_,unfinished_count:_,write_count:_},unfinished:[{checklist:{open:_,ticked:_,waived:_},deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,revisit_at:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}],waiting_on_human:[{checklist:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,revisit_at:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}]}",
    ),
    (
        "session show",
        "{checkpoint:_,context_check:{active_secs:_,after_secs:_,every:_,writes_since:_},deadlines:[],events:[{acting_session:_,at:_,details:_,kind:_,reason:_,session:_}],fog:[{created_at:_,entry:_,id:_,reason:_,resolution:_,session:_,title:_,updated_at:_}],log_lines:[{entries:[_],follow_ups:[_],no_promise:_,session:_,text:_,written_at:_}],pending_friction:[],pending_instructions:[{cadence:_,due_at:_,harness:_,id:_,layer:_,moment:_,owner:_,scope:{harness:_,layer:_,machine:_},text:_,write_count:_}],recent:[{changed:[_],entry:_,session:_,title:_,version:_,written_at:_}],session:{closed_at:_,created_at:_,fog_count:_,harness:_,last_activity_at:_,machine:_,name:_,state:_,unfinished_count:_,write_count:_},unfinished:[{checklist:{open:_,ticked:_,waived:_},deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,revisit_at:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}],waiting_on_human:[{checklist:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,revisit_at:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}]}",
    ),
    (
        "session list",
        "{sessions:[{closed_at:_,created_at:_,fog_count:_,harness:_,kept:_,last_activity_at:_,machine:_,name:_,stale:_,state:_,unfinished_count:_,write_count:_}]}",
    ),
    (
        "instructions",
        "{global:[],harness:[],machine:[],not_applied:[],workflows:[{name:_,statuses:[{check_within:_,group:_,name:_,needs_human:_,requires_reason:_}],stranded:[],transitions:[{from:_,requires_reason:_,to:_}]}],workspace:[{cadence:_,harness:_,id:_,layer:_,owner:_,scope:{harness:_,layer:_,machine:_},text:_}]}",
    ),
    (
        "instructions add",
        "{instruction:{cadence:_,harness:_,id:_,layer:_,owner:_,scope:{harness:_,layer:_,machine:_},text:_}}",
    ),
    (
        "instructions edit",
        "{instruction:{cadence:_,harness:_,id:_,layer:_,owner:_,scope:{harness:_,layer:_,machine:_},text:_}}",
    ),
    (
        "instructions list",
        "{instructions:[{cadence:_,harness:_,id:_,layer:_,owner:_,scope:{harness:_,layer:_,machine:_},text:_}]}",
    ),
    (
        "instructions remove",
        "{instruction:{cadence:_,harness:_,id:_,layer:_,owner:_,removed_at:_,removed_reason:_,removed_session:_,scope:{harness:_,layer:_,machine:_},text:_}}",
    ),
    (
        "instructions list --removed",
        "{instructions:[{cadence:_,harness:_,id:_,layer:_,owner:_,removed_at:_,removed_reason:_,removed_session:_,scope:{harness:_,layer:_,machine:_},text:_}]}",
    ),
    (
        "workflow list",
        "{workflows:[{name:_,statuses:[{check_within:_,group:_,name:_,needs_human:_,requires_reason:_}],transitions:[{from:_,requires_reason:_,to:_}]}]}",
    ),
    (
        "workflow show",
        "{workflow:{name:_,statuses:[{check_within:_,group:_,name:_,needs_human:_,requires_reason:_}],stranded:[],transitions:[{from:_,requires_reason:_,to:_}]}}",
    ),
    (
        "workflow status add",
        "{workflow:{name:_,statuses:[{check_within:_,group:_,name:_,needs_human:_,requires_reason:_}],transitions:[{from:_,requires_reason:_,to:_}]}}",
    ),
    (
        "workflow move-entries",
        "{affected:[{id:_,title:_}],moved:_}",
    ),
    (
        "workflow status set",
        "{affected:[{id:_,title:_}],workflow:{name:_,statuses:[{check_within:_,group:_,name:_,needs_human:_,requires_reason:_}],transitions:[{from:_,requires_reason:_,to:_}]}}",
    ),
    (
        "workflow status merge",
        "{affected:[{id:_,title:_}],workflow:{name:_,statuses:[{check_within:_,group:_,name:_,needs_human:_,requires_reason:_}],transitions:[{from:_,requires_reason:_,to:_}]}}",
    ),
    (
        "workflow status remove",
        "{affected:[{id:_,title:_}],workflow:{name:_,statuses:[{check_within:_,group:_,name:_,needs_human:_,requires_reason:_}],transitions:[{from:_,requires_reason:_,to:_}]}}",
    ),
    (
        "workflow delete",
        "{affected:[{id:_,title:_}],workflow:{name:_,statuses:[{check_within:_,group:_,name:_,needs_human:_,requires_reason:_}],transitions:[{from:_,requires_reason:_,to:_}]}}",
    ),
    ("link", "{reference:_}"),
    ("link --human-note", "{reference:_}"),
    (
        "show entry",
        "{deleted_links:[],entry:{blocked_by:[],body:_,checklist:[{added_at:_,evidence:_,number:_,reason:_,settled_at:_,state:_,text:_}],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[_],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_},fog:[]}",
    ),
    ("show human note", "{entry:_,human_note:_,version:_}"),
    (
        "show session",
        "{checkpoint:_,deadlines:[],fog:[{created_at:_,entry:_,id:_,reason:_,resolution:_,session:_,title:_,updated_at:_}],log_lines:[{entries:[_],follow_ups:[_],no_promise:_,session:_,text:_,written_at:_}],pending_friction:[],recent:[{changed:[_],entry:_,session:_,title:_,version:_,written_at:_}],session:{closed_at:_,created_at:_,fog_count:_,harness:_,last_activity_at:_,machine:_,name:_,state:_,unfinished_count:_,write_count:_},unfinished:[{checklist:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,revisit_at:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}],waiting_on_human:[{checklist:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,revisit_at:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}]}",
    ),
    (
        "show workspace",
        "{sessions:[{closed_at:_,created_at:_,fog_count:_,harness:_,last_activity_at:_,machine:_,name:_,state:_,unfinished_count:_,write_count:_}],workspace:{created_at:_,idle_after:_,last_activity_at:_,name:_,repo_root:_}}",
    ),
    (
        "show view",
        "{entries:[{checklist:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,revisit_at:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}]}",
    ),
    (
        "entry move",
        "{changed:_,entry:{blocked_by:[],body:_,checklist:[],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}}",
    ),
    (
        "fog move",
        "{changed:_,fog_item:{created_at:_,entry:_,id:_,reason:_,resolution:_,session:_,title:_,updated_at:_}}",
    ),
    (
        "fog dismiss",
        "{fog_item:{created_at:_,entry:_,id:_,reason:_,resolution:_,session:_,title:_,updated_at:_}}",
    ),
    (
        "fog history",
        "{events:[{at:_,details:{entry:_,session:_,title:_},fog:_,kind:_,reason:_,session:_,title:_}],fog:_}",
    ),
    (
        "entry delete",
        "{entry:{blocked_by:[],body:_,checklist:[],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}}",
    ),
    (
        "entry restore",
        "{entry:{blocked_by:[],body:_,checklist:[],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}}",
    ),
    (
        "entry list --overdue",
        "{entries:[{check_within:_,checklist:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,overdue_by:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,revisit_at:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}]}",
    ),
    (
        "entry touch",
        "{entry:{blocked_by:[],body:_,checklist:[],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}}",
    ),
    (
        "entry next",
        "{changed:_,entry:{blocked_by:[],body:_,checklist:[],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}}",
    ),
    (
        "entry next (unchanged)",
        "{changed:_,entry:{blocked_by:[],body:_,checklist:[],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}}",
    ),
    (
        "entry delete (several)",
        "{entries:[{blocked_by:[],body:_,checklist:[],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}]}",
    ),
    (
        "workspace set",
        "{setting_events:[],settings:{checkpoint_every:{default:_,last_change:_,value:_},checkpoint_min_interval_secs:{default:_,last_change:_,value:_},context_check_after_secs:{default:_,last_change:_,value:_},context_check_every:{default:_,last_change:_,value:_},deadline_warning_secs:{default:_,last_change:_,value:_},drift_after:{default:_,last_change:_,value:_},friction_after:{default:_,last_change:_,value:_}},workspace:{created_at:_,idle_after:_,last_activity_at:_,name:_,repo_root:_}}",
    ),
    (
        "workspace set --drift-after",
        "{setting_events:[{at:_,new:_,old:_,session:_,setting:_,user_said:_}],settings:{checkpoint_every:{default:_,last_change:_,value:_},checkpoint_min_interval_secs:{default:_,last_change:_,value:_},context_check_after_secs:{default:_,last_change:_,value:_},context_check_every:{default:_,last_change:_,value:_},deadline_warning_secs:{default:_,last_change:_,value:_},drift_after:{default:_,last_change:{at:_,new:_,old:_,session:_,setting:_,user_said:_},value:_},friction_after:{default:_,last_change:_,value:_}},workspace:{created_at:_,idle_after:_,last_activity_at:_,name:_,repo_root:_}}",
    ),
    (
        "workspace show (thresholds set)",
        "{idle_after:{default:_,value:_},linked:_,renames:[],settings:{checkpoint_every:{default:_,last_change:_,value:_},checkpoint_min_interval_secs:{default:_,last_change:_,value:_},context_check_after_secs:{default:_,last_change:_,value:_},context_check_every:{default:_,last_change:_,value:_},deadline_warning_secs:{default:_,last_change:_,value:_},drift_after:{default:_,last_change:{at:_,new:_,old:_,session:_,setting:_,user_said:_},value:_},friction_after:{default:_,last_change:_,value:_}},workspace:{created_at:_,idle_after:_,last_activity_at:_,name:_,repo_root:_}}",
    ),
    (
        "friction add",
        "{key:{count:_,key:_,kind:_,last_outcome:_,pending_session:_,state:_,threshold:_,total:_},occurrence:{key:_,kind:_,note:_,recorded_at:_,session:_}}",
    ),
    (
        "friction list",
        "{keys:[{count:_,key:_,kind:_,last_outcome:_,pending_session:_,state:_,threshold:_,total:_}]}",
    ),
    (
        "friction settle",
        "{instruction:_,pending_friction:[],settlement:{count:_,instruction:_,key:_,kind:_,link:_,note:_,outcome:_,reason:_,session:_,settled_at:_}}",
    ),
    (
        "friction show",
        "{key:{count:_,key:_,kind:_,last_outcome:_,pending_session:_,state:_,threshold:_,total:_},occurrences:[{key:_,kind:_,note:_,recorded_at:_,session:_}],settlements:[{count:_,instruction:_,key:_,kind:_,link:_,note:_,outcome:_,reason:_,session:_,settled_at:_}]}",
    ),
    (
        "friction policy set",
        "{event:{at:_,kind:_,new_mode:_,old_mode:_,scope:_,session:_,user_said:_,workspace:_}}",
    ),
    ("friction policy", "{policies:[{kind:_,mode:_,source:_}]}"),
    (
        "friction policy clear",
        "{event:{at:_,kind:_,new_mode:_,old_mode:_,scope:_,session:_,user_said:_,workspace:_}}",
    ),
    (
        "friction policy history",
        "{events:[{at:_,kind:_,new_mode:_,old_mode:_,scope:_,session:_,user_said:_,workspace:_}]}",
    ),
    (
        "changes (friction)",
        "{changes:[],checkpoints:{opened:[{id:_,items:_,opened_at:_,opened_reason:_,pending:_,session:_,settled_at:_}],settled:[{alternatives:[],id:_,kind:_,note:_,outcome:_,session:_,settle:_,settled_at:_,settled_by:_,state:_,subject:_,text:_}]},fog_events:[],friction:{occurrences:[{key:_,kind:_,note:_,recorded_at:_,session:_}],policy_events:[{at:_,kind:_,new_mode:_,old_mode:_,scope:_,session:_,user_said:_,workspace:_}],settlements:[{count:_,instruction:_,key:_,kind:_,link:_,note:_,outcome:_,reason:_,session:_,settled_at:_}]},retros:[],session_events:[{acting_session:_,at:_,details:_,kind:_,reason:_,session:_}],since:_,workspace_renames:[]}",
    ),
    (
        "checkpoint run",
        "{checkpoint:{id:_,items:[{alternatives:[_],id:_,kind:_,note:_,outcome:_,settle:_,settled_at:_,settled_by:_,state:_,subject:_,text:_}],opened_at:_,opened_reason:_,session:_,settled_at:_}}",
    ),
    (
        "checkpoint show",
        "{checkpoint:{id:_,items:[{alternatives:[_],id:_,kind:_,note:_,outcome:_,settle:_,settled_at:_,settled_by:_,state:_,subject:_,text:_}],opened_at:_,opened_reason:_,session:_,settled_at:_}}",
    ),
    (
        "checkpoint settle",
        "{checkpoint:{id:_,items:[{alternatives:[],id:_,kind:_,note:_,outcome:_,settle:_,settled_at:_,settled_by:_,state:_,subject:_,text:_}],opened_at:_,opened_reason:_,session:_,settled_at:_},follow_ups:[],settled:[{alternatives:[],id:_,kind:_,note:_,outcome:_,settle:_,settled_at:_,settled_by:_,state:_,subject:_,text:_}]}",
    ),
    (
        "checkpoint list",
        "{checkpoints:[{id:_,items:_,opened_at:_,opened_reason:_,pending:_,session:_,settled_at:_}]}",
    ),
    (
        "changes (checkpoints)",
        "{changes:[],checkpoints:{opened:[{id:_,items:_,opened_at:_,opened_reason:_,pending:_,session:_,settled_at:_}],settled:[{alternatives:[],id:_,kind:_,note:_,outcome:_,session:_,settle:_,settled_at:_,settled_by:_,state:_,subject:_,text:_}]},fog_events:[],friction:{occurrences:[{key:_,kind:_,note:_,recorded_at:_,session:_}],policy_events:[{at:_,kind:_,new_mode:_,old_mode:_,scope:_,session:_,user_said:_,workspace:_}],settlements:[{count:_,instruction:_,key:_,kind:_,link:_,note:_,outcome:_,reason:_,session:_,settled_at:_}]},retros:[],session_events:[{acting_session:_,at:_,details:_,kind:_,reason:_,session:_}],since:_,workspace_renames:[]}",
    ),
    (
        "retro",
        "{checkpoints:{opened:_,outcomes:{friction:{none:_}},settled:_,still_current:_,still_open:_},context_checks:{cleared_after:_,held:_},corrected:[],friction:[{count:_,key:_,kind:_,occurrences:_}],human_waits:{longest:[],total_secs:_},instructions_added:[],overdue:{longest:[],total_secs:_},refusals:[],refusals_without_session:_,reopened:[],session:_,since:_,since_retro:_,until:_}",
    ),
    (
        "retro record",
        "{retro:{id:_,links:{entries:[],instructions:[_],issues:[_]},recorded_at:_,session:_,since:_,summary:_}}",
    ),
    (
        "retro (after a retro)",
        "{checkpoints:{opened:_,outcomes:{},settled:_,still_current:_,still_open:_},context_checks:{cleared_after:_,held:_},corrected:[],friction:[],human_waits:{longest:[],total_secs:_},instructions_added:[],overdue:{longest:[],total_secs:_},refusals:[],refusals_without_session:_,reopened:[],session:_,since:_,since_retro:_,until:_}",
    ),
    (
        "retro list",
        "{retros:[{id:_,links:{entries:[],instructions:[_],issues:[_]},recorded_at:_,session:_,since:_,summary:_}]}",
    ),
    (
        "changes (retros)",
        "{changes:[],checkpoints:{opened:[{id:_,items:_,opened_at:_,opened_reason:_,pending:_,session:_,settled_at:_}],settled:[{alternatives:[],id:_,kind:_,note:_,outcome:_,session:_,settle:_,settled_at:_,settled_by:_,state:_,subject:_,text:_}]},fog_events:[],friction:{occurrences:[{key:_,kind:_,note:_,recorded_at:_,session:_}],policy_events:[{at:_,kind:_,new_mode:_,old_mode:_,scope:_,session:_,user_said:_,workspace:_}],settlements:[{count:_,instruction:_,key:_,kind:_,link:_,note:_,outcome:_,reason:_,session:_,settled_at:_}]},retros:[{id:_,links:{entries:[],instructions:[_],issues:[_]},recorded_at:_,session:_,since:_,summary:_}],session_events:[{acting_session:_,at:_,details:_,kind:_,reason:_,session:_}],since:_,workspace_renames:[]}",
    ),
    (
        "entry reopen",
        "{entry:{blocked_by:[],body:_,checklist:[],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}}",
    ),
    (
        "session keep",
        "{session:{closed_at:_,created_at:_,fog_count:_,harness:_,last_activity_at:_,machine:_,name:_,state:_,unfinished_count:_,write_count:_}}",
    ),
    (
        "session check",
        "{cleared:_,instructions:[{cadence:_,cue:_,id:_,layer:_,text:_}],session:_,state:{checkpoint:_,needs_human:_,unfinished:_}}",
    ),
    (
        "workspace rename",
        "{renamed:{from:_,reason:_,renamed_at:_,session:_,to:_,written_on:_},workspace:{created_at:_,idle_after:_,last_activity_at:_,name:_,repo_root:_}}",
    ),
    ("skills install", "{path:_,version:_}"),
    ("skills ack", "{acknowledged_at:_,content_hash:_,version:_}"),
    (
        "skills status",
        "{acknowledged:_,cli_version:_,installed:_,installed_version:_,path:_}",
    ),
    (
        "sync connect",
        "{abandon_backup:_,connection:{connected_at:_,machine:{id:_,name:_,slot:_},removed_at:_,service:{id:_,url:_}},renumbered:[{from:_,to:_}],shared:[_],shared_machine:{friction_policies:[],instructions:[]},waiting_for_catch_up:[]}",
    ),
    (
        "machine add",
        "{machine:{added_at:_,id:_,kind:_,name:_,reason:_,slot:_}}",
    ),
    (
        "harness add",
        "{added:_,harness:{built_in:_,id:_,machine:_,name:_}}",
    ),
    (
        "harness list",
        "{harnesses:[{built_in:_,id:_,machine:_,name:_}]}",
    ),
    (
        "workspace link",
        "{already_linked:_,linked:_,workspace:{created_at:_,idle_after:_,last_activity_at:_,name:_,repo_root:_}}",
    ),
    (
        "sync status",
        "{connected:_,connection:{connected_at:_,machine:{id:_,name:_,slot:_},removed_at:_,service:{id:_,url:_}},held_instructions:[],last_disconnect:_,machines:[{id:_,last_seen:_,name:_,slot:_,status:_,this:_,version:_}],old_changes:_,queued:_,reach:{state:_,why:_},rebuilding:[],replaced:[],retrying:[],service:{id:_,skew_seconds:_,time:_,version:_},stopped:[],stopped_workspaces:[],unlisted_instructions:[],update_required:_}",
    ),
    (
        "workspace link (already linked)",
        "{already_linked:_,created:_,linked:{not_here_yet:_,parts:[{as_of:_,machine:{id:_,name:_},read_only:_,stopped:_,workspace:_}]},workspace:{created_at:_,idle_after:_,last_activity_at:_,name:_,repo_root:_}}",
    ),
    (
        "workspace show (linked)",
        "{idle_after:{default:_,value:_},linked:{not_here_yet:_,parts:[{as_of:_,machine:{id:_,name:_},read_only:_,stopped:_,workspace:_}]},renames:[],settings:{checkpoint_every:{default:_,last_change:_,value:_},checkpoint_min_interval_secs:{default:_,last_change:_,value:_},context_check_after_secs:{default:_,last_change:_,value:_},context_check_every:{default:_,last_change:_,value:_},deadline_warning_secs:{default:_,last_change:_,value:_},drift_after:{default:_,last_change:_,value:_},friction_after:{default:_,last_change:_,value:_}},workspace:{created_at:_,idle_after:_,last_activity_at:_,name:_,repo_root:_}}",
    ),
    (
        "entry list (linked)",
        "{entries:[{checklist:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,machine:{id:_,name:_},needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:{id:_,name:_},session:_},parent:_,park_reason:_,parked:_,read_only:_,reference:_,revisit_at:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}],fog:[],linked:{not_here_yet:_,parts:[{as_of:_,machine:{id:_,name:_},read_only:_,stopped:_,workspace:_}]}}",
    ),
    (
        "entry merge",
        "{into:{entry:_,machine:{id:_,name:_},reference:_,title:_},merged:[{entry:_,machine:{id:_,name:_},reference:_,title:_}]}",
    ),
    (
        "entry list (merged)",
        "{entries:[{checklist:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,machine:{id:_,name:_},merged:[{adopted:_,changed_since:_,entry:_,machine:{id:_,name:_},merged_at:_,merged_by:{id:_,name:_},read_only:_,reason:_,reference:_,title:_,workspace:_}],needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:{id:_,name:_},session:_},parent:_,park_reason:_,parked:_,read_only:_,reference:_,revisit_at:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}],fog:[],linked:{not_here_yet:_,parts:[{as_of:_,machine:{id:_,name:_},read_only:_,stopped:_,workspace:_}]},merged_away:[{into:_,reference:_}]}",
    ),
    (
        "entry show (kept)",
        "{deleted_links:[],entry:{blocked_by:[],body:_,checklist:[],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,merged:[{adopted:_,changed_since:_,entry:_,machine:{id:_,name:_},merged_at:_,merged_by:{id:_,name:_},read_only:_,reason:_,reference:_,title:_,workspace:_}],needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:{id:_,name:_},session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_},fog:[]}",
    ),
    (
        "entry show (merged)",
        "{deleted_links:[],entry:{blocked_by:[],body:_,checklist:[],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,merged_into:{adopted:_,changed_since:_,entry:_,machine:{id:_,name:_},merged_at:_,merged_by:{id:_,name:_},read_only:_,reason:_,reference:_,title:_,workspace:_},needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:{id:_,name:_},session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_},fog:[]}",
    ),
    (
        "entry unmerge",
        "{unmerged:[{entry:_,machine:{id:_,name:_},reference:_,title:_}]}",
    ),
    (
        "entry adopt",
        "{adopted:[{entry:{blocked_by:[],body:_,checklist:[],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:{id:_,name:_},session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_},original:{entry:_,machine:{id:_,name:_},reference:_,title:_}}]}",
    ),
    (
        "workspace unlink",
        "{unlinked:{not_here_yet:_,parts:[{as_of:_,machine:{id:_,name:_},read_only:_,stopped:_,workspace:_}]},workspace:{created_at:_,idle_after:_,last_activity_at:_,name:_,repo_root:_}}",
    ),
    (
        "sync status (a copy retrying a delete)",
        "{connected:_,connection:{connected_at:_,machine:{id:_,name:_,slot:_},removed_at:_,service:{id:_,url:_}},held_instructions:[],last_disconnect:_,machines:[{id:_,last_seen:_,name:_,slot:_,status:_,this:_,version:_}],old_changes:_,queued:_,reach:{state:_,why:_},rebuilding:[],replaced:[],retrying:[{machine:_,seq:_,tries:_,why:_}],service:{id:_,skew_seconds:_,time:_,version:_},stopped:[],stopped_workspaces:[],unlisted_instructions:[],update_required:_}",
    ),
    (
        "sync disconnect",
        "{disconnected:{at:_,machine_name:_,paused:_,reason:_,service_url:_,unreturned:_}}",
    ),
    (
        "sync status (not connected)",
        "{connected:_,connection:_,held_instructions:[],last_disconnect:{at:_,machine_name:_,paused:_,reason:_,service_url:_},machines:[],old_changes:_,queued:_,reach:_,rebuilding:[],replaced:[],retrying:[],service:_,stopped:[],stopped_workspaces:[],unlisted_instructions:[],update_required:_}",
    ),
];

/// The name the contract gives each friction key state, in a match with no
/// wildcard.
fn contract_state(state: KeyState) -> &'static str {
    match state {
        KeyState::BelowThreshold => "below_threshold",
        KeyState::ThresholdReached => "threshold_reached",
        KeyState::Pending => "pending",
    }
}

// Agents act on these refusals' details: the skill tells them to show the
// user `SYNC_SHARE_UNCONFIRMED`'s lists, to use `INSTRUCTION_RENUMBERED`'s
// new ID, to pick from `MACHINE_UNKNOWN`'s machines, and to link the
// workspace `WORKSPACE_NOT_LINKED` names. So each one's shape is pinned.
mod given_the_sync_refusals {
    use super::*;

    /// A machine with a workspace and a global instruction, added on a
    /// running service: the service, the environment, the instruction's
    /// ID, and the connect token.
    fn machine_with_a_global_instruction()
    -> (support::sync_service::SyncService, Env, String, String) {
        let service = support::sync_service::SyncService::start();
        let (_, token) = service.add_machine("mac");
        let env = Env::new();
        env.ok(&["init"]);
        let added = env.json(&[
            "instructions",
            "add",
            "Check the board.",
            "--layer",
            "global",
            "--cadence",
            "start",
        ]);
        let id = added["data"]["instruction"]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        (service, env, id, token)
    }

    #[test]
    fn when_connecting_isnt_confirmed_then_the_refusals_details_have_exactly_the_contract_fields() {
        let (service, env, _, token) = machine_with_a_global_instruction();

        let refused = env.json(&["sync", "connect", &service.url(), "--token", &token]);

        assert_eq!(
            shape(&refused["error"]["details"]),
            "{machine:{friction_policies:[],instructions:[_]},renumbered:[{from:_,to:_}],workspaces:[_]}"
        );
    }

    #[test]
    fn when_an_old_instruction_id_is_used_then_the_refusals_details_have_exactly_the_contract_fields()
     {
        let (service, env, id, token) = machine_with_a_global_instruction();
        env.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);

        let refused = env.json(&["instructions", "edit", &id, "--text", "Check again."]);

        assert_eq!(shape(&refused["error"]["details"]), "{instruction:_,now:_}");
    }

    #[test]
    fn when_a_next_step_runs_on_an_unknown_machine_then_the_refusals_details_have_exactly_the_contract_fields()
     {
        let env = Env::with_session();
        env.ok(&["machine", "add", "laptop", "--reason", "A second machine."]);

        let refused = env.json(&[
            "--session",
            "s1",
            "entry",
            "add",
            "Build",
            "--workflow",
            "work",
            "--status",
            "todo",
            "--next-step",
            "Build it.",
            "--next-by",
            "subagent",
            "--runs-on",
            "buildbox",
        ]);

        assert_eq!(
            shape(&refused["error"]["details"]),
            "{machine:_,machines:[_]}"
        );
    }

    #[cfg(feature = "sharing")]
    #[test]
    fn when_a_checkout_isnt_linked_then_the_refusals_details_have_exactly_the_contract_fields() {
        let env = Env::new();
        std::fs::write(
            env.repo.join(".git/config"),
            "[core]\n\tbare = false\n[remote \"origin\"]\n\turl = https://github.com/acme/app.git\n",
        )
        .unwrap();
        env.ok(&["workspace", "list"]);
        env.sql(
            "INSERT INTO workspaces (gid, name, created_at, remote_url, received_at)
                 VALUES ('0193b000-0000-7000-8000-000000000001', 'shared', 't', 'github.com/acme/app', 't')",
        );

        let refused = env.json(&["session", "start", "s1", "--harness", "claude-code"]);

        assert_eq!(
            shape(&refused["error"]["details"]),
            "{repo_root:_,workspace:_}"
        );
    }
}

/// A machine paused with its delete of `doomed` unsent, connecting to
/// another service (workspace-delete FR-014): the app reads the refusal's
/// details to say it in its own words, so their shape is pinned.
#[cfg(unix)]
mod given_a_paused_machine_with_a_delete_unsent {
    use super::*;
    use support::sync_service::SyncService;
    use support::terminal::{Stdout, run_at_terminal};

    #[test]
    fn when_it_connects_to_another_service_then_the_refusals_details_have_exactly_the_contract_fields()
     {
        let first = SyncService::start();
        let (_, token) = first.add_machine("mac");
        let env = Env::new();
        env.ok(&["init", "--name", "doomed"]);
        env.ok(&[
            "sync",
            "connect",
            &first.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
        env.ok(&["sync", "now"]);
        env.ok(&["sync", "disconnect", "--reason", "Moving."]);
        let deleted = run_at_terminal(
            &env,
            &env.repo,
            &["workspace", "delete", "doomed"],
            b"doomed\n",
            Stdout::Terminal,
        );
        assert_eq!(deleted.code, 0, "{deleted:?}");
        let second = SyncService::start();
        let (_, token) = second.add_machine("mac");

        let envelope = env.json(&["sync", "connect", &second.url(), "--token", &token]);

        assert_eq!(
            shape(&envelope["error"]["details"]),
            "{can_send:_,service:_,step:_,to:_,token_used:_,workspaces:[_]}"
        );
    }
}

// agent-friction NFR-002, review round 1 of #222 (L4): the fields phase 1
// added are pinned exactly, as agents read them.
mod given_the_agent_friction_fields {
    use super::*;

    #[test]
    fn when_a_move_no_transition_allows_is_refused_then_its_details_have_exactly_the_contract_fields()
     {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "Ship",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);

        let envelope = env.json(&["--session", "s1", "entry", "status", "e1", "done"]);

        assert_eq!(
            shape(&envelope["error"]["details"]),
            "{add_transition:_,allowed:[_],entry:_,from:_,path:[_],to:_}"
        );
    }

    #[test]
    fn when_the_context_check_refuses_a_write_then_its_details_have_exactly_the_contract_fields() {
        let env = Env::with_session();
        env.sql("UPDATE workspaces SET context_check_every = 1;");
        env.json(&["--session", "s1", "log", "add", "One."]);

        let envelope = env.json(&["--session", "s1", "log", "add", "Two."]);

        assert_eq!(
            shape(&envelope["error"]["details"]),
            "{active_secs:_,after:_,every:_,instructions:[{cadence:_,cue:_,id:_,layer:_}],repeated:_,session:_,writes:_}"
        );
    }

    #[test]
    fn when_a_line_gives_its_entry_a_next_step_then_its_data_has_exactly_the_contract_fields() {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "Ship",
            "--workflow",
            "work",
            "--status",
            "todo",
            "--next-step",
            "Start.",
            "--next-by",
            "agent",
        ]);

        let logged = env.write(&[
            "log",
            "add",
            "Plan changed.",
            "--entry",
            "e1",
            "--next-step",
            "Ship it.",
            "--next-by",
            "agent",
        ]);

        assert_eq!(
            shape(&logged["data"]),
            "{log_line:{entries:[_],follow_ups:[],no_promise:_,session:_,text:_,written_at:_},next:{blocked_by:[],body:_,checklist:[],created_at:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,related_to:[],revisit_at:_,runs_on:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}}"
        );
    }

    #[test]
    fn when_entries_are_listed_with_text_then_its_data_has_exactly_the_contract_fields() {
        let env = Env::with_session();
        env.write(&[
            "entry",
            "add",
            "Ship #212",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);

        let listed = env.json(&["entry", "list", "--text", "#212"]);

        assert_eq!(
            shape(&listed["data"]),
            "{entries:[{checklist:_,deadline_at:_,deadline_state:_,deleted:_,drifting:_,has_human_note:_,id:_,matched_in:[_],needs_human:_,next_by:_,next_step:_,next_step_changed_at:_,owner:{harness:_,machine:_,session:_},parent:_,park_reason:_,parked:_,revisit_at:_,session:_,status:_,status_group:_,title:_,updated_at:_,version:_,wake_on:_,workflow:_}],finished_matches:_,fog:[]}"
        );
    }

    #[test]
    fn when_the_friction_item_is_settled_recording_friction_then_its_data_has_exactly_the_contract_fields()
     {
        let env = Env::with_session();
        env.write(&["checkpoint", "run"]);

        let settled = env.write(&[
            "checkpoint",
            "settle",
            "c2.1",
            "--outcome",
            "recorded",
            "--friction-kind",
            "shell",
            "--friction-key",
            "shell:quote",
            "--friction-note",
            "Quoted a backtick.",
        ]);

        assert_eq!(
            shape(&settled["data"]["friction"]),
            "[{key:{count:_,key:_,kind:_,last_outcome:_,pending_session:_,state:_,threshold:_,total:_},occurrence:{key:_,kind:_,note:_,recorded_at:_,session:_}}]"
        );
    }
}

/// The mac, whose workspace `repo` holds its session s1, and the pc, a
/// checkout of the same repository that links it, both connected to an
/// in-process sync service (sync-service FR-021).
#[cfg(feature = "sharing")]
mod given_a_session_on_another_machine {
    use super::*;
    use support::sync_service::SyncService;

    fn set_origin(env: &Env) {
        std::fs::write(
            env.repo.join(".git/config"),
            "[core]\n\tbare = false\n[remote \"origin\"]\n\turl = git@github.com:Acme/App.git\n",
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
        env.ok(&["sync", "now"]);
    }

    fn setup() -> (SyncService, Env, Env) {
        let service = SyncService::start();
        let mac = Env::new();
        set_origin(&mac);
        mac.ok(&["init"]);
        mac.ok(&["session", "start", "s1", "--harness", "claude-code"]);
        mac.ack_pending("s1");
        connect(&mac, &service, "mac");
        let pc = Env::new();
        set_origin(&pc);
        connect(&pc, &service, "pc");
        pc.ok(&["workspace", "link", "repo", "--reason", "From the pc too."]);
        pc.ok(&["session", "start", "p1", "--harness", "codex"]);
        pc.ack_pending("p1");
        pc.ok(&["sync", "now"]);
        mac.ok(&["sync", "now"]);
        (service, mac, pc)
    }

    #[test]
    fn when_a_write_in_it_is_refused_then_the_refusals_details_have_exactly_the_contract_fields() {
        let (_service, _mac, pc) = setup();

        let refused = pc.json(&["--session", "s1", "log", "add", "From the pc."]);

        assert_eq!(shape(&refused["error"]["details"]), "{machine:_,session:_}");
    }

    #[test]
    fn when_it_is_resumed_without_a_reason_then_the_refusals_details_have_exactly_the_contract_fields()
     {
        let (_service, _mac, pc) = setup();

        let refused = pc.json(&["session", "resume", "s1", "--harness", "codex"]);

        assert_eq!(shape(&refused["error"]["details"]), "{machine:_,session:_}");
    }

    #[test]
    fn when_it_is_moved_then_its_resumed_events_details_have_exactly_the_contract_fields() {
        let (_service, _mac, pc) = setup();

        let resumed = pc.json(&[
            "session",
            "resume",
            "s1",
            "--reason",
            "Moving.",
            "--harness",
            "codex",
        ]);
        let event = resumed["data"]["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|event| event["kind"] == "resumed" && event["reason"] == "Moving.")
            .cloned()
            .unwrap_or(Value::Null);

        assert_eq!(shape(&event["details"]), "{moved_to:{id:_,name:_}}");
    }
}

/// Two machines connected to an in-process sync service (sync-service
/// FR-021).
mod given_two_connected_machines {
    use super::*;
    use support::sync_service::SyncService;

    #[test]
    fn when_a_subagents_next_step_names_no_machine_then_the_refusals_details_have_exactly_the_contract_fields()
     {
        let service = SyncService::start();
        let pc = Env::with_session();
        for (env, name) in [(&Env::new(), "mac"), (&pc, "pc")] {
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

        let refused = pc.json(&[
            "--session",
            "s1",
            "entry",
            "add",
            "Review",
            "--workflow",
            "work",
            "--status",
            "todo",
            "--next-step",
            "Review it in a subagent.",
            "--next-by",
            "subagent",
        ]);

        assert_eq!(
            shape(&refused["error"]["details"]),
            "{machines:[_],next_by:_}"
        );
    }
}
