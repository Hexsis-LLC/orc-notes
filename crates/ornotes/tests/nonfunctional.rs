mod support;

use std::collections::HashSet;
use support::Env;

mod given_eight_processes_adding_entries_at_once {
    use super::*;

    const WRITERS: usize = 8;
    const EACH: usize = 25;

    fn act() -> (Env, Vec<i32>) {
        let env = Env::with_session();
        // The baseline's every:10 instruction would hold the writes once it
        // came due; this test is about concurrent writers, so it never comes due.
        env.write(&["instructions", "edit", "i2", "--cadence", "close"]);
        let codes = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..WRITERS)
                .map(|writer| {
                    let env = &env;
                    scope.spawn(move || {
                        (0..EACH)
                            .map(|n| {
                                let title = format!("writer {writer} entry {n}");
                                env.run(&[
                                    "--session",
                                    "s1",
                                    "entry",
                                    "add",
                                    &title,
                                    "--workflow",
                                    "work",
                                    "--status",
                                    "todo",
                                ])
                                .code
                            })
                            .collect::<Vec<i32>>()
                    })
                })
                .collect();
            handles
                .into_iter()
                .flat_map(|handle| handle.join().unwrap())
                .collect()
        });
        (env, codes)
    }

    #[test]
    fn then_every_process_succeeds_and_the_workspace_holds_every_entry_once_with_one_version() {
        let (env, codes) = act();
        let listed = env.json(&["entry", "list", "--all"]);
        let entries = listed["data"]["entries"].as_array().unwrap();
        let ids: HashSet<&str> = entries.iter().map(|e| e["id"].as_str().unwrap()).collect();

        assert!(codes.iter().all(|code| *code == 0), "exit codes: {codes:?}");
        assert_eq!(ids.len(), WRITERS * EACH);
        assert!(entries.iter().all(|e| e["version"] == 1));
    }
}

mod given_a_write_that_fails_partway {
    use super::*;

    // `entry add` inserts the entry before it checks its links, so a missing
    // blocker fails the command after a row was written.
    fn act() -> Env {
        let env = Env::with_session();
        let run = env.run(&[
            "--session",
            "s1",
            "entry",
            "add",
            "Broken",
            "--workflow",
            "work",
            "--status",
            "todo",
            "--blocked-by",
            "e99",
        ]);
        assert_eq!(run.code, 1);
        env
    }

    #[test]
    fn then_no_entry_is_left_behind() {
        assert!(
            act().json(&["entry", "list", "--all"])["data"]["entries"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn then_the_next_entry_takes_the_first_id() {
        let env = act();

        assert_eq!(
            env.write(&[
                "entry",
                "add",
                "Fine",
                "--workflow",
                "work",
                "--status",
                "todo"
            ])["data"]["entry"]["id"],
            "e1"
        );
    }

    #[test]
    fn then_the_failed_write_is_not_counted() {
        let env = act();

        assert_eq!(
            env.json(&["session", "list"])["data"]["sessions"][0]["write_count"],
            0
        );
    }
}

mod given_the_committed_cargo_lock {
    // OR Notes makes no network connection (NFR-001): the proof of concept has
    // no update check, so no HTTP client may be compiled in. The later update
    // track replaces this with a check that allows only the release endpoint.
    #[test]
    fn then_it_names_no_http_client_crate() {
        let lock =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.lock"))
                .unwrap();
        let forbidden = [
            "hyper",
            "reqwest",
            "ureq",
            "isahc",
            "curl",
            "attohttpc",
            "surf",
            "h2",
        ];

        let found: Vec<&str> = forbidden
            .iter()
            .copied()
            .filter(|name| lock.contains(&format!("name = \"{name}\"")))
            .collect();

        assert!(
            found.is_empty(),
            "HTTP client crates in Cargo.lock: {found:?}"
        );
    }
}
