//! scripts/release/require-clean-build.sh fails a job of the release workflow
//! whose build changed its checkout, since the scripts that attach the files
//! would refuse the build after an owner approved it.

mod support;

use support::{Run, Sandbox, git, run, script};

/// Runs the script in a repository that holds an untracked `stray` file, on a
/// build whose record says `clean`.
fn require(clean: bool) -> Run {
    let sandbox = Sandbox::new();
    let repo = sandbox.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "--quiet"]);
    sandbox.answer("repo/stray", "");
    sandbox.answer(
        "out/build-info",
        &format!("version=0.3.0\nclean={clean}\ndry_run=true\n"),
    );
    let out = sandbox.path().join("out");
    let mut command = sandbox.command(&script("require-clean-build.sh"), &[out.to_str().unwrap()]);
    command.current_dir(&repo);
    run(command)
}

#[test]
fn given_a_build_of_a_clean_tree_then_it_passes() {
    let result = require(true);
    assert!(result.success, "{}", result.stderr);
}

mod given_a_build_that_changed_its_tree {
    use super::*;

    #[test]
    fn then_it_fails() {
        assert!(!require(false).success);
    }

    #[test]
    fn then_it_prints_what_changed() {
        let result = require(false);
        assert!(result.stderr.contains("?? stray\n"), "{}", result.stderr);
    }
}
