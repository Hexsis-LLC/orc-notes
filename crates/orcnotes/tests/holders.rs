//! Where work is held, and the one resolver for workspaces and references
//! across machines (sync-service FR-026, FR-027, FR-029).

mod support;

use orcnotes::holders::{Holder, Holdings};
use orcnotes_core::ErrorCode;
use orcnotes_core::reference::{self, Reference, Target};
use std::path::Path;
use support::Env;
use support::sync_service::SyncService;

/// A machine named `name`, connected to `service` and sharing its
/// repository's workspace, `repo`, with an entry its session wrote.
fn connected(service: &SyncService, name: &str) -> Env {
    let (_, token) = service.add_machine(name);
    let env = Env::with_session();
    let title = format!("Ship {name}'s parser");
    env.write(&[
        "entry",
        "add",
        &title,
        "--workflow",
        "work",
        "--status",
        "todo",
    ]);
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    env.ok(&["sync", "now"]);
    env
}

/// A connected machine named `name` whose only workspace, `notes`, is
/// made outside any repository.
fn connected_without_repo(service: &SyncService, name: &str) -> Env {
    let (_, token) = service.add_machine(name);
    let env = Env::new();
    env.run_with(&env.outside(), &["init", "--workspace", "notes"], &[]);
    env.ok(&[
        "sync",
        "connect",
        &service.url(),
        "--token",
        &token,
        "--share-workspaces",
    ]);
    env
}

fn sync_now(env: &Env) {
    env.ok(&["sync", "now"]);
}

fn holdings(env: &Env) -> Holdings {
    Holdings::read(&env.data).unwrap()
}

fn copy_name(holder: &Holder) -> Option<String> {
    holder.copy().map(|copy| copy.machine.name.clone())
}

/// The Mac and the PC both have a workspace `repo`; the PC holds the
/// Mac's copy.
mod given_a_workspace_name_held_here_and_by_a_copy {
    use super::*;

    fn setup() -> (SyncService, Env, Env) {
        let service = SyncService::start();
        let mac = connected(&service, "mac");
        let pc = connected(&service, "pc");
        sync_now(&pc);
        (service, mac, pc)
    }

    #[test]
    fn when_it_is_located_without_a_machine_then_this_machines_own_is_found() {
        let (_service, _mac, pc) = setup();

        let located = holdings(&pc).locate("repo", None).unwrap();

        assert_eq!(located.holder, Holder::Here);
    }

    #[test]
    fn when_it_is_located_without_a_machine_then_the_notice_gives_the_copys_reference() {
        let (_service, _mac, pc) = setup();
        let reference = Reference::new("repo", Target::Entry("e1".to_owned()));

        let located = holdings(&pc).locate("repo", None).unwrap();

        assert!(
            located
                .notice(&reference)
                .unwrap()
                .contains("orcnotes://mac@repo/entry/e1")
        );
    }

    #[test]
    fn when_it_is_located_on_the_other_machine_then_its_copy_is_found() {
        let (_service, _mac, pc) = setup();

        let located = holdings(&pc).locate("repo", Some("mac")).unwrap();

        assert_eq!(copy_name(&located.holder).as_deref(), Some("mac"));
    }

    #[test]
    fn when_the_machine_is_named_in_another_case_then_its_copy_is_found() {
        let (_service, _mac, pc) = setup();

        let located = holdings(&pc).locate("repo", Some("MAC")).unwrap();

        assert_eq!(copy_name(&located.holder).as_deref(), Some("mac"));
    }

    #[test]
    fn when_it_is_located_on_this_machine_by_name_then_its_own_is_found() {
        let (_service, _mac, pc) = setup();

        let located = holdings(&pc).locate("repo", Some("pc")).unwrap();

        assert_eq!(located.holder, Holder::Here);
    }

    #[test]
    fn when_an_unknown_machine_is_named_then_it_is_refused_as_machine_unknown() {
        let (_service, _mac, pc) = setup();

        let refused = holdings(&pc).locate("repo", Some("laptop")).unwrap_err();

        assert_eq!(refused.code, ErrorCode::MachineUnknown);
    }

    #[test]
    fn when_a_reference_to_this_machines_own_is_built_then_it_names_this_machine() {
        let (_service, _mac, pc) = setup();

        let qualifier = holdings(&pc).qualifier(&Holder::Here, "repo").unwrap();

        assert_eq!(qualifier.as_deref(), Some("pc"));
    }

    #[test]
    fn when_a_reference_to_the_copys_is_built_then_it_names_the_other_machine() {
        let (_service, _mac, pc) = setup();
        let held = holdings(&pc);
        let located = held.locate("repo", Some("mac")).unwrap();

        let qualifier = held.qualifier(&located.holder, "repo").unwrap();

        assert_eq!(qualifier.as_deref(), Some("mac"));
    }

    #[test]
    fn when_a_reference_naming_the_mac_is_resolved_on_the_mac_then_its_own_is_found() {
        let (_service, mac, _pc) = setup();
        let parsed = reference::parse("orcnotes://mac@repo/entry/e1").unwrap();

        let located = holdings(&mac).resolve(&parsed).unwrap();

        assert_eq!(located.holder, Holder::Here);
    }
}

mod given_a_workspace_name_only_one_copy_holds {
    use super::*;

    fn setup() -> (SyncService, Env, Env) {
        let service = SyncService::start();
        let mac = connected(&service, "mac");
        let pc = connected_without_repo(&service, "pc");
        sync_now(&pc);
        (service, mac, pc)
    }

    #[test]
    fn when_it_is_located_without_a_machine_then_the_copy_is_found() {
        let (_service, _mac, pc) = setup();

        let located = holdings(&pc).locate("repo", None).unwrap();

        assert_eq!(copy_name(&located.holder).as_deref(), Some("mac"));
    }

    #[test]
    fn when_it_is_asked_for_as_another_machines_then_the_mac_is_named() {
        let (_service, _mac, pc) = setup();

        let owner = holdings(&pc).owner_elsewhere("repo").unwrap();

        assert_eq!(owner.map(|copy| copy.machine.name).as_deref(), Some("mac"));
    }

    #[test]
    fn when_this_machines_own_workspace_is_asked_for_then_no_other_machine_is_named() {
        let (_service, _mac, pc) = setup();

        let owner = holdings(&pc).owner_elsewhere("notes").unwrap();

        assert_eq!(owner, None);
    }

    #[test]
    fn when_its_copy_is_read_then_its_database_is_unchanged() {
        let (_service, _mac, pc) = setup();
        let held = holdings(&pc);
        let dir = held.copies[0].dir.clone();
        let before = digest(&dir);

        held.locate("repo", None).unwrap();
        held.copies[0]
            .open()
            .unwrap()
            .read(orcnotes_core::workspace::list)
            .unwrap();

        assert_eq!(digest(&dir), before);
    }

    #[test]
    fn when_its_copy_is_read_then_how_current_it_is_is_known() {
        let (_service, _mac, pc) = setup();

        let held = holdings(&pc);

        assert!(held.copies[0].as_of.is_some());
    }
}

mod given_a_workspace_name_two_copies_hold_and_this_machine_doesnt {
    use super::*;

    fn setup() -> (SyncService, Env, Env, Env) {
        let service = SyncService::start();
        let mac = connected(&service, "mac");
        let arch = connected(&service, "arch");
        let pc = connected_without_repo(&service, "pc");
        sync_now(&pc);
        (service, mac, arch, pc)
    }

    #[test]
    fn when_it_is_located_without_a_machine_then_it_is_refused_as_ambiguous() {
        let (_service, _mac, _arch, pc) = setup();

        let refused = holdings(&pc).locate("repo", None).unwrap_err();

        assert_eq!(refused.code, ErrorCode::ReferenceAmbiguous);
    }

    #[test]
    fn when_it_is_refused_then_the_details_give_each_machines_reference() {
        let (_service, _mac, _arch, pc) = setup();

        let refused = holdings(&pc).locate("repo", None).unwrap_err();

        assert_eq!(
            refused.details.unwrap()["references"],
            serde_json::json!(["orcnotes://arch@repo", "orcnotes://mac@repo"])
        );
    }

    #[test]
    fn when_it_is_located_on_one_machine_then_that_copy_is_found() {
        let (_service, _mac, _arch, pc) = setup();

        let located = holdings(&pc).locate("repo", Some("arch")).unwrap();

        assert_eq!(copy_name(&located.holder).as_deref(), Some("arch"));
    }
}

mod given_an_entry_written_on_a_connected_machine {
    use super::*;

    #[test]
    fn when_its_owner_is_filled_in_then_it_names_the_session_harness_and_machine() {
        let service = SyncService::start();
        let _mac = connected(&service, "mac");
        let pc = connected_without_repo(&service, "pc");
        sync_now(&pc);
        let held = holdings(&pc);

        let located = held.locate("repo", None).unwrap();
        let mut owner = held.copies[0]
            .open()
            .unwrap()
            .read(|tx| {
                let found = orcnotes_core::workspace::find_by_name(tx, "repo")?;
                Ok(orcnotes_core::entry::get(tx, &found, "e1")?.owner)
            })
            .unwrap();

        held.fill_owner(&located.holder, &mut owner);

        assert_eq!(
            (
                owner.session.as_str(),
                owner.harness.as_str(),
                owner.machine.map(|machine| machine.name)
            ),
            ("s1", "claude-code", Some("mac".to_owned()))
        );
    }
}

/// The SHA-256 of every file in a copy's folder but its lock.
fn digest(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<(String, Vec<u8>)> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_name() != "apply.lock")
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                std::fs::read(entry.path()).unwrap_or_default(),
            )
        })
        .collect();
    files.sort();
    files
}

#[test]
fn given_no_copies_when_a_name_is_located_then_this_machine_is_searched_as_before() {
    let env = Env::with_session();

    let located = Holdings::read(&env.data)
        .unwrap()
        .locate("repo", None)
        .unwrap();

    assert_eq!((located.holder, located.elsewhere.len()), (Holder::Here, 0));
}

/// A copy at an older schema, as one this build hasn't applied to yet.
mod given_a_copy_at_an_older_schema {
    use super::*;

    fn setup() -> (Env, std::path::PathBuf) {
        let env = Env::with_session();
        let dir = orcnotes::copies::copy_dir(&env.data, "0193a1b2-0000-7000-8000-0000000000cc");
        std::fs::create_dir_all(&dir).unwrap();
        let conn = rusqlite::Connection::open(dir.join("orcnotes.db")).unwrap();
        orcnotes_core::sync::scope::register(&conn).unwrap();
        orcnotes_core::schema::create_at_version(&conn, 6).unwrap();
        (env, dir)
    }

    fn files_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| !name.ends_with("-shm") && !name.ends_with("-wal"))
            .collect();
        names.sort();
        names
    }

    #[test]
    fn when_the_holdings_are_read_and_a_name_located_then_its_schema_is_unchanged() {
        let (env, dir) = setup();

        let held = Holdings::read(&env.data).unwrap();
        held.locate("repo", None).unwrap();

        let conn = rusqlite::Connection::open(dir.join("orcnotes.db")).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 6);
    }

    #[test]
    fn when_the_holdings_are_read_and_a_name_located_then_no_backup_is_made() {
        let (env, dir) = setup();

        let held = Holdings::read(&env.data).unwrap();
        held.locate("repo", None).unwrap();

        assert_eq!(files_in(&dir), ["orcnotes.db"]);
    }
}

/// The Mac was removed and added again: the service lists its new ID, and
/// the copy of its old one is left (review round 1, M4).
mod given_a_left_over_copy_of_a_machine_added_again {
    use super::*;

    const OLD: &str = "0193a1b2-0000-7000-8000-0000000000dd";

    fn setup() -> (SyncService, Env, Env) {
        let service = SyncService::start();
        let mac = connected(&service, "mac");
        let pc = connected_without_repo(&service, "pc");
        sync_now(&pc);
        let held = holdings(&pc);
        let old = orcnotes::copies::copy_dir(&pc.data, OLD);
        std::fs::create_dir_all(&old).unwrap();
        std::fs::copy(
            held.copies[0].dir.join("orcnotes.db"),
            old.join("orcnotes.db"),
        )
        .unwrap();
        (service, mac, pc)
    }

    #[test]
    fn when_the_holdings_are_read_then_the_left_over_copy_is_named_by_its_id() {
        let (_service, _mac, pc) = setup();

        let names: Vec<String> = holdings(&pc)
            .copies
            .iter()
            .map(|copy| copy.machine.name.clone())
            .collect();

        assert!(names.contains(&OLD.to_owned()) && names.contains(&"mac".to_owned()));
    }

    #[test]
    fn when_the_machine_is_named_then_the_listed_one_is_found() {
        let (_service, _mac, pc) = setup();

        let located = holdings(&pc).locate("repo", Some("mac")).unwrap();

        assert_ne!(located.holder.copy().unwrap().machine.id, OLD);
    }
}

#[test]
fn given_a_reference_naming_another_machine_when_it_is_shown_then_the_copy_is_read_not_this_machines_own()
 {
    let service = SyncService::start();
    let _mac = connected(&service, "mac");
    let pc = connected(&service, "pc");
    sync_now(&pc);

    let shown = pc.json(&["show", "orcnotes://mac@repo/entry/e1"]);

    assert_eq!(shown["held_on"]["machine"]["name"], "mac");
}

#[test]
fn given_a_copy_being_rebuilt_when_the_holdings_are_read_then_it_is_left_out() {
    let env = Env::with_session();
    let dir = orcnotes::copies::copy_dir(&env.data, "0193a1b2-0000-7000-8000-0000000000ee");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(env.data.join("orcnotes.db"), dir.join("orcnotes.db")).unwrap();
    std::fs::write(dir.join(orcnotes::copies::REBUILDING), b"").unwrap();

    let held = Holdings::read(&env.data).unwrap();

    assert!(held.copies.is_empty());
}

/// The Mac renamed `repo` after the PC fetched it: the PC's copy holds
/// `repo` as a former name (review round 1, L1).
#[test]
fn given_a_copy_holding_a_former_name_when_it_is_located_then_the_copy_is_found() {
    let service = SyncService::start();
    let mac = connected(&service, "mac");
    mac.write(&[
        "workspace",
        "rename",
        "repo-two",
        "--reason",
        "Clearer name.",
    ]);
    mac.ok(&["sync", "now"]);
    let pc = connected_without_repo(&service, "pc");
    sync_now(&pc);

    let located = holdings(&pc).locate("repo", None).unwrap();

    assert_eq!(copy_name(&located.holder).as_deref(), Some("mac"));
}

/// The PC renamed its own `repo` to `mine`. A reference naming the Mac is
/// answered by the Mac's work, never by that rename (review of #332).
mod given_this_machine_renamed_its_own_repo {
    use super::*;

    fn rename(env: &Env, to: &str) {
        env.write(&["workspace", "rename", to, "--reason", "Clearer name."]);
    }

    /// The PC, holding a copy of what `service` has of the Mac.
    fn renamed_pc(service: &SyncService) -> Env {
        let pc = connected(service, "pc");
        rename(&pc, "mine");
        sync_now(&pc);
        pc
    }

    #[test]
    fn when_a_reference_to_the_macs_repo_is_shown_then_the_macs_copy_is_read() {
        let service = SyncService::start();
        let _mac = connected(&service, "mac");
        let pc = renamed_pc(&service);

        let shown = pc.json(&["show", "orcnotes://mac@repo/entry/e1"]);

        assert_eq!(shown["held_on"]["machine"]["name"], "mac", "{shown}");
    }

    #[test]
    fn when_the_mac_renamed_its_repo_too_then_showing_it_is_refused_with_the_macs_new_name() {
        let service = SyncService::start();
        let mac = connected(&service, "mac");
        rename(&mac, "theirs");
        sync_now(&mac);
        let pc = renamed_pc(&service);

        let refused = pc.json(&["show", "orcnotes://mac@repo/entry/e1"]);

        assert_eq!(
            (
                refused["error"]["code"].as_str(),
                refused["error"]["details"]["now"].as_str()
            ),
            (Some("WORKSPACE_RENAMED"), Some("theirs")),
            "{refused}"
        );
    }

    #[test]
    fn when_the_mac_has_no_repo_then_showing_it_is_refused_as_the_mac_not_having_it() {
        let service = SyncService::start();
        let mac = connected_without_repo(&service, "mac");
        sync_now(&mac);
        let pc = renamed_pc(&service);

        let refused = pc.json(&["show", "orcnotes://mac@repo/entry/e1"]);

        assert_eq!(
            (
                refused["error"]["code"].as_str(),
                refused["error"]["details"]["machine"].as_str()
            ),
            (Some("WORKSPACE_NOT_FOUND"), Some("mac")),
            "{refused}"
        );
    }
}

/// Ana's Mac renamed its `repo` to `notes`, a name the PC's own workspace has
/// too, and the PC never had a `repo` (#403).
mod given_another_machine_renamed_its_workspace_to_a_name_this_machine_has {
    use super::*;

    const MACHINE: &str = "Ana's Mac";

    /// The PC, with a workspace `notes` of its own and the copy that holds
    /// `repo` as a former name.
    fn setup() -> (SyncService, Env) {
        let service = SyncService::start();
        let mac = connected(&service, MACHINE);
        mac.write(&["workspace", "rename", "notes", "--reason", "Clearer name."]);
        sync_now(&mac);
        let pc = connected_without_repo(&service, "pc");
        sync_now(&pc);
        (service, pc)
    }

    /// The machine whose work is read once the command each refusal advises,
    /// from `args` on, is run as printed until one succeeds.
    fn read_by_the_advice(pc: &Env, args: &[&str]) -> serde_json::Value {
        let mut words: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        for _ in 0..3 {
            let mut args = vec!["--json"];
            args.extend(words.iter().map(String::as_str).filter(|w| *w != "--json"));
            let answer = pc.run_with(&pc.outside(), &args, &[]).json();
            if answer["ok"] == true {
                return answer["held_on"]["machine"]["name"].clone();
            }
            let message = answer["error"]["message"].as_str().unwrap();
            let advised = message.split('`').nth(1).expect(message);
            words = support::shell_words(advised).split_off(1);
        }
        panic!("the advice never succeeds: {words:?}");
    }

    #[test]
    fn when_a_reference_to_it_names_no_machine_then_the_advice_reads_that_machines() {
        let (_service, pc) = setup();

        let read = read_by_the_advice(&pc, &["show", "orcnotes://repo"]);

        assert_eq!(read, MACHINE);
    }

    #[test]
    fn when_a_session_of_it_is_read_by_such_a_reference_then_the_advice_reads_that_machines() {
        let (_service, pc) = setup();

        let read = read_by_the_advice(&pc, &["session", "show", "orcnotes://repo/session/s1"]);

        assert_eq!(read, MACHINE);
    }

    #[test]
    fn when_a_reference_to_it_names_the_machine_then_the_advice_reads_that_machines() {
        let (_service, pc) = setup();

        let read = read_by_the_advice(&pc, &["show", "orcnotes://Ana%27s%20Mac@repo"]);

        assert_eq!(read, MACHINE);
    }

    #[test]
    fn when_it_is_named_with_workspace_and_machine_then_the_advice_reads_that_machines() {
        let (_service, pc) = setup();

        let read = read_by_the_advice(
            &pc,
            &[
                "--workspace",
                "repo",
                "--machine",
                MACHINE,
                "session",
                "list",
            ],
        );

        assert_eq!(read, MACHINE);
    }

    #[test]
    fn when_it_is_named_with_workspace_alone_then_the_advice_reads_that_machines() {
        let (_service, pc) = setup();

        let read = read_by_the_advice(&pc, &["--workspace", "repo", "session", "list"]);

        assert_eq!(read, MACHINE);
    }
}

/// The Mac has no `repo`, which the PC and the box have. A reference naming
/// the Mac is refused as the Mac not having it: neither theirs, nor a
/// machine or an entry that isn't there.
mod given_a_reference_naming_a_machine_without_that_workspace {
    use super::*;

    const REFERENCE: &str = "orcnotes://mac@repo/entry/e1";

    fn assert_not_the_macs(refused: &serde_json::Value) {
        let error = &refused["error"];
        assert_eq!(
            (error["code"].as_str(), &error["details"]),
            (
                Some("WORKSPACE_NOT_FOUND"),
                &serde_json::json!({"workspace": "repo", "machine": "mac"})
            ),
            "{refused}"
        );
    }

    #[test]
    fn when_it_is_shown_where_this_machine_has_one_then_it_is_refused_as_the_mac_not_having_it() {
        let service = SyncService::start();
        let mac = connected_without_repo(&service, "mac");
        sync_now(&mac);
        let pc = connected(&service, "pc");

        let refused = pc.json(&["show", REFERENCE]);

        assert_not_the_macs(&refused);
    }

    /// The reader, which holds the mac's copy, without `repo`, and the
    /// box's, with it.
    fn reader(service: &SyncService) -> Env {
        let mac = connected_without_repo(service, "mac");
        sync_now(&mac);
        connected(service, "box");
        let reader = connected_without_repo(service, "reader");
        sync_now(&reader);
        reader
    }

    fn show(reader: &Env) -> serde_json::Value {
        reader
            .run_with(&reader.outside(), &["--json", "show", REFERENCE], &[])
            .json()
    }

    fn mark_as_being_rebuilt(reader: &Env, machine: &str) {
        let held = holdings(reader);
        let copy = held
            .copies
            .iter()
            .find(|copy| copy.machine.name == machine)
            .unwrap();
        std::fs::write(copy.dir.join(orcnotes::copies::REBUILDING), b"").unwrap();
    }

    #[test]
    fn when_it_is_shown_where_only_another_copy_has_one_then_it_is_refused_as_the_mac_not_having_it()
     {
        let service = SyncService::start();
        let reader = reader(&service);

        let refused = show(&reader);

        assert_not_the_macs(&refused);
    }

    #[test]
    fn when_it_is_shown_while_another_copy_is_rebuilt_then_it_is_refused_as_the_mac_not_having_it()
    {
        let service = SyncService::start();
        let reader = reader(&service);
        mark_as_being_rebuilt(&reader, "box");

        let refused = show(&reader);

        assert_not_the_macs(&refused);
    }

    #[test]
    fn when_it_is_shown_while_the_macs_copy_is_rebuilt_then_it_is_refused_as_the_macs_rebuild() {
        let service = SyncService::start();
        let reader = reader(&service);
        mark_as_being_rebuilt(&reader, "mac");

        let refused = show(&reader);

        let error = &refused["error"];
        assert_eq!(
            (&error["code"], &error["details"]["machine"]),
            (
                &serde_json::json!("DATABASE_BUSY"),
                &serde_json::json!("mac")
            ),
            "{refused}"
        );
    }
}
