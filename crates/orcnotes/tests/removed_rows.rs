//! A status or workflow one machine removes while another writes, in a
//! linked workspace (sync-service FR-019, FR-020; ADR 0028; issues #271 and
//! #277), through the in-process sync service: the mac, whose workspace
//! `repo` is, with the session s1; the pc, which links it, with the session
//! p1; and the box, which holds it in its read-only copy of the mac.
//!
//! A write that doesn't touch what went stays, and so does the removal: a
//! machine rewinds its own removal beneath an earlier arrival. One that
//! names what went is a sync conflict that says what took it away, which
//! only a drop settles.
//!
//! The rewind works whatever another workspace on the same machine did since,
//! a row that took a removed row's ID included (issue #292).

mod support;

use serde_json::{Value, json};
use support::Env;
use support::sync_service::SyncService;

const WHY: &str = "The other machine took it away.";

/// The changes that take a row away, each with what it leaves: an unused
/// workflow; one with an entry; and a status with an entry, removed or
/// merged.
const DELETE_EMPTY: &[&str] = &["workflow", "delete", "spare"];
const DELETE: &[&str] = &[
    "workflow",
    "delete",
    "side",
    "--move-to",
    "work:todo",
    "--reason",
    WHY,
];
const REMOVE: &[&str] = &[
    "workflow",
    "status",
    "remove",
    "side",
    "held",
    "--move-to",
    "open",
    "--reason",
    WHY,
];
const MERGE: &[&str] = &[
    "workflow", "status", "merge", "side", "held", "--into", "open", "--reason", WHY,
];

/// A change of the status `held`, which the removals above take away.
const SET_GROUP: &[&str] = &[
    "workflow", "status", "set", "side", "held", "--group", "todo",
];

/// Issue #271: the service orders one machine's log line before the other's
/// removal, which the other machine rewinds beneath the line.
mod given_a_removal_the_service_orders_after_the_other_machines_line {
    use super::*;

    /// `$remover` makes the change `$removal` before it receives the line
    /// `$writer` wrote, and every machine catches up.
    macro_rules! race {
        ($module:ident, $remover:ident, $writer:ident, $removal:expr) => {
            mod $module {
                use super::*;

                fn act() -> Machines {
                    let machines = setup();
                    write(&machines.$writer, &["log", "add", "Before the removal."]);
                    write(&machines.$remover, $removal);
                    machines.sync_all();
                    machines
                }

                #[test]
                fn then_every_machine_still_takes_writes_to_the_workspace() {
                    let machines = act();

                    assert_eq!(refused_writes(&machines), Vec::<Value>::new());
                }

                #[test]
                fn then_every_database_holds_the_line_and_the_removal() {
                    let machines = act();

                    assert_eq!(
                        holding(&machines, &["Before the removal."], $removal),
                        vec![(true, true); 3]
                    );
                }

                #[test]
                fn then_every_database_holds_the_workspace_alike() {
                    assert_eq!(differences(&act()), Vec::<String>::new());
                }
            }
        };
    }

    race!(
        when_the_pc_deletes_an_unused_workflow,
        pc,
        mac,
        DELETE_EMPTY
    );
    race!(
        when_the_mac_deletes_an_unused_workflow,
        mac,
        pc,
        DELETE_EMPTY
    );
    race!(
        when_the_pc_deletes_a_workflow_moving_its_entry,
        pc,
        mac,
        DELETE
    );
    race!(when_the_pc_removes_a_status, pc, mac, REMOVE);
    race!(when_the_pc_merges_a_status, pc, mac, MERGE);

    /// Both machines wrote several operations offline, the removal among
    /// the pc's, and the mac's reach the service first.
    macro_rules! backlog {
        ($module:ident, $removal:expr) => {
            mod $module {
                use super::*;

                const LINES: [&str; 4] = ["Mac one.", "Mac two.", "Pc one.", "Pc two."];

                fn act() -> Machines {
                    let machines = setup();
                    let Machines { mac, pc, .. } = &machines;
                    go_offline(mac);
                    go_offline(pc);
                    write(mac, &["log", "add", LINES[0]]);
                    write(pc, &["log", "add", LINES[2]]);
                    write(pc, $removal);
                    write(pc, &["log", "add", LINES[3]]);
                    write(mac, &["log", "add", LINES[1]]);
                    machines.sync_all();
                    machines
                }

                #[test]
                fn then_every_machine_still_takes_writes_to_the_workspace() {
                    let machines = act();

                    assert_eq!(refused_writes(&machines), Vec::<Value>::new());
                }

                #[test]
                fn then_every_database_holds_every_line_and_the_removal() {
                    let machines = act();

                    assert_eq!(holding(&machines, &LINES, $removal), vec![(true, true); 3]);
                }

                #[test]
                fn then_every_database_holds_the_workspace_alike() {
                    assert_eq!(differences(&act()), Vec::<String>::new());
                }
            }
        };
    }

    backlog!(
        when_the_pc_deletes_a_workflow_among_other_offline_writes,
        DELETE
    );
    backlog!(
        when_the_pc_merges_a_status_among_other_offline_writes,
        MERGE
    );
}

/// Issue #292: SQLite gives a removed row's ID out again, so a row another
/// workspace on the pc makes takes it before the pc rewinds the removal
/// beneath the mac's line.
mod given_another_workspace_took_a_removed_rows_id {
    use super::*;

    const LINE: &str = "Before the removal.";

    /// The pc runs `$removes` in `repo`, then `$takes` in its other
    /// repository, whose rows take the freed IDs of `$table`, before it
    /// receives the line the mac wrote first; and every machine catches up.
    macro_rules! taken {
        ($module:ident, $table:literal, $prepare:expr, $removes:expr, $takes:expr) => {
            mod $module {
                use super::*;

                fn act() -> (Machines, Vec<String>) {
                    let machines = setup();
                    let pc = &machines.pc;
                    $prepare(pc);
                    machines.sync_all();
                    write(&machines.mac, &["log", "add", LINE]);
                    let before = row_ids(pc, $table);
                    $removes(pc);
                    let freed: Vec<i64> = before
                        .into_iter()
                        .filter(|id| !row_ids(pc, $table).contains(id))
                        .collect();
                    $takes(pc);
                    let now = row_ids(pc, $table);
                    assert!(
                        freed.iter().any(|id| now.contains(id)),
                        "no freed ID of {} was taken: {freed:?}, {now:?}",
                        $table
                    );
                    let others = other_rows(pc);
                    machines.sync_all();
                    (machines, others)
                }

                #[test]
                fn then_every_machine_still_takes_writes_to_the_workspace() {
                    let (machines, _) = act();

                    assert_eq!(refused_writes(&machines), Vec::<Value>::new());
                }

                #[test]
                fn then_every_database_holds_the_workspace_alike() {
                    let (machines, _) = act();

                    assert_eq!(differences(&machines), Vec::<String>::new());
                }

                #[test]
                fn then_the_other_workspace_is_as_it_was() {
                    let (machines, others) = act();

                    assert_eq!(other_rows(&machines.pc), others);
                }
            }
        };
    }

    taken!(
        when_a_session_started_elsewhere_takes_an_acknowledged_instructions_id,
        "pending_instructions",
        |pc: &Env| {
            in_other_repo(pc, &["init"]);
            pc.ok(&["session", "start", "p2", "--harness", "codex"]);
        },
        |pc: &Env| pc.ack_pending("p2"),
        |pc: &Env| {
            in_other_repo(pc, &["session", "start", "o1", "--harness", "codex"]);
        }
    );
    taken!(
        when_a_workspace_made_elsewhere_takes_a_deleted_workflows_id,
        "workflows",
        |pc: &Env| {
            write(pc, &["workflow", "create", "newest"]);
            for args in [
                &["status", "add", "newest", "over", "--group", "done"][..],
                &[
                    "transition",
                    "add",
                    "newest",
                    "--from",
                    "any",
                    "--to",
                    "over",
                ],
                &["status", "add", "newest", "begun", "--group", "in_progress"],
            ] {
                write(pc, &[&["workflow"], args].concat());
            }
            write(
                pc,
                &[
                    "entry",
                    "add",
                    "Begin the parser",
                    "--workflow",
                    "newest",
                    "--status",
                    "begun",
                ],
            );
        },
        |pc: &Env| {
            write(
                pc,
                &[
                    "workflow",
                    "delete",
                    "newest",
                    "--move-to",
                    "work:todo",
                    "--reason",
                    WHY,
                ],
            );
        },
        |pc: &Env| in_other_repo(pc, &["init"])
    );
    taken!(
        when_a_workflow_made_after_it_and_then_two_workspaces_take_a_deleted_workflows_id,
        "workflows",
        |pc: &Env| {
            workflow(pc, "newest");
            workflow(pc, "newer");
        },
        |pc: &Env| {
            // Each delete frees an ID the next workflow takes, all unsent.
            delete_workflow(pc, "newer");
            workflow(pc, "between");
            delete_workflow(pc, "between");
            delete_workflow(pc, "newest");
        },
        |pc: &Env| {
            in_other_repo(pc, &["init"]);
            in_repo(pc, "third", &["init"]);
        }
    );
    taken!(
        when_a_workflow_is_made_and_deleted_before_it_is_sent,
        "statuses",
        |pc: &Env| workflow(pc, "newest"),
        |pc: &Env| {
            write(
                pc,
                &[
                    "workflow", "status", "add", "newest", "late", "--group", "done",
                ],
            );
            workflow(pc, "brief");
            delete_workflow(pc, "brief");
            delete_workflow(pc, "newest");
        },
        |pc: &Env| in_other_repo(pc, &["init"])
    );
}

/// Issue #292, in one workspace: a workflow the pc makes takes the ID of one
/// it deleted, both unsent when the mac's line arrives before them.
mod given_a_workflow_took_the_id_of_one_deleted_in_the_same_workspace {
    use super::*;

    fn act() -> Machines {
        let machines = setup();
        workflow(&machines.pc, "newest");
        machines.sync_all();
        write(&machines.mac, &["log", "add", "Before the removal."]);
        delete_workflow(&machines.pc, "newest");
        workflow(&machines.pc, "after");
        machines.sync_all();
        machines
    }

    #[test]
    fn then_every_machine_still_takes_writes_to_the_workspace() {
        assert_eq!(refused_writes(&act()), Vec::<Value>::new());
    }

    #[test]
    fn then_every_database_holds_the_workspace_alike() {
        assert_eq!(differences(&act()), Vec::<String>::new());
    }
}

/// Issue #292, in one workspace: a global instruction's change belongs to no
/// workspace, so a rewind of `repo` never takes back the pending instruction
/// its write made in the pc's session, which takes the ID of one the pc
/// acknowledged before it.
mod given_a_write_outside_the_workspace_took_an_acknowledged_instructions_id {
    use super::*;

    /// The pc's p1 has the workspace instruction `Check it.`, due every
    /// `every` writes, and acknowledges what its line brings due; then its
    /// global instruction's write brings `Check it.` due again, which it
    /// acknowledges too when `twice`. The mac's line comes first.
    fn act(twice: bool) -> Machines {
        let machines = setup();
        let pc = &machines.pc;
        write(
            pc,
            &[
                "instructions",
                "add",
                "Check it.",
                "--layer",
                "workspace",
                "--cadence",
                "every:1",
            ],
        );
        machines.sync_all();
        write(&machines.mac, &["log", "add", "Before the removal."]);
        write(pc, &["log", "add", "It brings the instruction due."]);
        pc.ack_pending("p1");
        write(
            pc,
            &[
                "instructions",
                "add",
                "Read the plan.",
                "--layer",
                "global",
                "--cadence",
                "close",
            ],
        );
        if twice {
            pc.ack_pending("p1");
        }
        machines.sync_all();
        machines
    }

    /// The global instruction's write is held until it's acknowledged.
    fn pending(env: &Env) -> Vec<Value> {
        env.json(&["--session", "p1", "instructions", "pending"])["data"]["pending_instructions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|pending| pending["text"].clone())
            .collect()
    }

    #[test]
    fn when_the_pc_acknowledges_both_then_its_sync_goes_on() {
        let machines = act(true);

        assert_eq!(stopped(&machines.pc), json!([]));
    }

    #[test]
    fn when_the_pc_acknowledges_both_then_nothing_is_pending() {
        let machines = act(true);

        assert_eq!(pending(&machines.pc), Vec::<Value>::new());
    }

    #[test]
    fn when_the_pc_acknowledges_only_the_first_then_its_sync_goes_on() {
        let machines = act(false);

        assert_eq!(stopped(&machines.pc), json!([]));
    }

    #[test]
    fn when_the_pc_acknowledges_only_the_first_then_the_second_is_still_pending() {
        let machines = act(false);

        assert_eq!(pending(&machines.pc), vec![json!("Check it.")]);
    }
}

/// Review round 1 of PR #299: the same rewind takes back what the pending
/// row a global instruction's write made names, so the row must follow it to
/// its new ID.
mod given_a_pending_instruction_naming_what_the_same_rewind_takes_back {
    use super::*;

    fn add(env: &Env, session: &str, text: &str, layer: &str, cadence: &str) {
        let args = [
            "instructions",
            "add",
            text,
            "--layer",
            layer,
            "--cadence",
            cadence,
        ];
        write_in(env, session, &args);
    }

    fn line(env: &Env, session: &str) {
        write_in(env, session, &["log", "add", "It counts.", "--no-promise"]);
    }

    fn start(env: &Env, session: &str) {
        env.ok(&["session", "start", session, "--harness", "codex"]);
        env.ack_pending(session);
    }

    /// Each pending instruction the pc holds in `repo`, with its session,
    /// but for the mac's s1.
    fn pending(machines: &Machines) -> Vec<String> {
        let conn = open(&machines.pc.data.join("orcnotes.db"));
        let mut stmt = conn
            .prepare(
                "SELECT s.name || ': ' || i.text FROM pending_instructions p
                   JOIN sessions s ON s.id = p.session_id
                   JOIN instructions i ON i.id = p.instruction_id
                  WHERE s.name <> 's1' ORDER BY 1",
            )
            .unwrap();
        stmt.query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    #[test]
    fn when_the_pc_made_and_acknowledged_the_instruction_then_it_is_pending_again() {
        let machines = setup();
        let pc = &machines.pc;
        go_offline(pc);
        add(pc, "p1", "Check it.", "workspace", "every:1");
        line(pc, "p1");
        pc.ack_pending("p1");
        add(pc, "p1", "Read the plan.", "global", "close");
        line(&machines.mac, "s1");

        machines.sync_all();

        assert_eq!(pending(&machines), vec!["p1: Check it."]);
    }

    #[test]
    fn when_the_macs_session_takes_the_sessions_id_then_it_stays_with_the_pcs() {
        let machines = setup();
        let pc = &machines.pc;
        add(pc, "p1", "Check it.", "workspace", "every:1");
        machines.sync_all();
        go_offline(pc);
        start(pc, "p2");
        line(pc, "p2");
        pc.ack_pending("p2");
        add(pc, "p2", "Read the plan.", "global", "close");
        start(&machines.mac, "m2");

        machines.sync_all();

        assert_eq!(pending(&machines), vec!["p2: Check it."]);
    }

    /// No acknowledgement: the row is set aside for the instruction it
    /// names, taken back before its session.
    #[test]
    fn when_the_pc_made_both_the_session_and_the_instruction_then_it_stays_with_that_session() {
        let machines = setup();
        let pc = &machines.pc;
        go_offline(pc);
        start(pc, "p2");
        add(pc, "p2", "Check it.", "workspace", "every:1");
        add(pc, "p2", "Read the plan.", "global", "close");
        start(&machines.mac, "m2");

        machines.sync_all();

        assert_eq!(pending(&machines), vec!["p2: Check it."]);
    }

    /// The pc's write into a status the mac removed carries the instruction
    /// out, so its acknowledgement is part of a sync conflict, and the line
    /// before it makes the instruction pending again.
    #[test]
    fn when_the_acknowledgement_comes_back_in_a_conflict_then_it_is_pending_once() {
        let machines = setup();
        let pc = &machines.pc;
        add(pc, "p1", "Check it.", "workspace", "every:1");
        machines.sync_all();
        go_offline(pc);
        start(pc, "p2");
        line(pc, "p2");
        let listed = pc.json(&["--session", "p2", "instructions", "pending"]);
        let id = listed["data"]["pending_instructions"][0]["id"].as_str();
        let entry = [
            "entry",
            "add",
            "Hold it",
            "--workflow",
            "side",
            "--status",
            "held",
        ];
        write_in(pc, "p2", &[&entry[..], &["--for", id.unwrap()]].concat());
        add(pc, "p2", "Read the plan.", "global", "close");
        start(&machines.mac, "m2");
        write(&machines.mac, REMOVE);

        machines.sync_all();

        conflict_of(&machines, "p2");
        assert_eq!(pending(&machines), vec!["p2: Check it."]);
    }
}

/// Issue #301: a global instruction's write opens a checkpoint in the pc's
/// session with an item about a row the pc wrote offline, which the pc's
/// next sync rewinds beneath the mac's earlier write.
mod given_a_checkpoint_a_write_outside_the_workspace_opened_about_an_unconfirmed_row {
    use super::*;

    const LINE: &[&str] = &["log", "add", "I will check it."];
    const FOG: &[&str] = &["fog", "add", "Which way?"];

    /// The pc's p1 writes `about` offline, then a global instruction, which
    /// opens the checkpoint c2: the time c1 was settled is set back, past
    /// the least time between two checkpoints.
    fn opened(about: &[&str]) -> Machines {
        let machines = setup();
        go_offline(&machines.pc);
        write_in(&machines.pc, "p1", about);
        open_checkpoint(&machines.pc, "Read the plan.");
        machines
    }

    /// An entry whose deadline is an hour away.
    fn entry() -> Vec<&'static str> {
        let near = orcnotes_core::clock::seconds_ago(-3600);
        let mut args = vec!["entry", "add", "Test it", "--workflow", "work"];
        args.extend(["--status", "todo", "--deadline", near.leak()]);
        args
    }

    fn open_checkpoint(pc: &Env, instruction: &str) {
        pc.sql(
            "UPDATE checkpoints SET settled_at = '2026-01-01T00:00:00.000Z',
                    opened_write_count = opened_write_count - 1000",
        );
        let add = ["instructions", "add", instruction, "--layer", "global"];
        write_in(pc, "p1", &[&add[..], &["--cadence", "close"]].concat());
    }

    /// The items of p1's checkpoint `id`.
    fn items(pc: &Env, id: &str) -> Vec<Value> {
        let shown = pc.json(&["checkpoint", "show", id, "--session", "p1"]);
        shown["data"]["checkpoint"]["items"]
            .as_array()
            .unwrap_or_else(|| panic!("no items: {shown}"))
            .clone()
    }

    /// [`items`], each by its ID and text.
    fn listed(pc: &Env, id: &str) -> Vec<String> {
        let line = |item: &Value| {
            let text = |field: &str| item[field].as_str().unwrap().to_owned();
            format!("{} {}", text("id"), text("text"))
        };
        items(pc, id).iter().map(line).collect()
    }

    fn settle_item(pc: &Env, item: &str, outcome: &str) {
        let mut args = vec!["checkpoint", "settle", item, "--outcome", outcome];
        if ["on-track", "still-open"].contains(&outcome) {
            args.extend(["--note", "It waits on the mac."]);
        }
        write_in(pc, "p1", &args);
    }

    /// The mac's line reaches the service first, and every machine syncs
    /// again after the pc's rewind.
    fn rewind(machines: &Machines) {
        write(&machines.mac, &["log", "add", "Before it."]);
        machines.sync_all();
        machines.sync_all();
    }

    macro_rules! about {
        ($module:ident, $about:expr, $outcome:expr, $resolve:expr) => {
            mod $module {
                use super::*;

                /// The machines after the rewind, and the checkpoint's items
                /// before it, once `settle` ran.
                fn act(settle: impl Fn(&Env)) -> (Machines, Vec<Value>) {
                    let machines = opened($about);
                    settle(&machines.pc);
                    let before = items(&machines.pc, "c2");
                    rewind(&machines);
                    (machines, before)
                }

                #[test]
                fn then_the_workspaces_sync_goes_on() {
                    let (machines, _) = act(|_| {});

                    assert_eq!(stopped(&machines.pc), json!([]));
                }

                #[test]
                fn then_the_checkpoint_has_the_same_items() {
                    let (machines, before) = act(|_| {});

                    assert_eq!(items(&machines.pc, "c2"), before);
                }

                #[test]
                fn then_the_agent_can_settle_it_and_write_on() {
                    let (machines, _) = act(|_| {});

                    settle_item(&machines.pc, "c2.1", $outcome);
                    settle_item(&machines.pc, "c2.2", "none");

                    write_in(&machines.pc, "p1", LINE);
                }

                #[test]
                fn given_the_item_settled_then_it_stays_settled_the_same_way() {
                    let (machines, before) = act(|pc| settle_item(pc, "c2.1", $outcome));

                    assert_eq!(items(&machines.pc, "c2"), before);
                }

                #[test]
                fn given_the_item_settled_by_a_write_then_it_names_the_same_write() {
                    let (machines, before) = act(|pc| {
                        let subject = items(pc, "c2")[0]["subject"].clone();
                        let subject = subject.as_str().unwrap_or_default();
                        let resolve: Vec<&str> = $resolve
                            .iter()
                            .map(|arg| if *arg == "SUBJECT" { subject } else { *arg })
                            .collect();
                        write_in(pc, "p1", &resolve);
                        assert_eq!(items(pc, "c2")[0]["state"], "settled");
                    });

                    assert_eq!(items(&machines.pc, "c2"), before);
                }
            }
        };
    }

    about!(
        when_a_log_line_is_rewound,
        LINE,
        "no-promise",
        [
            "checkpoint",
            "settle",
            "c2.1",
            "--outcome",
            "follow-up",
            "--follow-up",
            "Check it",
            "--follow-up-next",
            "Check it.",
            "--follow-up-by",
            "agent",
            "--follow-up-workflow",
            "work",
            "--follow-up-status",
            "todo"
        ]
    );
    about!(
        when_an_entry_is_rewound,
        &entry(),
        "on-track",
        ["entry", "deadline", "clear", "SUBJECT", "--reason", WHY]
    );
    about!(
        when_a_fog_item_is_rewound,
        FOG,
        "still-open",
        ["fog", "dismiss", "SUBJECT", "--reason", WHY]
    );

    /// The mac's o1, in a workspace the pc doesn't link, starts after the
    /// pc's rewind.
    fn receives_another_workspace(machines: &Machines) -> bool {
        let Machines { mac, pc, .. } = machines;
        in_other_repo(mac, &["init"]);
        in_other_repo(mac, &["session", "start", "o1", "--harness", "codex"]);
        mac.ok(&["sync", "now"]);
        pc.run(&["sync", "now"]);
        let copies = std::fs::read_dir(pc.data.join("sync").join("machines"));
        copies
            .unwrap()
            .map(|dir| dir.unwrap().path().join("orcnotes.db"))
            .filter(|path| path.exists())
            .any(|path| {
                open(&path)
                    .query_row(
                        "SELECT EXISTS (SELECT 1 FROM sessions WHERE name = 'o1')",
                        [],
                        |row| row.get(0),
                    )
                    .unwrap()
            })
    }

    #[test]
    fn when_the_row_is_rewound_then_another_workspace_still_syncs() {
        let machines = opened(LINE);
        rewind(&machines);

        assert!(receives_another_workspace(&machines));
    }

    /// A constraint the rewind can't get past, which no table has: nothing
    /// may delete a checkpoint's item.
    mod when_the_item_cant_be_set_aside {
        use super::*;

        fn act() -> (Machines, Vec<Value>) {
            let machines = opened(LINE);
            machines.pc.sql(
                "CREATE TRIGGER kept BEFORE DELETE ON checkpoint_items
                 BEGIN SELECT RAISE(ABORT, 'it stays'); END",
            );
            let before = items(&machines.pc, "c2");
            rewind(&machines);
            (machines, before)
        }

        #[test]
        fn then_the_workspaces_sync_stops_saying_why() {
            let (machines, _) = act();

            let status = machines.pc.json(&["sync", "status"]);
            let stopped = &status["data"]["stopped_workspaces"];
            assert_eq!(stopped[0]["workspace"], "repo");
            assert!(stopped.to_string().contains("it stays"), "{stopped}");
        }

        #[test]
        fn then_another_workspace_still_syncs() {
            assert!(receives_another_workspace(&act().0));
        }

        #[test]
        fn then_the_checkpoint_is_as_it_was() {
            let (machines, before) = act();

            assert_eq!(items(&machines.pc, "c2"), before);
        }
    }

    /// The line names e1, which the mac deleted first, so it comes back in
    /// a sync conflict; p1 answered for an older line in c2 before.
    mod when_the_line_comes_back_in_a_conflict {
        use super::*;

        fn act(settled: bool) -> Machines {
            let machines = setup();
            let pc = &machines.pc;
            write_in(pc, "p1", &["log", "add", "An older line."]);
            open_checkpoint(pc, "Read the plan.");
            settle_item(pc, "c2.1", "no-promise");
            settle_item(pc, "c2.2", "none");
            machines.sync_all();
            go_offline(pc);
            write_in(pc, "p1", &["log", "add", "About e1.", "--entry", "e1"]);
            open_checkpoint(pc, "Read it again.");
            if settled {
                settle_item(pc, "c3.1", "no-promise");
                settle_item(pc, "c3.2", "none");
            }
            delete_e1(&machines);
            machines.sync_all();
            machines
        }

        /// What the checkpoint after c3 asks about, once c3 is settled.
        fn asked_next(machines: &Machines) -> Vec<String> {
            settle_item(&machines.pc, "c3.2", "none");
            open_checkpoint(&machines.pc, "Read it once more.");
            listed(&machines.pc, "c4")
        }

        const FRICTION: &str = "Any friction since the last check?";

        #[test]
        fn then_the_checkpoint_keeps_its_other_item() {
            assert_eq!(
                listed(&act(false).pc, "c3"),
                vec![format!("c3.2 {FRICTION}")]
            );
        }

        #[test]
        fn given_it_was_settled_then_its_other_item_is_pending_until_the_conflict_is_settled() {
            let machines = act(true);

            assert_eq!(items(&machines.pc, "c3")[0]["state"], "pending");
        }

        #[test]
        fn given_the_conflict_dropped_then_the_next_checkpoint_asks_about_no_older_line() {
            let machines = act(true);
            assert_eq!(settle(&machines, "--drop")["ok"], true);

            assert_eq!(asked_next(&machines), vec![format!("c4.1 {FRICTION}")]);
        }

        #[test]
        fn given_the_conflict_redone_then_the_next_checkpoint_asks_about_the_line() {
            let machines = act(false);
            write(&machines.mac, &["entry", "restore", "e1", "--reason", WHY]);
            machines.sync_all();
            assert_eq!(settle(&machines, "--redo")["ok"], true);

            assert_eq!(
                asked_next(&machines),
                vec!["c4.1 About e1.".to_owned(), format!("c4.2 {FRICTION}")]
            );
        }

        #[test]
        fn given_it_was_settled_and_the_conflict_redone_then_it_is_settled_again() {
            let machines = act(true);
            write(&machines.mac, &["entry", "restore", "e1", "--reason", WHY]);
            machines.sync_all();
            assert_eq!(settle(&machines, "--redo")["ok"], true);

            write_in(&machines.pc, "p1", LINE);
        }
    }

    /// p1 answers for its line with a follow-up, "Check it" (round 1 of
    /// #302's review).
    mod when_a_follow_up_settles_the_line {
        use super::*;

        const ABOUT_E1: &[&str] = &["log", "add", "I will check e1.", "--entry", "e1"];
        const FRICTION: &str = "Any friction since the last check?";

        fn follow_up(item: &str) -> Vec<&str> {
            let mut args = vec!["checkpoint", "settle", item, "--outcome", "follow-up"];
            args.extend(["--follow-up", "Check it", "--follow-up-next", "Check it."]);
            args.extend(["--follow-up-by", "agent", "--follow-up-workflow", "work"]);
            args.extend(["--follow-up-status", "todo"]);
            args
        }

        /// The entries `conn` holds by the title `title`, each by its global
        /// ID and number, with its versions, latest state, relations and the
        /// lines that made it.
        fn entries(conn: &rusqlite::Connection, title: &str) -> Vec<String> {
            let mut stmt = conn
                .prepare(
                    "SELECT json_array(e.gid, e.number,
                            (SELECT json_group_array(json_array(v.version, v.snapshot))
                               FROM entry_versions v WHERE v.entry_id = e.id),
                            (SELECT json_group_array(k.kind || ' ' || t.gid) FROM links k
                               JOIN entries t ON t.id = k.target_id WHERE k.entry_id = e.id),
                            (SELECT json_group_array(l.gid || ' ' || l.text)
                               FROM log_line_follow_ups f JOIN log_lines l ON l.id = f.log_line_id
                              WHERE f.entry_id = e.id))
                       FROM entries e WHERE e.title = ?1",
                )
                .unwrap();
            stmt.query_map([title], |row| row.get(0))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap()
        }

        /// [`entries`] of the mac, the pc and the box.
        fn held(machines: &Machines, title: &str) -> Vec<Vec<String>> {
            databases(machines)
                .iter()
                .map(|conn| entries(conn, title))
                .collect()
        }

        /// What the pc alone holds of the follow-up, which every machine
        /// must hold: its one entry, about e1, which its line names.
        fn whole(pc: &Env) -> Vec<Vec<String>> {
            let made = entries(&open(&pc.data.join("orcnotes.db")), "Check it");
            assert_eq!(made.len(), 1, "{made:?}");
            assert!(made[0].contains("related_to "), "{made:?}");
            assert!(made[0].contains(" I will check e1."), "{made:?}");
            vec![made; 3]
        }

        /// The last settle of a checkpoint item `env` applied: how.
        fn applied(env: &Env) -> String {
            open(&env.data.join("orcnotes.db"))
                .query_row(
                    "SELECT state FROM sync_applied WHERE kind = 'checkpoint.settle'
                      ORDER BY id DESC LIMIT 1",
                    [],
                    |row| row.get(0),
                )
                .unwrap()
        }

        mod when_the_line_comes_back_in_a_conflict {
            use super::*;

            /// p1 answers for the line about e1, which the mac deleted first,
            /// then `then` writes: the machines, and the follow-up as the pc
            /// held it before.
            fn conflicted(then: impl Fn(&Env)) -> (Machines, Vec<Vec<String>>) {
                let machines = opened(ABOUT_E1);
                let pc = &machines.pc;
                write_in(pc, "p1", &follow_up("c2.1"));
                settle_item(pc, "c2.2", "none");
                then(pc);
                let before = whole(pc);
                delete_e1(&machines);
                machines.sync_all();
                (machines, before)
            }

            fn redone(then: impl Fn(&Env)) -> (Machines, Vec<Vec<String>>) {
                let (machines, before) = conflicted(then);
                write(&machines.mac, &["entry", "restore", "e1", "--reason", WHY]);
                machines.sync_all();
                let settled = settle(&machines, "--redo");
                assert_eq!(settled["ok"], true, "{settled}");
                machines.sync_all();
                (machines, before)
            }

            #[test]
            fn given_it_redone_then_every_machine_holds_the_follow_up_whole_and_once() {
                let (machines, before) = redone(|_| {});

                assert_eq!(held(&machines, "Check it"), before);
            }

            #[test]
            fn given_the_follow_up_edited_and_it_redone_then_every_machine_holds_the_edit() {
                let (machines, before) = redone(|pc| {
                    let number: i64 = open(&pc.data.join("orcnotes.db"))
                        .query_row(
                            "SELECT number FROM entries WHERE title = 'Check it'",
                            [],
                            |row| row.get(0),
                        )
                        .unwrap();
                    let id = format!("e{number}");
                    write_in(pc, "p1", &["entry", "edit", &id, "--body", "Run it twice."]);
                });

                assert_eq!(held(&machines, "Check it"), before);
            }

            #[test]
            fn given_it_redone_then_the_next_checkpoint_doesnt_ask_about_the_line_again() {
                let (machines, _) = redone(|_| {});
                open_checkpoint(&machines.pc, "Read it once more.");

                assert_eq!(listed(&machines.pc, "c3"), vec![format!("c3.1 {FRICTION}")]);
            }

            /// The follow-up goes as any entry the conflict holds does.
            #[test]
            fn given_it_dropped_then_no_machine_holds_the_follow_up_or_an_entry_added_after_it() {
                let (machines, _) = conflicted(|pc| {
                    let mut args = vec!["entry", "add", "Added after", "--workflow", "work"];
                    args.extend(["--status", "todo", "--next-step", "Start."]);
                    args.extend(["--next-by", "agent"]);
                    write_in(pc, "p1", &args);
                });
                let settled = settle(&machines, "--drop");
                assert_eq!(settled["data"]["held"], 4, "{settled}");
                machines.sync_all();

                assert_eq!(
                    (held(&machines, "Check it"), held(&machines, "Added after")),
                    (vec![vec![]; 3], vec![vec![]; 3])
                );
            }
        }

        /// The pc is online, so every settle goes to the service at once,
        /// and the mac applies it at its next sync.
        mod when_it_is_sent {
            use super::*;

            fn log_line() -> Machines {
                let machines = setup();
                write_in(&machines.pc, "p1", ABOUT_E1);
                machines
            }

            /// A global instruction's write opens c2, which no other machine
            /// receives.
            fn opened_outside() -> Machines {
                let machines = log_line();
                open_checkpoint(&machines.pc, "Read the plan.");
                machines
            }

            /// A write of the workspace opens c2, which every machine
            /// receives.
            fn opened_inside() -> Machines {
                let machines = log_line();
                machines.pc.sql(
                    "UPDATE checkpoints SET settled_at = '2026-01-01T00:00:00.000Z',
                            opened_write_count = opened_write_count - 1000",
                );
                write_in(&machines.pc, "p1", &["log", "add", "Next.", "--no-promise"]);
                machines.sync_all();
                machines
            }

            /// Changes the settle the service holds by `set`, as another
            /// build would have written it, and has the mac sync.
            fn arrives_as(machines: &Machines, set: &str) {
                machines.service.execute(&format!(
                    "UPDATE operations SET envelope = {set} WHERE kind = 'checkpoint.settle'
                        AND envelope LIKE '%\"Check it\"%'"
                ));
                machines.mac.ok(&["sync", "now"]);
            }

            fn on_the_mac(machines: &Machines) -> (String, usize) {
                let conn = open(&machines.mac.data.join("orcnotes.db"));
                (applied(&machines.mac), entries(&conn, "Check it").len())
            }

            #[test]
            fn given_no_other_machine_has_the_checkpoint_then_every_one_holds_the_follow_up() {
                let machines = opened_outside();
                write_in(&machines.pc, "p1", &follow_up("c2.1"));
                let before = whole(&machines.pc);
                machines.sync_all();

                assert_eq!(held(&machines, "Check it"), before);
            }

            #[test]
            fn given_every_machine_has_the_checkpoint_then_each_holds_the_follow_up_once() {
                let machines = opened_inside();
                write_in(&machines.pc, "p1", &follow_up("c2.1"));
                let before = whole(&machines.pc);
                machines.sync_all();

                assert_eq!(held(&machines, "Check it"), before);
            }

            #[test]
            fn given_the_mac_has_the_item_settled_already_then_it_is_moot_there() {
                let machines = opened_inside();
                machines.mac.sql(
                    "UPDATE checkpoint_items SET outcome = 'no-promise',
                            settled_at = '2026-01-01T00:00:00.000Z'
                      WHERE log_line_id IS NOT NULL AND outcome IS NULL",
                );
                write_in(&machines.pc, "p1", &follow_up("c2.1"));
                machines.mac.ok(&["sync", "now"]);

                assert_eq!(on_the_mac(&machines), ("moot".to_owned(), 0));
            }

            #[test]
            fn given_it_was_recorded_without_its_line_then_it_is_moot_where_the_item_is_missing() {
                let machines = opened_outside();
                write_in(&machines.pc, "p1", &follow_up("c2.1"));
                arrives_as(
                    &machines,
                    "json_set(json_remove(envelope, '$.body.line'), '$.body.v', 1)",
                );

                assert_eq!(on_the_mac(&machines), ("moot".to_owned(), 0));
            }

            #[test]
            fn given_its_line_is_missing_too_then_it_is_moot() {
                let machines = opened_outside();
                write_in(&machines.pc, "p1", &follow_up("c2.1"));
                arrives_as(&machines, "json_set(envelope, '$.body.line', 'gone')");

                assert_eq!(on_the_mac(&machines), ("moot".to_owned(), 0));
            }

            #[test]
            fn given_another_outcome_then_it_is_moot_where_the_item_is_missing() {
                let machines = opened_outside();
                settle_item(&machines.pc, "c2.1", "no-promise");
                machines.mac.ok(&["sync", "now"]);

                assert_eq!(on_the_mac(&machines), ("moot".to_owned(), 0));
            }

            /// The settle the pc recorded last: its body version, and
            /// whether it names a line.
            fn recorded(pc: &Env) -> (i64, bool) {
                open(&pc.data.join("orcnotes.db"))
                    .query_row(
                        "SELECT json_extract(envelope, '$.body.v'),
                                json_extract(envelope, '$.body.line') IS NOT NULL
                           FROM sync_outbox WHERE kind = 'checkpoint.settle'
                          ORDER BY rowid DESC LIMIT 1",
                        [],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )
                    .unwrap()
            }

            #[test]
            fn then_it_is_recorded_at_body_version_3_with_its_line() {
                let machines = opened_outside();
                write_in(&machines.pc, "p1", &follow_up("c2.1"));

                assert_eq!(recorded(&machines.pc), (3, true));
            }

            #[test]
            fn given_another_outcome_then_it_is_recorded_at_body_version_1() {
                let machines = opened_outside();
                settle_item(&machines.pc, "c2.1", "no-promise");

                assert_eq!(recorded(&machines.pc), (1, false));
            }

            #[test]
            fn given_it_records_friction_then_it_is_recorded_at_body_version_2() {
                let machines = opened_outside();
                let mut args = vec!["checkpoint", "settle", "c2.2", "--outcome", "recorded"];
                args.extend(["--friction-kind", "shell", "--friction-key", "shell:quote"]);
                write_in(&machines.pc, "p1", &args);

                assert_eq!(recorded(&machines.pc), (2, false));
            }
        }

        /// A command is never a replay, so it makes nothing without its item.
        mod when_the_command_names_an_item_it_cant_settle {
            use super::*;

            /// The refusal of settling `item`, and how many follow-ups the pc
            /// holds after it.
            fn refused(pc: &Env, item: &str) -> (Value, usize) {
                let refused = attempt_in(pc, "p1", &follow_up(item));
                let conn = open(&pc.data.join("orcnotes.db"));
                (
                    refused["error"]["code"].clone(),
                    entries(&conn, "Check it").len(),
                )
            }

            #[test]
            fn given_no_such_item_then_it_is_refused_and_makes_no_entry() {
                let machines = opened(LINE);

                assert_eq!(
                    refused(&machines.pc, "c9.1"),
                    (json!("CHECKPOINT_ITEM_NOT_PENDING"), 0)
                );
            }

            #[test]
            fn given_the_item_already_settled_so_then_it_is_refused_and_makes_no_second_entry() {
                let machines = opened(LINE);
                write_in(&machines.pc, "p1", &follow_up("c2.1"));

                assert_eq!(
                    refused(&machines.pc, "c2.1"),
                    (json!("CHECKPOINT_ITEM_NOT_PENDING"), 1)
                );
            }
        }
    }
}

/// Issue #277: the pc's change names what the mac took away first.
mod given_a_change_naming_what_another_machine_took_away {
    use super::*;

    const ADD_ENTRY: &[&str] = &[
        "entry",
        "add",
        "Check the parser",
        "--workflow",
        "side",
        "--status",
        "held",
    ];
    /// It names the status alone, not the workflow.
    const MOVE_ENTRY: &[&str] = &["entry", "status", "e12", "held"];
    const FOLLOW_UP: &[&str] = &[
        "log",
        "add",
        "Read the parser.",
        "--follow-up",
        "Check the parser",
        "--follow-up-next",
        "Run it",
        "--follow-up-by",
        "agent",
        "--follow-up-workflow",
        "side",
        "--follow-up-status",
        "held",
    ];

    /// The mac makes the change `$removal`; before receiving it, the pc
    /// makes `$change`, naming what went, and a line after it; and every
    /// machine catches up. The conflict has the code `$code`, and its
    /// refusal says `$says`.
    macro_rules! names {
        ($module:ident, $removal:expr, $change:expr, $code:expr, $says:expr) => {
            mod $module {
                use super::*;

                fn act() -> Machines {
                    let machines = setup();
                    write(&machines.mac, $removal);
                    write(&machines.pc, $change);
                    write(&machines.pc, &["log", "add", "Written after it."]);
                    machines.sync_all();
                    machines
                }

                #[test]
                fn then_every_machine_lists_it_by_its_code_saying_what_took_it_away() {
                    let machines = act();

                    let listed: Vec<(Value, bool)> = [&machines.mac, &machines.pc, &machines.bx]
                        .into_iter()
                        .flat_map(conflicts)
                        .map(|conflict| {
                            let says = conflict["message"].as_str().unwrap().contains($says);
                            (conflict["code"].clone(), says)
                        })
                        .collect();
                    assert_eq!(
                        listed,
                        vec![(json!($code), true); 3],
                        "{:?}",
                        conflicts(&machines.pc)
                    );
                }

                #[test]
                fn then_the_pc_is_offered_only_the_drop() {
                    let machines = act();

                    let conflict = the_conflict(&machines);
                    assert_eq!(
                        conflict["commands"],
                        json!([format!(
                            "orcnotes sync settle {} --drop --reason <why>",
                            conflict["id"].as_str().unwrap()
                        )])
                    );
                }

                #[test]
                fn when_the_pc_redoes_it_then_the_refusal_says_what_took_it_away() {
                    let machines = act();

                    let error = settle(&machines, "--redo")["error"].clone();

                    assert_eq!(error["code"], "INVALID_INPUT", "{error}");
                    assert!(
                        error["message"].as_str().unwrap().contains($says),
                        "{error}"
                    );
                }

                #[test]
                fn when_the_pc_drops_it_then_no_machine_lists_a_conflict() {
                    let machines = act();

                    settle(&machines, "--drop");
                    machines.sync_all();

                    let listed: Vec<Value> = [&machines.mac, &machines.pc, &machines.bx]
                        .into_iter()
                        .flat_map(conflicts)
                        .collect();
                    assert_eq!(listed, Vec::<Value>::new());
                }

                #[test]
                fn when_the_pc_drops_it_then_every_database_holds_the_workspace_alike() {
                    let machines = act();

                    settle(&machines, "--drop");
                    machines.sync_all();

                    assert_eq!(differences(&machines), Vec::<String>::new());
                }
            }
        };
    }

    names!(
        when_a_status_it_regroups_was_merged,
        MERGE,
        SET_GROUP,
        "STATUS_NOT_FOUND",
        "merged into 'open'"
    );
    names!(
        when_a_status_it_regroups_was_removed,
        REMOVE,
        SET_GROUP,
        "STATUS_NOT_FOUND",
        "removed, its entries moved to 'open'"
    );
    names!(
        when_a_workflow_it_changes_was_deleted,
        DELETE,
        SET_GROUP,
        "WORKFLOW_NOT_FOUND",
        "workflow 'side'"
    );
    names!(
        when_an_entry_moves_to_a_status_of_a_deleted_workflow,
        DELETE,
        MOVE_ENTRY,
        "STATUS_NOT_FOUND",
        "deleted with its workflow 'side'"
    );
    names!(
        when_an_entry_is_added_in_a_merged_status,
        MERGE,
        ADD_ENTRY,
        "STATUS_NOT_FOUND",
        "merged into 'open'"
    );
    names!(
        when_a_follow_up_is_added_in_a_removed_status,
        REMOVE,
        FOLLOW_UP,
        "STATUS_NOT_FOUND",
        "removed, its entries moved to 'open'"
    );
}

/// A conflict over something else holds a later change that names what went
/// since: a redo would be refused at that change every time.
mod given_a_conflict_holding_a_later_change_naming_a_merged_status {
    use super::*;

    fn act() -> Machines {
        let machines = setup();
        delete_e1(&machines);
        write(&machines.mac, MERGE);
        write_about_e1_and_held(&machines);
        machines.sync_all();
        machines
    }

    #[test]
    fn when_the_pc_redoes_it_then_the_refusal_says_what_took_it_away() {
        let error = settle(&act(), "--redo")["error"].clone();

        assert!(
            error["message"]
                .as_str()
                .unwrap()
                .contains("merged into 'open'"),
            "{error}"
        );
    }

    #[test]
    fn then_every_machine_lists_it_with_its_own_refusal_and_what_took_the_status_away() {
        let machines = act();

        let said: Vec<(bool, usize)> = [&machines.mac, &machines.pc, &machines.bx]
            .into_iter()
            .flat_map(conflicts)
            .map(|conflict| {
                let message = conflict["message"].as_str().unwrap();
                (
                    message.contains("e1 is deleted"),
                    message.matches("merged into 'open'").count(),
                )
            })
            .collect();
        assert_eq!(said, vec![(true, 1); 3], "{:?}", conflicts(&machines.pc));
    }

    #[test]
    fn then_the_pc_reads_what_took_the_status_away_once() {
        let text = act().pc.ok(&["sync", "show"]).stdout;

        assert_eq!(text.matches("merged into 'open'").count(), 1, "{text}");
    }
}

/// The conflict's own refusal says what took the row away.
mod given_a_conflict_over_a_change_naming_a_merged_status {
    use super::*;

    fn act() -> Machines {
        let machines = setup();
        write(&machines.mac, MERGE);
        write(&machines.pc, SET_GROUP);
        machines.sync_all();
        machines
    }

    #[test]
    fn then_the_pc_reads_what_took_the_status_away_once() {
        let text = act().pc.ok(&["sync", "show"]).stdout;

        assert_eq!(text.matches("merged into 'open'").count(), 1, "{text}");
    }

    #[test]
    fn then_its_message_says_what_took_the_status_away_once() {
        let conflict = the_conflict(&act());

        let message = conflict["message"].as_str().unwrap();
        assert_eq!(
            message.matches("merged into 'open'").count(),
            1,
            "{message}"
        );
    }

    #[test]
    fn when_its_session_writes_then_the_refusal_says_what_took_the_status_away_once() {
        let error = attempt(&act().pc, &["log", "add", "Written later."])["error"].clone();

        let message = error["message"].as_str().unwrap();
        assert_eq!(
            message.matches("merged into 'open'").count(),
            1,
            "{message}"
        );
    }
}

/// Review round 1 of PR #290: the pc's own removal isn't final until the
/// service numbers it, as it may itself conflict where it's ordered, and
/// the row is back.
mod given_a_conflict_holding_a_later_change_naming_a_status_the_pc_removes {
    use super::*;

    /// p1's conflict over e1 holds its later change of `held`, and the pc
    /// has a second session, p2.
    fn held() -> Machines {
        let machines = setup();
        machines
            .pc
            .ok(&["session", "start", "p2", "--harness", "codex"]);
        machines.pc.ack_pending("p2");
        delete_e1(&machines);
        write_about_e1_and_held(&machines);
        machines.sync_all();
        machines
    }

    /// The pc's p2 removes `held` while the pc can't reach the service.
    fn remove_offline(machines: &Machines) {
        go_offline(&machines.pc);
        write_in(&machines.pc, "p2", REMOVE);
        go_offline(&machines.pc);
    }

    mod when_the_service_has_not_numbered_the_removal {
        use super::*;

        #[test]
        fn then_the_pc_is_offered_the_redo_and_the_drop() {
            let machines = held();

            remove_offline(&machines);

            assert_eq!(offered(&machines), ["--redo", "--drop"]);
        }

        #[test]
        fn when_the_pc_redoes_it_then_the_refusal_leaves_both_settles() {
            let machines = held();
            remove_offline(&machines);

            let error = settle_of(&machines, "p1", "--redo")["error"].clone();

            let message = error["message"].as_str().unwrap();
            assert!(
                message.contains("redo it again") && !message.contains("never comes back"),
                "{message}"
            );
        }

        /// Review round 2 of PR #290: only the removal is in the redo's
        /// way, and syncing may take it back.
        #[test]
        fn given_e1_restored_when_the_pc_redoes_it_then_the_refusal_says_to_sync_and_look_again() {
            let machines = held();
            write(&machines.mac, &["entry", "restore", "e1", "--reason", WHY]);
            machines.sync_all();
            remove_offline(&machines);
            let id = conflict_of(&machines, "p1")["id"]
                .as_str()
                .unwrap()
                .to_owned();

            let error = settle_of(&machines, "p1", "--redo")["error"].clone();

            let message = error["message"].as_str().unwrap();
            assert!(
                message.contains("this machine's own removal isn't confirmed yet")
                    && message.contains(&format!(
                        "run `orcnotes sync now`, then `orcnotes sync show {id}`, before settling"
                    ))
                    && !message.contains("put right")
                    && !message.contains("--drop"),
                "{message}"
            );
        }
    }

    #[test]
    fn when_the_service_numbers_the_removal_then_the_pc_is_offered_only_the_drop() {
        let machines = held();
        remove_offline(&machines);

        machines.sync_all();

        assert_eq!(offered(&machines), ["--drop"]);
    }

    #[test]
    fn when_the_removal_conflicts_itself_then_the_pc_is_offered_the_redo_and_the_drop() {
        let machines = held();
        write(
            &machines.mac,
            &[
                "workflow",
                "status",
                "remove",
                "side",
                "open",
                "--move-to",
                "held",
                "--reason",
                WHY,
            ],
        );
        remove_offline(&machines);

        machines.sync_all();

        assert_eq!(offered(&machines), ["--redo", "--drop"]);
    }

    /// The removal is numbered, but waited in a conflict of p2's, whose
    /// redo applied it and isn't numbered: rewinding that redo takes the
    /// removal back too.
    mod given_the_removal_waited_in_a_conflict_the_pc_redoes {
        use super::*;

        fn redone_offline() -> Machines {
            let machines = setup();
            let Machines { mac, pc, .. } = &machines;
            pc.ok(&["session", "start", "p2", "--harness", "codex"]);
            pc.ack_pending("p2");
            delete_e1(&machines);
            write_about_e1_and_held(&machines);
            write_in(
                pc,
                "p2",
                &[
                    "log",
                    "add",
                    "Also about e1.",
                    "--entry",
                    "e1",
                    "--no-promise",
                ],
            );
            write_in(pc, "p2", REMOVE);
            machines.sync_all();
            write(mac, &["entry", "restore", "e1", "--reason", WHY]);
            machines.sync_all();
            go_offline(pc);
            let redone = settle_of(&machines, "p2", "--redo");
            assert_eq!(redone["ok"], true, "{redone}");
            go_offline(pc);
            machines
        }

        #[test]
        fn when_the_service_has_not_numbered_the_redo_then_the_pc_is_offered_both_settles() {
            let machines = redone_offline();

            assert_eq!(offered(&machines), ["--redo", "--drop"]);
        }

        #[test]
        fn when_the_service_numbers_the_redo_then_the_pc_is_offered_only_the_drop() {
            let machines = redone_offline();

            machines.sync_all();

            assert_eq!(offered(&machines), ["--drop"]);
        }
    }
}

/// The mac drops and deletes e1.
fn delete_e1(machines: &Machines) {
    let mac = &machines.mac;
    write(mac, &["entry", "status", "e1", "dropped", "--reason", WHY]);
    write(mac, &["entry", "delete", "e1", "--reason", WHY]);
}

/// The pc's p1 writes a line about e1, then changes `side`'s `held`.
fn write_about_e1_and_held(machines: &Machines) {
    let pc = &machines.pc;
    write(pc, &["log", "add", "About e1.", "--entry", "e1"]);
    write(pc, SET_GROUP);
}

/// The settles the pc is offered for p1's conflict.
fn offered(machines: &Machines) -> Vec<&'static str> {
    let conflict = conflict_of(machines, "p1");
    conflict["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|command| match command.as_str().unwrap() {
            redo if redo.contains(" --redo ") => "--redo",
            _ => "--drop",
        })
        .collect()
}

/// The three machines, caught up.
struct Machines {
    service: SyncService,
    mac: Env,
    pc: Env,
    bx: Env,
}

impl Machines {
    /// Each machine syncs, the mac first, then the mac and pc again, so
    /// every machine has received every operation.
    fn sync_all(&self) {
        for env in [&self.mac, &self.pc, &self.mac, &self.pc, &self.bx] {
            env.ok(&["sync", "now"]);
        }
    }
}

/// The mac, with `repo`, its session s1 and the entry e1 in `work`, the
/// workflow `spare` with one status and no entries, and the workflow `side`, whose statuses
/// `held`, with the entry e2, and `open` lead to its `shut`; the pc, linked
/// to it, with its session p1 and the entry e12 in `side`'s `open`; and the
/// box; all caught up.
fn setup() -> Machines {
    let service = SyncService::start();
    let checkout = || {
        let env = Env::new();
        std::fs::write(
            env.repo.join(".git/config"),
            "[core]\n\tbare = false\n[remote \"origin\"]\n\turl = git@github.com:Acme/App.git\n",
        )
        .unwrap();
        env
    };
    let join = |env: &Env, name: &str| {
        let (_, token) = service.add_machine(name);
        let url = service.url();
        env.ok(&[
            "sync",
            "connect",
            &url,
            "--token",
            &token,
            "--share-workspaces",
        ]);
        env.ok(&["sync", "now"]);
    };
    let mac = checkout();
    mac.ok(&["init"]);
    mac.ok(&["session", "start", "s1", "--harness", "claude-code"]);
    mac.ack_pending("s1");
    write(
        &mac,
        &[
            "entry",
            "add",
            "Ship the parser",
            "--workflow",
            "work",
            "--status",
            "todo",
        ],
    );
    for name in ["spare", "side"] {
        write(&mac, &["workflow", "create", name]);
        let status = |status: &str, group: &str| {
            write(
                &mac,
                &["workflow", "status", "add", name, status, "--group", group],
            );
        };
        let transition = |from: &str, to: &str| {
            write(
                &mac,
                &[
                    "workflow",
                    "transition",
                    "add",
                    name,
                    "--from",
                    from,
                    "--to",
                    to,
                ],
            );
        };
        status("shut", "done");
        transition("any", "shut");
        if name == "spare" {
            continue;
        }
        status("open", "in_progress");
        status("held", "waiting");
        transition("open", "held");
        transition("held", "open");
    }
    write(
        &mac,
        &[
            "entry",
            "add",
            "Hold the parser",
            "--workflow",
            "side",
            "--status",
            "held",
        ],
    );
    join(&mac, "mac");
    let pc = checkout();
    join(&pc, "pc");
    pc.ok(&[
        "workspace",
        "link",
        "repo",
        "--reason",
        "Work on it here too.",
    ]);
    pc.ok(&["session", "start", "p1", "--harness", "codex"]);
    pc.ack_pending("p1");
    write(
        &pc,
        &[
            "entry",
            "add",
            "Open the parser",
            "--workflow",
            "side",
            "--status",
            "open",
        ],
    );
    let bx = checkout();
    join(&bx, "box");
    let machines = Machines {
        service,
        mac,
        pc,
        bx,
    };
    machines.sync_all();
    machines
}

/// The session `env` writes in: the mac's s1, or the pc's p1.
fn session_of(env: &Env) -> &'static str {
    let mine: bool = open(&env.data.join("orcnotes.db"))
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM sessions s JOIN machines m ON m.id = s.machine_id
                             WHERE s.name = 'p1' AND m.gid = (SELECT value FROM sync_state
                                                               WHERE key = 'this_machine'))",
            [],
            |row| row.get(0),
        )
        .unwrap();
    if mine { "p1" } else { "s1" }
}

/// Runs a write with `--json` in `env`'s own session, whatever its outcome,
/// and returns its envelope.
fn attempt(env: &Env, args: &[&str]) -> Value {
    let mut all = args.to_vec();
    if args[0] == "log" && !args.contains(&"--follow-up") {
        all.push("--no-promise");
    }
    attempt_in(env, session_of(env), &all)
}

/// [`attempt`] in `session`, with `args` as they are.
fn attempt_in(env: &Env, session: &str, args: &[&str]) -> Value {
    let mut all = vec!["--json", "--session", session];
    all.extend_from_slice(args);
    env.run(&all).json()
}

/// [`attempt`], requiring success.
fn write(env: &Env, args: &[&str]) {
    let answer = attempt(env, args);
    assert_eq!(answer["ok"], true, "{args:?}: {answer}");
}

/// [`attempt_in`], requiring success.
fn write_in(env: &Env, session: &str, args: &[&str]) {
    let answer = attempt_in(env, session, args);
    assert_eq!(answer["ok"], true, "{args:?}: {answer}");
}

/// The refusals of a line the mac and the pc each write now.
fn refused_writes(machines: &Machines) -> Vec<Value> {
    [&machines.mac, &machines.pc]
        .into_iter()
        .map(|env| attempt(env, &["log", "add", "Written later."])["error"].clone())
        .filter(|error| !error.is_null())
        .collect()
}

/// The workspaces whose sync stopped on `env`.
fn stopped(env: &Env) -> Value {
    let conn = open(&env.data.join("orcnotes.db"));
    let mut stmt = conn
        .prepare("SELECT value FROM sync_state WHERE key LIKE '%stopped:%'")
        .unwrap();
    stmt.query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .map(Result::unwrap)
        .map(Value::from)
        .collect()
}

/// Makes the workflow `name` of `repo` on `env`, with one status an entry can
/// end in.
fn workflow(env: &Env, name: &str) {
    write(env, &["workflow", "create", name]);
    write(
        env,
        &["workflow", "status", "add", name, "over", "--group", "done"],
    );
}

/// Deletes the workflow `name` of `repo`, which holds no entry, on `env`.
fn delete_workflow(env: &Env, name: &str) {
    write(
        env,
        &[
            "workflow",
            "delete",
            name,
            "--move-to",
            "work:todo",
            "--reason",
            WHY,
        ],
    );
}

/// Runs a command in `env`'s other repository, a workspace of its own,
/// requiring success.
fn in_other_repo(env: &Env, args: &[&str]) {
    in_repo(env, "other", args);
}

/// Runs a command in `env`'s repository `name`, requiring success.
fn in_repo(env: &Env, name: &str, args: &[&str]) {
    let other = env.root.path().join(name);
    std::fs::create_dir_all(other.join(".git")).unwrap();
    let run = env.run_with(&other, args, &[]);
    assert_eq!(run.code, 0, "{args:?}: {}{}", run.stdout, run.stderr);
}

/// The row IDs `table` holds in `env`'s database.
fn row_ids(env: &Env, table: &str) -> Vec<i64> {
    let conn = open(&env.data.join("orcnotes.db"));
    let mut stmt = conn
        .prepare(&format!("SELECT rowid FROM {table} ORDER BY rowid"))
        .unwrap();
    stmt.query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

/// The workflows, statuses, transitions and pending instructions of `env`'s
/// other repository, with their row IDs.
fn other_rows(env: &Env) -> Vec<String> {
    let conn = open(&env.data.join("orcnotes.db"));
    let mut rows = Vec::new();
    for sql in [
        "SELECT json_array('workflow', f.id, f.gid, f.name)
           FROM workflows f JOIN workspaces w ON w.id = f.workspace_id WHERE w.name = 'other'",
        "SELECT json_array('status', s.id, s.gid, s.workflow_id, s.name)
           FROM statuses s JOIN workflows f ON f.id = s.workflow_id
           JOIN workspaces w ON w.id = f.workspace_id WHERE w.name = 'other'",
        "SELECT json_array('transition', t.id, t.gid, t.from_status_id, t.to_status_id)
           FROM transitions t JOIN workflows f ON f.id = t.workflow_id
           JOIN workspaces w ON w.id = f.workspace_id WHERE w.name = 'other'",
        "SELECT json_array('pending', p.rowid, s.gid, p.instruction_id)
           FROM pending_instructions p JOIN sessions s ON s.id = p.session_id
           JOIN workspaces w ON w.id = s.workspace_id WHERE w.name = 'other'",
    ] {
        let mut stmt = conn.prepare(sql).unwrap();
        rows.extend(
            stmt.query_map([], |row| row.get::<_, String>(0))
                .unwrap()
                .map(Result::unwrap),
        );
    }
    rows
}

/// Marks `env` unable to reach its service, so its writes wait unsent until
/// it runs `sync now`.
fn go_offline(env: &Env) {
    env.sql(&format!(
        "INSERT INTO sync_state (key, value) VALUES ('{}', '{}')
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        orcnotes_core::sync::outbox::SEND_FAILED_KEY,
        orcnotes_core::clock::now()
    ));
}

/// The sync conflicts `env` lists.
fn conflicts(env: &Env) -> Vec<Value> {
    env.json(&["sync", "show"])["data"]["conflicts"]
        .as_array()
        .unwrap()
        .clone()
}

/// The one sync conflict the pc lists.
fn the_conflict(machines: &Machines) -> Value {
    let listed = conflicts(&machines.pc);
    assert_eq!(listed.len(), 1, "{listed:?}");
    listed[0].clone()
}

/// The pc's conflict holding its session `session`.
fn conflict_of(machines: &Machines, session: &str) -> Value {
    let listed = conflicts(&machines.pc);
    listed
        .iter()
        .find(|conflict| conflict["session"] == session)
        .unwrap_or_else(|| panic!("no conflict holds {session}: {listed:?}"))
        .clone()
}

/// The pc settles its one conflict `how`, whatever its outcome: the
/// settle's envelope.
fn settle(machines: &Machines, how: &str) -> Value {
    settle_as(machines, &the_conflict(machines), how)
}

/// The pc settles the conflict holding `session` `how`, as [`settle`] does.
fn settle_of(machines: &Machines, session: &str, how: &str) -> Value {
    settle_as(machines, &conflict_of(machines, session), how)
}

fn settle_as(machines: &Machines, conflict: &Value, how: &str) -> Value {
    let id = conflict["id"].as_str().unwrap();
    machines
        .pc
        .run(&["--json", "sync", "settle", id, how, "--reason", WHY])
        .json()
}

fn open(path: &std::path::Path) -> rusqlite::Connection {
    rusqlite::Connection::open(path).unwrap()
}

/// The databases that hold `repo`: the mac's, the pc's, and the box's copy.
fn databases(machines: &Machines) -> [rusqlite::Connection; 3] {
    let copies = machines.bx.data.join("sync").join("machines");
    let copy = std::fs::read_dir(copies)
        .unwrap()
        .map(|dir| dir.unwrap().path().join("orcnotes.db"))
        .find(|path| {
            path.exists()
                && open(path)
                    .query_row(
                        "SELECT COUNT(*) FROM workspaces WHERE name = 'repo'",
                        [],
                        |row| row.get::<_, i64>(0),
                    )
                    .unwrap()
                    > 0
        })
        .expect("the box holds no copy of the mac");
    [
        open(&machines.mac.data.join("orcnotes.db")),
        open(&machines.pc.data.join("orcnotes.db")),
        open(&copy),
    ]
}

/// Whether each database holds every line of `lines`, and whether what
/// `removal` took away is gone from it.
fn holding(machines: &Machines, lines: &[&str], removal: &[&str]) -> Vec<(bool, bool)> {
    let gone = if removal[1] == "delete" {
        format!(
            "SELECT COUNT(*) = 0 FROM workflows WHERE name = '{}'",
            removal[2]
        )
    } else {
        format!(
            "SELECT COUNT(*) = 0 FROM statuses s JOIN workflows w ON w.id = s.workflow_id
              WHERE w.name = '{}' AND s.name = '{}'",
            removal[3], removal[4]
        )
    };
    databases(machines)
        .iter()
        .map(|conn| {
            let holds = lines.iter().all(|line| {
                conn.query_row(
                    "SELECT COUNT(*) = 1 FROM log_lines WHERE text = ?1",
                    [line],
                    |row| row.get(0),
                )
                .unwrap()
            });
            (holds, conn.query_row(&gone, [], |row| row.get(0)).unwrap())
        })
        .collect()
}

/// How the pc's database and the box's copy differ from the mac's: each row
/// of the workspace's work, workflows, history and sync conflicts only one
/// of the two holds, named by global ID, local row IDs aside.
fn differences(machines: &Machines) -> Vec<String> {
    let rows = |conn: &rusqlite::Connection| -> Vec<String> {
        let mut rows = Vec::new();
        for sql in [
            "SELECT json_array('workflow', gid, name) FROM workflows WHERE workspace_id = REPO",
            "SELECT json_array('status', s.gid, w.gid, s.name, s.status_group, s.position)
               FROM statuses s JOIN workflows w ON w.id = s.workflow_id
              WHERE w.workspace_id = REPO",
            "SELECT json_array('transition', t.gid, w.gid, f.gid, o.gid, t.requires_reason)
               FROM transitions t JOIN workflows w ON w.id = t.workflow_id
               LEFT JOIN statuses f ON f.id = t.from_status_id
               JOIN statuses o ON o.id = t.to_status_id
              WHERE w.workspace_id = REPO",
            "SELECT json_array('change', w.gid, c.workflow_name, s.gid, c.change, c.changed_at)
               FROM workflow_changes c LEFT JOIN workflows w ON w.id = c.workflow_id
               LEFT JOIN sessions s ON s.id = c.session_id
              WHERE c.workspace_id = REPO",
            "SELECT json_array('entry', e.gid, e.number, e.title, st.gid, s.gid, e.version)
               FROM entries e JOIN statuses st ON st.id = e.status_id
               JOIN sessions s ON s.id = e.session_id
              WHERE e.workspace_id = REPO",
            "SELECT json_array('version', e.gid, v.version, v.changed, v.snapshot)
               FROM entry_versions v JOIN entries e ON e.id = v.entry_id
              WHERE e.workspace_id = REPO",
            "SELECT json_array('line', l.gid, s.gid, l.text)
               FROM log_lines l JOIN sessions s ON s.id = l.session_id
              WHERE s.workspace_id = REPO",
            "SELECT json_array('session', gid, name, write_count) FROM sessions
              WHERE workspace_id = REPO",
            "SELECT json_array('pending', s.gid, i.gid, p.moment)
               FROM pending_instructions p JOIN sessions s ON s.id = p.session_id
               JOIN instructions i ON i.id = p.instruction_id
              WHERE s.workspace_id = REPO",
            "SELECT json_array('conflict', number, code, message, settlement) FROM sync_conflicts",
        ] {
            let mut stmt = conn
                .prepare(&sql.replace("REPO", "(SELECT id FROM workspaces WHERE name = 'repo')"))
                .unwrap();
            rows.extend(
                stmt.query_map([], |row| row.get::<_, String>(0))
                    .unwrap()
                    .map(Result::unwrap),
            );
        }
        rows
    };
    let [mac, pc, copy] = databases(machines).map(|conn| rows(&conn));
    let mut found = Vec::new();
    for (name, other) in [("the pc", &pc), ("the box's copy", &copy)] {
        found.extend(
            mac.iter()
                .filter(|row| !other.contains(row))
                .map(|row| format!("only the mac, not {name}: {row}")),
        );
        found.extend(
            other
                .iter()
                .filter(|row| !mac.contains(row))
                .map(|row| format!("only {name}, not the mac: {row}")),
        );
    }
    found
}
