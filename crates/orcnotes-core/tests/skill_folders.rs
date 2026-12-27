//! Where each managed harness loads skills (harness-agent-skills FR-001 to
//! FR-004), over made-up variables: nothing here reads this machine's.

use orcnotes_core::skill::folders::{
    MANAGED, PROJECT_FOLDERS, SkillFolder, Variables, copy_in, other_folders,
};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

mod given_home_and_a_user_profile_that_differ {
    use super::*;

    fn setup(windows: bool) -> Variables {
        Variables {
            windows,
            home: dir("/home/ada"),
            user_profile: dir("/profiles/ada"),
            ..Variables::default()
        }
    }

    #[test]
    fn when_windows_looks_for_claude_codes_folder_then_it_is_in_the_user_profile() {
        assert_eq!(
            SkillFolder::Claude.path(&setup(true)).unwrap(),
            Path::new("/profiles/ada/.claude/skills")
        );
    }

    #[test]
    fn when_windows_looks_for_the_shared_folder_then_it_is_in_the_user_profile() {
        assert_eq!(
            SkillFolder::Shared.path(&setup(true)).unwrap(),
            Path::new("/profiles/ada/.agents/skills")
        );
    }

    #[test]
    fn when_another_system_looks_for_claude_codes_folder_then_it_is_in_home() {
        assert_eq!(
            SkillFolder::Claude.path(&setup(false)).unwrap(),
            Path::new("/home/ada/.claude/skills")
        );
    }

    #[test]
    fn when_another_system_looks_for_the_shared_folder_then_it_is_in_home() {
        assert_eq!(
            SkillFolder::Shared.path(&setup(false)).unwrap(),
            Path::new("/home/ada/.agents/skills")
        );
    }
}

mod given_home_and_no_user_profile {
    use super::*;

    #[test]
    fn when_windows_has_none_then_home_stands_in() {
        let variables = Variables {
            windows: true,
            ..at_home()
        };
        assert_eq!(
            variables.home_folder().as_deref(),
            Some(Path::new("/home/ada"))
        );
    }

    #[test]
    fn when_windows_has_an_empty_one_then_home_stands_in() {
        let variables = Variables {
            windows: true,
            user_profile: dir(""),
            ..at_home()
        };
        assert_eq!(
            variables.home_folder().as_deref(),
            Some(Path::new("/home/ada"))
        );
    }
}

mod given_a_user_profile_and_no_home {
    use super::*;

    #[test]
    fn when_another_system_looks_for_the_shared_folder_then_it_is_refused_naming_home() {
        let variables = Variables {
            user_profile: dir("/profiles/ada"),
            ..Variables::default()
        };
        let error = SkillFolder::Shared.path(&variables).unwrap_err();
        assert!(error.message.contains("set HOME"), "{}", error.message);
    }
}

mod given_claude_config_dir {
    use super::*;

    fn setup() -> Variables {
        Variables {
            claude_config_dir: dir("/elsewhere/claude"),
            ..at_home()
        }
    }

    #[test]
    fn then_it_moves_claude_codes_folder() {
        assert_eq!(
            SkillFolder::Claude.path(&setup()).unwrap(),
            Path::new("/elsewhere/claude/skills")
        );
    }

    #[test]
    fn then_the_shared_folder_stays_in_home() {
        assert_eq!(
            SkillFolder::Shared.path(&setup()).unwrap(),
            Path::new("/home/ada/.agents/skills")
        );
    }

    #[test]
    fn when_it_is_empty_then_claude_codes_folder_is_in_home() {
        let variables = Variables {
            claude_config_dir: dir(""),
            ..at_home()
        };
        assert_eq!(
            SkillFolder::Claude.path(&variables).unwrap(),
            Path::new("/home/ada/.claude/skills")
        );
    }
}

mod given_the_managed_harnesses {
    use super::*;

    #[test]
    fn then_claude_codes_folder_serves_claude_code_alone() {
        assert_eq!(SkillFolder::Claude.serves(), ["claude-code"]);
    }

    #[test]
    fn then_the_shared_folder_serves_codex_antigravity_and_grok_build() {
        assert_eq!(
            SkillFolder::Shared.serves(),
            ["codex", "antigravity", "grok-build"]
        );
    }

    #[test]
    fn then_a_folder_serves_each_of_them() {
        let unserved: Vec<&str> = MANAGED
            .into_iter()
            .filter(|harness| SkillFolder::serving(harness).is_none())
            .collect();
        assert!(unserved.is_empty(), "{unserved:?}");
    }

    #[test]
    fn then_no_folder_serves_t3_code() {
        assert_eq!(SkillFolder::serving("t3-code"), None);
    }

    #[test]
    fn then_the_copy_is_the_orcnotes_skills_file() {
        assert_eq!(
            copy_in(Path::new("skills")),
            Path::new("skills/orcnotes/SKILL.md")
        );
    }
}

// The table is what the vendors' pages say, so a change to it needs a look
// at the research note: each harness's folders are pinned whole.
mod given_the_other_folders_each_harness_reads {
    use super::*;

    #[test]
    fn then_codex_reads_its_old_folder() {
        assert_eq!(read_by("codex", &at_home()), ["/home/ada/.codex/skills"]);
    }

    #[test]
    fn then_antigravity_reads_four_gemini_folders() {
        assert_eq!(
            read_by("antigravity", &at_home()),
            [
                "/home/ada/.gemini/config/skills",
                "/home/ada/.gemini/antigravity-cli/skills",
                "/home/ada/.gemini/skills",
                "/home/ada/.gemini/antigravity/skills",
            ]
        );
    }

    #[test]
    fn then_grok_build_reads_codexs_its_own_and_cursors() {
        assert_eq!(
            read_by("grok-build", &at_home()),
            [
                "/home/ada/.codex/skills",
                "/home/ada/.grok/skills",
                "/home/ada/.cursor/skills",
            ]
        );
    }

    #[test]
    fn when_codex_home_is_set_then_codexs_folder_moves() {
        let variables = Variables {
            codex_home: dir("/elsewhere/codex"),
            ..at_home()
        };
        assert_eq!(read_by("codex", &variables), ["/elsewhere/codex/skills"]);
    }

    #[test]
    fn when_grok_home_is_set_then_grok_builds_folder_moves() {
        let variables = Variables {
            grok_home: dir("/elsewhere/grok"),
            ..at_home()
        };
        assert!(
            read_by("grok-build", &variables).contains(&"/elsewhere/grok/skills".to_owned()),
            "{:?}",
            read_by("grok-build", &variables)
        );
    }

    #[test]
    fn when_codex_home_is_the_shared_folders_then_it_isnt_listed_again() {
        let variables = Variables {
            codex_home: dir("/home/ada/.agents"),
            ..at_home()
        };
        assert!(read_by("codex", &variables).is_empty());
    }

    #[test]
    fn when_there_is_no_home_then_only_the_folders_variables_name_are_listed() {
        let variables = Variables {
            codex_home: dir("/elsewhere/codex"),
            ..Variables::default()
        };
        let paths: Vec<PathBuf> = other_folders(&variables)
            .into_iter()
            .map(|folder| folder.path)
            .collect();
        assert_eq!(paths, [Path::new("/elsewhere/codex/skills")]);
    }
}

mod given_the_folders_each_harness_reads_in_a_repository {
    use super::*;

    fn project(harness: &str) -> Vec<&'static str> {
        PROJECT_FOLDERS
            .iter()
            .filter(|(_, readers)| readers.contains(&harness))
            .map(|(folder, _)| *folder)
            .collect()
    }

    #[test]
    fn then_claude_code_reads_its_own() {
        assert_eq!(project("claude-code"), [".claude/skills"]);
    }

    #[test]
    fn then_codex_reads_the_shared_one_and_its_own() {
        assert_eq!(project("codex"), [".agents/skills", ".codex/skills"]);
    }

    #[test]
    fn then_antigravity_reads_the_shared_one_and_its_older_name() {
        assert_eq!(project("antigravity"), [".agents/skills", ".agent/skills"]);
    }

    #[test]
    fn then_grok_build_reads_every_one_but_antigravitys() {
        assert_eq!(
            project("grok-build"),
            [
                ".claude/skills",
                ".agents/skills",
                ".codex/skills",
                ".grok/skills",
                ".cursor/skills",
            ]
        );
    }
}

fn dir(path: &str) -> Option<OsString> {
    Some(OsString::from(path))
}

fn at_home() -> Variables {
    Variables {
        home: dir("/home/ada"),
        ..Variables::default()
    }
}

/// The other folders `harness` reads, with `/` between their parts on every
/// system.
fn read_by(harness: &str, variables: &Variables) -> Vec<String> {
    other_folders(variables)
        .into_iter()
        .filter(|folder| folder.readers.contains(&harness))
        .map(|folder| folder.path.display().to_string().replace('\\', "/"))
        .collect()
}
