//! scripts/check-names.sh fails on a name from before the rename to Orc Notes
//! in a tracked file, except where its allowlist says why (rename track
//! FR-012). Each test runs it in a temporary Git repository.

use std::path::{Path, PathBuf};
use std::process::Command;

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/check-names.sh");

struct Repo {
    dir: tempfile::TempDir,
}

impl Repo {
    /// A repository with the script, an allowlist of `allow`, and nothing
    /// else.
    fn new(allow: &str) -> Repo {
        let repo = Repo {
            dir: tempfile::tempdir().unwrap(),
        };
        repo.git(&["init", "-q"]);
        repo.write("scripts/check-names.allow", allow);
        repo
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    fn git(&self, args: &[&str]) {
        let status = Command::new("git")
            .current_dir(self.path())
            .args(args)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }

    /// Writes `text` to `path` and tracks it.
    fn write(&self, path: &str, text: &str) {
        let full: PathBuf = self.path().join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(&full, text).unwrap();
        self.git(&["add", path]);
    }

    fn check(&self) -> (i32, String) {
        let output = Command::new("bash")
            .arg(SCRIPT)
            .arg(self.path())
            .output()
            .unwrap();
        (
            output.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stdout).into_owned(),
        )
    }
}

mod given_tracked_files_with_only_new_names {
    use super::*;

    #[test]
    fn when_checked_then_it_passes() {
        let repo = Repo::new("");
        repo.write(
            "README.md",
            "Run `orcnotes init` in the orc-notes repository.\n",
        );
        assert_eq!(repo.check().0, 0);
    }

    // A link to the register's rename entry holds "or-notes" inside a word.
    #[test]
    fn when_a_link_names_the_rename_entry_then_it_passes() {
        let repo = Repo::new("");
        repo.write(
            "README.md",
            "See [the decision](docs/product-decisions.md#rename-or-notes-to-orc-notes).\n",
        );
        assert_eq!(repo.check().0, 0);
    }
}

mod given_a_stray_old_name {
    use super::*;

    fn act() -> (i32, String) {
        let repo = Repo::new("");
        repo.write("docs/guide.md", "Then run `ornotes skills ack`.\n");
        repo.check()
    }

    #[test]
    fn when_checked_then_it_fails() {
        assert_eq!(act().0, 1);
    }

    #[test]
    fn when_checked_then_it_names_the_file_and_line() {
        assert!(act().1.contains("docs/guide.md:1:"));
    }
}

mod given_an_allowlisted_file {
    use super::*;

    #[test]
    fn when_checked_then_its_old_names_pass() {
        let repo = Repo::new("docs/history.md # a dated record\n");
        repo.write("docs/history.md", "OR Notes 0.2 shipped `ornotes`.\n");
        assert_eq!(repo.check().0, 0);
    }
}

mod given_a_line_rule {
    use super::*;

    const ALLOW: &str = "docs/skill.md :: before the rename # explains the rename\n";

    #[test]
    fn when_a_line_matches_it_then_that_line_passes() {
        let repo = Repo::new(ALLOW);
        repo.write(
            "docs/skill.md",
            "The CLI was `ornotes` before the rename.\n",
        );
        assert_eq!(repo.check().0, 0);
    }

    #[test]
    fn when_another_line_of_the_file_doesnt_match_then_it_fails() {
        let repo = Repo::new(ALLOW);
        repo.write(
            "docs/skill.md",
            "The CLI was `ornotes` before the rename.\nRun `ornotes init`.\n",
        );
        assert_eq!(repo.check().0, 1);
    }
}

mod given_an_allowlist_line_without_a_reason {
    use super::*;

    #[test]
    fn when_checked_then_it_is_refused() {
        let repo = Repo::new("docs/history.md\n");
        repo.write("docs/history.md", "OR Notes\n");
        assert_eq!(repo.check().0, 2);
    }
}
