mod support;

use orcnotes_core::ErrorCode;
use orcnotes_core::detect::{Locator, canonical, locate, main_worktree_root};
use support::git::{git, init_repository};

mod given_a_repository_with_a_linked_worktree {
    use super::*;

    fn setup() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("main");
        init_repository(&main);
        git(
            &main,
            &["worktree", "add", "-q", "../linked", "-b", "linked"],
        );
        std::fs::create_dir_all(main.join("nested/deeper")).unwrap();
        dir
    }

    mod when_detected_from_each_worktree {
        use super::*;

        fn act() -> (tempfile::TempDir, Vec<Option<std::path::PathBuf>>) {
            let dir = setup();
            let roots = ["main", "linked", "main/nested/deeper"]
                .iter()
                .map(|path| main_worktree_root(&dir.path().join(path)).unwrap())
                .collect();
            (dir, roots)
        }

        #[test]
        fn then_the_linked_worktree_resolves_to_the_main_worktree() {
            let (dir, roots) = act();
            let main = canonical(&dir.path().join("main")).unwrap();
            assert_eq!(roots[1], Some(main));
        }

        #[test]
        fn then_a_nested_folder_resolves_to_the_main_worktree() {
            let (dir, roots) = act();
            let main = canonical(&dir.path().join("main")).unwrap();
            assert_eq!(roots[2], Some(main));
        }
    }
}

mod given_a_folder_outside_any_repository {
    use super::*;

    #[test]
    fn when_located_without_a_workspace_name_then_it_is_refused_naming_both_remedies() {
        let dir = tempfile::tempdir().unwrap();

        let error = locate(dir.path(), None).unwrap_err();

        assert_eq!(error.code, ErrorCode::NotInWorkspace);
        assert!(error.message.contains("--workspace") && error.message.contains("orcnotes init"));
    }

    #[test]
    fn when_located_with_a_workspace_name_then_that_name_is_used() {
        let dir = tempfile::tempdir().unwrap();

        let locator = locate(dir.path(), Some("notes")).unwrap();

        assert_eq!(locator, Locator::Named("notes".to_owned()));
    }
}

mod given_a_separate_git_dir_repository_with_a_linked_worktree {
    use super::*;

    fn setup() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        git(
            dir.path(),
            &["init", "-q", "--separate-git-dir", "store.git", "main"],
        );
        let main = dir.path().join("main");
        git(&main, &["commit", "-q", "--allow-empty", "-m", "start"]);
        git(
            &main,
            &["worktree", "add", "-q", "../linked", "-b", "linked"],
        );
        dir
    }

    #[test]
    fn when_detected_from_each_worktree_then_both_resolve_to_one_key() {
        let dir = setup();

        let from_main = main_worktree_root(&dir.path().join("main")).unwrap();
        let from_linked = main_worktree_root(&dir.path().join("linked")).unwrap();

        assert_eq!(from_main, from_linked);
    }
}

mod given_a_folder_whose_git_file_points_nowhere {
    use super::*;

    fn setup() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(".git"), "gitdir: ../missing/.git\n").unwrap();
        dir
    }

    #[test]
    fn when_located_then_it_is_refused_as_an_invalid_git_layout() {
        let dir = setup();

        let error = locate(dir.path(), None).unwrap_err();

        assert_eq!(error.code, ErrorCode::GitLayoutInvalid);
    }

    #[test]
    fn when_located_with_a_workspace_name_then_it_is_refused_as_an_invalid_git_layout() {
        let dir = setup();

        let error = locate(dir.path(), Some("notes")).unwrap_err();

        assert_eq!(error.code, ErrorCode::GitLayoutInvalid);
    }
}

#[test]
fn given_a_git_file_with_no_gitdir_line_when_located_then_it_is_refused_as_an_invalid_git_layout() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(".git"), "not a pointer\n").unwrap();

    let error = locate(dir.path(), None).unwrap_err();

    assert_eq!(error.code, ErrorCode::GitLayoutInvalid);
}

#[cfg(unix)]
mod given_a_folder_whose_git_is_a_symlink_that_doesnt_resolve {
    use super::*;

    /// A folder `inner` inside the repository `outer`, whose `.git` links to
    /// a folder that doesn't exist.
    fn setup() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let outer = dir.path().join("outer");
        let inner = outer.join("inner");
        std::fs::create_dir_all(outer.join(".git")).unwrap();
        std::fs::create_dir_all(&inner).unwrap();
        std::os::unix::fs::symlink(dir.path().join("missing"), inner.join(".git")).unwrap();
        (dir, inner)
    }

    #[test]
    fn when_located_then_it_is_refused_as_an_invalid_git_layout() {
        let (_dir, inner) = setup();

        let error = locate(&inner, None).unwrap_err();

        assert_eq!(error.code, ErrorCode::GitLayoutInvalid);
    }

    #[test]
    fn when_located_with_a_workspace_name_then_it_is_refused_as_an_invalid_git_layout() {
        let (_dir, inner) = setup();

        let error = locate(&inner, Some("notes")).unwrap_err();

        assert_eq!(error.code, ErrorCode::GitLayoutInvalid);
    }
}

mod given_a_linked_worktree_whose_git_folder_was_removed {
    use super::*;

    #[test]
    fn when_located_from_it_then_it_is_refused_as_an_invalid_git_layout() {
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("main");
        init_repository(&main);
        git(
            &main,
            &["worktree", "add", "-q", "../linked", "-b", "linked"],
        );
        std::fs::remove_dir_all(main.join(".git/worktrees/linked")).unwrap();

        let error = locate(&dir.path().join("linked"), None).unwrap_err();

        assert_eq!(error.code, ErrorCode::GitLayoutInvalid);
    }
}

mod given_a_repository {
    use super::*;

    #[test]
    fn when_located_with_a_workspace_name_then_the_name_must_match_the_repositorys_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("main");
        init_repository(&main);

        let locator = locate(&main, Some("notes")).unwrap();

        assert_eq!(
            locator,
            Locator::RepositoryNamed {
                root: canonical(&main).unwrap(),
                name: "notes".to_owned()
            }
        );
    }
}

// Windows names one folder in several ways: `canonicalize` adds `\\?\`, Git
// writes forward slashes, and a drive letter comes in either case. The root is
// a workspace's stored identity, so each must give the same plain path.
#[cfg(windows)]
mod given_a_windows_repository_with_a_linked_worktree {
    use super::*;
    use std::path::{Path, PathBuf};

    fn setup() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("main");
        init_repository(&main);
        git(
            &main,
            &["worktree", "add", "-q", "../linked", "-b", "linked"],
        );
        std::fs::create_dir_all(main.join("nested/deeper")).unwrap();
        std::fs::create_dir_all(dir.path().join("linked/nested")).unwrap();
        dir
    }

    /// The main worktree's path as Explorer writes it.
    fn plain_main(dir: &tempfile::TempDir) -> PathBuf {
        let canonical = dir.path().join("main").canonicalize().unwrap();
        let text = canonical.to_str().unwrap();
        PathBuf::from(text.strip_prefix(r"\\?\").unwrap())
    }

    /// The root found from `path` in `dir`, spelled by `spell`.
    fn root(dir: &tempfile::TempDir, path: &str, spell: fn(&str) -> String) -> PathBuf {
        let start = spell(dir.path().join(path).to_str().unwrap());
        main_worktree_root(Path::new(&start)).unwrap().unwrap()
    }

    fn with_drive(path: &str, case: fn(&char) -> char) -> String {
        let drive = path.chars().next().unwrap();
        format!("{}{}", case(&drive), &path[1..])
    }

    const PLACES: [&str; 4] = ["main", r"main\nested\deeper", "linked", r"linked\nested"];

    fn roots(dir: &tempfile::TempDir, spell: fn(&str) -> String) -> Vec<PathBuf> {
        PLACES.iter().map(|place| root(dir, place, spell)).collect()
    }

    #[test]
    fn when_detected_from_every_folder_then_the_root_is_the_plain_path() {
        let dir = setup();
        let main = plain_main(&dir);
        assert_eq!(roots(&dir, str::to_owned), vec![main; PLACES.len()]);
    }

    #[test]
    fn when_the_drive_letter_is_lower_case_then_the_root_is_the_same() {
        let dir = setup();
        let lower = roots(&dir, |path| with_drive(path, char::to_ascii_lowercase));
        assert_eq!(lower, vec![plain_main(&dir); PLACES.len()]);
    }

    #[test]
    fn when_the_drive_letter_is_upper_case_then_the_root_is_the_same() {
        let dir = setup();
        let upper = roots(&dir, |path| with_drive(path, char::to_ascii_uppercase));
        assert_eq!(upper, vec![plain_main(&dir); PLACES.len()]);
    }

    #[test]
    fn when_the_path_is_the_extended_form_then_the_root_is_the_same() {
        let dir = setup();
        let extended = roots(&dir, |path| format!(r"\\?\{path}"));
        assert_eq!(extended, vec![plain_main(&dir); PLACES.len()]);
    }

    #[test]
    fn when_the_path_is_git_s_own_output_then_the_root_is_the_same() {
        let dir = setup();
        let found: Vec<(bool, PathBuf)> = PLACES
            .iter()
            .map(|place| {
                let output = std::process::Command::new("git")
                    .args(["rev-parse", "--show-toplevel"])
                    .current_dir(dir.path().join(place))
                    .output()
                    .unwrap();
                let text = String::from_utf8(output.stdout).unwrap();
                let path = text.trim();
                let root = main_worktree_root(Path::new(path)).unwrap().unwrap();
                (path.contains('/') && !path.contains('\\'), root)
            })
            .collect();
        assert_eq!(found, vec![(true, plain_main(&dir)); PLACES.len()]);
    }

    #[test]
    fn when_a_folder_is_made_canonical_then_it_has_no_extended_prefix() {
        let dir = setup();
        assert_eq!(
            canonical(&dir.path().join("main")).unwrap(),
            plain_main(&dir)
        );
    }

    // A deep folder's own path is too long to write without `\\?\`; its
    // repository's root isn't.
    #[test]
    fn when_detected_from_a_folder_past_260_characters_then_the_root_is_the_same() {
        let dir = setup();
        let deep =
            plain_main(&dir).join(["a".repeat(100), "b".repeat(100), "c".repeat(100)].join(r"\"));
        let extended = PathBuf::from(format!(r"\\?\{}", deep.display()));
        std::fs::create_dir_all(&extended).unwrap();
        assert_eq!(
            main_worktree_root(&extended).unwrap(),
            Some(plain_main(&dir))
        );
    }
}
