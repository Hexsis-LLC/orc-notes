//! `orcnotes workspace rename` on the CLI: the command, its output and
//! history, former names refused with exact advice that works, and the
//! refusal log naming the renamed workspace (workspace-rename FR-001 to
//! FR-009, AC-001 to AC-003, AC-005; the actionable-refusals pattern).

mod support;

use serde_json::Value;
use support::sync_service::SyncService;
use support::{Env, Run};

const REASON: &str = "The repository was renamed";

/// The repository's workspace `repo`, with the session s1 and the entry e1,
/// renamed to `renamed`.
fn renamed() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "build",
        "--workflow",
        "work",
        "--status",
        "doing",
    ]);
    env.write(&["workspace", "rename", "renamed", "--reason", REASON]);
    env
}

/// The commands a refusal's advice gives in backticks, in order.
fn advised(message: &str) -> Vec<String> {
    message
        .split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

/// Runs an advised `orcnotes …` command in `dir`, with `--json`.
fn run_advice(env: &Env, dir: &std::path::Path, command: &str) -> Run {
    let words: Vec<&str> = command.split(' ').collect();
    assert_eq!(words[0], "orcnotes", "not a command: {command}");
    let mut args = vec!["--json"];
    args.extend(&words[1..]);
    env.run_with(dir, &args, &[])
}

fn error(run: &Run) -> Value {
    run.json()["error"].clone()
}

fn query_i64(env: &Env, sql: &str) -> i64 {
    let conn = rusqlite::Connection::open(env.data.join("orcnotes.db")).unwrap();
    conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

mod given_the_repositorys_workspace_with_a_session {
    use super::*;

    mod when_it_is_renamed_with_a_reason {
        use super::*;

        fn act() -> (Env, Value) {
            let env = Env::with_session();
            let out = env.write(&["workspace", "rename", "renamed", "--reason", REASON]);
            (env, out)
        }

        #[test]
        fn then_the_json_gives_the_rename() {
            let (_env, out) = act();
            let renamed = &out["data"]["renamed"];
            assert_eq!(
                (
                    renamed["from"].as_str(),
                    renamed["to"].as_str(),
                    renamed["reason"].as_str(),
                    renamed["session"].as_str(),
                    renamed["renamed_at"].is_string()
                ),
                (
                    Some("repo"),
                    Some("renamed"),
                    Some(REASON),
                    Some("s1"),
                    true
                )
            );
        }

        #[test]
        fn then_the_json_gives_the_workspace_by_its_new_name() {
            let (_env, out) = act();
            assert_eq!(out["data"]["workspace"]["name"], "renamed");
        }

        #[test]
        fn then_the_output_names_the_session() {
            let (_env, out) = act();
            assert_eq!(out["session"], "s1");
        }
    }

    mod when_it_is_renamed_in_text {
        use super::*;

        fn act() -> Run {
            let env = Env::with_session();
            env.ok(&[
                "--session",
                "s1",
                "workspace",
                "rename",
                "renamed",
                "--reason",
                REASON,
            ])
        }

        #[test]
        fn then_it_says_what_it_renamed() {
            assert!(
                act()
                    .stdout
                    .contains("Renamed the workspace 'repo' to 'renamed'.")
            );
        }

        #[test]
        fn then_it_says_the_former_name_is_refused_from_now_on() {
            assert!(act().stdout.contains(
                "From now on, references and --workspace that name 'repo' are refused with WORKSPACE_RENAMED, naming 'renamed'."
            ));
        }
    }

    mod when_it_is_renamed_without_a_reason {
        use super::*;

        #[test]
        fn then_the_parser_refuses_it() {
            let env = Env::with_session();
            let run = env.run(&["--session", "s1", "workspace", "rename", "renamed"]);
            assert_eq!(run.code, 2);
        }
    }

    mod when_it_is_renamed_without_a_session {
        use super::*;

        #[test]
        fn then_it_is_refused_with_session_required() {
            let env = Env::with_session();
            let run = env.run(&[
                "--json",
                "workspace",
                "rename",
                "renamed",
                "--reason",
                REASON,
            ]);
            assert_eq!(error(&run)["code"], "SESSION_REQUIRED");
        }
    }

    mod when_its_reason_is_over_2000_characters {
        use super::*;

        #[test]
        fn then_it_is_refused_with_invalid_input() {
            let env = Env::with_session();
            let long = "x".repeat(2_001);
            let run = env.run(&[
                "--json",
                "--session",
                "s1",
                "workspace",
                "rename",
                "renamed",
                "--reason",
                &long,
            ]);
            assert_eq!(error(&run)["code"], "INVALID_INPUT");
        }
    }

    mod when_it_was_received_from_another_machine {
        use super::*;

        fn act() -> (Env, Run) {
            let env = Env::with_session();
            env.sql("UPDATE workspaces SET received_at = '2026-12-01T00:00:00Z';");
            let run = env.run(&[
                "--json",
                "--session",
                "s1",
                "workspace",
                "rename",
                "renamed",
                "--reason",
                REASON,
            ]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_with_workspace_on_other_machine() {
            assert_eq!(error(&act().1)["code"], "WORKSPACE_ON_OTHER_MACHINE");
        }

        #[test]
        fn then_it_keeps_its_name() {
            let (env, _) = act();
            assert_eq!(
                query_i64(&env, "SELECT COUNT(*) FROM workspaces WHERE name = 'repo'"),
                1
            );
        }
    }
}

mod given_repo_renamed_to_renamed {
    use super::*;

    mod when_the_workspace_is_shown {
        use super::*;

        #[test]
        fn then_the_json_lists_the_rename() {
            let env = renamed();
            let shown = env.json(&["workspace", "show"]);
            let renames = &shown["data"]["renames"];
            assert_eq!(
                (
                    renames.as_array().map(Vec::len),
                    renames[0]["from"].as_str(),
                    renames[0]["reason"].as_str()
                ),
                (Some(1), Some("repo"), Some(REASON))
            );
        }

        #[test]
        fn then_the_text_has_a_renamed_section() {
            let env = renamed();
            let run = env.ok(&["workspace", "show"]);
            assert!(run.stdout.contains("Renamed:\n  repo → renamed"));
        }
    }

    mod when_the_workspaces_are_listed {
        use super::*;

        #[test]
        fn then_each_gives_its_former_names() {
            let env = renamed();
            let listed = env.json(&["workspace", "list"]);
            assert_eq!(
                listed["data"]["workspaces"][0]["former_names"],
                serde_json::json!(["repo"])
            );
        }
    }

    mod when_changes_since_the_start_are_listed {
        use super::*;

        #[test]
        fn then_the_json_gives_the_rename() {
            let env = renamed();
            let changes = env.json(&["changes", "--since", "1d"]);
            assert_eq!(changes["data"]["workspace_renames"][0]["to"], "renamed");
        }

        #[test]
        fn then_the_text_has_a_workspace_renames_section() {
            let env = renamed();
            let run = env.ok(&["changes", "--since", "1d"]);
            assert!(run.stdout.contains("Workspace renames:"));
        }

        #[test]
        fn then_another_sessions_changes_leave_it_out() {
            let env = renamed();
            env.ok(&["session", "start", "s2", "--harness", "claude-code"]);
            let changes = env.json(&["--session", "s2", "changes", "--since", "1d"]);
            assert_eq!(changes["data"]["workspace_renames"], serde_json::json!([]));
        }
    }

    mod when_repo_is_named_with_workspace_outside_any_repository {
        use super::*;

        fn act() -> (Env, Run) {
            let env = renamed();
            let run = env.run_with(
                &env.outside(),
                &["--json", "--workspace", "repo", "workspace", "show"],
                &[],
            );
            (env, run)
        }

        #[test]
        fn then_it_is_refused_with_workspace_renamed() {
            let (_env, run) = act();
            let error = error(&run);
            assert_eq!(
                (error["code"].as_str(), error["details"]["now"].as_str()),
                (Some("WORKSPACE_RENAMED"), Some("renamed"))
            );
        }

        #[test]
        fn then_its_advice_runs_the_command_with_the_new_name() {
            let (env, run) = act();
            let advice = advised(error(&run)["message"].as_str().unwrap());
            assert_eq!(advice, ["orcnotes --workspace renamed workspace show"]);
            assert_eq!(run_advice(&env, &env.outside(), &advice[0]).code, 0);
        }

        #[test]
        fn then_the_refusal_log_names_the_renamed_workspace() {
            let (env, _) = act();
            assert_eq!(
                query_i64(
                    &env,
                    "SELECT COUNT(*) FROM refusals r JOIN workspaces w ON w.id = r.workspace_id
                      WHERE r.code = 'WORKSPACE_RENAMED' AND w.name = 'renamed'"
                ),
                1
            );
        }
    }

    mod when_repo_is_named_with_workspace_inside_its_repository {
        use super::*;

        #[test]
        fn then_its_advice_runs_the_command_without_workspace() {
            let env = renamed();
            let run = env.run(&["--json", "--workspace", "repo", "workspace", "show"]);
            let advice = advised(error(&run)["message"].as_str().unwrap());
            assert_eq!(advice, ["orcnotes workspace show"]);
            assert_eq!(run_advice(&env, &env.repo, &advice[0]).code, 0);
        }
    }

    mod when_a_reference_to_repo_is_shown_outside_any_repository {
        use super::*;

        fn act() -> (Env, Run) {
            let env = renamed();
            let run = env.run_with(
                &env.outside(),
                &["--json", "show", "orcnotes://repo/entry/e1"],
                &[],
            );
            (env, run)
        }

        #[test]
        fn then_its_advice_runs_the_reference_with_the_new_name() {
            let (env, run) = act();
            let advice = advised(error(&run)["message"].as_str().unwrap());
            assert_eq!(advice, ["orcnotes show orcnotes://renamed/entry/e1"]);
            assert_eq!(run_advice(&env, &env.outside(), &advice[0]).code, 0);
        }

        #[test]
        fn then_the_refusal_log_names_the_renamed_workspace() {
            let (env, _) = act();
            assert_eq!(
                query_i64(
                    &env,
                    "SELECT COUNT(*) FROM refusals r JOIN workspaces w ON w.id = r.workspace_id
                      WHERE r.code = 'WORKSPACE_RENAMED' AND w.name = 'renamed'"
                ),
                1
            );
        }
    }

    mod when_a_reference_to_repo_is_shown_inside_another_repository {
        use super::*;

        #[test]
        fn then_the_refusal_log_names_the_renamed_workspace() {
            let env = renamed();
            let other = env.root.path().join("other");
            std::fs::create_dir_all(other.join(".git")).unwrap();
            env.run_with(&other, &["show", "orcnotes://repo/entry/e1"], &[]);
            assert_eq!(
                query_i64(
                    &env,
                    "SELECT COUNT(*) FROM refusals r JOIN workspaces w ON w.id = r.workspace_id
                      WHERE r.code = 'WORKSPACE_RENAMED' AND w.name = 'renamed'"
                ),
                1
            );
        }
    }

    mod when_a_workspace_is_copied_from_repo {
        use super::*;

        #[test]
        fn then_its_advice_runs_the_copy_from_the_new_name() {
            let env = renamed();
            let run = env.run_with(
                &env.outside(),
                &["--json", "--workspace", "copy", "init", "--from", "repo"],
                &[],
            );
            let advice = advised(error(&run)["message"].as_str().unwrap());
            assert_eq!(advice, ["orcnotes --workspace copy init --from renamed"]);
            assert_eq!(run_advice(&env, &env.outside(), &advice[0]).code, 0);
        }
    }

    mod when_another_repository_is_initialised_with_name_repo {
        use super::*;

        #[test]
        fn then_it_is_refused_with_workspace_name_taken() {
            let env = renamed();
            let other = env.root.path().join("other");
            std::fs::create_dir_all(other.join(".git")).unwrap();
            let run = env.run_with(&other, &["--json", "init", "--name", "repo"], &[]);
            assert_eq!(error(&run)["code"], "WORKSPACE_NAME_TAKEN");
        }
    }

    mod when_a_workspace_named_repo_is_initialised_outside_any_repository {
        use super::*;

        #[test]
        fn then_it_is_refused_with_workspace_name_taken() {
            let env = renamed();
            let run = env.run_with(
                &env.outside(),
                &["--json", "--workspace", "repo", "init"],
                &[],
            );
            assert_eq!(error(&run)["code"], "WORKSPACE_NAME_TAKEN");
        }
    }

    mod when_its_checkout_runs_a_command {
        use super::*;

        #[test]
        fn then_it_finds_the_workspace_by_its_repository() {
            let env = renamed();
            let shown = env.json(&["workspace", "show"]);
            assert_eq!(shown["data"]["workspace"]["name"], "renamed");
        }
    }
}

mod given_repo_renamed_with_an_instruction_reference {
    use super::*;

    fn act() -> (Env, Run) {
        let env = renamed();
        let run = env.run_with(
            &env.outside(),
            &["--json", "show", "orcnotes://repo/instruction/i1"],
            &[],
        );
        (env, run)
    }

    #[test]
    fn when_the_reference_to_repo_is_shown_then_its_advice_runs_with_the_new_name() {
        let (env, run) = act();
        let advice = advised(error(&run)["message"].as_str().unwrap());
        assert_eq!(advice, ["orcnotes show orcnotes://renamed/instruction/i1"]);
        assert_eq!(run_advice(&env, &env.outside(), &advice[0]).code, 0);
    }

    #[test]
    fn when_the_reference_to_repo_is_shown_then_the_refusal_log_names_the_renamed_workspace() {
        let (env, _) = act();
        assert_eq!(
            query_i64(
                &env,
                "SELECT COUNT(*) FROM refusals r JOIN workspaces w ON w.id = r.workspace_id
                  WHERE r.code = 'WORKSPACE_RENAMED' AND w.name = 'renamed'"
            ),
            1
        );
    }
}

mod given_repo_renamed_and_named_in_other_capitals {
    use super::*;

    #[test]
    fn when_workspace_repo_is_given_as_repo_capitalised_then_its_advice_runs_with_the_new_name() {
        let env = renamed();
        let run = env.run_with(
            &env.outside(),
            &["--json", "--workspace", "Repo", "workspace", "show"],
            &[],
        );
        let advice = advised(error(&run)["message"].as_str().unwrap());
        assert_eq!(advice, ["orcnotes --workspace renamed workspace show"]);
        assert_eq!(run_advice(&env, &env.outside(), &advice[0]).code, 0);
    }

    #[test]
    fn when_workspace_equals_repo_capitalised_then_its_advice_runs_with_the_new_name() {
        let env = renamed();
        let run = env.run_with(
            &env.outside(),
            &["--json", "--workspace=Repo", "workspace", "show"],
            &[],
        );
        let advice = advised(error(&run)["message"].as_str().unwrap());
        assert_eq!(advice, ["orcnotes --workspace=renamed workspace show"]);
        assert_eq!(run_advice(&env, &env.outside(), &advice[0]).code, 0);
    }
}

mod given_repo_renamed_on_the_connected_machine_mac {
    use super::*;

    fn setup() -> (SyncService, Env) {
        let service = SyncService::start();
        let mac = Env::with_session();
        mac.write(&[
            "entry",
            "add",
            "build",
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
        connect(&service, &mac, "mac");
        mac.write(&["workspace", "rename", "renamed", "--reason", REASON]);
        (service, mac)
    }

    mod when_a_reference_naming_mac_and_repo_is_shown_on_mac {
        use super::*;

        fn act() -> (SyncService, Env, Run) {
            let (service, mac) = setup();
            let run = mac.run_with(
                &mac.outside(),
                &["--json", "show", "orcnotes://mac@repo/entry/e1"],
                &[],
            );
            (service, mac, run)
        }

        #[test]
        fn then_it_is_refused_with_workspace_renamed() {
            let (_service, _mac, run) = act();
            assert_eq!(error(&run)["code"], "WORKSPACE_RENAMED");
        }

        #[test]
        fn then_its_advice_names_mac_and_the_new_name() {
            let (_service, _mac, run) = act();
            let advice = advised(error(&run)["message"].as_str().unwrap());
            assert_eq!(advice, ["orcnotes show orcnotes://mac@renamed/entry/e1"]);
        }

        #[test]
        fn then_its_advice_runs() {
            let (_service, mac, run) = act();
            let advice = advised(error(&run)["message"].as_str().unwrap());
            assert_eq!(run_advice(&mac, &mac.outside(), &advice[0]).code, 0);
        }
    }

    mod when_a_reference_naming_mac_and_repo_is_shown_on_another_machine {
        use super::*;

        fn act() -> (SyncService, Env, Env, Run) {
            let (service, mac) = setup();
            let pc = Env::new();
            pc.run_with(&pc.outside(), &["init", "--workspace", "notes"], &[]);
            connect(&service, &pc, "pc");
            pc.ok(&["sync", "now"]);
            let run = pc.run_with(
                &pc.outside(),
                &["--json", "show", "orcnotes://mac@repo/entry/e1"],
                &[],
            );
            (service, mac, pc, run)
        }

        #[test]
        fn then_it_is_refused_with_workspace_renamed() {
            let (_service, _mac, _pc, run) = act();
            assert_eq!(error(&run)["code"], "WORKSPACE_RENAMED");
        }

        #[test]
        fn then_its_advice_names_mac_and_the_new_name() {
            let (_service, _mac, _pc, run) = act();
            let advice = advised(error(&run)["message"].as_str().unwrap());
            assert_eq!(advice, ["orcnotes show orcnotes://mac@renamed/entry/e1"]);
        }

        #[test]
        fn then_its_advice_runs() {
            let (_service, _mac, pc, run) = act();
            let advice = advised(error(&run)["message"].as_str().unwrap());
            assert_eq!(run_advice(&pc, &pc.outside(), &advice[0]).code, 0);
        }
    }
}

/// Connects `env` to `service` as the machine `name`, sharing its
/// workspaces.
fn connect(service: &SyncService, env: &Env, name: &str) {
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
