//! `orcnotes skills install`, `remove`, and `status` for each managed harness
//! (harness-agent-skills FR-010 to FR-013). `skills.rs` covers one copy: its
//! marker, its refresh, links, and builds that aren't the installed CLI.

mod support;

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use support::{Env, Run};

mod given_no_copy {
    use super::*;

    mod when_the_skill_is_installed_for_all {
        use super::*;

        fn act() -> (Env, Value) {
            let env = Env::without_skill();
            let envelope = env.json(&["skills", "install", "--all"]);
            (env, envelope)
        }

        #[test]
        fn then_exactly_one_file_is_written_in_each_skill_folder() {
            let (env, _) = act();
            assert_eq!(files(&env.home()), [shared(&env), claude(&env)]);
        }

        #[test]
        fn then_both_hold_the_same_bytes() {
            let (env, _) = act();
            assert_eq!(read(&claude(&env)), read(&shared(&env)));
        }

        #[test]
        fn then_the_data_names_each_file_with_the_harnesses_it_serves() {
            let (env, envelope) = act();
            assert_eq!(
                envelope["data"]["folders"],
                json!([
                    { "path": claude(&env), "harnesses": ["claude-code"], "written": true },
                    { "path": shared(&env), "harnesses": SHARED, "written": true },
                ])
            );
        }
    }

    mod when_the_skill_is_installed_for_codex {
        use super::*;

        fn act() -> (Env, Run) {
            let env = Env::without_skill();
            let run = env.ok(&["skills", "install", "--harness", "codex"]);
            (env, run)
        }

        #[test]
        fn then_only_the_shared_copy_is_written() {
            let (env, _) = act();
            assert_eq!(files(&env.home()), [shared(&env)]);
        }

        #[test]
        fn then_the_text_names_the_three_harnesses_it_serves() {
            let (_env, run) = act();
            assert!(
                run.stdout.contains("Codex, Antigravity, and Grok Build"),
                "{}",
                run.stdout
            );
        }
    }

    #[test]
    fn when_two_harnesses_of_one_folder_are_named_then_it_is_listed_once() {
        let env = Env::without_skill();

        let envelope = env.json(&[
            "skills",
            "install",
            "--harness",
            "codex",
            "--harness",
            "grok-build",
        ]);

        assert_eq!(envelope["data"]["folders"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn when_every_copy_is_removed_then_it_is_refused_as_no_change() {
        let run = Env::without_skill().run(&["--json", "skills", "remove", "--all"]);
        assert_eq!(code(&run), "NO_CHANGE");
    }
}

/// `skills install` and `skills remove` run without a harness they manage.
mod given_a_command_that_names_no_managed_harness {
    use super::*;

    /// Runs `args`, refused, then the first command the refusal gives.
    fn follow(env: &Env, args: &[&str]) -> (Run, Run) {
        let refused = env.run(&[&["--json"], args].concat());
        let followed = run_advice(env, &refused, 0);
        (refused, followed)
    }

    // What skills, prompts, and instructions from before the flags say.
    #[test]
    fn when_the_bare_install_runs_then_its_advice_installs_for_all() {
        let env = Env::without_skill();
        let (refused, followed) = follow(&env, &["skills", "install"]);
        assert_eq!((code(&refused), followed.code), ("INVALID_INPUT".into(), 0));
        assert_eq!(files(&env.home()).len(), 2);
    }

    #[test]
    fn when_the_bare_remove_runs_then_its_advice_removes_for_all() {
        let env = installed_for_all();
        let (refused, followed) = follow(&env, &["skills", "remove"]);
        assert_eq!((code(&refused), followed.code), ("INVALID_INPUT".into(), 0));
        assert_eq!(files(&env.home()).len(), 0);
    }

    #[test]
    fn when_a_harness_is_named_beside_all_then_it_is_refused_and_nothing_is_written() {
        let env = Env::without_skill();
        let run = env.run(&["--json", "skills", "install", "--all", "--harness", "codex"]);
        assert_eq!(
            (code(&run), files(&env.home()).len()),
            ("INVALID_INPUT".into(), 0)
        );
    }

    #[test]
    fn when_t3_code_is_named_then_its_advice_installs_for_a_harness_it_runs() {
        let env = Env::without_skill();
        let (refused, followed) = follow(&env, &["skills", "install", "--harness", "t3-code"]);
        assert_eq!((code(&refused), followed.code), ("INVALID_INPUT".into(), 0));
        assert!(
            message(&refused).contains("runs agents as Claude Code or Codex"),
            "{}",
            message(&refused)
        );
    }

    #[test]
    fn when_another_harness_is_named_then_the_refusal_names_the_managed_ones() {
        let env = Env::without_skill();
        let run = env.run(&["--json", "skills", "install", "--harness", "pi-agent"]);
        assert_eq!(code(&run), "INVALID_INPUT");
        assert!(
            message(&run).contains("claude-code, codex, antigravity, or grok-build"),
            "{}",
            message(&run)
        );
    }
}

mod given_a_copy_in_each_skill_folder {
    use super::*;

    #[test]
    fn when_the_skill_is_installed_for_all_again_then_it_is_refused_as_no_change() {
        let run = installed_for_all().run(&["--json", "skills", "install", "--all"]);
        assert_eq!(code(&run), "NO_CHANGE");
    }

    #[test]
    fn when_every_copy_is_removed_then_no_file_is_left() {
        let env = installed_for_all();
        env.ok(&["skills", "remove", "--all"]);
        assert_eq!(files(&env.home()).len(), 0);
    }

    #[test]
    fn when_claude_codes_is_removed_then_the_shared_one_is_kept() {
        let env = installed_for_all();
        env.ok(&["skills", "remove", "--harness", "claude-code"]);
        assert_eq!(files(&env.home()), [shared(&env)]);
    }

    mod when_it_is_removed_for_codex_alone {
        use super::*;

        fn act() -> (Env, Run) {
            let env = installed_for_all();
            let run = env.run(&["--json", "skills", "remove", "--harness", "codex"]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_with_skill_folder_shared() {
            assert_eq!(code(&act().1), "SKILL_FOLDER_SHARED");
        }

        #[test]
        fn then_the_details_name_the_other_harnesses() {
            let (_env, run) = act();
            assert_eq!(
                run.json()["error"]["details"]["harnesses"],
                json!(["antigravity", "grok-build"])
            );
        }

        #[test]
        fn then_both_copies_are_kept() {
            assert_eq!(files(&act().0.home()).len(), 2);
        }

        #[test]
        fn then_the_command_it_gives_removes_the_shared_copy_alone() {
            let (env, refused) = act();
            run_advice(&env, &refused, 0);
            assert_eq!(files(&env.home()), [claude(&env)]);
        }
    }

    // The command it gives keeps what the first one asked for.
    #[test]
    fn when_it_is_removed_for_claude_code_and_codex_then_the_advice_removes_both() {
        let env = installed_for_all();
        let refused = env.run(&[
            "--json",
            "skills",
            "remove",
            "--harness",
            "claude-code",
            "--harness",
            "codex",
        ]);
        run_advice(&env, &refused, 0);
        assert_eq!(files(&env.home()).len(), 0);
    }
}

mod given_claude_codes_copy_alone {
    use super::*;

    fn setup() -> Env {
        let env = Env::without_skill();
        env.ok(&["skills", "install", "--harness", "claude-code"]);
        env
    }

    #[test]
    fn when_the_skill_is_installed_for_all_then_only_the_shared_one_is_written() {
        let envelope = setup().json(&["skills", "install", "--all"]);
        let written: Vec<&Value> = envelope["data"]["folders"]
            .as_array()
            .unwrap()
            .iter()
            .map(|folder| &folder["written"])
            .collect();
        assert_eq!(written, [&json!(false), &json!(true)]);
    }

    #[test]
    fn when_every_copy_is_removed_then_no_file_is_left() {
        let env = setup();
        env.ok(&["skills", "remove", "--all"]);
        assert_eq!(files(&env.home()).len(), 0);
    }
}

/// Installing for all where one folder refuses writes neither.
mod given_a_shared_folder_that_refuses {
    use super::*;

    #[test]
    fn when_its_file_is_foreign_then_an_install_for_all_writes_nothing() {
        let env = Env::without_skill();
        place(&shared(&env), "Someone else's.\n");
        let run = env.run(&["--json", "skills", "install", "--all"]);
        assert_eq!(
            (code(&run), files(&env.home())),
            ("SKILL_FOREIGN_COPY".into(), vec![shared(&env)])
        );
    }

    #[test]
    fn when_its_file_is_foreign_then_the_refusals_advice_installs_the_skill() {
        let env = Env::without_skill();
        place(&shared(&env), "Someone else's.\n");
        let refused = env.run(&["--json", "skills", "install", "--harness", "grok-build"]);
        std::fs::remove_file(shared(&env)).unwrap();

        let run = run_advice(&env, &refused, 0);

        assert_eq!((run.code, files(&env.home())), (0, vec![shared(&env)]));
    }

    #[test]
    fn when_its_file_is_foreign_then_an_install_for_alls_advice_installs_both() {
        let env = Env::without_skill();
        place(&shared(&env), "Someone else's.\n");
        let refused = env.run(&["--json", "skills", "install", "--all"]);
        std::fs::remove_file(shared(&env)).unwrap();

        run_advice(&env, &refused, 0);

        assert_eq!(files(&env.home()), [shared(&env), claude(&env)]);
    }

    #[test]
    fn when_its_file_is_foreign_then_a_removal_for_alls_advice_removes_the_other_copy() {
        let env = Env::without_skill();
        env.ok(&["skills", "install", "--harness", "claude-code"]);
        place(&shared(&env), "Someone else's.\n");
        let refused = env.run(&["--json", "skills", "remove", "--all"]);
        std::fs::remove_file(shared(&env)).unwrap();

        run_advice(&env, &refused, 0);

        assert_eq!(files(&env.home()).len(), 0);
    }

    #[test]
    fn when_its_copy_is_newer_then_an_install_for_all_writes_nothing() {
        let env = Env::without_skill();
        place(&shared(&env), &copy_at("999.0.0"));
        let run = env.run(&["--json", "skills", "install", "--all"]);
        assert_eq!(
            (code(&run), files(&env.home())),
            ("SKILL_NEWER_THAN_CLI".into(), vec![shared(&env)])
        );
    }

    #[test]
    fn when_a_link_leads_to_it_then_the_refusals_advice_installs_the_skill() {
        let env = Env::without_skill();
        let elsewhere = env.root.path().join("dotfiles");
        std::fs::create_dir_all(&elsewhere).unwrap();
        let skills = env.home().join(".agents").join("skills");
        std::fs::create_dir_all(skills.parent().unwrap()).unwrap();
        support::link_folder(&elsewhere, &skills);
        let refused = env.run(&["--json", "skills", "install", "--harness", "codex"]);
        support::remove_link(&skills);

        let run = run_advice(&env, &refused, 0);

        assert_eq!((run.code, files(&elsewhere).len()), (0, 0));
    }
}

mod given_a_foreign_file_in_each_skill_folder {
    use super::*;

    fn setup() -> Env {
        let env = Env::without_skill();
        place(&claude(&env), "Someone else's.\n");
        place(&shared(&env), "Someone else's.\n");
        env
    }

    #[test]
    fn when_the_skill_is_installed_for_all_then_one_refusal_names_both() {
        let env = setup();
        let run = env.run(&["--json", "skills", "install", "--all"]);
        assert_eq!(foreign_files(&run), [claude(&env), shared(&env)]);
    }

    #[test]
    fn when_both_are_moved_as_the_refusal_says_then_its_command_installs_both() {
        let env = setup();
        let refused = env.run(&["--json", "skills", "install", "--all"]);
        for path in foreign_files(&refused) {
            std::fs::remove_file(path).unwrap();
        }

        run_advice(&env, &refused, 0);

        let skill = orcnotes_core::skill::contents();
        assert_eq!(
            (read(&claude(&env)), read(&shared(&env))),
            (skill.clone(), skill)
        );
    }

    // Once both are gone there is nothing to remove, so a command would only
    // be refused.
    #[test]
    fn when_the_skill_is_removed_for_all_then_the_refusal_gives_no_command() {
        let run = setup().run(&["--json", "skills", "remove", "--all"]);
        assert_eq!(
            (code(&run), message(&run).contains('`')),
            ("SKILL_FOREIGN_COPY".into(), false)
        );
    }

    /// The files a `SKILL_FOREIGN_COPY` refusal's details name.
    fn foreign_files(refused: &Run) -> Vec<PathBuf> {
        let details = refused.json()["error"]["details"].clone();
        let others = details["others"].as_array().cloned().unwrap_or_default();
        std::iter::once(&details)
            .chain(&others)
            .map(|file| PathBuf::from(file["path"].as_str().unwrap()))
            .collect()
    }
}

// Permissions stop the second folder's change here; Windows has no such
// read-only folder.
#[cfg(unix)]
mod given_a_shared_folder_that_cant_be_changed {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// Runs `args` while `folder` is read-only.
    fn act(env: &Env, folder: &Path, args: &[&str]) -> Run {
        let set = |mode| {
            std::fs::set_permissions(folder, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        set(0o555);
        let run = env.run(args);
        set(0o755);
        run
    }

    /// Whether the refusal names the shared copy as the one that failed, then
    /// Claude Code's as the one already `done`.
    fn names_both(env: &Env, run: &Run, done: &str) -> bool {
        let message = message(run);
        let failed = message.find(&shared(env).display().to_string());
        let changed = message.find(&format!("already {done} at {}", claude(env).display()));
        failed.is_some() && changed.is_some() && failed < changed
    }

    #[test]
    fn when_an_install_for_all_fails_there_then_it_names_the_path_and_the_copy_written() {
        let env = Env::without_skill();
        let agents = env.home().join(".agents");
        std::fs::create_dir_all(&agents).unwrap();
        let run = act(&env, &agents, &["--json", "skills", "install", "--all"]);
        assert_eq!(
            (code(&run), names_both(&env, &run, "installed")),
            ("IO".into(), true),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_a_removal_for_all_fails_there_then_it_names_the_path_and_the_copy_removed() {
        let env = installed_for_all();
        let folder = shared(&env).parent().unwrap().to_path_buf();
        let run = act(&env, &folder, &["--json", "skills", "remove", "--all"]);
        assert_eq!(
            (code(&run), names_both(&env, &run, "removed")),
            ("IO".into(), true),
            "{}",
            run.stdout
        );
    }
}

mod given_copies_in_several_states {
    use super::*;

    /// Claude Code's copy is current, the shared one is missing, and
    /// Antigravity's own folder and the repository hold old ones.
    fn setup() -> Env {
        let env = Env::without_skill();
        env.ok(&["skills", "install", "--harness", "claude-code"]);
        place(&antigravitys(&env), &copy_at("0.0.1"));
        place(&project(&env), &copy_at("0.0.2"));
        env
    }

    #[test]
    fn when_the_status_is_read_then_it_lists_the_four_harnesses_with_folder_and_state() {
        let env = setup();

        let listed = env.json(&["skills", "status"])["data"]["harnesses"].clone();

        let current = |harness: &str| {
            json!({
                "harness": harness, "path": claude(&env), "state": "current",
                "version": env!("CARGO_PKG_VERSION"),
            })
        };
        let missing = |harness: &str| json!({ "harness": harness, "path": shared(&env), "state": "missing", "version": null });
        assert_eq!(
            listed,
            json!([
                current("claude-code"),
                missing("codex"),
                missing("antigravity"),
                missing("grok-build"),
            ])
        );
    }

    #[test]
    fn when_the_status_is_read_then_it_lists_the_other_copies_with_their_readers() {
        let env = setup();

        let listed = env.json(&["skills", "status"])["data"]["other_copies"].clone();

        assert_eq!(
            listed,
            json!([
                {
                    "path": antigravitys(&env), "state": "outdated", "version": "0.0.1",
                    "readers": ["antigravity"], "project": false,
                },
                {
                    "path": project(&env), "state": "outdated", "version": "0.0.2",
                    "readers": SHARED, "project": true,
                },
            ])
        );
    }

    #[test]
    fn when_the_status_is_read_in_text_mode_then_it_names_each_other_copys_readers() {
        let run = setup().ok(&["skills", "status"]);
        assert!(
            run.stdout.contains("read by Antigravity")
                && run
                    .stdout
                    .contains("read by Codex, Antigravity, and Grok Build"),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_the_skill_is_removed_for_all_then_the_other_copies_are_kept() {
        let env = setup();
        env.ok(&["skills", "remove", "--all"]);
        assert_eq!(
            (read(&antigravitys(&env)), read(&project(&env))),
            (copy_at("0.0.1"), copy_at("0.0.2"))
        );
    }
}

mod given_a_repository_that_is_the_home_folder {
    use super::*;

    // Its `.agents/skills` is the shared skill folder, not a project's.
    #[test]
    fn when_the_status_is_read_then_no_copy_is_listed_twice() {
        let env = installed_for_all();
        std::fs::create_dir_all(env.home().join(".git")).unwrap();

        let run = env
            .command(&env.home())
            .args(["--json", "skills", "status"])
            .output()
            .unwrap();

        let envelope: Value = serde_json::from_slice(&run.stdout).unwrap();
        assert_eq!(envelope["data"]["other_copies"], json!([]), "{envelope}");
    }
}

mod given_a_skill_folder_that_cannot_be_read {
    use super::*;

    #[test]
    fn when_the_status_is_read_then_its_state_is_unreadable() {
        let env = Env::without_skill();
        std::fs::create_dir_all(shared(&env)).unwrap();

        let envelope = env.json(&["skills", "status"]);

        assert_eq!(envelope["data"]["harnesses"][1]["state"], "unreadable");
    }
}

const SHARED: [&str; 3] = ["codex", "antigravity", "grok-build"];

fn installed_for_all() -> Env {
    let env = Env::without_skill();
    env.ok(&["skills", "install", "--all"]);
    env
}

fn claude(env: &Env) -> PathBuf {
    skill_in(&env.claude)
}

fn shared(env: &Env) -> PathBuf {
    skill_in(&env.home().join(".agents"))
}

/// Antigravity's own folder, which Orc Notes only reads.
fn antigravitys(env: &Env) -> PathBuf {
    skill_in(&env.home().join(".gemini").join("config"))
}

/// The repository's copy for the harnesses that read `.agents`.
fn project(env: &Env) -> PathBuf {
    let root = orcnotes_core::detect::canonical(&env.repo).unwrap();
    skill_in(&root.join(".agents"))
}

fn skill_in(parent: &Path) -> PathBuf {
    parent.join("skills").join("orcnotes").join("SKILL.md")
}

/// Orc Notes' copy as version `version` would have written it.
fn copy_at(version: &str) -> String {
    format!("---\nname: orcnotes\n---\nA body.\n<!-- orcnotes-skill-version: {version} -->\n")
}

fn place(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

/// Every file under `folder`, in order.
fn files(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files(&path));
        } else {
            found.push(path);
        }
    }
    found.sort();
    found
}

fn code(run: &Run) -> String {
    run.json()["error"]["code"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

fn message(run: &Run) -> String {
    run.json()["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// Runs the `index`th backticked `orcnotes` command of a refusal's advice.
fn run_advice(env: &Env, refused: &Run, index: usize) -> Run {
    let message = message(refused);
    let command = message
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|quoted| quoted.starts_with("orcnotes "))
        .nth(index)
        .unwrap_or_else(|| panic!("no command in {message}"));
    let words = support::shell_words(command);
    let args: Vec<&str> = words[1..].iter().map(String::as_str).collect();
    env.run(&args)
}
