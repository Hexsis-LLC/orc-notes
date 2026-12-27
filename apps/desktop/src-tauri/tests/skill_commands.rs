//! The skill commands, which write only the copy in the skill folder they
//! name (harness-agent-skills FR-030 to FR-034, AC-012), and the copies
//! Settings lists. Each test runs in a temporary home.

mod support;

use orcnotes_core::VERSION;
use orcnotes_core::detect::Locator;
use orcnotes_core::store::Store;
use orcnotes_core::workspace::{self, InitSource};
use orcnotes_desktop::commands;
use orcnotes_desktop::error::CommandResult;
use orcnotes_desktop::state::{AppState, Host, Surroundings};
use orcnotes_desktop::versions::CliVersion;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

/// The skill folders' IDs, as the front end sends them.
const FOLDERS: [&str; 2] = ["claude-code", "shared"];

const OLD: &str = "# Orc Notes\n<!-- orcnotes-skill-version: 0.0.1 content: 0000000000000000 -->\n";
const FOREIGN: &str = "---\nname: orcnotes\n---\nSomeone else's.\n";

/// Where the steps that start a development build are, as each message that
/// points at them names it.
const RUN_STEPS: &str = r#"docs/development/desktop-app.md, "Run it""#;

type Action = fn(&AppState, &str) -> CommandResult;

const ACTIONS: [Action; 3] = [
    commands::skill_install,
    commands::skill_update,
    commands::skill_remove,
];

struct World {
    state: AppState,
    home: TempDir,
    data: TempDir,
}

impl World {
    /// A temporary home with no copy in it, and no database.
    fn new() -> World {
        let data = tempfile::tempdir().unwrap();
        let (state, home) = support::state(data.path());
        World { state, home, data }
    }

    /// The same, with `text` as the copy in both skill folders.
    fn with_both(text: &str) -> World {
        let world = World::new();
        for folder in FOLDERS {
            write(&world.copy(folder), text);
        }
        world
    }

    /// Where the skill folder with this ID holds the copy.
    fn copy(&self, folder: &str) -> PathBuf {
        let parent = match folder {
            "claude-code" => "claude",
            _ => ".agents",
        };
        skill_in(&self.home.path().join(parent))
    }

    /// What each skill folder's copy holds, in [`FOLDERS`]' order.
    fn both(&self) -> [Option<String>; 2] {
        FOLDERS.map(|folder| std::fs::read_to_string(self.copy(folder)).ok())
    }

    fn versions(&self) -> Value {
        commands::app_versions(&self.state).unwrap()
    }
}

fn skill_in(parent: &Path) -> PathBuf {
    parent.join("skills").join("orcnotes").join("SKILL.md")
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// The skill as the app installs it.
fn current() -> String {
    orcnotes_core::skill::contents()
}

mod given_no_copy_in_either_folder {
    use super::*;

    #[test]
    fn when_one_is_installed_then_only_its_folder_gains_the_apps_copy() {
        let after = FOLDERS.map(|folder| {
            let world = World::new();
            commands::skill_install(&world.state, folder).unwrap();
            world.both()
        });
        assert_eq!(after, [[Some(current()), None], [None, Some(current())]]);
    }

    #[test]
    fn when_the_shared_one_is_installed_then_it_reports_its_harnesses_and_version() {
        let world = World::new();
        let status = commands::skill_install(&world.state, "shared").unwrap();
        assert_eq!(
            (&status["folder"], &status["harnesses"], &status["version"]),
            (
                &json!("shared"),
                &json!(["codex", "antigravity", "grok-build"]),
                &json!(VERSION)
            )
        );
    }

    #[test]
    fn when_one_is_updated_then_it_is_refused_as_missing() {
        let codes = FOLDERS.map(|folder| {
            commands::skill_update(&World::new().state, folder)
                .unwrap_err()
                .code
        });
        assert_eq!(codes, ["SKILL_MISSING", "SKILL_MISSING"]);
    }

    #[test]
    fn when_one_is_removed_then_it_is_refused_as_no_change() {
        let codes = FOLDERS.map(|folder| {
            commands::skill_remove(&World::new().state, folder)
                .unwrap_err()
                .code
        });
        assert_eq!(codes, ["NO_CHANGE", "NO_CHANGE"]);
    }

    #[test]
    fn when_settings_reads_the_versions_then_both_folders_are_listed_as_missing() {
        let versions = World::new().versions();
        let listed: Vec<(Value, Value)> = versions["skills"]
            .as_array()
            .unwrap()
            .iter()
            .map(|skill| (skill["folder"].clone(), skill["copy"].clone()))
            .collect();
        assert_eq!(
            listed,
            FOLDERS.map(|folder| (json!(folder), json!("missing")))
        );
    }
}

mod given_an_older_copy_in_both_folders {
    use super::*;

    #[test]
    fn when_one_is_updated_then_only_that_copy_is_the_apps() {
        let after = FOLDERS.map(|folder| {
            let world = World::with_both(OLD);
            commands::skill_update(&world.state, folder).unwrap();
            world.both()
        });
        let old = || Some(OLD.to_owned());
        assert_eq!(after, [[Some(current()), old()], [old(), Some(current())]]);
    }

    #[test]
    fn when_one_is_removed_then_only_that_copy_goes() {
        let after = FOLDERS.map(|folder| {
            let world = World::with_both(OLD);
            commands::skill_remove(&world.state, folder).unwrap();
            world.both()
        });
        let old = || Some(OLD.to_owned());
        assert_eq!(after, [[None, old()], [old(), None]]);
    }
}

mod given_a_file_orc_notes_didnt_write_in_both_folders {
    use super::*;

    #[test]
    fn when_settings_reads_the_versions_then_both_are_foreign() {
        let versions = World::with_both(FOREIGN).versions();
        assert_eq!(
            (
                &versions["skills"][0]["copy"],
                &versions["skills"][1]["copy"]
            ),
            (&json!("foreign"), &json!("foreign"))
        );
    }

    #[test]
    fn when_each_action_runs_then_it_is_refused_and_both_files_are_left_as_they_were() {
        for folder in FOLDERS {
            for action in ACTIONS {
                let world = World::with_both(FOREIGN);
                let error = action(&world.state, folder).unwrap_err();
                assert_eq!(
                    (error.code.as_str(), world.both()),
                    (
                        "SKILL_FOREIGN_COPY",
                        [Some(FOREIGN.to_owned()), Some(FOREIGN.to_owned())]
                    )
                );
            }
        }
    }
}

mod given_a_folder_where_the_shared_skills_file_belongs {
    use super::*;

    // A folder there can't be read as a file on any system or as any user.
    #[test]
    fn when_settings_reads_the_versions_then_the_shared_copy_is_unreadable() {
        let world = World::new();
        std::fs::create_dir_all(world.copy("shared")).unwrap();
        assert_eq!(world.versions()["skills"][1]["copy"], json!("unreadable"));
    }
}

mod given_an_id_that_names_no_skill_folder {
    use super::*;

    #[test]
    fn when_each_action_runs_then_it_is_refused_as_invalid() {
        let codes = ACTIONS.map(|action| action(&World::new().state, "codex").unwrap_err().code);
        assert_eq!(codes, ["INVALID_INPUT"; 3]);
    }
}

mod given_a_build_whose_home_is_the_accounts {
    use super::*;

    /// A build with an older copy in both folders of the account's own home,
    /// which stands in for the real one.
    fn setup(development: bool) -> World {
        let world = World::with_both(OLD);
        let mut around = support::surroundings(world.home.path());
        around.development = development;
        around.accounts = vec![world.home.path().to_path_buf()];
        World {
            state: AppState::new(world.data.path(), host(around)),
            ..world
        }
    }

    fn host(around: Surroundings) -> Host {
        Host::Fixed {
            around: Box::new(around),
            cli: CliVersion::not_found(),
            revealed: Default::default(),
        }
    }

    #[test]
    fn when_a_development_build_runs_each_action_then_it_is_refused_and_changes_nothing() {
        for folder in FOLDERS {
            for action in ACTIONS {
                let world = setup(true);
                let error = action(&world.state, folder).unwrap_err();
                assert_eq!(
                    (error.code.as_str(), world.both()),
                    (
                        "DEVELOPMENT_BUILD",
                        [Some(OLD.to_owned()), Some(OLD.to_owned())]
                    )
                );
            }
        }
    }

    #[test]
    fn when_a_development_build_is_refused_then_it_says_why_and_which_steps_set_a_home() {
        let world = setup(true);
        let message = commands::skill_install(&world.state, "shared")
            .unwrap_err()
            .message;
        assert_eq!(
            (message.contains("HOME is"), message.contains(RUN_STEPS)),
            (true, true),
            "{message}"
        );
    }

    /// Moving `HOME` alone hides the tools the app is started with, which
    /// the steps name first.
    #[test]
    fn when_a_development_build_is_refused_then_it_gives_no_command_that_moves_the_home() {
        let message = commands::skill_install(&setup(true).state, "shared")
            .unwrap_err()
            .message;
        assert!(
            !message.contains("mktemp") && !message.contains("GetTempPath"),
            "{message}"
        );
    }

    #[test]
    fn when_a_development_build_reads_the_versions_then_it_still_lists_both_copies() {
        let versions = setup(true).versions();
        assert_eq!(versions["skills"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn when_a_release_build_updates_a_copy_then_it_is_the_apps() {
        let world = setup(false);
        commands::skill_update(&world.state, "shared").unwrap();
        assert_eq!(world.both()[1], Some(current()));
    }
}

mod given_copies_in_other_folders_agents_read {
    use super::*;

    /// Antigravity's own folder holds an older copy, Codex's a current one,
    /// and the repository of the workspace `shop` someone else's file in a
    /// folder Claude Code and Grok Build read.
    fn setup() -> (World, TempDir, PathBuf) {
        let world = World::new();
        write(&skill_in(&world.home.path().join(".gemini/config")), OLD);
        write(&skill_in(&world.home.path().join(".codex")), &current());
        let repository = tempfile::tempdir().unwrap();
        let root = repository.path().canonicalize().unwrap().join("shop");
        write(&skill_in(&root.join(".claude")), FOREIGN);
        Store::open(world.data.path())
            .unwrap()
            .write(|tx| {
                workspace::init(
                    tx,
                    &Locator::Repository(root.clone()),
                    None,
                    &InitSource::Baseline,
                )
            })
            .unwrap();
        (world, repository, root)
    }

    #[test]
    fn when_settings_reads_the_versions_then_each_that_isnt_current_is_listed_with_its_readers() {
        let (world, _repository, root) = setup();
        assert_eq!(
            world.versions()["other_copies"],
            json!([
                {
                    "path": skill_in(&world.home.path().join(".gemini").join("config")),
                    "readers": ["antigravity"],
                    "workspace": null,
                    "copy": "outdated",
                    "version": "0.0.1"
                },
                {
                    "path": skill_in(&root.join(".claude")),
                    "readers": ["claude-code", "grok-build"],
                    "workspace": "shop",
                    "copy": "foreign",
                    "version": null
                }
            ])
        );
    }

    #[test]
    fn when_the_shared_copy_is_installed_and_removed_then_they_are_left_as_they_were() {
        let (world, _repository, root) = setup();
        commands::skill_install(&world.state, "shared").unwrap();
        commands::skill_remove(&world.state, "shared").unwrap();
        assert_eq!(
            [
                skill_in(&world.home.path().join(".gemini/config")),
                skill_in(&root.join(".claude"))
            ]
            .map(|path| std::fs::read_to_string(path).unwrap()),
            [OLD, FOREIGN]
        );
    }
}

mod given_task_app_dev_without_a_data_folder {
    use super::*;

    /// The message the task stops with, from the Taskfile itself.
    fn message() -> &'static str {
        include_str!("../../../../Taskfile.yml")
            .lines()
            .find(|line| line.contains("msg: 'task app:dev needs"))
            .unwrap()
    }

    #[test]
    fn when_it_stops_then_it_names_the_steps_that_start_the_app() {
        assert!(message().contains(RUN_STEPS), "{}", message());
    }

    #[test]
    fn when_it_stops_then_it_gives_no_command_that_leaves_the_home_out() {
        assert!(!message().contains("mktemp"), "{}", message());
    }
}
