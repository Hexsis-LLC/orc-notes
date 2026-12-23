//! Linking a checkout to another machine's workspace, and where a linked
//! workspace's operations apply (sync-service FR-039, FR-040, AC-034,
//! AC-035; ADR 0027), through the in-process sync service: the mac, whose
//! workspace `repo` is; the pc, a checkout of the same repository that
//! links it; and the box, which doesn't.
// Only a build that shares workspaces between machines runs these.
#![cfg(feature = "sharing")]

mod support;

use serde_json::Value;
use support::Env;
use support::sync_service::SyncService;

/// The repository's `origin`, which the mac's and the pc's checkouts share.
const ORIGIN: &str = "git@github.com:Acme/App.git";

const REASON: &str = "Work on the parser from the pc too.";

fn set_origin(env: &Env, url: &str) {
    std::fs::write(
        env.repo.join(".git/config"),
        format!("[core]\n\tbare = false\n[remote \"origin\"]\n\turl = {url}\n"),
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

/// The mac: its checkout's workspace `repo`, with the session s1 and the
/// entry e1, connected and sent.
fn mac(service: &SyncService) -> Env {
    let (_, token) = service.add_machine("mac");
    let env = Env::new();
    set_origin(&env, ORIGIN);
    env.ok(&["init"]);
    env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
    env.ack_pending("s1");
    env.write(&[
        "entry",
        "add",
        "Ship the parser",
        "--workflow",
        "work",
        "--status",
        "todo",
    ]);
    connect(&env, service, &token);
    env.ok(&["sync", "now"]);
    env
}

/// A machine with a checkout of `origin`, or of no remote, and no
/// workspace, connected and caught up.
fn other(service: &SyncService, name: &str, origin: Option<&str>) -> Env {
    let (_, token) = service.add_machine(name);
    let env = Env::new();
    if let Some(origin) = origin {
        set_origin(&env, origin);
    }
    connect(&env, service, &token);
    env.ok(&["sync", "now"]);
    env
}

fn setup() -> (SyncService, Env, Env) {
    let service = SyncService::start();
    let mac = mac(&service);
    let pc = other(&service, "pc", Some(ORIGIN));
    (service, mac, pc)
}

fn link(env: &Env, args: &[&str]) -> Value {
    let mut all = vec!["--json", "workspace", "link"];
    all.extend_from_slice(args);
    env.run(&all).json()
}

fn json_outside(env: &Env, args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    env.run_with(&env.outside(), &all, &[]).json()
}

/// Runs a write in `session` with `--json`, requiring success.
fn write_in(env: &Env, session: &str, args: &[&str]) -> Value {
    let mut all = vec!["--json", "--session", session];
    all.extend_from_slice(args);
    let run = env.run(&all);
    assert_eq!(run.code, 0, "{all:?} failed: {}{}", run.stdout, run.stderr);
    run.json()
}

/// The commands a refusal's advice gives in backticks, in order.
fn advised(refused: &Value) -> Vec<String> {
    refused["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

/// The first advised command that starts with `prefix`.
fn advice(refused: &Value, prefix: &str) -> String {
    advised(refused)
        .into_iter()
        .find(|command| command.starts_with(prefix))
        .unwrap_or_else(|| panic!("no `{prefix}` advised: {refused}"))
}

/// Runs an advised command with `--json` in `env`'s checkout, its
/// placeholders filled.
fn follow(env: &Env, command: &str, fills: &[(&str, &str)]) -> Value {
    let mut command = command.to_owned();
    for (placeholder, value) in fills {
        command = command.replace(placeholder, value);
    }
    let words = shell_words(&command);
    let mut args: Vec<&str> = vec!["--json"];
    args.extend(words.iter().skip(1).map(String::as_str));
    env.run(&args).json()
}

/// Splits a command on spaces, keeping single-quoted words whole.
fn shell_words(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in command.chars() {
        match c {
            '\'' => quoted = !quoted,
            ' ' if !quoted => {
                if !current.is_empty() {
                    words.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

/// The copy of `machine` in `env`'s data folder.
fn copy_of(env: &Env, machine: &str) -> orcnotes::holders::Copy {
    orcnotes::holders::Holdings::read(&env.data)
        .unwrap()
        .copies
        .into_iter()
        .find(|copy| copy.machine.name == machine)
        .unwrap_or_else(|| panic!("no copy of {machine}"))
}

fn count_in_copy(env: &Env, machine: &str, sql: &str) -> i64 {
    let dir = copy_of(env, machine).dir;
    let conn = rusqlite::Connection::open(dir.join("orcnotes.db")).unwrap();
    conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

fn count_here(env: &Env, sql: &str) -> i64 {
    let conn = rusqlite::Connection::open(env.data.join("orcnotes.db")).unwrap();
    conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

/// The global ID `env`'s machine is connected as.
fn machine_id(env: &Env) -> String {
    orcnotes_core::sync::settings::Files::in_dir(&env.data)
        .connection()
        .unwrap()
        .unwrap()
        .machine
        .id
}

/// Sets the version the service last heard `env`'s machine report, as a
/// request from that build would, or none.
fn reported(service: &SyncService, env: &Env, version: Option<&str>) {
    let version = version.map_or("NULL".to_owned(), |version| format!("'{version}'"));
    service.execute(&format!(
        "UPDATE machines SET version = {version} WHERE uid = '{}'",
        machine_id(env)
    ));
}

/// Drops every version `env`'s `sync.json` keeps, as a `sync.json` that
/// 0.6.0 wrote has none.
fn forget_versions(env: &Env) {
    let files = orcnotes_core::sync::settings::Files::in_dir(&env.data);
    let mut settings = files.read().unwrap();
    let connection = settings.connection.as_mut().unwrap();
    for machine in &mut connection.machines {
        machine.version = None;
    }
    files.write(&settings).unwrap();
}

/// The version `env`'s `sync.json` keeps for the machine `other` is.
fn kept_version(env: &Env, other: &Env) -> Option<String> {
    let id = machine_id(other);
    orcnotes_core::sync::settings::Files::in_dir(&env.data)
        .connection()
        .unwrap()
        .unwrap()
        .machines
        .into_iter()
        .find(|machine| machine.id == id)
        .and_then(|machine| machine.version)
}

/// The name and version of each machine a `MACHINE_UPDATE_REQUIRED`
/// refusal names.
fn named_versions(refused: &Value) -> Vec<(String, Option<String>)> {
    refused["error"]["details"]["machines"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .map(|machine| {
            (
                machine["name"].as_str().unwrap_or_default().to_owned(),
                machine["version"].as_str().map(str::to_owned),
            )
        })
        .collect()
}

fn titles(listed: &Value) -> Vec<String> {
    listed["data"]["entries"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .map(|entry| entry["title"].as_str().unwrap_or_default().to_owned())
        .collect()
}

mod given_the_macs_workspace_in_the_pcs_copy {
    use super::*;

    mod when_the_pc_links_its_checkout_to_it {
        use super::*;

        fn act() -> (SyncService, Env, Env, Value) {
            let (service, mac, pc) = setup();
            let linked = link(&pc, &["repo", "--reason", REASON]);
            (service, mac, pc, linked)
        }

        #[test]
        fn then_it_succeeds() {
            let (_service, _mac, _pc, linked) = act();
            assert_eq!(linked["ok"], true, "{linked}");
        }

        #[test]
        fn then_its_text_says_what_it_did() {
            let (_service, _mac, pc) = setup();
            let run = pc.ok(&["workspace", "link", "repo", "--reason", REASON]);
            assert!(
                run.stdout.starts_with(
                    "Linked this checkout to mac's workspace 'repo'. Agents here now write it, shared with mac."
                ),
                "{}",
                run.stdout
            );
        }

        #[test]
        fn then_the_pcs_own_database_holds_the_macs_entry() {
            let (_service, _mac, pc, _) = act();
            assert_eq!(
                pc.json(&["entry", "show", "e1"])["data"]["entry"]["title"],
                "Ship the parser"
            );
        }

        #[test]
        fn then_the_macs_session_keeps_its_machine() {
            let (_service, _mac, pc, _) = act();
            assert_eq!(
                count_here(
                    &pc,
                    "SELECT COUNT(*) FROM sessions s JOIN machines m ON m.id = s.machine_id
                      WHERE s.name = 's1' AND m.name = 'mac'"
                ),
                1
            );
        }

        #[test]
        fn then_the_copy_of_the_mac_no_longer_holds_it() {
            let (_service, _mac, pc, _) = act();
            assert_eq!(
                count_in_copy(&pc, "mac", "SELECT COUNT(*) FROM workspaces"),
                0
            );
        }

        #[test]
        fn then_the_workspace_is_this_checkouts() {
            let (_service, _mac, pc, _) = act();
            assert_eq!(
                count_here(
                    &pc,
                    "SELECT COUNT(*) FROM workspaces WHERE name = 'repo' AND repo_root IS NOT NULL"
                ),
                1
            );
        }

        #[test]
        fn then_the_service_holds_the_pcs_link() {
            let (service, _mac, _pc, _) = act();
            let conn = rusqlite::Connection::open(service.database()).unwrap();
            let kinds: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM operations WHERE kind = 'workspace.link'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(kinds, 1);
        }

        #[test]
        fn then_the_link_says_why() {
            let (service, _mac, _pc, _) = act();
            let conn = rusqlite::Connection::open(service.database()).unwrap();
            let envelope: String = conn
                .query_row(
                    "SELECT envelope FROM operations WHERE kind = 'workspace.link'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            let envelope: Value = serde_json::from_str(&envelope).unwrap();
            assert_eq!(envelope["body"]["reason"], REASON);
        }

        mod and_it_links_again {
            use super::*;

            #[test]
            fn then_it_succeeds_saying_it_already_is() {
                let (_service, _mac, pc, _) = act();
                let again = pc.ok(&["workspace", "link", "repo", "--reason", REASON]);
                assert!(again.stdout.contains("already linked"), "{}", again.stdout);
            }

            #[test]
            fn then_no_second_link_is_recorded() {
                let (service, _mac, pc, _) = act();
                pc.ok(&["workspace", "link", "repo", "--reason", REASON]);
                let conn = rusqlite::Connection::open(service.database()).unwrap();
                let kinds: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM operations WHERE kind = 'workspace.link'",
                        [],
                        |row| row.get(0),
                    )
                    .unwrap();
                assert_eq!(kinds, 1);
            }
        }
    }

    #[test]
    fn when_link_is_given_no_reason_then_it_is_refused() {
        let (_service, _mac, pc) = setup();
        let run = pc.run(&["workspace", "link", "repo"]);
        assert_ne!(run.code, 0);
    }

    #[test]
    fn when_its_help_is_read_then_it_says_the_workspace_moves_here() {
        let (_service, _mac, pc) = setup();
        let help = pc.ok(&["workspace", "link", "--help"]).stdout;
        assert!(
            help.contains("another machine's workspace") && help.contains("--reason"),
            "{help}"
        );
    }
}

mod given_an_unlinked_checkout_of_the_macs_repository {
    use super::*;

    #[test]
    fn when_a_session_starts_then_it_is_refused_as_not_linked() {
        let (_service, _mac, pc) = setup();
        let refused = pc.json(&["session", "start", "p1", "--harness", "claude-code"]);
        assert_eq!(
            refused["error"]["code"], "WORKSPACE_NOT_LINKED",
            "{refused}"
        );
    }

    #[test]
    fn when_it_follows_the_advice_to_link_then_the_session_starts() {
        let (_service, _mac, pc) = setup();
        let refused = pc.json(&["session", "start", "p1", "--harness", "claude-code"]);
        let linked = follow(
            &pc,
            &advice(&refused, "orcnotes workspace link"),
            &[("<why>", REASON)],
        );
        assert_eq!(linked["ok"], true, "{linked}");
        let started = pc.json(&["session", "start", "p1", "--harness", "claude-code"]);
        assert_eq!(started["ok"], true, "{started}");
    }

    #[test]
    fn when_it_follows_the_advice_to_init_then_a_separate_workspace_is_made() {
        let (_service, _mac, pc) = setup();
        let refused = pc.json(&["session", "start", "p1", "--harness", "claude-code"]);
        let made = follow(&pc, &advice(&refused, "orcnotes init"), &[]);
        assert_eq!(made["ok"], true, "{made}");
    }

    #[test]
    fn when_init_runs_then_it_gives_a_notice_naming_the_link() {
        let (_service, _mac, pc) = setup();
        let made = pc.json(&["init"]);
        let notices = made["notices"].to_string();
        assert!(
            notices.contains("mac") && notices.contains("orcnotes workspace link repo"),
            "{made}"
        );
    }
}

mod given_the_pc_linked_to_the_macs_workspace {
    use super::*;

    /// The mac, the pc linked and its session p1 started, and the box,
    /// connected and caught up.
    fn three() -> (SyncService, Env, Env, Env) {
        let (service, mac, pc) = setup();
        let linked = link(&pc, &["repo", "--reason", REASON]);
        assert_eq!(linked["ok"], true, "{linked}");
        pc.ok(&["session", "start", "p1", "--harness", "claude-code"]);
        pc.ack_pending("p1");
        let bx = other(&service, "box", None);
        (service, mac, pc, bx)
    }

    /// The pc adds the entry "From the pc", and the mac and the box catch
    /// up.
    fn pc_writes() -> (SyncService, Env, Env, Env) {
        let (service, mac, pc, bx) = three();
        write_in(
            &pc,
            "p1",
            &[
                "entry",
                "add",
                "From the pc",
                "--workflow",
                "work",
                "--status",
                "todo",
            ],
        );
        mac.ok(&["sync", "now"]);
        bx.ok(&["sync", "now"]);
        (service, mac, pc, bx)
    }

    #[test]
    fn when_the_pc_writes_then_the_macs_own_database_holds_it() {
        let (_service, mac, _pc, _bx) = pc_writes();
        assert!(titles(&mac.json(&["entry", "list"])).contains(&"From the pc".to_owned()));
    }

    #[test]
    fn when_the_pc_writes_then_the_boxs_copy_of_the_mac_holds_it() {
        let (_service, _mac, _pc, bx) = pc_writes();
        let listed = json_outside(
            &bx,
            &["entry", "list", "--workspace", "repo", "--machine", "mac"],
        );
        assert!(
            titles(&listed).contains(&"From the pc".to_owned()),
            "{listed}"
        );
    }

    #[test]
    fn when_the_pc_writes_then_only_the_boxs_copy_of_the_mac_holds_the_workspace() {
        let (_service, _mac, _pc, bx) = pc_writes();
        let holding: Vec<String> = orcnotes::holders::Holdings::read(&bx.data)
            .unwrap()
            .copies_holding("repo")
            .unwrap()
            .into_iter()
            .map(|copy| copy.machine.name)
            .collect();
        assert_eq!(holding, vec!["mac".to_owned()]);
    }

    #[test]
    fn when_the_mac_writes_then_the_pcs_own_database_holds_it() {
        let (_service, mac, pc, _bx) = three();
        mac.write(&[
            "entry",
            "add",
            "From the mac",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        pc.ok(&["sync", "now"]);
        assert!(titles(&pc.json(&["entry", "list"])).contains(&"From the mac".to_owned()));
    }

    #[test]
    fn when_the_mac_catches_up_then_it_counts_the_pc_as_linking() {
        let (_service, mac, _pc, _bx) = three();
        mac.ok(&["sync", "now"]);
        assert_eq!(
            count_here(&mac, "SELECT COUNT(*) FROM workspace_links WHERE first = 0"),
            1
        );
    }

    mod when_the_box_lists_every_machines_workspaces {
        use super::*;

        fn listed() -> Vec<Value> {
            let (_service, _mac, _pc, bx) = pc_writes();
            json_outside(&bx, &["workspace", "list", "--all-machines"])["data"]["workspaces"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|row| row["name"] == "repo")
                .cloned()
                .collect()
        }

        #[test]
        fn then_the_workspace_is_listed_once_under_the_mac() {
            let rows = listed();
            assert_eq!(
                rows.iter()
                    .map(|row| row["machine"]["name"].clone())
                    .collect::<Vec<_>>(),
                vec![Value::from("mac")]
            );
        }

        #[test]
        fn then_the_mac_and_the_pc_link_it() {
            let rows = listed();
            let machines: Vec<Value> = rows[0]["linked"]["machines"]
                .as_array()
                .unwrap()
                .iter()
                .map(|machine| machine["name"].clone())
                .collect();
            assert_eq!(machines, vec![Value::from("mac"), Value::from("pc")]);
        }
    }

    mod when_the_pc_lists_every_machines_workspaces {
        use super::*;

        fn listed() -> Vec<Value> {
            let (_service, _mac, pc, _bx) = three();
            json_outside(&pc, &["workspace", "list", "--all-machines"])["data"]["workspaces"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|row| row["name"] == "repo")
                .cloned()
                .collect()
        }

        #[test]
        fn then_the_workspace_is_listed_once_as_this_machines() {
            let rows = listed();
            assert_eq!(
                rows.iter()
                    .map(|row| row["machine"]["name"].clone())
                    .collect::<Vec<_>>(),
                vec![Value::from("pc")]
            );
        }

        #[test]
        fn then_its_owning_machine_is_the_mac() {
            assert_eq!(listed()[0]["linked"]["owning_machine"]["name"], "mac");
        }
    }

    mod when_a_reference_to_an_entry_is_built_on_the_mac {
        use super::*;

        fn reference(mac: &Env) -> String {
            mac.json(&["link", "entry", "e1"])["data"]["reference"]
                .as_str()
                .unwrap()
                .to_owned()
        }

        #[test]
        fn then_it_names_the_mac() {
            let (_service, mac, _pc, _bx) = pc_writes();
            let built = reference(&mac);
            assert!(built.contains("mac"), "{built}");
        }

        #[test]
        fn then_it_opens_the_entry_on_the_pc() {
            let (_service, mac, pc, _bx) = pc_writes();
            let shown = json_outside(&pc, &["show", &reference(&mac)]);
            assert_eq!(
                shown["data"]["entry"]["title"], "Ship the parser",
                "{shown}"
            );
        }

        #[test]
        fn then_it_opens_the_entry_on_the_box() {
            let (_service, mac, _pc, bx) = pc_writes();
            let shown = json_outside(&bx, &["show", &reference(&mac)]);
            assert_eq!(
                shown["data"]["entry"]["title"], "Ship the parser",
                "{shown}"
            );
        }
    }

    /// Makes the copy in `dir` unreadable, its database files moved aside
    /// into `aside` and "not a database" written in their place.
    fn unreadable(dir: &std::path::Path, aside: &std::path::Path) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::create_dir_all(aside).unwrap();
        for suffix in ["", "-wal", "-shm"] {
            let name = format!("{}{suffix}", orcnotes_core::store::DATABASE_FILE);
            let _ = std::fs::rename(dir.join(&name), aside.join(&name));
        }
        std::fs::write(
            dir.join(orcnotes_core::store::DATABASE_FILE),
            "not a database",
        )
        .unwrap();
    }

    /// Puts back the database files [`unreadable`] moved aside.
    fn readable_again(dir: &std::path::Path, aside: &std::path::Path) {
        std::fs::remove_file(dir.join(orcnotes_core::store::DATABASE_FILE)).unwrap();
        for suffix in ["", "-wal", "-shm"] {
            let name = format!("{}{suffix}", orcnotes_core::store::DATABASE_FILE);
            let _ = std::fs::rename(aside.join(&name), dir.join(&name));
        }
    }

    /// The pc adds the entry "From the pc" in `repo`.
    fn pc_adds_an_entry(pc: &Env) {
        write_in(
            pc,
            "p1",
            &[
                "entry",
                "add",
                "From the pc",
                "--workflow",
                "work",
                "--status",
                "todo",
            ],
        );
    }

    /// Round 3 of PR #209's review, L (#213): the box's copy of the pc
    /// can't be read, and another process rebuilds its copy of the mac, so
    /// neither can say whether it holds `repo` when the pc writes.
    mod when_the_box_syncs_while_neither_of_its_copies_can_say_what_it_holds {
        use super::*;

        /// The box syncs while the test holds its copy of the mac's lock,
        /// with the rebuilding marker, as a rebuild would; the rebuild ends
        /// only once the box's sync says it waits for that lock, so the
        /// operation meets both copies unable to say (round 1 of PR #215's
        /// review, L3).
        fn act() -> Env {
            let (_service, _mac, pc, bx) = three();
            let pcs = bx.data.join("sync").join("machines").join(machine_id(&pc));
            unreadable(&pcs, &bx.root.path().join("aside"));
            let macs = copy_of(&bx, "mac").dir;
            let lock = std::fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(macs.join("apply.lock"))
                .unwrap();
            lock.lock().unwrap();
            std::fs::write(macs.join(orcnotes::copies::REBUILDING), "").unwrap();
            pc_adds_an_entry(&pc);
            let waiting = bx.root.path().join("settle-waiting");
            let signal = waiting.display().to_string();
            std::thread::scope(|scope| {
                let syncing = scope.spawn(|| {
                    bx.run_with(
                        &bx.repo,
                        &["--json", "sync", "now"],
                        &[("ORCNOTES_TEST_SETTLE_WAITING", &signal)],
                    )
                });
                while !waiting.exists() && !syncing.is_finished() {
                    std::thread::yield_now();
                }
                std::fs::remove_file(macs.join(orcnotes::copies::REBUILDING)).unwrap();
                drop(lock);
                syncing.join().unwrap();
            });
            bx
        }

        #[test]
        fn then_its_copy_of_the_mac_holds_the_pcs_entry() {
            let bx = act();

            let held = count_in_copy(
                &bx,
                "mac",
                "SELECT COUNT(*) FROM entries WHERE title = 'From the pc'",
            );

            assert_eq!(held, 1);
        }
    }

    /// Round 1 of PR #215's review, L1: neither of the box's copies can be
    /// read, and neither is being rebuilt, so nothing will rebuild them.
    mod when_the_box_syncs_while_neither_of_its_copies_can_be_read {
        use super::*;

        /// The box syncs with both copies unreadable, then its copy of the
        /// mac reads again and it syncs once more. Returns the box and the
        /// first sync.
        fn act() -> (Env, crate::support::Run) {
            let (_service, _mac, pc, bx) = three();
            let pcs = bx.data.join("sync").join("machines").join(machine_id(&pc));
            unreadable(&pcs, &bx.root.path().join("aside-pc"));
            let macs = copy_of(&bx, "mac").dir;
            let aside = bx.root.path().join("aside-mac");
            unreadable(&macs, &aside);
            pc_adds_an_entry(&pc);
            let first = bx.run(&["--json", "sync", "now"]);
            readable_again(&macs, &aside);
            bx.run(&["--json", "sync", "now"]);
            (bx, first)
        }

        #[test]
        fn then_the_first_sync_fails() {
            let (_bx, first) = act();

            assert_ne!(first.code, 0, "{}", first.stdout);
        }

        #[test]
        fn then_its_copy_of_the_mac_holds_the_pcs_entry_once_it_reads_again() {
            let (bx, _first) = act();

            let held = count_in_copy(
                &bx,
                "mac",
                "SELECT COUNT(*) FROM entries WHERE title = 'From the pc'",
            );

            assert_eq!(held, 1);
        }
    }

    /// Review round 2 of PR #209, H2: while the box rebuilds its copy of
    /// the pc, which holds no workspace of the mac's, the mac's operations
    /// of `repo` still apply into the box's copy of the mac.
    mod when_the_box_rebuilds_its_copy_of_the_pc_while_the_mac_writes {
        use super::*;

        /// The pc shares a workspace `tools` of its own, so the box holds a
        /// copy of the pc, which the box is set to rebuild at its next sync
        /// once the mac has written.
        fn act() -> (SyncService, Env, Env, Env) {
            let (service, mac, pc, bx) = pc_writes();
            let tools = pc.root.path().join("elsewhere").join("tools");
            std::fs::create_dir_all(tools.join(".git")).unwrap();
            let made = pc.run_with(&tools, &["--json", "init"], &[]).json();
            assert_eq!(made["ok"], true, "{made}");
            pc.ok(&["sync", "now"]);
            bx.ok(&["sync", "now"]);
            let copy = copy_of(&bx, "pc");
            let conn =
                rusqlite::Connection::open(copy.dir.join(orcnotes_core::store::DATABASE_FILE))
                    .unwrap();
            let stopped = serde_json::json!({
                "machine": copy.machine.id,
                "seq": 1,
                "why": "rebuild it",
                "version": orcnotes::copies::REBUILD,
            });
            conn.execute(
                "INSERT INTO sync_state (key, value) VALUES ('copy_stopped', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [stopped.to_string()],
            )
            .unwrap();
            drop(conn);
            mac.write(&[
                "entry",
                "add",
                "From the mac",
                "--workflow",
                "work",
                "--status",
                "todo",
            ]);
            bx.ok(&["sync", "now"]);
            (service, mac, pc, bx)
        }

        #[test]
        fn then_the_copy_of_the_pc_holds_no_workspace_named_repo() {
            let (_service, _mac, _pc, bx) = act();

            let held = count_in_copy(
                &bx,
                "pc",
                "SELECT COUNT(*) FROM workspaces WHERE name = 'repo'",
            );

            assert_eq!(held, 0);
        }

        #[test]
        fn then_the_copy_of_the_mac_holds_the_macs_new_entry() {
            let (_service, _mac, _pc, bx) = act();

            let held = count_in_copy(
                &bx,
                "mac",
                "SELECT COUNT(*) FROM entries WHERE title = 'From the mac'",
            );

            assert_eq!(held, 1);
        }

        #[test]
        fn then_the_workspace_is_listed_once_under_the_mac() {
            let (_service, _mac, _pc, bx) = act();

            let listed = json_outside(&bx, &["workspace", "list", "--all-machines"]);

            let machines: Vec<Value> = listed["data"]["workspaces"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|row| row["name"] == "repo")
                .map(|row| row["machine"]["name"].clone())
                .collect();
            assert_eq!(machines, vec![Value::from("mac")]);
        }
    }

    #[test]
    fn when_a_reference_is_built_on_the_pc_then_it_opens_the_entry_on_the_mac() {
        let (_service, mac, pc, _bx) = pc_writes();
        let built = pc.json(&["link", "entry", "e1"])["data"]["reference"]
            .as_str()
            .unwrap()
            .to_owned();
        let shown = json_outside(&mac, &["show", &built]);
        assert_eq!(
            shown["data"]["entry"]["title"], "Ship the parser",
            "{shown}"
        );
    }
}

/// Each refusal of FR-039, and a test following its advice.
mod refusals {
    use super::*;

    mod given_a_machine_that_isnt_connected {
        use super::*;

        fn act() -> (SyncService, Env, Env, Value) {
            let service = SyncService::start();
            let mac = mac(&service);
            let pc = Env::new();
            set_origin(&pc, ORIGIN);
            let refused = link(&pc, &["repo", "--reason", REASON]);
            (service, mac, pc, refused)
        }

        #[test]
        fn when_it_links_then_it_is_refused_as_not_connected() {
            let (_service, _mac, _pc, refused) = act();
            assert_eq!(refused["error"]["code"], "SYNC_NOT_CONNECTED", "{refused}");
        }

        #[test]
        fn when_it_follows_the_advice_then_the_link_succeeds() {
            let (service, _mac, pc, refused) = act();
            let (_, token) = service.add_machine("pc");
            let connected = follow(
                &pc,
                &advice(&refused, "orcnotes sync connect"),
                &[("<url>", &service.url()), ("<token>", &token)],
            );
            assert_eq!(connected["ok"], true, "{connected}");
            follow(&pc, &advice(&refused, "orcnotes sync now"), &[]);
            let linked = link(&pc, &["repo", "--reason", REASON]);
            assert_eq!(linked["ok"], true, "{linked}");
        }
    }

    mod given_a_name_no_copy_holds {
        use super::*;

        #[test]
        fn when_it_is_linked_then_it_is_refused_as_not_found() {
            let (_service, _mac, pc) = setup();
            let refused = link(&pc, &["nope", "--reason", REASON]);
            assert_eq!(refused["error"]["code"], "WORKSPACE_NOT_FOUND", "{refused}");
        }

        #[test]
        fn when_it_follows_the_advice_then_it_lists_the_macs_workspace() {
            let (_service, _mac, pc) = setup();
            let refused = link(&pc, &["nope", "--reason", REASON]);
            let listed = follow(&pc, &advice(&refused, "orcnotes workspace list"), &[]);
            assert!(
                listed["data"]["workspaces"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|row| row["name"] == "repo" && row["machine"]["name"] == "mac"),
                "{listed}"
            );
        }
    }

    mod given_two_machines_with_a_workspace_of_the_same_name {
        use super::*;

        /// The box shares a workspace `repo` of its own too.
        fn act() -> (SyncService, Env, Env, Env, Value) {
            let (service, mac, pc) = setup();
            let (_, token) = service.add_machine("box");
            let bx = Env::new();
            bx.ok(&["init"]);
            connect(&bx, &service, &token);
            bx.ok(&["sync", "now"]);
            pc.ok(&["sync", "now"]);
            let refused = link(&pc, &["repo", "--reason", REASON]);
            (service, mac, pc, bx, refused)
        }

        #[test]
        fn when_it_is_linked_then_it_is_refused_as_ambiguous() {
            let (_service, _mac, _pc, _bx, refused) = act();
            assert_eq!(refused["error"]["code"], "WORKSPACE_AMBIGUOUS", "{refused}");
        }

        #[test]
        fn when_it_is_linked_then_the_refusal_lists_each_machine() {
            let (_service, _mac, _pc, _bx, refused) = act();
            assert_eq!(
                refused["error"]["details"]["machines"],
                serde_json::json!(["box", "mac"])
            );
        }

        #[test]
        fn when_it_follows_the_advice_for_the_mac_then_the_link_succeeds() {
            let (_service, _mac, pc, _bx, refused) = act();
            let linked = follow(
                &pc,
                &advice(&refused, "orcnotes workspace link repo --machine mac"),
                &[("<why>", REASON)],
            );
            assert_eq!(linked["ok"], true, "{linked}");
        }
    }

    mod given_a_checkout_of_another_remote {
        use super::*;

        fn act() -> (SyncService, Env, Env, Value) {
            let (service, mac, pc) = setup();
            set_origin(&pc, "git@github.com:Acme/Other.git");
            let refused = link(&pc, &["repo", "--reason", REASON]);
            (service, mac, pc, refused)
        }

        #[test]
        fn when_it_is_linked_then_it_is_refused_as_invalid_input() {
            let (_service, _mac, _pc, refused) = act();
            assert_eq!(refused["error"]["code"], "INVALID_INPUT", "{refused}");
        }

        #[test]
        fn when_it_follows_the_advice_in_a_checkout_of_the_remote_then_the_link_succeeds() {
            let (_service, _mac, pc, refused) = act();
            set_origin(&pc, ORIGIN);
            let linked = follow(
                &pc,
                &advice(&refused, "orcnotes workspace link"),
                &[("<why>", REASON)],
            );
            assert_eq!(linked["ok"], true, "{linked}");
        }
    }

    #[test]
    fn given_a_checkout_with_no_remote_when_it_is_linked_then_it_is_refused_as_invalid_input() {
        let (_service, _mac, pc) = setup();
        std::fs::write(pc.repo.join(".git/config"), "[core]\n\tbare = false\n").unwrap();
        let refused = link(&pc, &["repo", "--reason", REASON]);
        assert_eq!(refused["error"]["code"], "INVALID_INPUT", "{refused}");
    }

    mod given_a_checkout_with_its_own_workspace_here {
        use super::*;

        fn act() -> (SyncService, Env, Env, Value) {
            let (service, mac, pc) = setup();
            pc.ok(&["init", "--name", "local"]);
            let refused = link(&pc, &["repo", "--reason", REASON]);
            (service, mac, pc, refused)
        }

        #[test]
        fn when_it_is_linked_then_it_is_refused_as_existing() {
            let (_service, _mac, _pc, refused) = act();
            assert_eq!(refused["error"]["code"], "WORKSPACE_EXISTS", "{refused}");
        }

        #[test]
        fn when_it_is_linked_then_the_advice_names_merging_as_the_owners_choice() {
            let (_service, _mac, _pc, refused) = act();
            let message = refused["error"]["message"].as_str().unwrap();
            assert!(
                message.contains("owner") && message.contains("`orcnotes workspace merge"),
                "{message}"
            );
        }

        #[test]
        fn when_it_is_linked_then_it_keeps_its_own() {
            let (_service, _mac, pc, _) = act();
            assert_eq!(
                pc.json(&["workspace", "show"])["data"]["workspace"]["name"],
                "local"
            );
        }
    }

    mod given_the_copy_of_the_mac_stopped {
        use super::*;

        fn act() -> (SyncService, Env, Env, Value) {
            let (service, mac, pc) = setup();
            let copy = copy_of(&pc, "mac");
            let stopped = serde_json::json!({
                "machine": copy.machine.id,
                "seq": 1,
                "why": "a row the operation names isn't in this copy",
                "version": "0.5.0",
            });
            let conn = rusqlite::Connection::open(copy.dir.join("orcnotes.db")).unwrap();
            conn.execute(
                "INSERT INTO sync_state (key, value) VALUES ('copy_stopped', ?1)",
                [stopped.to_string()],
            )
            .unwrap();
            let refused = link(&pc, &["repo", "--reason", REASON]);
            (service, mac, pc, refused)
        }

        #[test]
        fn when_it_is_linked_then_it_is_refused_as_stopped() {
            let (_service, _mac, _pc, refused) = act();
            assert_eq!(refused["error"]["code"], "SYNC_COPY_STOPPED", "{refused}");
        }

        #[test]
        fn when_it_is_linked_then_the_refusal_says_why() {
            let (_service, _mac, _pc, refused) = act();
            assert!(
                refused["error"]["message"]
                    .as_str()
                    .unwrap()
                    .contains("a row the operation names isn't in this copy"),
                "{refused}"
            );
        }

        #[test]
        fn when_it_follows_the_advice_then_the_link_succeeds() {
            let (_service, _mac, pc, refused) = act();
            let synced = follow(&pc, &advice(&refused, "orcnotes sync now"), &[]);
            assert_eq!(synced["ok"], true, "{synced}");
            let linked = link(&pc, &["repo", "--reason", REASON]);
            assert_eq!(linked["ok"], true, "{linked}");
        }
    }

    mod given_the_mac_renamed_its_workspace {
        use super::*;

        fn act() -> (SyncService, Env, Env, Value) {
            let (service, mac, pc) = setup();
            mac.write(&[
                "workspace",
                "rename",
                "app",
                "--reason",
                "The repository is the app.",
            ]);
            pc.ok(&["sync", "now"]);
            let refused = link(&pc, &["repo", "--reason", REASON]);
            (service, mac, pc, refused)
        }

        #[test]
        fn when_its_former_name_is_linked_then_it_is_refused_as_renamed() {
            let (_service, _mac, _pc, refused) = act();
            assert_eq!(refused["error"]["code"], "WORKSPACE_RENAMED", "{refused}");
        }

        #[test]
        fn when_it_follows_the_advice_then_the_link_succeeds() {
            let (_service, _mac, pc, refused) = act();
            let linked = follow(
                &pc,
                &advice(&refused, "orcnotes workspace link app"),
                &[("<why>", REASON)],
            );
            assert_eq!(linked["ok"], true, "{linked}");
        }
    }

    mod given_the_mac_deleted_its_workspace {
        use super::*;

        fn act() -> (SyncService, Env, Env, Value) {
            let (service, mac, pc) = setup();
            let deleted = support::terminal::run_at_terminal(
                &mac,
                &mac.repo,
                &["workspace", "delete", "repo"],
                b"repo\n",
                support::terminal::Stdout::Terminal,
            );
            assert_eq!(deleted.code, 0, "{deleted:?}");
            pc.ok(&["sync", "now"]);
            let refused = link(&pc, &["repo", "--reason", REASON]);
            (service, mac, pc, refused)
        }

        #[test]
        fn when_it_is_linked_then_it_is_refused_as_deleted() {
            let (_service, _mac, _pc, refused) = act();
            assert_eq!(refused["error"]["code"], "WORKSPACE_DELETED", "{refused}");
        }

        #[test]
        fn when_it_follows_the_advice_then_a_new_workspace_is_made() {
            let (_service, _mac, pc, refused) = act();
            let made = follow(&pc, &advice(&refused, "orcnotes init"), &[]);
            assert_eq!(made["ok"], true, "{made}");
        }
    }

    /// Review of PR #209, M3: a workspace here with the linked one's name,
    /// for another checkout.
    mod given_a_same_named_workspace_here {
        use super::*;

        fn act() -> (SyncService, Env, Env, std::path::PathBuf, Value) {
            let (service, mac, pc) = setup();
            let other = pc.root.path().join("elsewhere").join("repo");
            std::fs::create_dir_all(other.join(".git")).unwrap();
            let made = pc.run_with(&other, &["--json", "init"], &[]).json();
            assert_eq!(made["ok"], true, "{made}");
            let started = pc
                .run_with(
                    &other,
                    &[
                        "--json",
                        "session",
                        "start",
                        "o1",
                        "--harness",
                        "claude-code",
                    ],
                    &[],
                )
                .json();
            assert_eq!(started["ok"], true, "{started}");
            let refused = link(&pc, &["repo", "--reason", REASON]);
            (service, mac, pc, other, refused)
        }

        #[test]
        fn when_it_links_then_it_is_refused_as_existing() {
            let (_service, _mac, _pc, _other, refused) = act();
            assert_eq!(refused["error"]["code"], "WORKSPACE_EXISTS", "{refused}");
        }

        #[test]
        fn when_it_follows_the_advice_then_the_link_succeeds() {
            let (_service, mac, pc, _other, refused) = act();
            let why = "'The pc has its own repo workspace.'";
            let renamed = follow(
                &mac,
                &advice(&refused, "orcnotes --session"),
                &[("<session>", "s1"), ("<new-name>", "app"), ("'<why>'", why)],
            );
            assert_eq!(renamed["ok"], true, "{renamed}");
            mac.ok(&["sync", "now"]);
            follow(&pc, &advice(&refused, "orcnotes sync now"), &[]);
            let linked = follow(
                &pc,
                &advice(&refused, "orcnotes workspace link"),
                &[("<new-name>", "app"), ("'<why>'", why)],
            );
            assert_eq!(linked["ok"], true, "{linked}");
        }
    }

    /// Review round 2 of PR #209, M: a workspace here, for another
    /// checkout, that was named `repo` before a rename, so the name stays
    /// reserved for it.
    mod given_a_workspace_here_renamed_from_the_linked_ones_name {
        use super::*;

        fn act() -> (SyncService, Env, Env, Value) {
            let (service, mac, pc) = setup();
            let other = pc.root.path().join("elsewhere").join("repo");
            std::fs::create_dir_all(other.join(".git")).unwrap();
            let run = |args: &[&str]| {
                let mut all = vec!["--json"];
                all.extend_from_slice(args);
                let done = pc.run_with(&other, &all, &[]).json();
                assert_eq!(done["ok"], true, "{args:?}: {done}");
                done
            };
            run(&["init"]);
            run(&["session", "start", "o1", "--harness", "claude-code"]);
            let pending = run(&["--session", "o1", "instructions", "pending"]);
            for instruction in pending["data"]["pending_instructions"].as_array().unwrap() {
                run(&[
                    "--session",
                    "o1",
                    "instructions",
                    "ack",
                    instruction["id"].as_str().unwrap(),
                ]);
            }
            run(&[
                "--session",
                "o1",
                "workspace",
                "rename",
                "tools",
                "--reason",
                "The other checkout is the tools.",
            ]);
            let refused = link(&pc, &["repo", "--reason", REASON]);
            (service, mac, pc, refused)
        }

        #[test]
        fn when_it_links_then_it_is_refused_as_existing() {
            let (_service, _mac, _pc, refused) = act();

            assert_eq!(refused["error"]["code"], "WORKSPACE_EXISTS", "{refused}");
        }

        #[test]
        fn when_it_links_then_the_refusal_names_the_workspace_that_had_the_name() {
            let (_service, _mac, _pc, refused) = act();

            assert_eq!(
                refused["error"]["details"]["workspace"], "tools",
                "{refused}"
            );
        }

        #[test]
        fn when_it_follows_the_advice_then_the_link_succeeds() {
            let (_service, mac, pc, refused) = act();
            let why = "'The pc has its own repo workspace.'";
            let renamed = follow(
                &mac,
                &advice(&refused, "orcnotes --session"),
                &[("<session>", "s1"), ("<new-name>", "app"), ("'<why>'", why)],
            );
            assert_eq!(renamed["ok"], true, "{renamed}");
            mac.ok(&["sync", "now"]);
            follow(&pc, &advice(&refused, "orcnotes sync now"), &[]);

            let linked = follow(
                &pc,
                &advice(&refused, "orcnotes workspace link"),
                &[("<new-name>", "app"), ("'<why>'", why)],
            );

            assert_eq!(linked["ok"], true, "{linked}");
        }
    }

    /// Round 3 of PR #209's review, M (#213): the pc followed the advice,
    /// so the mac's `app`, renamed from `repo`, is linked here beside the
    /// pc's `tools`, which was `repo` here first.
    mod given_the_pc_linked_the_macs_workspace_by_following_the_reserved_name_advice {
        use super::*;

        fn linked() -> (SyncService, Env, Env) {
            let (service, mac, pc) = setup();
            let other = pc.root.path().join("elsewhere").join("repo");
            std::fs::create_dir_all(other.join(".git")).unwrap();
            let run = |args: &[&str]| {
                let mut all = vec!["--json"];
                all.extend_from_slice(args);
                let done = pc.run_with(&other, &all, &[]).json();
                assert_eq!(done["ok"], true, "{args:?}: {done}");
            };
            run(&["init"]);
            run(&["session", "start", "o1", "--harness", "claude-code"]);
            let pending = pc
                .run_with(
                    &other,
                    &["--json", "--session", "o1", "instructions", "pending"],
                    &[],
                )
                .json();
            for instruction in pending["data"]["pending_instructions"].as_array().unwrap() {
                run(&[
                    "--session",
                    "o1",
                    "instructions",
                    "ack",
                    instruction["id"].as_str().unwrap(),
                ]);
            }
            run(&[
                "--session",
                "o1",
                "workspace",
                "rename",
                "tools",
                "--reason",
                "The other checkout is the tools.",
            ]);
            let refused = link(&pc, &["repo", "--reason", REASON]);
            let why = "'The pc has its own repo workspace.'";
            follow(
                &mac,
                &advice(&refused, "orcnotes --session"),
                &[("<session>", "s1"), ("<new-name>", "app"), ("'<why>'", why)],
            );
            mac.ok(&["sync", "now"]);
            follow(&pc, &advice(&refused, "orcnotes sync now"), &[]);
            let done = follow(
                &pc,
                &advice(&refused, "orcnotes workspace link"),
                &[("<new-name>", "app"), ("'<why>'", why)],
            );
            assert_eq!(done["ok"], true, "{done}");
            (service, mac, pc)
        }

        #[test]
        fn when_repo_is_named_with_workspace_then_it_is_refused_naming_tools() {
            let (_service, _mac, pc) = linked();

            let refused = json_outside(&pc, &["--workspace", "repo", "workspace", "show"]);

            assert_eq!(
                (
                    refused["error"]["code"].as_str(),
                    refused["error"]["details"]["now"].as_str()
                ),
                (Some("WORKSPACE_RENAMED"), Some("tools")),
                "{refused}"
            );
        }

        #[test]
        fn when_a_reference_to_repo_is_shown_then_it_is_refused_naming_tools() {
            let (_service, _mac, pc) = linked();

            let refused = json_outside(&pc, &["show", "orcnotes://repo/entry/e1"]);

            assert_eq!(
                (
                    refused["error"]["code"].as_str(),
                    refused["error"]["details"]["now"].as_str()
                ),
                (Some("WORKSPACE_RENAMED"), Some("tools")),
                "{refused}"
            );
        }
    }

    /// Round 3 of PR #209's review, M (#213): the pc links the mac's
    /// `app`, renamed from `repo`, while the pc's own workspace is still
    /// named `repo`, and only then renames its own to `tools`. Without the
    /// link dropping the mac's clashing row, the newest row wins and this
    /// passes too; it pins the case that preferring the row here first, the
    /// review's other fix, would get wrong (round 1 of PR #215's review,
    /// M2). The module before it fails without the drop.
    mod given_the_pc_renamed_its_repo_after_linking_the_macs_former_repo {
        use super::*;

        #[test]
        fn when_repo_is_named_with_workspace_then_it_is_refused_naming_tools() {
            let (_service, mac, pc) = setup();
            let why = "The pc has its own repo workspace.";
            mac.write(&["workspace", "rename", "app", "--reason", why]);
            mac.ok(&["sync", "now"]);
            pc.ok(&["sync", "now"]);
            let other = pc.root.path().join("elsewhere").join("repo");
            std::fs::create_dir_all(other.join(".git")).unwrap();
            let run = |args: &[&str]| {
                let mut all = vec!["--json"];
                all.extend_from_slice(args);
                let done = pc.run_with(&other, &all, &[]).json();
                assert_eq!(done["ok"], true, "{args:?}: {done}");
                done
            };
            run(&["init"]);
            let linked = link(&pc, &["app", "--reason", REASON]);
            assert_eq!(linked["ok"], true, "{linked}");
            run(&["session", "start", "o1", "--harness", "claude-code"]);
            let pending = run(&["--session", "o1", "instructions", "pending"]);
            for instruction in pending["data"]["pending_instructions"].as_array().unwrap() {
                run(&[
                    "--session",
                    "o1",
                    "instructions",
                    "ack",
                    instruction["id"].as_str().unwrap(),
                ]);
            }
            run(&[
                "--session",
                "o1",
                "workspace",
                "rename",
                "tools",
                "--reason",
                "The other checkout is the tools.",
            ]);

            let refused = json_outside(&pc, &["--workspace", "repo", "workspace", "show"]);

            assert_eq!(
                (
                    refused["error"]["code"].as_str(),
                    refused["error"]["details"]["now"].as_str()
                ),
                (Some("WORKSPACE_RENAMED"), Some("tools")),
                "{refused}"
            );
        }
    }

    /// Review of PR #209, M1: the copy waits to pull operations again, so
    /// its cursor is ahead of what it applied.
    mod given_a_copy_that_waits_to_pull_again {
        use super::*;

        fn act() -> (SyncService, Env, Env, Value) {
            let (service, mac, pc) = setup();
            let dir = copy_of(&pc, "mac").dir;
            let conn = rusqlite::Connection::open(dir.join("orcnotes.db")).unwrap();
            conn.execute(
                "INSERT INTO sync_state (key, value) VALUES ('copy_repull_after', '0')",
                [],
            )
            .unwrap();
            let refused = link(&pc, &["repo", "--reason", REASON]);
            (service, mac, pc, refused)
        }

        #[test]
        fn when_it_links_then_it_is_refused_as_busy() {
            let (_service, _mac, _pc, refused) = act();
            assert_eq!(refused["error"]["code"], "DATABASE_BUSY", "{refused}");
        }

        #[test]
        fn when_it_follows_the_advice_then_the_link_succeeds() {
            let (_service, _mac, pc, refused) = act();
            let synced = follow(&pc, &advice(&refused, "orcnotes sync now"), &[]);
            assert_eq!(synced["ok"], true, "{synced}");
            let linked = link(&pc, &["repo", "--reason", REASON]);
            assert_eq!(linked["ok"], true, "{linked}");
        }
    }

    /// Review of PR #209, M1: the copy holds part of an operation sent in
    /// parts whose last part hasn't come.
    mod given_a_copy_holding_part_of_an_operation {
        use super::*;

        #[test]
        fn when_it_links_then_it_is_refused_as_busy() {
            let (_service, _mac, pc) = setup();
            let dir = copy_of(&pc, "mac").dir;
            let conn = rusqlite::Connection::open(dir.join("orcnotes.db")).unwrap();
            conn.execute(
                "INSERT INTO sync_state (key, value) VALUES ('part:0193b000-0000-7000-8000-0000000000aa:1', '{}')",
                [],
            )
            .unwrap();

            let refused = link(&pc, &["repo", "--reason", REASON]);

            assert_eq!(refused["error"]["code"], "DATABASE_BUSY", "{refused}");
        }
    }

    /// sync-service FR-050: the mac, which owns `repo`, last reported a
    /// version before this build's, as a build before 0.7.0 does.
    mod given_the_mac_last_reported_an_older_version {
        use super::*;

        fn act() -> (SyncService, Env, Env, Value) {
            let (service, mac, pc) = setup();
            reported(&service, &mac, Some("0.5.0"));
            pc.ok(&["sync", "now"]);
            let refused = link(&pc, &["repo", "--reason", REASON]);
            (service, mac, pc, refused)
        }

        #[test]
        fn when_it_is_linked_then_it_is_refused_as_update_required() {
            let (_service, _mac, _pc, refused) = act();
            assert_eq!(
                refused["error"]["code"], "MACHINE_UPDATE_REQUIRED",
                "{refused}"
            );
        }

        #[test]
        fn when_it_is_linked_then_the_refusal_names_the_mac_and_its_version() {
            let (_service, _mac, _pc, refused) = act();
            assert_eq!(
                named_versions(&refused),
                [("mac".to_owned(), Some("0.5.0".to_owned()))],
                "{refused}"
            );
        }

        #[test]
        fn when_it_is_linked_then_the_message_names_the_mac_and_its_version() {
            let (_service, _mac, _pc, refused) = act();
            assert!(
                refused["error"]["message"]
                    .as_str()
                    .unwrap_or_default()
                    .contains("mac last reported 0.5.0"),
                "{refused}"
            );
        }

        #[test]
        fn when_it_is_linked_then_the_copy_of_the_mac_still_holds_it() {
            let (_service, _mac, pc, _refused) = act();
            assert_eq!(
                count_in_copy(
                    &pc,
                    "mac",
                    "SELECT COUNT(*) FROM workspaces WHERE name = 'repo'"
                ),
                1
            );
        }

        #[test]
        fn when_the_mac_updates_and_the_pc_follows_the_advice_then_the_link_succeeds() {
            let (_service, mac, pc, refused) = act();
            mac.ok(&["sync", "now"]);
            let synced = follow(&pc, &advice(&refused, "orcnotes sync now"), &[]);
            assert!(synced["ok"] == true, "precondition: sync now: {synced}");

            let linked = link(&pc, &["repo", "--reason", REASON]);

            assert_eq!(linked["ok"], true, "{linked}");
        }

        #[test]
        fn when_the_service_no_longer_lists_the_mac_then_the_link_succeeds() {
            let (service, mac, pc, _refused) = act();
            service.remove(&machine_id(&mac));
            pc.ok(&["sync", "now"]);
            let linked = link(&pc, &["repo", "--reason", REASON]);
            assert_eq!(linked["ok"], true, "{linked}");
        }
    }

    /// sync-service FR-050, review round 1 of PR #264, H1: the pc knows no
    /// version for the mac, so it can't tell the mac is on 0.7.0.
    mod given_the_mac_reported_no_version {
        use super::*;

        fn act() -> (SyncService, Env, Env, Value) {
            let (service, mac, pc) = setup();
            reported(&service, &mac, None);
            pc.ok(&["sync", "now"]);
            let refused = link(&pc, &["repo", "--reason", REASON]);
            (service, mac, pc, refused)
        }

        #[test]
        fn when_it_is_linked_then_it_is_refused_as_update_required() {
            let (_service, _mac, _pc, refused) = act();
            assert_eq!(
                refused["error"]["code"], "MACHINE_UPDATE_REQUIRED",
                "{refused}"
            );
        }

        #[test]
        fn when_it_is_linked_then_the_refusal_names_the_mac_with_no_version() {
            let (_service, _mac, _pc, refused) = act();
            assert_eq!(
                named_versions(&refused),
                [("mac".to_owned(), None)],
                "{refused}"
            );
        }

        /// Review round 2 of PR #264, L-a: `sync now` here can't learn a
        /// version the service never heard.
        #[test]
        fn when_it_is_linked_then_the_message_says_to_have_the_mac_sync_if_it_stays_unknown() {
            let (_service, _mac, _pc, refused) = act();
            assert!(
                refused["error"]["message"]
                    .as_str()
                    .unwrap_or_default()
                    .ends_with(
                        "if it's still unknown after that, mac hasn't reported a version; have it run `orcnotes sync now`"
                    ),
                "{refused}"
            );
        }
    }

    /// Review round 2 of PR #264, L-c: the service heard an empty version
    /// from the mac.
    mod given_the_mac_reported_an_empty_version {
        use super::*;

        #[test]
        fn when_it_is_linked_then_the_refusal_names_the_mac_with_no_version() {
            let (service, mac, pc) = setup();
            reported(&service, &mac, Some(""));
            pc.ok(&["sync", "now"]);

            let refused = link(&pc, &["repo", "--reason", REASON]);

            assert_eq!(
                named_versions(&refused),
                [("mac".to_owned(), None)],
                "{refused}"
            );
        }
    }

    /// Review round 2 of PR #264, L-b: the mac, which owns `repo`, last
    /// reported an older version, and the box doesn't know the pc's, which
    /// links it.
    mod given_one_machine_older_and_one_unknown {
        use super::*;

        fn act() -> Value {
            let (service, mac, pc) = setup();
            let linked = link(&pc, &["repo", "--reason", REASON]);
            assert!(linked["ok"] == true, "precondition: link: {linked}");
            let bx = other(&service, "box", Some(ORIGIN));
            reported(&service, &mac, Some("0.5.0"));
            reported(&service, &pc, None);
            bx.ok(&["sync", "now"]);
            link(&bx, &["repo", "--reason", REASON])
        }

        #[test]
        fn when_the_box_links_then_the_message_names_each_once() {
            let refused = act();
            assert!(
                refused["error"]["message"]
                    .as_str()
                    .unwrap_or_default()
                    .contains(": mac last reported 0.5.0 and this machine doesn't know which version pc last reported, so this checkout isn't linked to 'repo'; "),
                "{refused}"
            );
        }

        #[test]
        fn when_the_box_links_then_the_message_states_the_requirement_once() {
            let refused = act();
            assert_eq!(
                refused["error"]["message"]
                    .as_str()
                    .unwrap_or_default()
                    .matches("needs Orc Notes")
                    .count(),
                1,
                "{refused}"
            );
        }

        #[test]
        fn when_the_box_links_then_the_refusal_names_both() {
            let refused = act();
            assert_eq!(
                named_versions(&refused),
                [
                    ("mac".to_owned(), Some("0.5.0".to_owned())),
                    ("pc".to_owned(), None)
                ],
                "{refused}"
            );
        }
    }

    /// Review round 2 of PR #264, L-e: the pc holds the mac's `repo` as a
    /// workspace received before copies, which links in place (AC-034),
    /// and the mac last reported an older version.
    mod given_a_received_workspace_whose_owner_last_reported_an_older_version {
        use super::*;

        fn act() -> (SyncService, Env, Env, Value) {
            let (service, mac, pc) = setup();
            let gid: String = rusqlite::Connection::open(mac.data.join("orcnotes.db"))
                .unwrap()
                .query_row(
                    "SELECT gid FROM workspaces WHERE name = 'repo'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            pc.sql(&format!(
                "INSERT INTO workspaces (gid, name, created_at, remote_url, received_at)
                     VALUES ('{gid}', 'repo', 't', 'github.com/acme/app', 't')"
            ));
            reported(&service, &mac, Some("0.5.0"));
            pc.ok(&["sync", "now"]);
            let refused = link(&pc, &["repo", "--reason", REASON]);
            (service, mac, pc, refused)
        }

        #[test]
        fn when_it_is_linked_then_it_is_refused_as_update_required() {
            let (_service, _mac, _pc, refused) = act();
            assert_eq!(
                refused["error"]["code"], "MACHINE_UPDATE_REQUIRED",
                "{refused}"
            );
        }

        #[test]
        fn when_it_is_linked_then_it_stays_unlinked() {
            let (_service, _mac, pc, _refused) = act();
            assert_eq!(
                count_here(
                    &pc,
                    "SELECT COUNT(*) FROM workspaces WHERE name = 'repo' AND repo_root IS NOT NULL"
                ),
                0
            );
        }
    }

    /// Review round 1 of PR #264, H1: the pc's `sync.json` keeps no
    /// versions, as one 0.6.0 wrote doesn't, until it next hears the
    /// service's list.
    mod given_a_sync_json_without_versions {
        use super::*;

        fn act() -> (SyncService, Env, Env, Value) {
            let (service, mac, pc) = setup();
            reported(&service, &mac, Some("0.5.0"));
            pc.ok(&["sync", "now"]);
            forget_versions(&pc);
            let refused = link(&pc, &["repo", "--reason", REASON]);
            (service, mac, pc, refused)
        }

        #[test]
        fn when_it_is_linked_then_it_is_refused_as_update_required() {
            let (_service, _mac, _pc, refused) = act();
            assert_eq!(
                refused["error"]["code"], "MACHINE_UPDATE_REQUIRED",
                "{refused}"
            );
        }

        #[test]
        fn when_it_is_linked_then_the_message_advises_sync_now_here() {
            let (_service, _mac, _pc, refused) = act();
            assert_eq!(
                advised(&refused).first().map(String::as_str),
                Some("orcnotes sync now"),
                "{refused}"
            );
        }

        #[test]
        fn when_it_follows_the_advice_then_the_refusal_names_the_macs_version() {
            let (_service, _mac, pc, refused) = act();
            let synced = follow(&pc, &advice(&refused, "orcnotes sync now"), &[]);
            assert!(synced["ok"] == true, "precondition: sync now: {synced}");

            let again = link(&pc, &["repo", "--reason", REASON]);

            assert_eq!(
                named_versions(&again),
                [("mac".to_owned(), Some("0.5.0".to_owned()))],
                "{again}"
            );
        }
    }

    /// Review round 1 of PR #264, L1: the mac and the pc, which links its
    /// `repo`, both last reported a version before this build's; the box
    /// links it too.
    mod given_two_machines_last_reported_older_versions {
        use super::*;

        #[test]
        fn when_the_box_links_then_the_message_names_both_with_their_versions() {
            let (service, mac, pc) = setup();
            let linked = link(&pc, &["repo", "--reason", REASON]);
            assert!(linked["ok"] == true, "precondition: link: {linked}");
            let bx = other(&service, "box", Some(ORIGIN));
            reported(&service, &mac, Some("0.5.0"));
            reported(&service, &pc, Some("0.5.1"));
            bx.ok(&["sync", "now"]);

            let refused = link(&bx, &["repo", "--reason", REASON]);

            assert!(
                refused["error"]["message"]
                    .as_str()
                    .unwrap_or_default()
                    .contains(": mac last reported 0.5.0 and pc last reported 0.5.1, so"),
                "{refused}"
            );
        }
    }

    /// Review round 1 of PR #264, L1: what keeps the versions in
    /// `sync.json` current.
    mod given_the_mac_reported_an_older_version_on_the_service {
        use super::*;

        #[test]
        fn when_the_pc_reads_sync_status_then_its_sync_json_keeps_the_macs_version() {
            let (service, mac, pc) = setup();
            reported(&service, &mac, Some("0.5.0"));

            pc.ok(&["sync", "status"]);

            assert_eq!(kept_version(&pc, &mac).as_deref(), Some("0.5.0"));
        }

        #[test]
        fn when_the_pc_runs_sync_now_then_its_sync_json_keeps_the_macs_version() {
            let (service, mac, pc) = setup();
            reported(&service, &mac, Some("0.5.0"));

            pc.ok(&["sync", "now"]);

            assert_eq!(kept_version(&pc, &mac).as_deref(), Some("0.5.0"));
        }
    }

    /// sync-service FR-050: the pc links the mac's `repo` and last reported
    /// a version before this build's; the box, a checkout of the same
    /// repository, links it too.
    mod given_a_linking_machine_last_reported_an_older_version {
        use super::*;

        fn act() -> (SyncService, Env, Env, Env, Value) {
            let (service, mac, pc) = setup();
            let linked = link(&pc, &["repo", "--reason", REASON]);
            assert_eq!(linked["ok"], true, "{linked}");
            let bx = other(&service, "box", Some(ORIGIN));
            reported(&service, &pc, Some("0.5.0"));
            bx.ok(&["sync", "now"]);
            let refused = link(&bx, &["repo", "--reason", REASON]);
            (service, mac, pc, bx, refused)
        }

        #[test]
        fn when_the_box_links_then_it_is_refused_as_update_required() {
            let (_service, _mac, _pc, _bx, refused) = act();
            assert_eq!(
                refused["error"]["code"], "MACHINE_UPDATE_REQUIRED",
                "{refused}"
            );
        }

        #[test]
        fn when_the_box_links_then_the_refusal_names_only_the_pc() {
            let (_service, _mac, _pc, _bx, refused) = act();
            assert_eq!(
                named_versions(&refused),
                [("pc".to_owned(), Some("0.5.0".to_owned()))],
                "{refused}"
            );
        }

        #[test]
        fn when_the_service_no_longer_lists_the_pc_then_the_box_links() {
            let (service, _mac, pc, bx, _refused) = act();
            service.remove(&machine_id(&pc));
            bx.ok(&["sync", "now"]);
            let linked = link(&bx, &["repo", "--reason", REASON]);
            assert_eq!(linked["ok"], true, "{linked}");
        }
    }
}

/// The mac and the pc after the mac, which first shared `repo`, is removed
/// from the service, added again, and connects afresh, sending a new
/// snapshot of `repo`, made before it received the pc's work; the mac's
/// entry has the body in the file `body` if given. The pc then catches up.
fn connected_again(body: Option<&std::path::Path>) -> (SyncService, Env, Env) {
    let service = SyncService::start();
    let (uid, token) = service.add_machine("mac");
    let mac = Env::new();
    set_origin(&mac, ORIGIN);
    mac.ok(&["init"]);
    mac.ok(&["session", "start", "s1", "--harness", "claude-code"]);
    mac.ack_pending("s1");
    let mut add = vec![
        "entry",
        "add",
        "Ship the parser",
        "--workflow",
        "work",
        "--status",
        "todo",
    ];
    let body = body.map(|path| path.to_string_lossy().into_owned());
    if let Some(path) = &body {
        add.extend_from_slice(&["--body-file", path]);
    }
    mac.write(&add);
    connect(&mac, &service, &token);
    mac.ok(&["sync", "now"]);
    let pc = other(&service, "pc", Some(ORIGIN));
    let linked = link(&pc, &["repo", "--reason", REASON]);
    assert_eq!(linked["ok"], true, "{linked}");
    pc.ok(&["session", "start", "p1", "--harness", "claude-code"]);
    pc.ack_pending("p1");
    write_in(
        &pc,
        "p1",
        &[
            "entry",
            "add",
            "PC work",
            "--workflow",
            "work",
            "--status",
            "todo",
        ],
    );
    pc.ok(&["sync", "now"]);
    service.remove(&uid);
    mac.ok(&["sync", "status"]);
    mac.ok(&["sync", "disconnect", "--reason", "Removed from sync."]);
    let (_, token) = service.add_machine("mac");
    connect(&mac, &service, &token);
    mac.ok(&["sync", "now"]);
    pc.ok(&["sync", "now"]);
    (service, mac, pc)
}

/// Review of PR #209, H1: the mac, which first shared `repo`, is removed
/// from the service, added again, and connects afresh, sending a new
/// snapshot of `repo`, made before it received the pc's work.
mod given_the_pc_linked_when_the_mac_connects_again_as_a_new_machine {
    use super::*;

    fn act() -> (SyncService, Env, Env) {
        connected_again(None)
    }

    #[test]
    fn when_the_pc_catches_up_then_its_own_entry_stays() {
        let (_service, _mac, pc) = act();

        let listed = pc.json(&["entry", "list"]);

        assert!(titles(&listed).contains(&"PC work".to_owned()), "{listed}");
    }

    #[test]
    fn when_the_pc_catches_up_then_its_session_stays() {
        let (_service, _mac, pc) = act();

        let sessions = count_here(&pc, "SELECT COUNT(*) FROM sessions WHERE name = 'p1'");

        assert_eq!(sessions, 1);
    }

    #[test]
    fn when_the_pc_catches_up_then_its_checkout_stays_linked() {
        let (_service, _mac, pc) = act();

        let written = pc.run(&[
            "--json",
            "--session",
            "p1",
            "entry",
            "add",
            "More PC work",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);

        assert_eq!(written.code, 0, "{}{}", written.stdout, written.stderr);
    }
}

/// Review round 2 of PR #209, H1: the mac's new snapshot of `repo` is over
/// what one operation holds, so it arrives in parts, and the last part
/// joins them into the snapshot.
mod given_the_pc_linked_when_the_mac_with_a_large_entry_connects_again_as_a_new_machine {
    use super::*;

    fn act() -> (tempfile::TempDir, SyncService, Env, Env) {
        let dir = tempfile::tempdir().unwrap();
        let body = dir.path().join("body.md");
        std::fs::write(&body, "Parse it. ".repeat(300 * 1024 / 10)).unwrap();
        let (service, mac, pc) = connected_again(Some(&body));
        (dir, service, mac, pc)
    }

    #[test]
    fn when_the_pc_catches_up_then_its_own_entry_stays() {
        let (_dir, _service, _mac, pc) = act();

        let listed = pc.json(&["entry", "list"]);

        assert!(titles(&listed).contains(&"PC work".to_owned()), "{listed}");
    }

    #[test]
    fn when_the_pc_catches_up_then_its_session_stays() {
        let (_dir, _service, _mac, pc) = act();

        let sessions = count_here(&pc, "SELECT COUNT(*) FROM sessions WHERE name = 'p1'");

        assert_eq!(sessions, 1);
    }

    #[test]
    fn when_the_pc_catches_up_then_it_holds_none_of_the_snapshots_parts() {
        let (_dir, _service, _mac, pc) = act();

        let held = count_here(
            &pc,
            "SELECT COUNT(*) FROM sync_state WHERE key LIKE 'part:%'",
        );

        assert_eq!(held, 0);
    }
}

/// Review of PR #209, M2: a workspace this machine received before copies
/// (schema 6), which no checkout here links, keeps its owner's copy current.
mod given_a_received_workspace_no_checkout_here_links {
    use super::*;

    #[test]
    fn when_its_owner_writes_then_its_owners_copy_holds_it() {
        let (service, mac, _pc) = setup();
        let bx = other(&service, "box", None);
        let gid: String = rusqlite::Connection::open(mac.data.join("orcnotes.db"))
            .unwrap()
            .query_row(
                "SELECT gid FROM workspaces WHERE name = 'repo'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        bx.sql(&format!(
            "INSERT INTO workspaces (gid, name, created_at, received_at)
                 VALUES ('{gid}', 'repo', 't', 't')"
        ));
        mac.write(&[
            "entry",
            "add",
            "After the box",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        mac.ok(&["sync", "now"]);

        bx.ok(&["sync", "now"]);

        assert_eq!(
            count_in_copy(
                &bx,
                "mac",
                "SELECT COUNT(*) FROM entries WHERE title = 'After the box'"
            ),
            1
        );
    }
}

/// Review of PR #209, L1: a workspace received before copies (schema 6)
/// links in place, and records its link like any other.
mod given_a_received_workspace_linked_in_place {
    use super::*;

    #[test]
    fn when_the_checkout_links_it_then_it_records_its_link() {
        let service = SyncService::start();
        let pc = other(&service, "pc", Some(ORIGIN));
        pc.sql(
            "INSERT INTO workspaces (gid, name, created_at, remote_url, received_at)
                 VALUES ('0193b000-0000-7000-8000-000000000001', 'shared', 't', 'github.com/acme/app', 't')",
        );

        pc.ok(&["workspace", "link", "shared", "--reason", REASON]);

        let mut store = orcnotes_core::Store::open(&pc.data).unwrap();
        let outbox = store.read(orcnotes_core::sync::outbox::all).unwrap();
        assert!(
            outbox.iter().any(|envelope| matches!(
                envelope.operation,
                orcnotes_core::sync::operation::Operation::WorkspaceLink(_)
            )),
            "{outbox:?}"
        );
    }
}

/// Review of PR #209, L4: a machine the service no longer lists drops out
/// of the machines that link a workspace.
mod given_the_pc_removed_from_the_service {
    use super::*;

    #[test]
    fn when_the_mac_lists_its_workspaces_then_the_pc_no_longer_links_repo() {
        let service = SyncService::start();
        let mac = mac(&service);
        let (pc_uid, token) = service.add_machine("pc");
        let pc = Env::new();
        set_origin(&pc, ORIGIN);
        connect(&pc, &service, &token);
        pc.ok(&["sync", "now"]);
        let linked = link(&pc, &["repo", "--reason", REASON]);
        assert_eq!(linked["ok"], true, "{linked}");
        pc.ok(&["sync", "now"]);
        mac.ok(&["sync", "now"]);
        let pc_id = machine_id(&pc);
        service.remove(&pc_uid);
        mac.ok(&["sync", "status"]);

        let listed = mac.json(&["workspace", "list", "--all-machines"]);

        let text = listed.to_string();
        let repo = listed["data"]["workspaces"]
            .as_array()
            .unwrap()
            .iter()
            .find(|workspace| workspace["name"] == "repo")
            .unwrap_or_else(|| panic!("{text}"))
            .clone();
        let machines: Vec<String> = repo["linked"]["machines"]
            .as_array()
            .map(|machines| {
                machines
                    .iter()
                    .map(|machine| machine["id"].as_str().unwrap_or_default().to_owned())
                    .collect()
            })
            .unwrap_or_default();
        assert!(!machines.contains(&pc_id), "{text}");
    }
}

/// Review of PR #209, L3: an operation of a linked workspace this build
/// can't read, written by a machine other than the one whose copy holds the
/// workspace: the machine stops at it, so the owning machine's copy never
/// goes on missing it (sync-service FR-021).
mod given_an_unreadable_operation_of_a_linked_workspace {
    use super::*;

    #[test]
    fn when_the_box_applies_it_then_the_box_stops_at_it() {
        let (service, mac, pc) = setup();
        let linked = link(&pc, &["repo", "--reason", REASON]);
        assert_eq!(linked["ok"], true, "{linked}");
        pc.ok(&["session", "start", "p1", "--harness", "claude-code"]);
        pc.ack_pending("p1");
        pc.ok(&["sync", "now"]);
        let bx = other(&service, "box", None);
        drop(mac);
        let token = std::fs::read_to_string(bx.data.join("sync-token")).unwrap();
        let client = orcnotes_sync_client::Client::new(
            &orcnotes_sync_client::ServiceUrl::parse(&service.url()).unwrap(),
            orcnotes_sync_client::INTERACTIVE,
        );
        let ops = client.catch_up(token.trim(), 0).unwrap().ops;
        let pc_id = machine_id(&pc);
        let mut raw = ops
            .iter()
            .rev()
            .find(|op| {
                op["envelope"]["machine"] == pc_id.as_str()
                    && !op["envelope"]["workspace"].is_null()
            })
            .unwrap()
            .clone();
        raw["seq"] = serde_json::json!(service.last_seq() + 1);
        raw["envelope"]["op"] = serde_json::json!("0193b000-0000-7000-8000-0000000000bb");
        raw["envelope"]["a_field_from_a_later_release"] = serde_json::json!(true);
        let settings = orcnotes_core::sync::settings::Files::in_dir(&bx.data)
            .connection()
            .unwrap()
            .unwrap();
        let seen = orcnotes::copies::cursor(&bx.data).unwrap();
        let seq = raw["seq"].as_i64().unwrap();

        orcnotes::copies::apply_relayed(&bx.data, &settings.machine.id, &[raw], seen).unwrap();

        assert_eq!(
            orcnotes::copies::update_required(&bx.data)
                .unwrap()
                .map(|stop| stop.seq),
            Some(seq)
        );
    }
}
