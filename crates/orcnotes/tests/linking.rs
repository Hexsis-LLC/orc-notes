//! `orcnotes workspace link` and `unlink` between machines on one sync
//! service, each with its own checkout of one repository (sync-service
//! FR-064).
mod support;

use support::Env;
use support::linked::*;
use support::sync_service::SyncService;

mod given_the_same_repository_with_work_on_two_machines {
    use super::*;

    fn setup() -> (SyncService, Env, Env) {
        let service = SyncService::start();
        let mac = working(&service, "mac", Some(ORIGIN));
        let pc = working(&service, "pc", Some(ORIGIN));
        mac.ok(&["sync", "now"]);
        (service, mac, pc)
    }

    #[test]
    fn when_one_links_without_the_users_words_then_it_is_refused_and_nothing_changes() {
        let (_service, _mac, pc) = setup();
        let refused = link(&pc, &["repo"], &[]);
        assert_eq!(
            (refused["error"]["code"].as_str(), machines(&pc)),
            (Some("INVALID_INPUT"), vec![]),
            "{refused}"
        );
    }

    #[test]
    fn when_the_refusals_command_runs_with_the_users_words_then_it_links() {
        let (_service, _mac, pc) = setup();
        let refused = link(&pc, &["repo"], &[]);
        let message = refused["error"]["message"].as_str().unwrap();
        let advised = message.split('`').nth(1).unwrap();
        let words = support::shell_words(advised);
        let args: Vec<&str> = words[1..].iter().map(String::as_str).collect();
        pc.ok(&args);
        assert_eq!(machines(&pc), ["pc", "mac"]);
    }

    #[test]
    fn when_the_name_is_not_one_another_machine_has_then_it_is_refused() {
        let (_service, _mac, pc) = setup();
        let refused = link(&pc, &["other"], &SAID);
        assert_eq!(refused["error"]["code"], "INVALID_INPUT", "{refused}");
    }

    mod when_one_links_with_the_users_words {
        use super::*;

        fn act() -> (SyncService, Env, Env) {
            let (service, mac, pc) = setup();
            linked(&pc);
            (service, mac, pc)
        }

        #[test]
        fn then_the_other_finds_the_link_once_it_syncs() {
            let (_service, mac, _pc) = act();
            mac.ok(&["sync", "now"]);
            assert_eq!(machines(&mac), ["mac", "pc"]);
        }

        #[test]
        fn then_linking_again_changes_nothing() {
            let (_service, _mac, pc) = act();
            let again = link(&pc, &["repo"], &[]);
            assert_eq!(again["data"]["already_linked"], true, "{again}");
        }

        #[test]
        fn then_a_rename_is_refused_with_unlink_first_and_the_name_stays() {
            let (_service, _mac, pc) = act();
            let refused = pc.json(&[
                "--session",
                "s1",
                "workspace",
                "rename",
                "other",
                "--reason",
                "Clearer.",
            ]);
            let name = pc.json(&["workspace", "show"])["data"]["workspace"]["name"].clone();
            let message = refused["error"]["message"].as_str().unwrap();
            assert!(
                refused["error"]["code"] == "WORKSPACE_LINKED"
                    && message.contains("orcnotes workspace unlink")
                    && name == "repo",
                "{refused}"
            );
        }

        #[cfg(unix)]
        #[test]
        fn then_a_persons_delete_is_refused_with_unlink_first_and_the_workspace_stays() {
            use support::terminal::{Stdout, run_at_terminal};
            let (_service, _mac, pc) = act();
            let refused = run_at_terminal(
                &pc,
                &pc.repo,
                &["workspace", "delete", "repo"],
                b"repo\n",
                Stdout::Terminal,
            );
            assert!(
                refused.stderr.contains("orcnotes workspace unlink")
                    && pc.run(&["workspace", "show"]).code == 0,
                "{refused:?}"
            );
        }

        // The unlink is for the linked workspace, not for the one this
        // command was given.
        #[cfg(unix)]
        #[test]
        fn then_a_delete_given_another_workspace_prints_the_unlink_without_it() {
            use support::terminal::{Stdout, run_at_terminal};
            let (_service, _mac, pc) = act();
            let refused = run_at_terminal(
                &pc,
                &pc.outside(),
                &["workspace", "delete", "repo", "--workspace", "other"],
                b"repo\n",
                Stdout::Terminal,
            );
            assert!(
                refused
                    .stderr
                    .contains("`orcnotes workspace unlink --reason '<why>'`"),
                "{refused:?}"
            );
        }

        #[test]
        fn then_what_each_wrote_offline_reaches_the_other_once_both_sync() {
            let (_service, mac, pc) = act();
            for (env, line) in [
                (&mac, "Written on the mac, offline."),
                (&pc, "Written on the pc, offline."),
            ] {
                go_offline(env);
                env.write(&["log", "add", line]);
                go_online(env);
            }
            for env in [&mac, &pc, &mac] {
                env.ok(&["sync", "now"]);
            }
            let of = |env: &Env, machine: &str| {
                env.run_with(
                    &env.outside(),
                    &["log", "--machine", machine, "--workspace", "repo"],
                    &[],
                )
                .stdout
            };
            assert!(
                of(&mac, "pc").contains("Written on the pc, offline.")
                    && of(&pc, "mac").contains("Written on the mac, offline.")
            );
        }

        #[test]
        fn then_the_link_stands_after_the_machine_that_made_it_leaves_and_connects_again() {
            let (service, mac, pc) = act();
            pc.ok(&["sync", "disconnect", "--reason", "A pause."]);
            let id = pc_id(&mac);
            reconnect(&pc, &service, &id);
            for env in [&pc, &mac] {
                env.ok(&["sync", "now"]);
            }
            assert_eq!(
                (machines(&pc), machines(&mac)),
                (names(&["pc", "mac"]), names(&["mac", "pc"]))
            );
        }

        #[test]
        fn then_the_link_stands_when_both_move_to_another_service() {
            let (_service, mac, pc) = act();
            let other = SyncService::start();
            for (env, name) in [(&mac, "mac"), (&pc, "pc")] {
                env.ok(&["sync", "disconnect", "--reason", "Another service."]);
                connect(env, &other, name);
            }
            for env in [&pc, &mac, &pc] {
                env.ok(&["sync", "now"]);
            }
            assert_eq!(
                (machines(&pc), machines(&mac)),
                (names(&["pc", "mac"]), names(&["mac", "pc"]))
            );
        }
    }

    mod when_the_machine_that_did_not_link_unlinks {
        use super::*;

        fn act() -> (SyncService, Env, Env) {
            let (service, mac, pc) = setup();
            linked(&pc);
            mac.ok(&["sync", "now"]);
            mac.ok(&["workspace", "unlink", "--reason", "Two projects."]);
            pc.ok(&["sync", "now"]);
            (service, mac, pc)
        }

        #[test]
        fn then_neither_is_linked() {
            let (_service, mac, pc) = act();
            assert_eq!((machines(&mac), machines(&pc)), (vec![], vec![]));
        }

        #[test]
        fn then_each_keeps_its_own_entry() {
            let (_service, mac, pc) = act();
            let title =
                |env: &Env| env.json(&["entry", "show", "e1"])["data"]["entry"]["title"].clone();
            assert_eq!(
                [title(&mac), title(&pc)],
                ["Ship mac's parser", "Ship pc's parser"]
            );
        }

        #[test]
        fn then_unlinking_again_is_refused_as_no_change() {
            let (_service, mac, _pc) = act();
            let refused = mac.json(&["workspace", "unlink", "--reason", "Again."]);
            assert_eq!(refused["error"]["code"], "NO_CHANGE", "{refused}");
        }

        #[test]
        fn then_either_can_link_them_again() {
            let (_service, mac, pc) = act();
            linked(&pc);
            mac.ok(&["sync", "now"]);
            assert_eq!(machines(&mac), ["mac", "pc"]);
        }
    }

    mod when_a_third_machine_with_no_workspace_links_to_one_of_two_linked {
        use super::*;

        fn act() -> (SyncService, Env, Env, Env) {
            let (service, mac, pc) = setup();
            linked(&pc);
            mac.ok(&["sync", "now"]);
            let omarchy = checkout(&service, "omarchy", Some(ORIGIN));
            omarchy.ok(&["sync", "now"]);
            let joined = link(&omarchy, &["repo"], &[]);
            assert_eq!(joined["ok"], true, "{joined}");
            for env in [&mac, &pc] {
                env.ok(&["sync", "now"]);
            }
            (service, mac, pc, omarchy)
        }

        #[test]
        fn then_every_machine_shows_all_three() {
            let (_service, mac, pc, omarchy) = act();
            assert_eq!(
                [machines(&mac), machines(&pc), machines(&omarchy)],
                [
                    names(&["mac", "omarchy", "pc"]),
                    names(&["pc", "mac", "omarchy"]),
                    names(&["omarchy", "mac", "pc"]),
                ]
            );
        }

        #[test]
        fn then_the_other_two_stay_linked_when_one_unlinks() {
            let (_service, mac, pc, omarchy) = act();
            pc.ok(&["workspace", "unlink", "--reason", "It stops here."]);
            for env in [&mac, &omarchy] {
                env.ok(&["sync", "now"]);
            }
            assert_eq!(
                [machines(&mac), machines(&omarchy), machines(&pc)],
                [
                    names(&["mac", "omarchy"]),
                    names(&["omarchy", "mac"]),
                    vec![]
                ]
            );
        }
    }
}

/// The pc's checkout is linked with the mac's, and the pc has a second
/// clone of the repository.
mod given_a_second_clone_on_a_machine_that_is_linked {
    use super::*;

    fn setup() -> (SyncService, Env, Env, std::path::PathBuf) {
        let service = SyncService::start();
        let mac = working(&service, "mac", Some(ORIGIN));
        let pc = working(&service, "pc", Some(ORIGIN));
        linked(&pc);
        mac.ok(&["sync", "now"]);
        let clone = pc.root.path().join("second");
        std::fs::create_dir_all(clone.join(".git")).unwrap();
        std::fs::copy(pc.repo.join(".git/config"), clone.join(".git/config")).unwrap();
        (service, mac, pc, clone)
    }

    /// The message a refused command gave.
    fn refused(run: &support::Run) -> String {
        run.json()["error"]["message"].as_str().unwrap().to_owned()
    }

    #[test]
    fn when_a_read_runs_there_then_its_refusal_names_the_first_clone_and_not_the_link() {
        let (_service, _mac, pc, clone) = setup();
        let message = refused(&pc.run_with(&clone, &["--json", "entry", "list"], &[]));
        // The path the CLI records: the repository's canonical root.
        let first = orcnotes_core::detect::canonical(&pc.repo).unwrap();
        assert!(
            message.contains(&*first.to_string_lossy()) && !message.contains("workspace link"),
            "{message}"
        );
    }

    #[test]
    fn when_it_links_then_it_is_refused_and_no_workspace_is_made() {
        let (_service, _mac, pc, clone) = setup();
        let link = "--json workspace link repo --machine mac --reason One.";
        let run = pc.run_with(&clone, &link.split(' ').collect::<Vec<_>>(), &[]);
        let made = pc.json(&["workspace", "list"])["data"]["workspaces"]
            .as_array()
            .unwrap()
            .len();
        assert!(
            refused(&run).contains("already takes part in that project") && made == 1,
            "{run:?}"
        );
    }

    #[test]
    fn when_it_is_initialised_then_no_notice_gives_the_link() {
        let (_service, _mac, pc, clone) = setup();
        let made = pc.run_with(&clone, &["--json", "init", "--name", "apart"], &[]);
        let notices = made.json()["notices"].to_string();
        assert!(!notices.contains("workspace link"), "{notices}");
    }

    #[test]
    fn when_the_mac_links_to_its_workspace_then_it_is_refused() {
        let (_service, mac, pc, clone) = setup();
        pc.run_with(&clone, &["init", "--name", "apart"], &[]);
        mac.ok(&["sync", "now"]);
        let refused = link(&mac, &["apart", "--machine", "pc"], &SAID);
        assert!(
            refused["error"]["message"]
                .to_string()
                .contains("pc's 'repo' is already in this project"),
            "{refused}"
        );
    }

    #[test]
    fn when_a_git_worktree_of_the_first_clone_reads_then_it_is_in_the_project() {
        let (_service, _mac, pc, _clone) = setup();
        let worktree = pc.root.path().join("worktree");
        let inside = pc.repo.join(".git/worktrees/worktree");
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::create_dir_all(&worktree).unwrap();
        std::fs::write(inside.join("commondir"), "../..\n").unwrap();
        std::fs::write(inside.join("HEAD"), "ref: refs/heads/side\n").unwrap();
        std::fs::write(
            worktree.join(".git"),
            format!("gitdir: {}\n", inside.display()),
        )
        .unwrap();
        let shown = pc.run_with(&worktree, &["--json", "workspace", "show"], &[]);
        let parts = shown.json()["data"]["linked"]["parts"]
            .as_array()
            .map(Vec::len);
        assert_eq!(parts, Some(2), "{shown:?}");
    }
}

/// The mac made the link, so only its part says that the two are linked.
#[cfg(unix)]
mod given_the_pc_cannot_read_the_copy_of_the_mac_that_linked_them {
    use super::*;

    fn setup() -> (SyncService, Env, Env) {
        let service = SyncService::start();
        let mac = working(&service, "mac", Some(ORIGIN));
        let pc = working(&service, "pc", Some(ORIGIN));
        mac.ok(&["sync", "now"]);
        linked(&mac);
        pc.ok(&["sync", "now"]);
        break_copy(&pc);
        (service, mac, pc)
    }

    #[test]
    fn when_a_person_deletes_the_pcs_workspace_then_it_is_refused_naming_the_mac() {
        let (_service, _mac, pc) = setup();
        let refused = delete(&pc);
        assert!(
            refused.stderr.contains("mac's copy here can't be read now")
                && pc.run(&["workspace", "show"]).code == 0,
            "{refused:?}"
        );
    }
}

/// The pc linked them, and the mac unlinked its part and then deleted it.
#[cfg(unix)]
mod given_a_linked_workspace_that_was_unlinked_and_deleted_on_its_machine {
    use super::*;

    fn setup() -> (SyncService, Env, Env) {
        let service = SyncService::start();
        let mac = working(&service, "mac", Some(ORIGIN));
        let pc = working(&service, "pc", Some(ORIGIN));
        linked(&pc);
        mac.ok(&["sync", "now"]);
        mac.ok(&["workspace", "unlink", "--reason", "It moves."]);
        assert_eq!(delete(&mac).code, 0);
        mac.ok(&["sync", "now"]);
        pc.ok(&["sync", "now"]);
        (service, mac, pc)
    }

    #[test]
    fn then_the_other_machines_workspace_is_not_linked() {
        let (_service, _mac, pc) = setup();
        let shown = pc.json(&["workspace", "show"]);
        assert!(shown["data"]["linked"].is_null(), "{shown}");
    }

    #[test]
    fn then_the_other_machines_workspace_can_be_renamed() {
        let (_service, _mac, pc) = setup();
        pc.write(&["workspace", "rename", "app", "--reason", "Clearer."]);
        let shown = pc.json(&["workspace", "show"]);
        assert_eq!(shown["data"]["workspace"]["name"], "app");
    }
}

/// The owner's case: the older side, with the work, was made before a
/// workspace kept its Git remote.
mod given_a_workspace_that_recorded_no_remote_on_the_mac_and_one_that_did_on_the_pc {
    use super::*;

    fn setup() -> (SyncService, Env, Env) {
        let service = SyncService::start();
        let mac = working(&service, "mac", None);
        set_origin(&mac, ORIGIN);
        let pc = working(&service, "pc", Some(ORIGIN));
        mac.ok(&["sync", "now"]);
        pc.ok(&["sync", "now"]);
        (service, mac, pc)
    }

    #[test]
    fn when_the_mac_links_then_both_show_one_project() {
        let (_service, mac, pc) = setup();
        linked(&mac);
        pc.ok(&["sync", "now"]);
        assert_eq!(
            (machines(&mac), machines(&pc)),
            (names(&["mac", "pc"]), names(&["pc", "mac"]))
        );
    }

    #[test]
    fn when_the_pc_links_then_both_show_one_project() {
        let (_service, mac, pc) = setup();
        linked(&pc);
        mac.ok(&["sync", "now"]);
        assert_eq!(
            (machines(&mac), machines(&pc)),
            (names(&["mac", "pc"]), names(&["pc", "mac"]))
        );
    }

    #[test]
    fn when_the_mac_links_then_its_workspace_records_the_checkouts_remote() {
        let (_service, mac, _pc) = setup();
        linked(&mac);
        let remote: Option<String> = rusqlite::Connection::open(mac.data.join("orcnotes.db"))
            .unwrap()
            .query_row("SELECT remote_url FROM workspaces", [], |row| row.get(0))
            .unwrap();
        assert_eq!(remote.as_deref(), Some("github.com/acme/app"));
    }
}

/// The mac's remote is SSH and the pc's HTTPS, which are the same.
mod given_a_checkout_with_no_workspace_of_a_repository_another_machine_works_in {
    use super::*;

    fn setup() -> (SyncService, Env, Env) {
        let service = SyncService::start();
        let mac = working(&service, "mac", Some(ORIGIN));
        mac.ok(&["sync", "now"]);
        let pc = checkout(&service, "pc", Some("https://github.com/Acme/App.git"));
        pc.ok(&["sync", "now"]);
        (service, mac, pc)
    }

    #[test]
    fn when_a_read_runs_then_its_refusal_gives_the_command_that_links() {
        let (_service, _mac, pc) = setup();
        let refused = pc.json(&["entry", "list"]);
        let message = refused["error"]["message"].as_str().unwrap();
        assert!(
            message.contains("orcnotes workspace link repo --machine mac"),
            "{refused}"
        );
    }

    #[test]
    fn when_it_is_initialised_then_a_notice_gives_the_command_that_links() {
        let (_service, _mac, pc) = setup();
        let notices = pc.json(&["init"])["notices"].to_string();
        assert!(
            notices.contains("orcnotes workspace link repo --machine mac"),
            "{notices}"
        );
    }

    #[test]
    fn when_it_links_then_it_has_a_workspace_of_its_own_linked_to_the_other() {
        let (_service, _mac, pc) = setup();
        let made = link(&pc, &["repo"], &[]);
        assert_eq!(
            (made["data"]["created"].as_bool(), machines(&pc)),
            (Some(true), names(&["pc", "mac"])),
            "{made}"
        );
    }

    #[test]
    fn when_it_links_then_the_other_machine_shows_both_once_it_syncs() {
        let (_service, mac, pc) = setup();
        link(&pc, &["repo"], &[]);
        mac.ok(&["sync", "now"]);
        assert_eq!(machines(&mac), ["mac", "pc"]);
    }
}

mod given_a_checkout_of_a_repository_that_a_machine_with_a_space_in_its_name_works_in {
    use super::*;

    #[test]
    fn when_a_read_runs_then_its_refusals_command_quotes_the_machines_name() {
        let service = SyncService::start();
        let _mac = working(&service, "MacBook Pro", Some(ORIGIN));
        let pc = checkout(&service, "pc", Some(ORIGIN));
        pc.ok(&["sync", "now"]);
        let refused = pc.json(&["entry", "list"])["error"]["message"].to_string();
        assert!(refused.contains("--machine 'MacBook Pro' "), "{refused}");
    }
}

mod given_workspaces_whose_remotes_differ {
    use super::*;

    fn setup() -> (SyncService, Env, Env) {
        let service = SyncService::start();
        let mac = working(&service, "mac", Some(ORIGIN));
        mac.ok(&["sync", "now"]);
        let pc = checkout(&service, "pc", Some("git@github.com:Acme/Fork.git"));
        pc.ok(&["sync", "now"]);
        (service, mac, pc)
    }

    #[test]
    fn when_one_links_without_the_users_words_then_the_refusal_names_both_remotes() {
        let (_service, _mac, pc) = setup();
        let refused = link(&pc, &["repo"], &[]);
        let message = refused["error"]["message"].as_str().unwrap();
        assert!(
            message.contains("github.com/acme/fork")
                && message.contains("github.com/acme/app")
                && message.contains("--user-said"),
            "{refused}"
        );
    }

    #[test]
    fn when_one_links_with_the_users_words_then_it_links() {
        let (_service, _mac, pc) = setup();
        link(&pc, &["repo"], &SAID);
        assert_eq!(machines(&pc), ["pc", "mac"]);
    }
}

/// Deletes `env`'s workspace as a person at a terminal does.
#[cfg(unix)]
fn delete(env: &Env) -> support::terminal::TerminalRun {
    support::terminal::run_at_terminal(
        env,
        &env.repo,
        &["workspace", "delete", "repo"],
        b"repo\n",
        support::terminal::Stdout::Terminal,
    )
}
