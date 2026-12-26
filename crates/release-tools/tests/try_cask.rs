//! scripts/release/try-cask.sh installs a dry run's cask from a throwaway
//! tap into a temporary app folder, never /Applications, refuses when Orc
//! Notes is already installed, and always uninstalls, untrusts, and untaps
//! (release-homebrew FR-006, NFR-005). A stand-in `brew` answers; nothing
//! touches the real Homebrew.
//!
//! Not on Windows, which has no Homebrew. Also, Git Bash's `kill` counts
//! processes its own way there, so the ID Windows gives for the script could be
//! that of another program the person runs in Git Bash.
#![cfg(not(windows))]

mod support;

use support::{Run, Sandbox, run, script};

/// A sandbox with a dry run's release in `out/` and nothing installed.
fn dry_run() -> Sandbox {
    let sandbox = Sandbox::new();
    sandbox.answer(
        "out/orc-notes.rb",
        "cask \"orc-notes\" do\n  version \"0.3.0\"\n  url \"https://example.com/a.tar.gz\"\nend\n",
    );
    sandbox.answer("out/Orc.Notes_0.3.0_universal.app.tar.gz", "archive");
    std::fs::create_dir_all(sandbox.path().join("prefix/bin")).unwrap();
    sandbox
}

fn try_cask(sandbox: &Sandbox) -> Run {
    let out = sandbox.path().join("out");
    run(sandbox.command(&script("try-cask.sh"), &[out.to_str().unwrap()]))
}

fn called(sandbox: &Sandbox, start: &str) -> bool {
    sandbox.calls().lines().any(|line| line.starts_with(start))
}

#[test]
fn given_orc_notes_installed_through_homebrew_when_trying_then_it_refuses_before_installing() {
    let sandbox = dry_run();
    sandbox.answer("installed", "");
    let result = try_cask(&sandbox);
    assert!(
        !result.success && result.stderr.contains("already installed"),
        "{}",
        result.stderr
    );
    assert!(!called(&sandbox, "brew install"));
}

#[test]
fn given_an_orcnotes_in_homebrews_bin_when_trying_then_it_refuses_naming_it() {
    let sandbox = dry_run();
    sandbox.answer("prefix/bin/orcnotes", "another orcnotes");
    let result = try_cask(&sandbox);
    let link = sandbox.path().join("prefix/bin/orcnotes");
    assert!(
        !result.success && result.stderr.contains(link.to_str().unwrap()),
        "{}",
        result.stderr
    );
    assert!(!called(&sandbox, "brew install"));
}

#[test]
fn given_the_throwaway_tap_left_from_before_when_trying_then_it_refuses_naming_the_untap() {
    let sandbox = dry_run();
    sandbox.answer("taps", "homebrew/core\norc-release/dry-run\n");
    let result = try_cask(&sandbox);
    assert!(
        !result.success && result.stderr.contains("`brew untap orc-release/dry-run`"),
        "{}",
        result.stderr
    );
    assert!(!called(&sandbox, "brew tap-new"));
}

mod given_an_install_that_fails {
    use super::*;

    fn act() -> (Sandbox, Run) {
        let sandbox = dry_run();
        sandbox.answer("install-fails", "");
        let result = try_cask(&sandbox);
        (sandbox, result)
    }

    #[test]
    fn when_trying_then_it_fails() {
        let (_, result) = act();
        assert!(!result.success);
    }

    #[test]
    fn when_trying_then_it_still_untaps_the_throwaway_tap() {
        let (sandbox, _) = act();
        assert!(called(&sandbox, "brew untap"), "{}", sandbox.calls());
    }

    #[test]
    fn when_trying_then_it_still_untrusts_the_cask() {
        let (sandbox, _) = act();
        assert!(called(&sandbox, "brew untrust"), "{}", sandbox.calls());
    }
}

mod given_a_dry_run_that_installs {
    use super::*;

    fn act() -> (Sandbox, Run) {
        let sandbox = dry_run();
        let result = try_cask(&sandbox);
        (sandbox, result)
    }

    #[test]
    fn then_it_succeeds() {
        let (_, result) = act();
        assert!(result.success, "{}\n{}", result.stdout, result.stderr);
    }

    #[test]
    fn then_it_installs_into_a_temporary_app_folder_never_applications() {
        let (sandbox, _) = act();
        let install = sandbox
            .calls()
            .lines()
            .find(|line| line.starts_with("brew install"))
            .unwrap_or_default()
            .to_owned();
        assert!(
            install.contains("--appdir=") && !install.contains("/Applications"),
            "{install}"
        );
    }

    // Running anything from the quarantined install puts macOS's block
    // message on the owner's screen.
    #[test]
    fn then_it_never_runs_the_installed_cli() {
        let (sandbox, _) = act();
        assert!(!sandbox.path().join("cli-home").exists());
    }

    #[test]
    fn then_nothing_is_left_in_homebrews_bin() {
        let (sandbox, _) = act();
        assert!(!sandbox.path().join("prefix/bin/orcnotes").exists());
    }

    // Uninstalling a cask otherwise removes the machine's unneeded formulae
    // too, which a dry run must never touch.
    #[test]
    fn then_its_uninstall_removes_nothing_else() {
        let (sandbox, _) = act();
        assert!(
            sandbox
                .calls()
                .contains("uninstall with HOMEBREW_NO_AUTOREMOVE=1"),
            "{}",
            sandbox.calls()
        );
    }

    // A download of a dry run's archive, which an unmarked build makes
    // harmless, still never stays behind.
    #[test]
    fn then_it_leaves_no_download_in_homebrews_cache() {
        let (sandbox, _) = act();
        assert!(
            !sandbox
                .path()
                .join("cache/orc-notes--0.3.0.tar.gz")
                .exists()
        );
    }

    // Homebrew's own cache is never written, not even for a moment.
    #[test]
    fn then_it_installs_with_a_cache_in_its_own_temporary_folder() {
        let (sandbox, _) = act();
        let calls = sandbox.calls();
        let value = |prefix: &str| {
            calls
                .lines()
                .find_map(|line| line.split_once(prefix).map(|(_, rest)| rest.to_owned()))
                .unwrap_or_default()
        };
        let cache = std::path::PathBuf::from(value("install with HOMEBREW_CACHE="));
        let appdir = std::path::PathBuf::from(value("--appdir=").split(' ').next().unwrap());
        // The run's temporary folder holds both the app folder and the cache.
        assert!(cache.is_absolute(), "{calls}");
        assert_eq!(cache.parent(), appdir.parent(), "{calls}");
    }

    #[test]
    fn then_it_untaps_the_throwaway_tap() {
        let (sandbox, _) = act();
        assert!(called(&sandbox, "brew untap"), "{}", sandbox.calls());
    }
}

mod given_an_uninstall_that_removes_another_formula {
    use super::*;

    fn act() -> (Sandbox, Run) {
        let sandbox = dry_run();
        sandbox.answer("formulae", "git\nicu4c@78\nlibgit2\n");
        sandbox.answer("uninstall-removes", "libgit2\n");
        let result = try_cask(&sandbox);
        (sandbox, result)
    }

    #[test]
    fn when_trying_then_it_fails_naming_the_formula() {
        let (_, result) = act();
        assert!(
            !result.success && result.stderr.contains("libgit2"),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_trying_then_it_names_no_formula_that_stayed() {
        let (_, result) = act();
        assert!(!result.stderr.contains("icu4c@78"), "{}", result.stderr);
    }
}

mod given_ctrl_c_during_the_install {
    use super::*;

    fn act() -> (Sandbox, std::process::ExitStatus) {
        let sandbox = dry_run();
        sandbox.answer("install-waits", "");
        let out = sandbox.path().join("out");
        let mut child = sandbox
            .command(&script("try-cask.sh"), &[out.to_str().unwrap()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        while !called(&sandbox, "brew install") {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let interrupted = std::process::Command::new("kill")
            .args(["-INT", &child.id().to_string()])
            .status()
            .unwrap();
        assert!(interrupted.success());
        let status = child.wait().unwrap();
        (sandbox, status)
    }

    #[test]
    fn then_it_stops_with_a_failure() {
        let (_, status) = act();
        assert!(!status.success());
    }

    #[test]
    fn then_it_still_uninstalls_untrusts_and_untaps() {
        let (sandbox, _) = act();
        assert!(
            called(&sandbox, "brew uninstall")
                && called(&sandbox, "brew untrust")
                && called(&sandbox, "brew untap"),
            "{}",
            sandbox.calls()
        );
    }
}

#[test]
fn given_no_archive_when_trying_then_it_refuses_saying_so() {
    let sandbox = dry_run();
    std::fs::remove_file(
        sandbox
            .path()
            .join("out/Orc.Notes_0.3.0_universal.app.tar.gz"),
    )
    .unwrap();
    let result = try_cask(&sandbox);
    assert!(
        !result.success && result.stderr.contains("no universal .app.tar.gz"),
        "{}",
        result.stderr
    );
}

// The cask installs a copy of the archive, so nothing Homebrew does can
// reach the dry run's own files.
#[test]
fn given_a_dry_run_when_installing_then_the_cask_points_at_a_copy_of_the_archive() {
    let sandbox = dry_run();
    try_cask(&sandbox);
    let cask = std::fs::read_to_string(
        sandbox
            .path()
            .join("repository/Library/Taps/orc-release/homebrew-dry-run/Casks/orc-notes.rb"),
    )
    .unwrap();
    let out = sandbox.path().join("out");
    assert!(
        cask.contains("url \"file://") && !cask.contains(out.to_str().unwrap()),
        "{cask}"
    );
}
