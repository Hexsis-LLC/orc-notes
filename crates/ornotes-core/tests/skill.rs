use ornotes_core::ErrorCode;
use ornotes_core::skill::{self, CLI_VERSION, CONTENT_HASH, Copy};
use std::path::PathBuf;
use tempfile::TempDir;

/// Where the skill would be in a temporary Claude Code folder.
fn skill_path() -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("skills").join("ornotes").join("SKILL.md");
    (dir, path)
}

fn copy_at(version: &str) -> String {
    format!("old text\n<!-- ornotes-skill-version: {version} content: 0000000000000000 -->\n")
}

mod given_no_copy {
    use super::*;

    mod when_the_skill_is_installed {
        use super::*;

        fn act() -> (TempDir, PathBuf) {
            let (dir, path) = skill_path();
            skill::install(&path).unwrap();
            (dir, path)
        }

        #[test]
        fn then_the_copy_is_this_versions_with_its_marker() {
            let (_dir, path) = act();
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(text.ends_with(&format!(
                "<!-- ornotes-skill-version: {CLI_VERSION} content: {CONTENT_HASH} -->\n"
            )));
        }

        #[test]
        fn then_it_reads_as_current() {
            let (_dir, path) = act();
            assert_eq!(Copy::read(&path), Copy::Current);
        }
    }

    mod when_the_skill_is_removed {
        use super::*;

        #[test]
        fn then_it_is_refused_as_no_change() {
            let (_dir, path) = skill_path();
            assert_eq!(skill::remove(&path).unwrap_err().code, ErrorCode::NoChange);
        }
    }
}

mod given_an_older_copy {
    use super::*;

    mod when_the_skill_is_installed {
        use super::*;

        #[test]
        fn then_it_is_replaced_by_the_current_one() {
            let (_dir, path) = skill_path();
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, copy_at("0.0.1")).unwrap();

            skill::install(&path).unwrap();

            assert_eq!(Copy::read(&path), Copy::Current);
        }
    }
}

mod given_a_newer_copy {
    use super::*;

    mod when_the_skill_is_installed {
        use super::*;

        fn act() -> (TempDir, PathBuf, ornotes_core::Error) {
            let (dir, path) = skill_path();
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, copy_at("999.0.0")).unwrap();
            let error = skill::install(&path).unwrap_err();
            (dir, path, error)
        }

        #[test]
        fn then_it_is_refused_as_newer_than_the_cli() {
            let (_dir, _, error) = act();
            assert_eq!(error.code, ErrorCode::SkillNewerThanCli);
        }

        #[test]
        fn then_the_newer_copy_is_kept() {
            let (_dir, path, _) = act();
            assert_eq!(std::fs::read_to_string(path).unwrap(), copy_at("999.0.0"));
        }
    }
}

mod given_an_installed_copy {
    use super::*;

    mod when_the_skill_is_removed {
        use super::*;

        #[test]
        fn then_the_file_and_its_folder_are_gone() {
            let (_dir, path) = skill_path();
            skill::install(&path).unwrap();

            skill::remove(&path).unwrap();

            assert!(!path.parent().unwrap().exists());
        }
    }
}

#[cfg(unix)]
mod given_a_skill_folder_that_is_a_symbolic_link {
    use super::*;

    mod when_the_skill_is_removed {
        use super::*;

        fn act() -> (TempDir, PathBuf, ornotes_core::Error) {
            let (dir, path) = skill_path();
            let target = dir.path().join("checkout");
            std::fs::create_dir_all(&target).unwrap();
            std::fs::write(target.join("SKILL.md"), "kept").unwrap();
            std::fs::create_dir_all(path.parent().unwrap().parent().unwrap()).unwrap();
            std::os::unix::fs::symlink(&target, path.parent().unwrap()).unwrap();
            let error = skill::remove(&path).unwrap_err();
            (dir, target, error)
        }

        #[test]
        fn then_it_is_refused() {
            let (_dir, _, error) = act();
            assert_eq!(error.code, ErrorCode::Io);
        }

        #[test]
        fn then_the_file_it_points_to_is_kept() {
            let (_dir, target, _) = act();
            assert_eq!(
                std::fs::read_to_string(target.join("SKILL.md")).unwrap(),
                "kept"
            );
        }
    }

    mod when_the_skill_is_installed {
        use super::*;

        #[test]
        fn then_it_is_refused() {
            let (dir, path) = skill_path();
            let target = dir.path().join("checkout");
            std::fs::create_dir_all(&target).unwrap();
            std::fs::create_dir_all(path.parent().unwrap().parent().unwrap()).unwrap();
            std::os::unix::fs::symlink(&target, path.parent().unwrap()).unwrap();

            assert_eq!(skill::install(&path).unwrap_err().code, ErrorCode::Io);
        }
    }
}
