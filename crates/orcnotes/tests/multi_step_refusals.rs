//! What a refused `skills`, `sync`, or `update` command says it changed: each
//! works in several steps, so its message and its last line both say that
//! nothing was changed, where it knows that, or neither does
//! (agent-paper-cuts FR-010, AC-065).

mod support;

use orcnotes_core::updates::{self, Delivery};
use support::sync_service::SyncService;
use support::{Env, Run};

const NOTHING: &str = "nothing was changed";
/// An address no service listens at: port 9 discards.
const NO_SERVICE: &str = "http://127.0.0.1:9";
const DISCONNECT: &[&str] = &["sync", "disconnect", "--reason", "x"];

mod given_a_machine_that_never_connected {
    use super::*;

    #[test]
    fn when_a_skills_command_is_refused_before_a_step_then_both_say_nothing_was_changed() {
        let env = Env::new();
        assert_eq!(
            said(
                &env,
                &[
                    &["skills", "install"],
                    &["skills", "install", "--harness", "pi-agent"],
                    &["skills", "install", "--all"],
                    &["skills", "remove", "--harness", "codex"],
                    &["skills", "ack"],
                    &["skills", "ack", "--session", "s1"],
                    &["skills", "status", "--machine", "pc"],
                ]
            ),
            [
                ("INVALID_INPUT", Both),
                ("INVALID_INPUT", Both),
                ("NO_CHANGE", Both),
                ("SKILL_FOLDER_SHARED", Both),
                ("NO_CHANGE", Both),
                ("INVALID_INPUT", Both),
                ("INVALID_INPUT", Both),
            ]
            .map(owned)
        );
    }

    #[test]
    fn when_the_skill_isnt_there_to_remove_then_both_say_nothing_was_changed() {
        let env = Env::without_skill();
        assert_eq!(
            said(&env, &[&["skills", "remove", "--all"]]),
            [("NO_CHANGE", Both)].map(owned)
        );
    }

    #[test]
    fn when_someone_elses_file_is_in_the_way_then_both_say_nothing_was_changed() {
        let env = Env::new();
        std::fs::write(env.claude.join("skills/orcnotes/SKILL.md"), "Mine.\n").unwrap();
        assert_eq!(
            said(
                &env,
                &[
                    &["skills", "install", "--all"],
                    &["skills", "remove", "--all"],
                ]
            ),
            [("SKILL_FOREIGN_COPY", Both), ("SKILL_FOREIGN_COPY", Both)].map(owned)
        );
    }

    // The refresh came first, so what was there isn't there now.
    #[test]
    fn when_ack_refreshed_the_skill_first_then_neither_says_it() {
        let env = Env::new();
        env.sql("DELETE FROM skill_acks;");
        let copy = env.claude.join("skills/orcnotes/SKILL.md");
        let old = std::fs::read_to_string(&copy)
            .unwrap()
            .replace(orcnotes_core::VERSION, "0.0.1");
        std::fs::write(&copy, old).unwrap();
        assert_eq!(
            said(&env, &[&["skills", "ack"]]),
            [("SKILL_ACK_REQUIRED", Neither)].map(owned)
        );
    }

    #[test]
    fn when_a_sync_command_is_refused_before_a_step_then_both_say_nothing_was_changed() {
        let env = Env::with_session();
        let connect = |url, token| ["sync", "connect", url, "--token", token];
        assert_eq!(
            said(
                &env,
                &[
                    &["sync", "now"],
                    DISCONNECT,
                    &[DISCONNECT, &["--abandon-deletes"]].concat(),
                    &connect("http://example.com", "ocs_connect_x"),
                    &connect(NO_SERVICE, "x"),
                    &connect(NO_SERVICE, "ocs_connect_x"),
                    &["sync", "status", "--session", "s1"],
                ]
            ),
            [
                ("SYNC_NOT_CONNECTED", Both),
                ("NO_CHANGE", Both),
                ("HUMAN_ONLY", Both),
                ("SYNC_URL_NOT_HTTPS", Both),
                ("SYNC_TOKEN_INVALID", Both),
                ("SYNC_SHARE_UNCONFIRMED", Both),
                ("INVALID_INPUT", Both),
            ]
            .map(owned)
        );
    }

    #[test]
    fn when_its_connection_file_is_damaged_then_every_sync_command_says_it_in_both() {
        let env = Env::with_session();
        std::fs::write(env.data.join("sync.json"), "{").unwrap();
        assert_eq!(
            said(
                &env,
                &[
                    &["sync", "status"],
                    &["sync", "now"],
                    DISCONNECT,
                    &["sync", "connect", NO_SERVICE, "--token", "ocs_connect_x"],
                ]
            )
            .into_iter()
            .map(|(_, said)| said)
            .collect::<Vec<_>>(),
            [Both; 4]
        );
    }

    // Where the package manager updates Orc Notes, it's refused before it
    // reads the file.
    #[test]
    fn when_the_settings_file_is_damaged_then_update_checks_says_it_in_both() {
        let code = if updates::DELIVERY == Delivery::PackageManager {
            "UPDATES_FROM_PACKAGE_MANAGER"
        } else {
            "INVALID_INPUT"
        };
        let env = Env::with_session();
        std::fs::write(env.data.join("settings.json"), "{").unwrap();
        assert_eq!(
            said(
                &env,
                &[&["update", "checks", "on"], &["update", "checks", "off"]]
            ),
            [(code, Both), (code, Both)].map(owned)
        );
    }

    // The service may have taken the token before it stopped answering.
    #[test]
    fn when_the_service_doesnt_answer_then_neither_says_it() {
        let connect = ["sync", "connect", NO_SERVICE, "--token", "ocs_connect_x"];
        assert_eq!(
            said(&Env::new(), &[&connect]),
            [("SYNC_SERVICE_UNREACHABLE", Neither)].map(owned)
        );
    }

    #[test]
    fn when_the_service_refuses_the_token_then_both_say_nothing_was_changed() {
        let service = SyncService::start();
        let url = service.url();
        let connect = ["sync", "connect", &url, "--token", "ocs_connect_x"];
        assert_eq!(
            said(&Env::new(), &[&connect]),
            [("SYNC_TOKEN_INVALID", Both)].map(owned)
        );
    }

    #[test]
    fn when_a_disconnect_clears_a_token_left_behind_then_neither_says_it() {
        let env = Env::new();
        std::fs::create_dir_all(&env.data).unwrap();
        std::fs::write(env.data.join("sync-token"), "ocs_machine_left\n").unwrap();
        assert_eq!(
            said(&env, &[DISCONNECT]),
            [("NO_CHANGE", Neither)].map(owned)
        );
    }

    // This build belongs to no app, and on Linux the package manager updates
    // Orc Notes.
    #[test]
    fn when_update_is_refused_then_both_say_nothing_was_changed() {
        let code = if cfg!(target_os = "linux") {
            "UPDATES_FROM_PACKAGE_MANAGER"
        } else {
            "NOT_BUNDLED_CLI"
        };
        assert_eq!(said(&Env::new(), &[&["update"]]), [(code, Both)].map(owned));
    }
}

mod given_a_connected_machine {
    use super::*;

    fn connected() -> (SyncService, Env, String) {
        let service = SyncService::start();
        let (uid, token) = service.add_machine("mac");
        let env = Env::with_session();
        let connect = ["sync", "connect", &service.url(), "--token", &token];
        env.ok(&[&connect[..], &["--share-workspaces"]].concat());
        (service, env, uid)
    }

    #[test]
    fn when_it_connects_again_then_both_say_nothing_was_changed() {
        let (_service, env, _) = connected();
        let connect = ["sync", "connect", NO_SERVICE, "--token", "ocs_connect_x"];
        assert_eq!(
            said(&env, &[&connect]),
            [("SYNC_ALREADY_CONNECTED", Both)].map(owned)
        );
    }

    #[test]
    fn when_a_sync_stops_partway_then_neither_says_it() {
        let (mut service, env, _) = connected();
        service.stop();
        assert_eq!(
            said(&env, &[&["sync", "now"]]),
            [("SYNC_SERVICE_UNREACHABLE", Neither)].map(owned)
        );
    }

    /// The machine with a workspace's delete it hasn't sent, and its ID.
    fn with_a_delete_unsent() -> (SyncService, Env, String) {
        let (service, env, uid) = connected();
        env.ok(&["sync", "now"]);
        let mut store = orcnotes_core::Store::open(&env.data).unwrap();
        let files = orcnotes_core::sync::settings::Files::in_dir(&env.data);
        store.set_writer(orcnotes_core::sync::settings::writer(&files).unwrap());
        orcnotes_core::deletion::delete(&mut store, "repo").unwrap();
        (service, env, uid)
    }

    #[test]
    fn when_a_step_would_drop_the_delete_of_a_removed_machine_then_both_say_nothing_was_changed() {
        let (service, env, uid) = with_a_delete_unsent();
        service.remove(&uid);
        env.ok(&["sync", "status"]);
        let url = service.url();
        let connect = ["sync", "connect", &url, "--token", "ocs_connect_x"];
        assert_eq!(
            said(&env, &[DISCONNECT, &connect]),
            [("SYNC_DELETE_UNSENT", Both), ("SYNC_DELETE_UNSENT", Both)].map(owned)
        );
    }

    // The other service took the connect token before it was known to be
    // another one.
    #[test]
    fn when_connecting_elsewhere_would_drop_the_delete_then_neither_says_it() {
        let (_service, env, _) = with_a_delete_unsent();
        env.ok(DISCONNECT);
        let other = SyncService::start();
        let (_, token) = other.add_machine("mac");
        let url = other.url();
        assert_eq!(
            said(
                &env,
                &[&[
                    "sync",
                    "connect",
                    &url,
                    "--token",
                    &token,
                    "--share-workspaces"
                ]]
            ),
            [("SYNC_DELETE_UNSENT", Neither)].map(owned)
        );
    }
}

/// Where a refusal says that nothing was changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Said {
    /// In its message and its last line.
    Both,
    Neither,
    OnlyMessage,
    OnlyLastLine,
}
use Said::*;

/// The code of each refusal, run in turn, and where it makes the claim.
fn said(env: &Env, commands: &[&[&str]]) -> Vec<(String, Said)> {
    commands
        .iter()
        .map(|args| of(&env.run(args), args))
        .collect()
}

fn of(run: &Run, args: &[&str]) -> (String, Said) {
    let stderr = run.stderr.trim_end();
    let (message, last) = stderr
        .rsplit_once('\n')
        .unwrap_or_else(|| panic!("{args:?} wasn't refused: {}{stderr}", run.stdout));
    let code = last
        .strip_prefix("REFUSED ")
        .and_then(|rest| rest.split(['.', ':']).next())
        .unwrap_or_else(|| panic!("{args:?}: {stderr}"));
    let said = match (
        message.to_lowercase().contains(NOTHING),
        last.contains(NOTHING),
    ) {
        (true, true) => Both,
        (false, false) => Neither,
        (true, false) => OnlyMessage,
        (false, true) => OnlyLastLine,
    };
    (code.to_owned(), said)
}

fn owned((code, said): (&str, Said)) -> (String, Said) {
    (code.to_owned(), said)
}
