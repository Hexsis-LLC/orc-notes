mod support;

use orcnotes_core::ErrorCode;
use orcnotes_core::detect::{Locator, locate, main_worktree_root};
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
            let main = dir.path().join("main").canonicalize().unwrap();
            assert_eq!(roots[1], Some(main));
        }

        #[test]
        fn then_a_nested_folder_resolves_to_the_main_worktree() {
            let (dir, roots) = act();
            let main = dir.path().join("main").canonicalize().unwrap();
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
                root: main.canonicalize().unwrap(),
                name: "notes".to_owned()
            }
        );
    }
}
