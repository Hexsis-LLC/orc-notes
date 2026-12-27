use orcnotes_core::ErrorCode;
use orcnotes_core::skill::{self, CLI_VERSION, CONTENT_HASH, Copy, Refresh};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

/// Where the skill would be in a temporary Claude Code folder.
fn skill_path() -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("skills").join("orcnotes").join("SKILL.md");
    (dir, path)
}

fn copy_at(version: &str) -> String {
    format!("old text\n<!-- orcnotes-skill-version: {version} content: 0000000000000000 -->\n")
}

mod given_no_copy {
    use super::*;

    mod when_the_skill_is_installed {
        use super::*;

        fn act() -> (TempDir, PathBuf) {
            let (dir, path) = skill_path();
            skill::install(&claude(&path)).unwrap();
            (dir, path)
        }

        #[test]
        fn then_the_copy_is_this_versions_with_its_marker() {
            let (_dir, path) = act();
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(text.ends_with(&format!(
                "<!-- orcnotes-skill-version: {CLI_VERSION} content: {CONTENT_HASH} -->\n"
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
            assert_eq!(
                skill::remove(&claude(&path)).unwrap_err().code,
                ErrorCode::NoChange
            );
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

            skill::install(&claude(&path)).unwrap();

            assert_eq!(Copy::read(&path), Copy::Current);
        }
    }
}

mod given_a_newer_copy {
    use super::*;

    mod when_the_skill_is_installed {
        use super::*;

        fn act() -> (TempDir, PathBuf, orcnotes_core::Error) {
            let (dir, path) = skill_path();
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, copy_at("999.0.0")).unwrap();
            let error = skill::install(&claude(&path)).unwrap_err();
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

mod given_a_file_without_the_marker {
    use super::*;

    /// What someone else's copy holds, such as one from `npx skills add`.
    const FOREIGN: &str = "---\nname: orcnotes\n---\nSomeone else's.\n";

    fn setup() -> (TempDir, PathBuf) {
        let (dir, path) = skill_path();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, FOREIGN).unwrap();
        (dir, path)
    }

    #[test]
    fn then_it_reads_as_foreign() {
        let (_dir, path) = setup();
        assert_eq!(Copy::read(&path), Copy::Foreign);
    }

    #[test]
    fn when_the_skill_is_refreshed_then_the_file_is_left_as_it_was() {
        let (_dir, path) = setup();
        let refresh = skill::refresh_at(&claude(&path));
        assert!(matches!(refresh, Refresh::Nothing), "{refresh:?}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), FOREIGN);
    }

    mod when_the_skill_is_installed {
        use super::*;

        fn act() -> (TempDir, PathBuf, orcnotes_core::Error) {
            let (dir, path) = setup();
            let error = skill::install(&claude(&path)).unwrap_err();
            (dir, path, error)
        }

        #[test]
        fn then_it_is_refused_as_a_foreign_copy_naming_the_file() {
            let (_dir, path, error) = act();
            assert_eq!(
                (error.code, error.details),
                (
                    ErrorCode::SkillForeignCopy,
                    Some(serde_json::json!({ "path": path }))
                )
            );
        }

        #[test]
        fn then_the_file_is_left_as_it_was() {
            let (_dir, path, _) = act();
            assert_eq!(std::fs::read_to_string(path).unwrap(), FOREIGN);
        }
    }

    mod when_the_skill_is_removed {
        use super::*;

        fn act() -> (TempDir, PathBuf, orcnotes_core::Error) {
            let (dir, path) = setup();
            let error = skill::remove(&claude(&path)).unwrap_err();
            (dir, path, error)
        }

        #[test]
        fn then_it_is_refused_as_a_foreign_copy() {
            let (_dir, _, error) = act();
            assert_eq!(error.code, ErrorCode::SkillForeignCopy);
        }

        #[test]
        fn then_the_file_is_left_as_it_was() {
            let (_dir, path, _) = act();
            assert_eq!(std::fs::read_to_string(path).unwrap(), FOREIGN);
        }
    }
}

mod given_a_folder_where_the_file_should_be {
    use super::*;

    #[test]
    fn when_the_skill_is_installed_then_it_is_refused_as_unreadable() {
        let (_dir, path) = skill_path();
        std::fs::create_dir_all(&path).unwrap();
        let error = skill::install(&claude(&path)).unwrap_err();
        assert!(error.message.contains("can't read"), "{}", error.message);
    }
}

mod given_an_installed_copy {
    use super::*;

    mod when_the_skill_is_removed {
        use super::*;

        #[test]
        fn then_the_file_and_its_folder_are_gone() {
            let (_dir, path) = skill_path();
            skill::install(&claude(&path)).unwrap();

            skill::remove(&claude(&path)).unwrap();

            assert!(!path.parent().unwrap().exists());
        }
    }
}

mod given_a_skill_folder_that_is_a_symbolic_link {
    use super::*;

    mod when_the_skill_is_removed {
        use super::*;

        fn act() -> (TempDir, PathBuf, orcnotes_core::Error) {
            let (dir, path) = skill_path();
            let target = dir.path().join("checkout");
            std::fs::create_dir_all(&target).unwrap();
            std::fs::write(target.join("SKILL.md"), "kept").unwrap();
            std::fs::create_dir_all(path.parent().unwrap().parent().unwrap()).unwrap();
            link_folder(&target, path.parent().unwrap());
            let error = skill::remove(&claude(&path)).unwrap_err();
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
            link_folder(&target, path.parent().unwrap());

            assert_eq!(
                skill::install(&claude(&path)).unwrap_err().code,
                ErrorCode::Io
            );
        }
    }
}

mod given_a_skills_folder_that_is_a_symbolic_link {
    use super::*;

    /// `<config>/skills` links to a folder elsewhere, such as a dotfiles
    /// repository, which holds a copy of the skill.
    fn linked() -> (TempDir, PathBuf, PathBuf) {
        let (dir, path) = skill_path();
        let target = dir.path().join("dotfiles");
        std::fs::create_dir_all(target.join("orcnotes")).unwrap();
        std::fs::write(target.join("orcnotes").join("SKILL.md"), "kept").unwrap();
        link_folder(&target, path.parent().unwrap().parent().unwrap());
        (dir, path, target)
    }

    mod when_the_skill_is_removed {
        use super::*;

        #[test]
        fn then_it_is_refused_and_the_linked_copy_is_kept() {
            let (_dir, path, target) = linked();
            let error = skill::remove(&claude(&path)).unwrap_err();
            assert_eq!(
                (
                    error.code,
                    std::fs::read_to_string(target.join("orcnotes").join("SKILL.md")).unwrap()
                ),
                (ErrorCode::Io, "kept".to_owned())
            );
        }
    }

    mod when_the_skill_is_installed {
        use super::*;

        #[test]
        fn then_it_is_refused_and_the_linked_copy_is_kept() {
            let (_dir, path, target) = linked();
            let error = skill::install(&claude(&path)).unwrap_err();
            assert_eq!(
                (
                    error.code,
                    std::fs::read_to_string(target.join("orcnotes").join("SKILL.md")).unwrap()
                ),
                (ErrorCode::Io, "kept".to_owned())
            );
        }
    }
}

mod given_a_linked_skill_folder_inside_a_linked_skills_folder {
    use super::*;

    // Removing the inner link would change the folder the outer one leads to,
    // and install would still be refused over the outer one.
    #[test]
    fn when_its_foreign_file_is_refused_then_the_outer_link_is_named() {
        let (dir, path) = skill_path();
        let dotfiles = dir.path().join("dotfiles");
        let target = dir.path().join("shared");
        std::fs::create_dir_all(&dotfiles).unwrap();
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("SKILL.md"), "Someone else's.").unwrap();
        link_folder(&target, &dotfiles.join("orcnotes"));
        let skills = path.parent().unwrap().parent().unwrap();
        std::fs::create_dir_all(skills.parent().unwrap()).unwrap();
        link_folder(&dotfiles, skills);

        let error = skill::foreign(&[&claude(&path)], "");

        assert_eq!(
            error.details,
            Some(serde_json::json!({ "path": path, "link": skills }))
        );
    }
}

mod given_many_installs_at_once {
    use super::*;

    /// Installs the skill from 8 threads, 10 times each.
    fn act() -> (TempDir, PathBuf, Vec<orcnotes_core::Result<()>>) {
        let (dir, path) = skill_path();
        let results = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..8)
                .map(|_| {
                    let path = &path;
                    scope.spawn(move || {
                        (0..10)
                            .map(|_| skill::install(&claude(path)))
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            handles
                .into_iter()
                .flat_map(|handle| handle.join().unwrap())
                .collect()
        });
        (dir, path, results)
    }

    #[test]
    fn then_every_install_succeeds_and_the_copy_is_current() {
        let (_dir, path, results) = act();
        assert_eq!(
            (results.iter().all(Result::is_ok), Copy::read(&path)),
            (true, Copy::Current)
        );
    }

    #[test]
    fn then_no_temporary_file_is_left_beside_it() {
        let (_dir, path, _) = act();
        let names: Vec<String> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|item| item.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["SKILL.md".to_owned()]);
    }
}

/// Claude Code's copy at `path`.
fn claude(path: &Path) -> skill::Place {
    skill::Place::new(skill::folders::SkillFolder::Claude, path.to_owned())
}

/// Makes `link` lead to the folder `target`: a symbolic link, or on Windows a
/// junction, which any account may make.
fn link_folder(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    {
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
    }
}
