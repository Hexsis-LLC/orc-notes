//! scripts/check-names.sh fails on a name from before the rename to Orc Notes
//! in a file Git tracks or would track, except where its allowlist says why
//! (rename track FR-012, `agent-paper-cuts` FR-041). Each test runs it in a
//! temporary Git repository.
//!
//! Not on Windows, where `Command::new("bash")` can start the `bash.exe` of
//! the Windows Subsystem for Linux, in System32, before Git Bash on `PATH`, as
//! it does on GitHub's runners. These tests then never reach the script. The
//! script itself is right there: with Git Bash's full path, every test passes.
#![cfg(not(windows))]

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
        self.write_untracked(path, text);
        self.git(&["add", path]);
    }

    /// Writes `contents` to `path` without telling Git.
    fn write_untracked(&self, path: &str, contents: impl AsRef<[u8]>) {
        let full: PathBuf = self.path().join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(&full, contents).unwrap();
    }

    fn check(&self) -> (i32, String) {
        self.check_with(&mut Command::new("bash"))
    }

    /// Runs the script with `bash`, a command that may have its own
    /// environment.
    fn check_with(&self, bash: &mut Command) -> (i32, String) {
        let output = bash.arg(SCRIPT).arg(self.path()).output().unwrap();
        (
            output.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stdout).into_owned(),
        )
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.path().join(path)).unwrap()
    }
}

// This checkout holds old names its own allowlist explains, so a run that
// read it, with a test's allowlist or none, would name its files.
mod given_a_repository_with_one_stray_old_name {
    use super::*;

    #[test]
    fn when_checked_then_it_names_only_that_repositorys_file() {
        let repo = Repo::new("");
        repo.write("docs/only-here.md", "Run `ornotes init`.\n");
        assert_eq!(repo.check().1, "docs/only-here.md:1:Run `ornotes init`.\n");
    }
}

// Git then puts colour codes around each path it lists.
mod given_a_git_that_always_colours_its_output {
    use super::*;

    fn checked(text: &str) -> i32 {
        let repo = Repo::new("");
        repo.git(&["config", "color.ui", "always"]);
        repo.write("src/lib.rs", text);
        repo.check().0
    }

    #[test]
    fn when_only_new_names_are_there_then_it_passes() {
        assert_eq!(checked("// Orc Notes core.\n"), 0);
    }

    #[test]
    fn when_an_old_name_wraps_then_it_fails() {
        assert_eq!(checked("// The OR\n// Notes core.\n"), 1);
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

    // Words that end in "or" before "notes" aren't the old name.
    #[test]
    fn when_a_word_ends_in_or_before_notes_then_it_passes() {
        let repo = Repo::new("");
        repo.write(
            "README.md",
            "Editor notes, for notes, and Major Notes are fine.\n",
        );
        assert_eq!(repo.check().0, 0);
    }
}

mod given_an_old_name_in_another_case_or_spelling {
    use super::*;

    // Review A: each of these passed a case-sensitive check.
    const SPELLINGS: [&str; 10] = [
        "Ornotes",
        "OrNotes",
        "ORNotes",
        "Or Notes",
        "or notes",
        "or_notes",
        "OR_NOTES",
        "OR-Notes",
        "dev-or-notes",
        "then_the_name_is_or_notes",
    ];

    #[test]
    fn when_checked_then_each_fails() {
        for spelling in SPELLINGS {
            let repo = Repo::new("");
            repo.write("docs/guide.md", &format!("Open {spelling} here.\n"));
            assert_eq!(repo.check().0, 1, "{spelling} passed");
        }
    }
}

// Three kinds of old name that got past a line-by-line, word-boundary check
// (review A, round 2).
mod given_an_old_name_in_camel_case {
    use super::*;

    #[test]
    fn when_checked_then_each_fails() {
        for name in [
            "fromOrNotes",
            "isOrNotesLink",
            "legacyORNotesScheme",
            "orNotes",
        ] {
            let repo = Repo::new("");
            repo.write("src/link.ts", &format!("const {name} = 1;\n"));
            assert_eq!(repo.check().0, 1, "{name} passed");
        }
    }

    #[test]
    fn when_a_word_ending_in_or_runs_into_notes_then_it_passes() {
        let repo = Repo::new("");
        repo.write("src/notes.ts", "const editorNotes = majorNotes;\n");
        assert_eq!(repo.check().0, 0);
    }
}

mod given_an_old_name_split_across_lines {
    use super::*;

    #[test]
    fn when_markup_wraps_it_then_it_fails() {
        let repo = Repo::new("");
        repo.write(
            "src/Notice.svelte",
            "<p>\n\tYour OR\n\tNotes data moved.\n</p>\n",
        );
        assert_eq!(repo.check().0, 1);
    }

    #[test]
    fn when_a_comment_wraps_it_then_it_fails() {
        let repo = Repo::new("");
        repo.write("src/lib.rs", "// The data from OR\n// Notes moves once.\n");
        assert_eq!(repo.check().0, 1);
    }

    #[test]
    fn when_a_line_rule_allows_the_joined_text_then_it_passes() {
        let repo = Repo::new("src/Notice.svelte :: Your OR Notes data # says the data moved\n");
        repo.write(
            "src/Notice.svelte",
            "<p>\n\tYour OR\n\tNotes data moved.\n</p>\n",
        );
        assert_eq!(repo.check().0, 0);
    }
}

// More ways a name gets split or joined (#51).
mod given_an_old_name_split_across_doc_comments_or_quotes {
    use super::*;

    #[test]
    fn when_rust_doc_comments_wrap_it_then_it_fails() {
        for text in [
            "/// Opens the database the OR\n/// Notes CLI wrote.\n",
            "//! The OR\n//! Notes core.\n",
        ] {
            let repo = Repo::new("");
            repo.write("src/lib.rs", text);
            assert_eq!(repo.check().0, 1, "{text:?} passed");
        }
    }

    #[test]
    fn when_a_markdown_quote_wraps_it_then_it_fails() {
        let repo = Repo::new("");
        repo.write("docs/adr.md", "> Amended: the OR\n> Notes app.\n");
        assert_eq!(repo.check().0, 1);
    }
}

mod given_an_old_name_joined_by_a_non_breaking_space {
    use super::*;

    #[test]
    fn when_written_as_an_html_entity_then_it_fails() {
        let repo = Repo::new("");
        repo.write("src/Notice.svelte", "<p>Your OR&nbsp;Notes data</p>\n");
        assert_eq!(repo.check().0, 1);
    }

    #[test]
    fn when_written_as_the_character_then_it_fails() {
        let repo = Repo::new("");
        repo.write("src/notice.ts", "const name = 'OR\u{a0}Notes';\n");
        assert_eq!(repo.check().0, 1);
    }

    #[test]
    fn when_camel_case_is_joined_by_one_then_it_fails() {
        let repo = Repo::new("");
        repo.write("src/notice.ts", "const fromOr\u{a0}Notes = 1;\n");
        assert_eq!(repo.check().0, 1);
    }
}

// Forms close to #51's that still got past (review 6108650818).
mod given_an_old_name_in_forms_close_to_those_already_caught {
    use super::*;

    fn fails(path: &str, text: &str) {
        let repo = Repo::new("");
        repo.write(path, text);
        assert_eq!(repo.check().0, 1, "{text:?} passed");
    }

    #[test]
    fn when_nested_markdown_quotes_wrap_it_then_it_fails() {
        fails("docs/adr.md", "> > the OR\n> > Notes app.\n");
    }

    #[test]
    fn when_an_nbsp_entity_comes_before_the_wrap_then_it_fails() {
        fails("src/Notice.svelte", "<p>the OR&nbsp;\nNotes app</p>\n");
    }

    #[test]
    fn when_a_non_breaking_space_comes_before_the_wrap_then_it_fails() {
        fails("src/notice.ts", "// the OR\u{a0}\n// Notes app\n");
    }

    #[test]
    fn when_joined_by_a_decimal_entity_then_it_fails() {
        fails("src/Notice.svelte", "<p>OR&#160;Notes</p>\n");
    }

    #[test]
    fn when_joined_by_a_hexadecimal_entity_then_it_fails() {
        fails("src/Notice.svelte", "<p>OR&#xa0;Notes</p>\n");
    }

    #[test]
    fn when_joined_by_a_four_digit_escape_then_it_fails() {
        fails("src/notice.ts", "const name = 'OR\\u00a0Notes';\n");
    }

    #[test]
    fn when_joined_by_a_braced_escape_then_it_fails() {
        fails("src/name.rs", "const NAME: &str = \"OR\\u{a0}Notes\";\n");
    }
}

mod given_an_old_name_in_a_file_path {
    use super::*;

    #[test]
    fn when_checked_then_it_fails() {
        let repo = Repo::new("");
        repo.write("crates/orcnotes/src/ornotes_helper.rs", "fn help() {}\n");
        assert_eq!(repo.check().0, 1);
    }

    #[test]
    fn when_the_allowlist_names_the_file_then_it_passes() {
        let repo = Repo::new("docs/rename-from-or-notes.md # the runbook\n");
        repo.write("docs/rename-from-or-notes.md", "Moving machines.\n");
        assert_eq!(repo.check().0, 0);
    }
}

// A new file used to escape until it was staged (#58).
mod given_an_untracked_file {
    use super::*;

    fn checked(path: &str, contents: &[u8]) -> (i32, String) {
        let repo = Repo::new("");
        repo.write_untracked(path, contents);
        repo.check()
    }

    #[test]
    fn when_it_holds_an_old_name_then_the_file_and_line_are_named() {
        let (code, stdout) = checked("docs/new.md", b"New.\nRun `ornotes init`.\n");
        assert_eq!(
            (code, stdout.as_str()),
            (1, "docs/new.md:2:Run `ornotes init`.\n")
        );
    }

    #[test]
    fn when_it_holds_an_old_name_in_camel_case_then_it_fails() {
        assert_eq!(checked("src/new.ts", b"const fromOrNotes = 1;\n").0, 1);
    }

    #[test]
    fn when_an_old_name_wraps_in_it_then_it_fails() {
        assert_eq!(checked("src/new.rs", b"// The OR\n// Notes core.\n").0, 1);
    }

    #[test]
    fn when_it_is_a_binary_file_with_an_old_name_then_it_fails() {
        assert_eq!(checked("icons/new.icns", b"\x00\x01OR Notes\x00\xff").0, 1);
    }

    #[test]
    fn when_its_path_holds_an_old_name_then_it_fails() {
        assert_eq!(checked("src/ornotes_new.rs", b"fn help() {}\n").0, 1);
    }

    #[test]
    fn when_it_holds_only_new_names_then_it_passes() {
        assert_eq!(checked("docs/new.md", b"Run `orcnotes init`.\n").0, 0);
    }

    #[test]
    fn when_the_allowlist_names_it_then_it_passes() {
        let repo = Repo::new("docs/new.md # a dated record\n");
        repo.write_untracked("docs/new.md", "Run `ornotes init`.\n");
        assert_eq!(repo.check().0, 0);
    }
}

// With `submodule.recurse`, `git grep` recurses into submodules by default,
// which it can't do for untracked files (review round 1 of #425, B-M3).
mod given_a_repository_whose_git_recurses_into_submodules {
    use super::*;

    #[test]
    fn when_an_old_name_wraps_in_an_untracked_file_then_it_fails() {
        let repo = Repo::new("");
        repo.git(&["config", "submodule.recurse", "true"]);
        repo.write_untracked("src/new.rs", "// The OR\n// Notes core.\n");
        assert_eq!(repo.check().0, 1);
    }
}

mod given_a_git_whose_search_fails {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// The script's exit code when each `git` given `argument` fails.
    fn code_without(argument: &str) -> i32 {
        let repo = Repo::new("");
        repo.write("README.md", "Run `orcnotes init`.\n");
        let bin = tempfile::tempdir().unwrap();
        let git = bin.path().join("git");
        let path = std::env::var("PATH").unwrap();
        let shim = format!(
            "#!/bin/sh\nfor given in \"$@\"; do [ \"$given\" = '{argument}' ] && exit 128; done\n\
             PATH='{path}' exec git \"$@\"\n"
        );
        std::fs::write(&git, shim).unwrap();
        std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = format!("{}:{path}", bin.path().display());
        repo.check_with(Command::new("bash").env("PATH", path)).0
    }

    // Both searches, tracked and untracked, are `git grep`.
    #[test]
    fn when_no_search_works_then_the_check_fails() {
        assert_eq!(code_without("grep"), 2);
    }

    #[test]
    fn when_only_the_search_of_untracked_files_fails_then_the_check_fails() {
        assert_eq!(code_without("--untracked"), 2);
    }

    // Each search the hits come from runs beside the others.
    #[test]
    fn when_only_the_search_for_names_in_any_case_fails_then_the_check_fails() {
        assert_eq!(code_without("-nIiE"), 2);
    }

    #[test]
    fn when_only_the_search_for_camel_case_names_fails_then_the_check_fails() {
        assert_eq!(code_without("-nIE"), 2);
    }

    #[test]
    fn when_the_files_cant_be_listed_then_the_check_fails() {
        assert_eq!(code_without("ls-files"), 2);
    }
}

// Perl once took these names from its command line, where they are switches,
// modes, and commands (review round 1 of #425, B-M4). Only ever in this
// test's own repository: `-i` empties the files it's given.
mod given_an_untracked_file_whose_name_perl_reads_as_something_else {
    use super::*;

    const WRAPPED: &str = "// The OR\n// Notes core.\n";
    const FINE: &str = "Run `orcnotes init`.\n";

    #[test]
    fn when_another_files_old_name_wraps_then_that_file_is_named() {
        for name in ["-foo", "-i", "-n", "--", ">x", "a|", "|a", "-"] {
            let repo = Repo::new("");
            repo.write_untracked(name, FINE);
            repo.write("src/lib.rs", WRAPPED);
            assert_eq!(
                repo.check(),
                (1, "src/lib.rs:1:// The OR Notes core.\n".to_owned()),
                "{name}"
            );
        }
    }

    #[test]
    fn when_an_old_name_wraps_in_it_then_it_is_named() {
        for name in ["-foo", "-i", ">x", "a|", "|a", "-"] {
            let repo = Repo::new("");
            repo.write_untracked(name, WRAPPED);
            assert_eq!(
                repo.check(),
                (1, format!("{name}:1:// The OR Notes core.\n")),
                "{name}"
            );
        }
    }

    #[test]
    fn when_it_is_named_dash_i_then_the_other_files_keep_their_text() {
        let repo = Repo::new("");
        repo.write_untracked("-i", FINE);
        repo.write("README.md", FINE);
        repo.check();
        assert_eq!(repo.read("README.md"), FINE);
    }

    #[test]
    fn when_it_is_named_as_a_write_to_another_file_then_that_file_keeps_its_text() {
        let repo = Repo::new("");
        repo.write_untracked(">README.md", FINE);
        repo.write("README.md", FINE);
        repo.check();
        assert_eq!(repo.read("README.md"), FINE);
    }

    #[test]
    fn when_it_is_named_as_a_command_then_the_command_doesnt_run() {
        let repo = Repo::new("");
        repo.write_untracked("touch ran|", FINE);
        repo.check();
        assert!(!repo.path().join("ran").exists());
    }
}

// Git writes such a name in quotes unless told to write each as it is
// (review round 1 of #425, B-L2).
mod given_a_file_whose_name_git_quotes {
    use super::*;

    const NAMES: [&str; 3] = ["a\"b.icns", "a\\b.icns", "a\nb.icns"];

    #[test]
    fn when_it_is_a_binary_file_with_an_old_name_then_it_fails() {
        for name in NAMES {
            let repo = Repo::new("");
            repo.write_untracked(name, b"\x00\x01OR Notes\x00\xff");
            assert_eq!(repo.check().0, 1, "{name:?}");
        }
    }

    #[test]
    fn when_an_old_name_wraps_in_it_then_it_fails() {
        for name in NAMES {
            let repo = Repo::new("");
            repo.write_untracked(name, "// The OR\n// Notes core.\n");
            assert_eq!(repo.check().0, 1, "{name:?}");
        }
    }

    #[test]
    fn when_it_holds_only_new_names_then_it_passes() {
        for name in NAMES {
            let repo = Repo::new("");
            repo.write_untracked(name, "Run `orcnotes init`.\n");
            assert_eq!(repo.check(), (0, String::new()), "{name:?}");
        }
    }
}

mod given_files_that_git_ignores {
    use super::*;

    /// Every way an old name is found, each in an ignored folder.
    #[test]
    fn when_checked_then_their_old_names_pass() {
        let repo = Repo::new("");
        repo.write(".gitignore", "/scratch/\n");
        repo.write_untracked("scratch/notes.md", "Run `ornotes init`.\n");
        repo.write_untracked("scratch/link.ts", "const fromOrNotes = 1;\n");
        repo.write_untracked("scratch/lib.rs", "// The OR\n// Notes core.\n");
        repo.write_untracked("scratch/icon.icns", b"\x00\x01OR Notes\x00\xff");
        repo.write_untracked("scratch/ornotes_helper.rs", "fn help() {}\n");
        assert_eq!(repo.check(), (0, String::new()));
    }

    // Tracked all the same, so it ships.
    #[test]
    fn when_one_was_added_by_force_then_its_line_is_named() {
        let repo = Repo::new("");
        repo.write(".gitignore", "/scratch/\n");
        repo.write_untracked("scratch/kept.md", "Run `ornotes init`.\n");
        repo.git(&["add", "--force", "scratch/kept.md"]);
        assert_eq!(repo.check().1, "scratch/kept.md:1:Run `ornotes init`.\n");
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

    const ALLOW: &str = "docs/skill.md :: was `ornotes` # explains the rename\n";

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

    // Review A: a line rule allows only the text it matches, not the line.
    #[test]
    fn when_the_line_has_another_old_name_beside_the_match_then_it_fails() {
        let repo = Repo::new(ALLOW);
        repo.write(
            "docs/skill.md",
            "The CLI was `ornotes`; run `ornotes init` now.\n",
        );
        assert_eq!(repo.check().0, 1);
    }
}

mod given_a_line_rule_for_the_rename_entrys_anchor {
    use super::*;

    // A link to the register's rename entry holds "or-notes" inside a word.
    #[test]
    fn when_a_link_names_the_rename_entry_then_it_passes() {
        let repo = Repo::new("* :: #rename-or-notes-to-orc-notes # links to the rename entry\n");
        repo.write(
            "README.md",
            "See [the decision](docs/product-decisions.md#rename-or-notes-to-orc-notes).\n",
        );
        assert_eq!(repo.check().0, 0);
    }
}

mod given_a_binary_file_with_an_old_name {
    use super::*;

    /// A tracked binary file whose metadata says OR Notes.
    fn write_binary(repo: &Repo) {
        let full = repo.path().join("icons/icon.icns");
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(&full, b"\x00\x01icns\x00OR Notes\x00\xff").unwrap();
        repo.git(&["add", "icons/icon.icns"]);
    }

    // Review A: binary files were skipped, whatever they held.
    #[test]
    fn when_checked_then_it_fails() {
        let repo = Repo::new("");
        write_binary(&repo);
        assert_eq!(repo.check().0, 1);
    }

    #[test]
    fn when_the_allowlist_names_it_then_it_passes() {
        let repo = Repo::new("icons/icon.icns # made before the rename\n");
        write_binary(&repo);
        assert_eq!(repo.check().0, 0);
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
