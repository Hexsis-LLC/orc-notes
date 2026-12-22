//! What the other machines make of a machine-level write in a linked
//! workspace's session (issue #303, ADR 0019), through the in-process sync
//! service: the mac, whose workspace `repo` is, with the session `mac1` in
//! it; the pc, which links it, with the session `pc1`; and the box, which
//! holds both machines in read-only copies. Each machine has a workspace of
//! its own too, `macown`, `pcown` and `boxown`, linked nowhere.
//!
//! Such a write names no workspace, so it goes to the read-only copy of the
//! machine that wrote it. The mac's and the box's copies of the pc don't hold
//! `repo`, which is the mac's, and nor does the pc's copy of the mac, since
//! the pc holds `repo` in its own database. The box's copy of the mac does.

mod support;

use support::Env;
use support::sync_service::SyncService;

const PLAN: &str = "Read the plan.";
const NEW_TEXT: &str = "Read the new plan.";
const LATER: &str = "Written later.";
const WHY: &str = "Because the test needs it.";

/// A global instruction every new session follows.
const ADD_GLOBAL: &[&str] = &[
    "instructions",
    "add",
    PLAN,
    "--layer",
    "global",
    "--cadence",
    "start",
];
/// The same for sessions in codex, the harness of every session here.
const ADD_HARNESS: &[&str] = &[
    "instructions",
    "add",
    PLAN,
    "--layer",
    "harness",
    "--harness",
    "codex",
    "--cadence",
    "start",
];

mod given_a_workspace_linked_on_the_pc {
    use super::*;

    fn setup() -> Machines {
        Machines::new()
    }

    mod when_a_global_instruction_is_added_in_it {
        use super::*;

        mod on_the_pc {
            use super::*;

            fn act() -> Machines {
                setup().written_on_the_pc(ADD_GLOBAL)
            }

            #[test]
            fn then_a_new_session_on_the_box_follows_it() {
                assert!(follows(&act().bx, PLAN));
            }

            #[test]
            fn then_a_new_session_on_the_mac_follows_it() {
                assert!(follows(&act().mac, PLAN));
            }

            #[test]
            fn then_the_pcs_later_line_in_its_own_workspace_reaches_the_box() {
                assert!(reads_later_line(&act().bx, "pc"));
            }

            #[test]
            fn then_the_pcs_later_line_in_its_own_workspace_reaches_the_mac() {
                assert!(reads_later_line(&act().mac, "pc"));
            }

            #[test]
            fn then_a_machine_that_joins_later_follows_it() {
                assert!(follows(&act().joined_later(), PLAN));
            }

            #[test]
            fn then_the_pcs_later_line_reaches_a_machine_that_joins_later() {
                assert!(reads_later_line(&act().joined_later(), "pc"));
            }
        }

        mod on_the_mac {
            use super::*;

            fn act() -> Machines {
                setup().written_on_the_mac(ADD_GLOBAL)
            }

            #[test]
            fn then_a_new_session_on_the_box_follows_it() {
                assert!(follows(&act().bx, PLAN));
            }

            #[test]
            fn then_a_new_session_on_the_pc_follows_it() {
                assert!(follows(&act().pc, PLAN));
            }

            #[test]
            fn then_the_macs_later_line_in_its_own_workspace_reaches_the_box() {
                assert!(reads_later_line(&act().bx, "mac"));
            }

            #[test]
            fn then_the_macs_later_line_in_its_own_workspace_reaches_the_pc() {
                assert!(reads_later_line(&act().pc, "mac"));
            }

            #[test]
            fn then_a_machine_that_joins_later_follows_it() {
                assert!(follows(&act().joined_later(), PLAN));
            }
        }
    }

    mod when_a_harness_instruction_is_added_in_it {
        use super::*;

        #[test]
        fn on_the_pc_then_a_new_session_on_the_box_follows_it() {
            let machines = setup().written_on_the_pc(ADD_HARNESS);

            assert!(follows(&machines.bx, PLAN));
        }

        #[test]
        fn on_the_mac_then_a_new_session_on_the_pc_follows_it() {
            let machines = setup().written_on_the_mac(ADD_HARNESS);

            assert!(follows(&machines.pc, PLAN));
        }
    }

    /// The write carries out an instruction of `repo`, so the operation
    /// records an acknowledgement in the session too.
    mod when_the_pc_adds_a_global_instruction_that_carries_one_out {
        use super::*;

        fn act() -> Machines {
            let machines = setup();
            let pc = &machines.pc;
            let every = [
                "instructions",
                "add",
                "Check it.",
                "--layer",
                "workspace",
                "--cadence",
                "every:1",
            ];
            write(pc, "repo", "pc1", &every);
            write(pc, "repo", "pc1", &["log", "add", "One.", "--no-promise"]);
            let pending = pending(pc, "repo", "pc1");
            let id = pending[0]["id"].as_str().unwrap();
            machines.written_on_the_pc(&[ADD_GLOBAL, &["--for", id]].concat())
        }

        #[test]
        fn then_a_new_session_on_the_box_follows_it() {
            assert!(follows(&act().bx, PLAN));
        }

        #[test]
        fn then_the_pcs_later_line_in_its_own_workspace_reaches_the_box() {
            assert!(reads_later_line(&act().bx, "pc"));
        }

        #[test]
        fn then_the_pcs_later_edit_of_it_reaches_the_box() {
            let machines = act();
            let id = id_of(&machines.pc, PLAN);

            let machines =
                machines.written_on_the_pc(&["instructions", "edit", &id, "--text", NEW_TEXT]);

            assert!(follows(&machines.bx, NEW_TEXT));
        }
    }
}

/// The instruction comes from the writer's own workspace, so only its change
/// is written in the linked one.
mod given_an_instruction_of_the_writer_followed_on_every_machine {
    use super::*;

    /// The instruction `add` makes, added on the machine named `writer`.
    fn setup(writer: &str, add: &[&str]) -> Machines {
        let machines = Machines::new();
        let env = machines.named(writer);
        write(env, &own(writer), &own_session(writer), add);
        machines.sync();
        machines
    }

    fn edited(writer: &str, add: &[&str]) -> Machines {
        let machines = setup(writer, add);
        let id = id_of(machines.named(writer), PLAN);
        machines.written_on(writer, &["instructions", "edit", &id, "--text", NEW_TEXT])
    }

    fn removed(writer: &str, add: &[&str]) -> Machines {
        let machines = setup(writer, add);
        let id = id_of(machines.named(writer), PLAN);
        machines.written_on(writer, &["instructions", "remove", &id, "--reason", WHY])
    }

    mod when_a_global_one_is_edited_in_the_linked_workspace {
        use super::*;

        #[test]
        fn on_the_pc_then_a_new_session_on_the_box_follows_its_new_text() {
            assert!(follows(&edited("pc", ADD_GLOBAL).bx, NEW_TEXT));
        }

        #[test]
        fn on_the_mac_then_a_new_session_on_the_pc_follows_its_new_text() {
            assert!(follows(&edited("mac", ADD_GLOBAL).pc, NEW_TEXT));
        }
    }

    mod when_a_harness_one_is_edited_in_the_linked_workspace {
        use super::*;

        #[test]
        fn on_the_pc_then_a_new_session_on_the_box_follows_its_new_text() {
            assert!(follows(&edited("pc", ADD_HARNESS).bx, NEW_TEXT));
        }

        #[test]
        fn on_the_mac_then_a_new_session_on_the_pc_follows_its_new_text() {
            assert!(follows(&edited("mac", ADD_HARNESS).pc, NEW_TEXT));
        }
    }

    mod when_a_global_one_is_removed_in_the_linked_workspace {
        use super::*;

        #[test]
        fn on_the_pc_then_a_new_session_on_the_box_doesnt_follow_it() {
            assert!(!follows(&removed("pc", ADD_GLOBAL).bx, PLAN));
        }

        #[test]
        fn on_the_mac_then_a_new_session_on_the_pc_doesnt_follow_it() {
            assert!(!follows(&removed("mac", ADD_GLOBAL).pc, PLAN));
        }
    }

    mod when_a_harness_one_is_removed_in_the_linked_workspace {
        use super::*;

        #[test]
        fn on_the_pc_then_a_new_session_on_the_box_doesnt_follow_it() {
            assert!(!follows(&removed("pc", ADD_HARNESS).bx, PLAN));
        }

        #[test]
        fn on_the_mac_then_a_new_session_on_the_pc_doesnt_follow_it() {
            assert!(!follows(&removed("mac", ADD_HARNESS).pc, PLAN));
        }
    }
}

mod given_a_global_friction_policy_of_the_writer {
    use super::*;

    fn set(mode: &'static str) -> [&'static str; 8] {
        [
            "friction",
            "policy",
            "set",
            "all",
            mode,
            "--scope",
            "global",
            "--user-said=Do so.",
        ]
    }

    const CLEAR: &[&str] = &[
        "friction",
        "policy",
        "clear",
        "all",
        "--scope",
        "global",
        "--user-said=Do so.",
    ];

    /// The policy `fix`, set in the writer's own workspace.
    fn setup(writer: &str) -> Machines {
        let machines = Machines::new();
        let env = machines.named(writer);
        write(env, &own(writer), &own_session(writer), &set("fix"));
        machines.sync();
        machines
    }

    mod when_it_is_set_again_in_the_linked_workspace {
        use super::*;

        #[test]
        fn on_the_pc_then_the_box_reads_the_new_one() {
            let machines = setup("pc").written_on_the_pc(&set("instruct"));

            assert_eq!(global_policy(&machines.bx, "pc"), ["instruct"]);
        }

        #[test]
        fn on_the_mac_then_the_pc_reads_the_new_one() {
            let machines = setup("mac").written_on_the_mac(&set("instruct"));

            assert_eq!(global_policy(&machines.pc, "mac"), ["instruct"]);
        }
    }

    mod when_it_is_cleared_in_the_linked_workspace {
        use super::*;

        #[test]
        fn on_the_pc_then_the_box_reads_none() {
            let machines = setup("pc").written_on_the_pc(CLEAR);

            assert!(global_policy(&machines.bx, "pc").is_empty());
        }

        #[test]
        fn on_the_mac_then_the_pc_reads_none() {
            let machines = setup("mac").written_on_the_mac(CLEAR);

            assert!(global_policy(&machines.pc, "mac").is_empty());
        }
    }

    /// The first policy the machine sets.
    mod when_the_first_is_set_in_the_linked_workspace {
        use super::*;

        #[test]
        fn on_the_pc_then_the_box_reads_it() {
            let machines = Machines::new().written_on_the_pc(&set("fix"));

            assert_eq!(global_policy(&machines.bx, "pc"), ["fix"]);
        }

        #[test]
        fn on_the_mac_then_the_pc_reads_it() {
            let machines = Machines::new().written_on_the_mac(&set("fix"));

            assert_eq!(global_policy(&machines.pc, "mac"), ["fix"]);
        }
    }
}

mod given_a_workspace_linked_on_the_pc_and_the_box {
    use super::*;

    fn setup() -> Machines {
        let machines = Machines::new();
        link(&machines.bx);
        machines.sync();
        machines
    }

    mod when_a_global_instruction_is_added_in_it {
        use super::*;

        #[test]
        fn on_the_pc_then_a_new_session_on_the_box_follows_it() {
            assert!(follows(&setup().written_on_the_pc(ADD_GLOBAL).bx, PLAN));
        }

        #[test]
        fn on_the_mac_then_a_new_session_on_the_box_follows_it() {
            assert!(follows(&setup().written_on_the_mac(ADD_GLOBAL).bx, PLAN));
        }
    }
}

/// The box's copy of the pc stopped at the pc's write, as before issue #303
/// was fixed: it took nothing the pc wrote since.
mod given_a_copy_that_stopped_at_such_a_write {
    use super::*;

    fn setup(version: &str) -> Machines {
        let machines = Machines::new();
        write(&machines.pc, "repo", "pc1", ADD_GLOBAL);
        write_later(&machines.pc, "pc");
        now(&machines.pc);
        let gid = session_gid(&machines.pc.data, "pc1");
        let why = format!(
            "the operation names the session pc1 ({gid}), which isn't in the operation's workspace"
        );
        stop(&machines, &why, version);
        machines
    }

    mod when_the_box_syncs {
        use super::*;

        mod with_the_version_that_stopped_it {
            use super::*;

            fn act() -> Machines {
                let machines = setup(orcnotes_core::VERSION);
                now(&machines.bx);
                machines
            }

            #[test]
            fn then_a_new_session_on_the_box_follows_the_instruction() {
                assert!(follows(&act().bx, PLAN));
            }

            #[test]
            fn then_the_box_has_the_pcs_later_line() {
                assert!(reads_later_line(&act().bx, "pc"));
            }
        }

        mod with_a_later_version {
            use super::*;

            fn act() -> Machines {
                let machines = setup("0.5.1");
                now(&machines.bx);
                machines
            }

            #[test]
            fn then_a_new_session_on_the_box_follows_the_instruction() {
                assert!(follows(&act().bx, PLAN));
            }

            #[test]
            fn then_the_box_has_the_pcs_later_line() {
                assert!(reads_later_line(&act().bx, "pc"));
            }
        }
    }
}

/// The pc and the box are on another service before the mac, so the box holds
/// the linked workspace nowhere yet, and its copy of the pc stops.
mod given_a_box_that_has_the_write_before_the_linked_workspace {
    use super::*;

    fn setup() -> (Machines, SyncService) {
        let machines = Machines::new();
        let other = SyncService::start();
        move_to(&machines.pc, "pc", &other);
        move_to(&machines.bx, "box", &other);
        write(&machines.pc, "repo", "pc1", ADD_GLOBAL);
        write_later(&machines.pc, "pc");
        now(&machines.pc);
        now(&machines.bx);
        (machines, other)
    }

    #[test]
    fn when_the_mac_moves_there_too_then_the_box_has_the_pcs_later_line() {
        let (machines, other) = setup();

        move_to(&machines.mac, "mac", &other);
        now(&machines.bx);
        now(&machines.bx);

        assert!(reads_later_line(&machines.bx, "pc"));
    }
}

/// A gap: the box's copy of the pc lost a session it should hold.
mod given_a_copy_that_lost_a_session_of_its_own {
    use super::*;

    fn setup() -> Machines {
        let machines = Machines::new();
        let copy = copy_of(&machines.bx, &machines.pc);
        execute(
            &copy,
            "UPDATE sessions SET gid = 'lost' WHERE name = 'pcown1'",
        );
        machines
    }

    #[test]
    fn when_the_pc_adds_a_global_instruction_in_it_then_the_copy_stops() {
        let machines = setup();

        write(&machines.pc, "pcown", "pcown1", ADD_GLOBAL);
        machines.sync();

        let gid = session_gid(&machines.pc.data, "pcown1");
        assert_eq!(
            stops(&machines.bx),
            [format!(
                "the operation names the session pcown1 ({gid}), which isn't in the operation's workspace"
            )]
        );
    }
}

mod given_a_workspace_linked_nowhere {
    use super::*;

    #[test]
    fn when_the_pc_adds_a_global_instruction_in_it_then_its_copy_records_the_session() {
        let machines = Machines::new();

        write(&machines.pc, "pcown", "pcown1", ADD_GLOBAL);
        machines.sync();

        let session: Option<String> = connection(&copy_of(&machines.bx, &machines.pc))
            .query_row(
                "SELECT s.name FROM instruction_events e
                   JOIN instructions i ON i.id = e.instruction_id
                   LEFT JOIN sessions s ON s.id = e.session_id
                  WHERE i.text = ?1",
                [PLAN],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(session.as_deref(), Some("pcown1"));
    }
}

mod given_machines_whose_sync_connection_changed {
    use super::*;

    /// Every machine moves to a new service, the mac first, and syncs.
    fn all_moved(machines: &Machines) -> SyncService {
        let to = SyncService::start();
        all_moved_to(machines, &to);
        to
    }

    fn all_moved_to(machines: &Machines, to: &SyncService) {
        for name in ["mac", "pc", "box"] {
            let to_again = format!("{name}{}", to.last_seq());
            move_to(machines.named(name), &to_again, to);
        }
        machines.sync();
    }

    /// The pc, then the mac, adds the global instruction and writes later.
    fn both_write(machines: Machines) -> Machines {
        machines
            .written_on_the_pc(ADD_GLOBAL)
            .written_on_the_mac(ADD_GLOBAL)
    }

    /// Whether the machines whose copy lacks the acting session have what
    /// it wrote later: the box what the pc wrote, the pc what the mac wrote.
    fn both_arrive(machines: &Machines) -> bool {
        reads_later_line(&machines.bx, "pc") && reads_later_line(&machines.pc, "mac")
    }

    #[test]
    fn when_all_moved_then_what_the_pc_and_the_mac_write_later_arrives() {
        let machines = Machines::new();
        let _second = all_moved(&machines);
        let machines = both_write(machines);

        assert!(both_arrive(&machines));
    }

    #[test]
    fn when_all_moved_to_a_third_then_what_the_pc_and_the_mac_write_later_arrives() {
        let machines = Machines::new();
        let _second = all_moved(&machines);
        let _third = all_moved(&machines);
        let machines = both_write(machines);

        assert!(both_arrive(&machines));
    }

    #[test]
    fn when_all_moved_back_then_what_the_pc_and_the_mac_write_later_arrives() {
        let machines = Machines::new();
        let _second = all_moved(&machines);
        all_moved_to(&machines, &machines.service);
        let machines = both_write(machines);

        assert!(both_arrive(&machines));
    }

    #[test]
    fn when_the_pc_moved_alone_and_back_then_what_the_pc_and_the_mac_write_later_arrives() {
        let machines = Machines::new();
        let second = SyncService::start();
        move_to(&machines.pc, "pc", &second);
        write(
            &machines.mac,
            "repo",
            "mac1",
            &["log", "add", "Meanwhile.", "--no-promise"],
        );
        now(&machines.mac);
        now(&machines.bx);
        move_to(&machines.pc, "pc2", &machines.service);
        machines.sync();
        let machines = both_write(machines);

        assert!(both_arrive(&machines));
    }

    #[test]
    fn when_the_pc_was_removed_and_added_again_then_what_the_pc_and_the_mac_write_later_arrives() {
        let machines = Machines::new();
        machines.service.remove(&machine_id(&machines.pc));
        move_to(&machines.pc, "pc", &machines.service);
        machines.sync();
        let machines = both_write(machines);

        assert!(both_arrive(&machines));
    }

    #[test]
    fn when_the_mac_was_removed_and_added_again_then_what_the_pc_and_the_mac_write_later_arrives() {
        let machines = Machines::new();
        machines.service.remove(&machine_id(&machines.mac));
        move_to(&machines.mac, "mac", &machines.service);
        machines.sync();
        let machines = both_write(machines);

        assert!(both_arrive(&machines));
    }

    /// The pc writes the instruction while it's out of sync, in a session it
    /// started then.
    #[test]
    fn when_the_pc_paused_wrote_and_resumed_then_its_later_line_reaches_the_box() {
        let machines = Machines::new();
        let pc = &machines.pc;
        let uid = machine_id(pc);
        ok(pc, "repo", &["sync", "disconnect", "--reason", WHY]);
        begin(pc, "repo", "pc2");
        write(pc, "repo", "pc2", ADD_GLOBAL);
        write_later(pc, "pc");

        connect(pc, &machines.service, &machines.service.new_token(&uid));
        machines.sync();

        assert!(reads_later_line(&machines.bx, "pc"));
    }
}

/// The three machines and their service.
struct Machines {
    service: SyncService,
    mac: Env,
    pc: Env,
    bx: Env,
}

impl Machines {
    /// The machines in step, `repo` linked on the pc.
    fn new() -> Machines {
        let service = SyncService::start();
        let mac = with_own_workspace("mac");
        ok(&mac, "repo", &["init"]);
        begin(&mac, "repo", "mac1");
        connect(&mac, &service, &service.add_machine("mac").1);
        let pc = with_own_workspace("pc");
        connect(&pc, &service, &service.add_machine("pc").1);
        link(&pc);
        begin(&pc, "repo", "pc1");
        let bx = with_own_workspace("box");
        connect(&bx, &service, &service.add_machine("box").1);
        let machines = Machines {
            service,
            mac,
            pc,
            bx,
        };
        machines.sync();
        machines
    }

    fn named(&self, name: &str) -> &Env {
        match name {
            "mac" => &self.mac,
            "pc" => &self.pc,
            _ => &self.bx,
        }
    }

    /// Each machine sends what it wrote, then receives the others'.
    fn sync(&self) {
        for env in [&self.mac, &self.pc, &self.mac, &self.bx] {
            now(env);
        }
    }

    fn written_on_the_pc(self, args: &[&str]) -> Machines {
        self.written_on("pc", args)
    }

    fn written_on_the_mac(self, args: &[&str]) -> Machines {
        self.written_on("mac", args)
    }

    /// Runs the write `args` on the machine `name`, in its session in
    /// `repo`, then a line in its own workspace, and syncs every machine.
    fn written_on(self, name: &str, args: &[&str]) -> Machines {
        write(self.named(name), "repo", &format!("{name}1"), args);
        write_later(self.named(name), name);
        self.sync();
        self
    }

    /// A machine that joins the service now.
    fn joined_later(&self) -> Env {
        let env = with_own_workspace("late");
        connect(&env, &self.service, &self.service.add_machine("late").1);
        env
    }
}

fn own(name: &str) -> String {
    format!("{name}own")
}

fn own_session(name: &str) -> String {
    format!("{name}own1")
}

/// A machine out of sync, with a workspace and a session of its own, and a
/// checkout of `repo`. [`begin`] settles its sessions' first checkpoints: the
/// environment settles them past the CLI, which no other machine receives.
fn with_own_workspace(name: &str) -> Env {
    let mut env = Env::new();
    env.settle_first_checkpoints = false;
    std::fs::write(
        env.repo.join(".git/config"),
        "[core]\n\tbare = false\n[remote \"origin\"]\n\turl = git@github.com:Acme/App.git\n",
    )
    .unwrap();
    ok(&env, &own(name), &["init"]);
    begin(&env, &own(name), &own_session(name));
    env
}

/// Runs the CLI in the checkout `dir` and requires success.
fn ok(env: &Env, dir: &str, args: &[&str]) -> support::Run {
    let at = env.root.path().join(dir);
    std::fs::create_dir_all(at.join(".git")).unwrap();
    let run = env.run_with(&at, args, &[]);
    assert_eq!(run.code, 0, "{args:?}: {}{}", run.stdout, run.stderr);
    run
}

fn write(env: &Env, dir: &str, session: &str, args: &[&str]) {
    ok(env, dir, &[&["--session", session], args].concat());
}

/// The line [`reads_later_line`] looks for, in the machine's own workspace.
fn write_later(env: &Env, name: &str) {
    let line = ["log", "add", LATER, "--no-promise"];
    write(env, &own(name), &own_session(name), &line);
}

/// Starts a session in codex that can write, its first checkpoint settled.
fn begin(env: &Env, dir: &str, session: &str) {
    ok(env, dir, &["session", "start", session, "--harness=codex"]);
    for pending in pending(env, dir, session) {
        let id = pending["id"].as_str().unwrap();
        write(env, dir, session, &["instructions", "ack", id]);
    }
    write(env, dir, session, &["checkpoint", "run"]);
    let settle = ["checkpoint", "settle", "c1.1", "--outcome", "none"];
    write(env, dir, session, &settle);
}

fn pending(env: &Env, dir: &str, session: &str) -> Vec<serde_json::Value> {
    let args = ["--json", "--session", session, "instructions", "pending"];
    let listed = ok(env, dir, &args).json();
    listed["data"]["pending_instructions"]
        .as_array()
        .unwrap()
        .clone()
}

fn now(env: &Env) {
    ok(env, "repo", &["sync", "now"]);
}

fn connect(env: &Env, service: &SyncService, token: &str) {
    let url = service.url();
    let args = ["sync", "connect", &url, "--token", token];
    ok(env, "repo", &[&args[..], &["--share-workspaces"]].concat());
    now(env);
}

/// Disconnects the machine and connects it to `to` as a machine new there.
fn move_to(env: &Env, name: &str, to: &SyncService) {
    ok(env, "repo", &["sync", "disconnect", "--reason", WHY]);
    connect(env, to, &to.add_machine(name).1);
}

fn link(env: &Env) {
    ok(env, "repo", &["workspace", "link", "repo", "--reason", WHY]);
}

fn machine_id(env: &Env) -> String {
    let status = env.json(&["sync", "status"]);
    let id = &status["data"]["connection"]["machine"]["id"];
    id.as_str().unwrap().to_owned()
}

/// Whether a session the machine starts now, in a new workspace of its own,
/// has the instruction `text` to follow.
fn follows(env: &Env, text: &str) -> bool {
    ok(env, "fresh", &["init"]);
    let start = ["session", "start", "fresh1", "--harness=codex"];
    ok(env, "fresh", &start);
    pending(env, "fresh", "fresh1")
        .iter()
        .any(|pending| pending["text"] == text)
}

/// Whether the machine reads the line [`write_later`] wrote on `of`, in any
/// of its read-only copies: one is under the machine's earlier ID once the
/// service removed it and added it again.
fn reads_later_line(env: &Env, of: &str) -> bool {
    let (workspace, session) = (own(of), own_session(of));
    let copies = std::fs::read_dir(env.data.join("sync/machines")).unwrap();
    copies.flatten().any(|copy| {
        let id = copy.file_name().into_string().unwrap();
        let at = ["--workspace", &workspace, "--session", &session];
        let args = [&["log", "--machine", &id], &at[..]].concat();
        let read = env.run_with(env.root.path(), &args, &[]);
        read.stdout.contains(LATER)
    })
}

/// The modes of the global friction policies the machine reads of `of`.
fn global_policy(env: &Env, of: &str) -> Vec<String> {
    let copy = copy_named(env, of);
    let conn = connection(&copy);
    let mut select = conn
        .prepare("SELECT mode FROM friction_policies WHERE scope = 'global'")
        .unwrap();
    let modes = select.query_map([], |row| row.get(0)).unwrap();
    modes.collect::<Result<_, _>>().unwrap()
}

/// The short ID of the instruction `text`.
fn id_of(env: &Env, text: &str) -> String {
    connection(&env.data)
        .query_row(
            "SELECT 'i' || number FROM instructions WHERE text = ?1",
            [text],
            |row| row.get(0),
        )
        .unwrap()
}

fn session_gid(data: &std::path::Path, name: &str) -> String {
    let sql = "SELECT gid FROM sessions WHERE name = ?1";
    let conn = connection(data);
    conn.query_row(sql, [name], |row| row.get(0)).unwrap()
}

/// Why each of the machine's copies stopped.
fn stops(env: &Env) -> Vec<String> {
    let status = env.json(&["sync", "status"]);
    let stopped = status["data"]["stopped"].as_array().unwrap();
    let why = stopped.iter().map(|copy| copy["why"].as_str().unwrap());
    why.map(str::to_owned).collect()
}

/// Marks the box's copy of the pc stopped by `version`, for `why`.
fn stop(machines: &Machines, why: &str, version: &str) {
    let machine = machine_id(&machines.pc);
    let stopped = serde_json::json!({
        "machine": machine, "seq": machines.service.last_seq(), "why": why, "version": version,
    });
    connection(&copy_of(&machines.bx, &machines.pc))
        .execute(
            "INSERT INTO sync_state (key, value) VALUES ('copy_stopped', ?1)",
            [stopped.to_string()],
        )
        .unwrap();
}

/// The data folder of `env`'s read-only copy of `of`.
fn copy_of(env: &Env, of: &Env) -> std::path::PathBuf {
    env.data.join("sync/machines").join(machine_id(of))
}

/// The same, by the machine's name.
fn copy_named(env: &Env, name: &str) -> std::path::PathBuf {
    let status = env.json(&["sync", "status"]);
    let machines = status["data"]["machines"].as_array().unwrap();
    let found = machines.iter().find(|machine| machine["name"] == name);
    let id = found.unwrap()["id"].as_str().unwrap();
    env.data.join("sync/machines").join(id)
}

fn connection(data: &std::path::Path) -> rusqlite::Connection {
    rusqlite::Connection::open(data.join("orcnotes.db")).unwrap()
}

/// Runs `sql` through the core's store, whose connection has the functions
/// the schema's triggers call.
fn execute(data: &std::path::Path, sql: &str) {
    let store = orcnotes_core::Store::open(data).unwrap();
    store.connection().execute(sql, []).unwrap();
}
