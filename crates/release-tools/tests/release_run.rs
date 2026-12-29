//! The steps of the release workflow's `sign and publish` job, run in order as
//! .github/workflows/release.yml has them, and run again after each of them
//! fails: the table of failures in docs/operations/release.md.
//!
//! The scripts are this checkout's, in a temporary checkout of their own. A
//! stand-in `gh` holds the draft, a stand-in `ssh` serves a local bare
//! repository as the Homebrew tap, and a stand-in signer makes a new signature
//! each time, so nothing reaches GitHub. The steps that use an action or
//! install something are left out: the test puts the builds where they would.
//!
//! Not on Windows: the job runs on Ubuntu, and Git Bash finds a stand-in only
//! through how it happens to read a `PATH` joined with `:`.
#![cfg(not(windows))]

mod support;

use release_tools::WORKSPACE_VERSION;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;
use support::{Run, Sandbox, finds_stand_ins, git, make_tap, run, workflow};

const INSTALLER: &str = "orc-notes_x64-setup.exe";
const WINDOWS_SUMS: &str = "SHA256SUMS-windows-x86_64";
const LINUX_SUMS: &str = "SHA256SUMS-linux-x86_64";
const UPDATER_KEY: &str = "THE-UPDATERS-KEY";
const PASSWORD: &str = "THE-PASSWORD";
const TAP_KEY: &str = "THE-TAPS-KEY";

const CHECK: &str = "Check that the release can be finished";
const TAP_KEY_CHECK: &str = "Check that the tap's key can write to the tap";
const SIGN: &str = "Sign the Mac's and the Windows update";
const ATTACH: &str = "Attach every platform's files to the draft";
const PUBLISH: &str = "Publish the release";
const PUSH: &str = "Push the cask to the Homebrew tap";

mod given_an_empty_draft_with_notes {
    use super::*;

    mod when_an_owner_approves_the_run {
        use super::*;

        fn act() -> (Sandbox, Attempt) {
            let sandbox = drafted();
            let attempt = attempt(&sandbox, 1, "the build");
            assert_eq!(attempt.failed, None, "{}", attempt.output);
            (sandbox, attempt)
        }

        #[test]
        fn then_the_release_is_published_with_the_runs_own_files() {
            let (sandbox, _) = act();
            assert!(is_published(&sandbox));
            for name in [archive().as_str(), INSTALLER, "orc-notes_amd64.deb"] {
                assert_eq!(released(&sandbox, name), format!("{name} of the build"));
            }
        }

        #[test]
        fn then_the_tap_holds_the_published_archives_cask() {
            let (sandbox, _) = act();
            let digest = sha256(&format!("{} of the build", archive()));
            assert!(
                tap_cask(&sandbox).contains(&format!("sha256 \"{digest}\"")),
                "{}",
                tap_cask(&sandbox)
            );
        }

        // The cask names a download, so it goes last.
        #[test]
        fn then_the_cask_is_pushed_after_the_release_is_published() {
            let (_, attempt) = act();
            let place = |name| attempt.ran.iter().position(|ran| ran == name);
            assert!(place(PUBLISH) < place(PUSH), "{:?}", attempt.ran);
        }

        #[test]
        fn then_no_output_holds_a_secret() {
            let (_, attempt) = act();
            for secret in [UPDATER_KEY, PASSWORD, TAP_KEY] {
                // The stand-in signer names its key in what it signs, which
                // no script prints.
                assert!(!attempt.output.contains(secret), "{}", attempt.output);
            }
        }
    }
}

mod given_a_run_that_failed_before_it_attached_a_file {
    use super::*;

    #[test]
    fn when_signing_failed_and_it_is_rerun_then_it_signs_and_publishes() {
        let sandbox = drafted();
        sandbox.answer("signer-fails", "");
        assert_eq!(attempt(&sandbox, 1, "the build").failed, Some(SIGN.into()));
        assert_eq!(assets(&sandbox), Vec::<String>::new());
        mend(&sandbox, "signer-fails");
        finishes(&sandbox);
    }

    // Before anything is signed.
    #[test]
    fn when_the_taps_key_could_only_read_and_it_is_rerun_then_it_signs_and_publishes() {
        let sandbox = drafted();
        sandbox.answer("ssh-read-only", "");
        let first = attempt(&sandbox, 1, "the build");
        assert!(!first.ran.contains(&SIGN.to_owned()), "{:?}", first.ran);
        assert!(first.failed.is_some());
        mend(&sandbox, "ssh-read-only");
        finishes(&sandbox);
    }
}

// Such as when GitHub changed the host key that the tag's script pins, which
// no rerun gets past.
mod given_a_run_that_couldnt_connect_to_the_tap {
    use super::*;

    fn setup() -> Sandbox {
        let sandbox = drafted();
        sandbox.answer("ssh-refuses", "");
        let first = attempt(&sandbox, 1, "the build");
        assert_eq!(first.failed, Some(TAP_KEY_CHECK.into()), "{}", first.output);
        sandbox
    }

    #[test]
    fn then_the_draft_holds_no_files() {
        assert_eq!(assets(&setup()), Vec::<String>::new());
    }

    #[test]
    fn when_publishing_from_the_terminal_then_it_names_the_missing_files_and_publishes_nothing() {
        let sandbox = setup();
        let result = terminal(&sandbox, "publish-release.sh", &[&tag(), "--publish"]);
        assert!(!result.success, "{}", result.stdout);
        assert!(
            result
                .stderr
                .contains(&format!("the draft for {} lacks {}", tag(), archive())),
            "{}",
            result.stderr
        );
        assert!(!is_published(&sandbox));
    }
}

#[test]
fn given_a_run_that_attached_only_linux_files_when_it_is_rerun_then_it_attaches_the_rest_and_publishes()
 {
    let sandbox = drafted();
    stops_uploading_after(&sandbox, "orc-notes_amd64.deb");
    assert!(!assets(&sandbox).is_empty());
    finishes(&sandbox);
}

// Signing again would make other signatures than those attached.
mod given_a_run_that_attached_some_of_the_signed_files {
    use super::*;

    fn setup() -> Sandbox {
        let sandbox = drafted();
        stops_uploading_after(&sandbox, INSTALLER);
        sandbox
    }

    #[test]
    fn when_it_is_rerun_then_it_refuses_before_it_signs_or_publishes() {
        let sandbox = setup();
        let made = signatures_made(&sandbox);
        let rerun = attempt(&sandbox, 2, "the build");
        assert_eq!(rerun.failed, Some(CHECK.into()), "{}", rerun.output);
        assert_eq!(signatures_made(&sandbox), made);
        assert!(!is_published(&sandbox));
    }

    // Before the rerun, so an owner is asked once.
    #[test]
    fn when_the_command_the_terminals_check_names_is_run_and_it_is_rerun_then_it_publishes() {
        let sandbox = setup();
        deletes_what_the_check_names(&sandbox);
        finishes(&sandbox);
    }
}

mod given_a_run_that_attached_every_file {
    use super::*;

    fn setup() -> Sandbox {
        let sandbox = drafted();
        stops_uploading_after(&sandbox, "SHA256SUMS");
        assert_eq!(assets(&sandbox).len(), 11);
        sandbox
    }

    #[test]
    fn when_it_is_rerun_then_it_publishes_the_attached_files_without_signing_again() {
        let sandbox = setup();
        let signature = released(&sandbox, &format!("{INSTALLER}.sig"));
        let made = signatures_made(&sandbox);
        finishes(&sandbox);
        assert_eq!(signatures_made(&sandbox), made);
        assert_eq!(
            released(&sandbox, &format!("{INSTALLER}.sig")),
            signature,
            "the attached signature changed"
        );
    }

    // Everything else agrees with the wrong signature, so only the key tells.
    #[test]
    fn when_a_signature_isnt_the_updater_keys_then_a_rerun_refuses_and_publishes_nothing() {
        let sandbox = setup();
        let signature = released(&sandbox, &format!("{INSTALLER}.sig"));
        let forged = signature.replace(UPDATER_KEY, "ANOTHER-KEY");
        assert_ne!(forged, signature);
        let manifest = released(&sandbox, "latest.json").replace(signature.trim(), forged.trim());
        replace(&sandbox, "latest.json", &manifest, "SHA256SUMS");
        replace(&sandbox, &format!("{INSTALLER}.sig"), &forged, WINDOWS_SUMS);
        let rerun = attempt(&sandbox, 2, "the build");
        assert_eq!(rerun.failed, Some(PUBLISH.into()), "{}", rerun.output);
        assert!(
            rerun
                .output
                .contains(&format!("{INSTALLER} that isn't signed by the key")),
            "{}",
            rerun.output
        );
        assert!(!is_published(&sandbox));
    }

    // What proves that a file belongs to the tag: it is this run's build.
    #[test]
    fn when_an_update_isnt_the_runs_build_then_a_rerun_refuses_and_publishes_nothing() {
        for (name, sums) in [
            (archive(), "SHA256SUMS"),
            (INSTALLER.to_owned(), WINDOWS_SUMS),
            ("orc-notes_amd64.deb".to_owned(), LINUX_SUMS),
        ] {
            let sandbox = setup();
            replace(&sandbox, &name, "another build", sums);
            let rerun = attempt(&sandbox, 2, "the build");
            assert_eq!(
                rerun.failed,
                Some(ATTACH.into()),
                "{name}: {}",
                rerun.output
            );
            assert!(!is_published(&sandbox), "{name}");
        }
    }
}

// GitHub may list such a file, though nobody can download it.
mod given_a_run_that_left_a_file_whose_upload_broke_off {
    use super::*;

    fn setup(name: &str) -> Sandbox {
        let sandbox = drafted();
        stops_uploading_after(&sandbox, "SHA256SUMS");
        std::fs::remove_file(sandbox.path().join("release-files").join(name)).unwrap();
        sandbox.answer("release-broken", &format!("{name}\n"));
        sandbox
    }

    #[test]
    fn when_it_is_rerun_then_it_refuses_before_it_signs_or_publishes() {
        let sandbox = setup("SHA256SUMS");
        let made = signatures_made(&sandbox);
        let rerun = attempt(&sandbox, 2, "the build");
        assert_eq!(rerun.failed, Some(CHECK.into()), "{}", rerun.output);
        assert_eq!(signatures_made(&sandbox), made);
        assert!(!is_published(&sandbox));
    }

    #[test]
    fn when_the_command_the_terminals_check_names_is_run_and_it_is_rerun_then_it_publishes() {
        for name in ["SHA256SUMS", "orc-notes.x86_64.rpm"] {
            let sandbox = setup(name);
            deletes_what_the_check_names(&sandbox);
            finishes(&sandbox);
        }
    }
}

mod given_a_run_that_failed_while_publishing {
    use super::*;

    fn setup(fails: &str) -> Sandbox {
        let sandbox = drafted();
        sandbox.answer("edit-fails", fails);
        let first = attempt(&sandbox, 1, "the build");
        assert_eq!(first.failed, Some(PUBLISH.into()), "{}", first.output);
        mend(&sandbox, "edit-fails");
        sandbox
    }

    #[test]
    fn when_the_draft_is_still_one_and_it_is_rerun_then_it_publishes_without_signing_again() {
        let sandbox = setup("before");
        assert!(!is_published(&sandbox));
        let made = signatures_made(&sandbox);
        finishes(&sandbox);
        assert_eq!(signatures_made(&sandbox), made);
    }

    // GitHub published it, and its answer was lost.
    #[test]
    fn when_it_was_published_and_it_is_rerun_then_it_pushes_the_cask_and_leaves_the_release() {
        let sandbox = setup("after");
        assert!(is_published(&sandbox));
        leaves_the_release_and_finishes(&sandbox);
    }
}

mod given_a_run_that_published_and_couldnt_push_the_cask {
    use super::*;

    fn setup() -> Sandbox {
        let sandbox = drafted();
        // The first connection to write is the check before signing.
        sandbox.answer("ssh-fails-write", "2");
        let first = attempt(&sandbox, 1, "the build");
        assert_eq!(first.failed, Some(PUSH.into()), "{}", first.output);
        assert!(is_published(&sandbox));
        sandbox
    }

    #[test]
    fn when_it_is_rerun_then_it_pushes_the_cask_and_leaves_the_release() {
        leaves_the_release_and_finishes(&setup());
    }

    #[test]
    fn when_the_cask_is_pushed_from_the_terminal_then_the_tap_holds_it() {
        let sandbox = setup();
        let result = terminal(&sandbox, "update-tap.sh", &[&tag(), "--push"]);
        assert!(result.success, "{}", result.stderr);
        assert!(tap_cask(&sandbox).contains(WORKSPACE_VERSION));
    }
}

mod given_a_run_whose_drafts_check_refused {
    use super::*;

    // The first row of the runbook's table.
    #[test]
    fn when_the_missing_notes_are_added_and_it_is_rerun_then_the_check_passes() {
        let sandbox = drafted();
        mend(&sandbox, "release-notes");
        let first = run_job(&sandbox, "draft", 1);
        assert_eq!(first.failed, Some(CHECK.into()), "{}", first.output);
        sandbox.answer("release-notes", "What changed.\n");
        let rerun = run_job(&sandbox, "draft", 2);
        assert_eq!(rerun.failed, None, "{}", rerun.output);
    }

    // An owner would be asked in vain, though the rerun publishes nothing.
    #[test]
    fn when_it_was_over_another_runs_files_and_it_is_rerun_then_it_refuses_naming_the_delete() {
        let sandbox = drafted();
        stops_uploading_after(&sandbox, "SHA256SUMS");
        let rerun = run_job(&sandbox, "draft", 2);
        assert_eq!(rerun.failed, Some(CHECK.into()), "{}", rerun.output);
        delete_command(&rerun.output);
    }

    #[test]
    fn when_the_files_are_deleted_as_it_says_and_it_is_rerun_then_the_check_passes() {
        let sandbox = drafted();
        stops_uploading_after(&sandbox, "SHA256SUMS");
        let first = run_job(&sandbox, "draft", 1);
        shell(&sandbox, &delete_command(&first.output));
        let rerun = run_job(&sandbox, "draft", 2);
        assert_eq!(rerun.failed, None, "{}", rerun.output);
    }

    #[test]
    fn when_the_release_is_published_and_it_is_rerun_then_it_refuses_naming_the_taps_command() {
        let sandbox = drafted();
        assert_eq!(attempt(&sandbox, 1, "the build").failed, None);
        let rerun = run_job(&sandbox, "draft", 2);
        assert_eq!(rerun.failed, Some(CHECK.into()), "{}", rerun.output);
        assert!(
            rerun
                .output
                .contains(&format!("`scripts/release/update-tap.sh {} --push`", tag())),
            "{}",
            rerun.output
        );
    }
}

// The new run's builds are other files than those attached, so it would
// publish neither: it stops before an owner is asked.
mod given_a_draft_that_holds_an_earlier_runs_signed_files {
    use super::*;

    fn setup() -> Sandbox {
        let sandbox = drafted();
        stops_uploading_after(&sandbox, "SHA256SUMS");
        // The seven signed files alone.
        for name in assets(&sandbox) {
            if name.contains("linux") || name.ends_with(".deb") || name.ends_with(".rpm") {
                shell(
                    &sandbox,
                    &format!("gh release delete-asset {} {name} --yes", tag()),
                );
            }
        }
        assert_eq!(assets(&sandbox).len(), 7);
        sandbox
    }

    #[test]
    fn when_a_run_is_started_afresh_then_the_drafts_check_refuses_naming_the_earlier_runs_rerun() {
        let sandbox = setup();
        let check = run_job(&sandbox, "draft", 1);
        assert_eq!(check.failed, Some(CHECK.into()));
        assert!(
            check.output.contains("which another build made")
                && check.output.contains("`gh run rerun <run id> --failed"),
            "{}",
            check.output
        );
    }

    #[test]
    fn when_a_run_is_started_afresh_and_approved_then_it_signs_and_publishes_nothing() {
        let sandbox = setup();
        let made = signatures_made(&sandbox);
        let approved = attempt(&sandbox, 1, "another build");
        assert_eq!(approved.failed, Some(CHECK.into()), "{}", approved.output);
        assert_eq!(signatures_made(&sandbox), made);
        assert!(!is_published(&sandbox));
    }

    // Were a rerun of the new run to get past the draft's check, the files
    // still aren't its builds.
    #[test]
    fn when_the_new_run_is_rerun_without_deleting_them_then_it_publishes_nothing() {
        let sandbox = setup();
        let rerun = attempt(&sandbox, 2, "another build");
        assert_eq!(rerun.failed, Some(ATTACH.into()), "{}", rerun.output);
        assert!(!is_published(&sandbox));
    }
}

/// How one attempt at a job went.
struct Attempt {
    /// The steps that ran and passed.
    ran: Vec<String>,
    /// The step that failed.
    failed: Option<String>,
    /// What every step printed.
    output: String,
}

/// The tag's draft, with notes and no files, and the tap, in a sandbox with a
/// checkout of its own at the tag.
fn drafted() -> Sandbox {
    let sandbox = Sandbox::new();
    let checkout = checkout(&sandbox);
    std::fs::create_dir_all(checkout.join("scripts")).unwrap();
    for folder in ["scripts/release", "packaging"] {
        let copied = Command::new("cp")
            .arg("-R")
            .arg(Path::new(support::ROOT).join(folder))
            .arg(checkout.join(folder))
            .status()
            .unwrap();
        assert!(copied.success(), "{folder}");
    }
    std::fs::copy(
        Path::new(support::ROOT).join(".tool-versions"),
        checkout.join(".tool-versions"),
    )
    .unwrap();
    std::fs::write(checkout.join(".gitignore"), "target/\n").unwrap();
    git(&checkout, &["init", "-q", "-b", "main"]);
    git(&checkout, &["add", "."]);
    git(&checkout, &["commit", "-q", "-m", "The tag's commit"]);
    sandbox.answer("tag-commit", &git(&checkout, &["rev-parse", "HEAD"]));
    sandbox.answer("repos/Hexsis-LLC__orc-notes", "PUBLIC\n");
    sandbox.answer("repos/Hexsis-LLC__homebrew-tap", "PUBLIC\n");
    sandbox.answer("release-state", "draft");
    sandbox.answer("release-notes", "What changed.\n");
    make_tap(&sandbox);
    sandbox
}

/// The approved job's attempt `number`, after the builds have handed over
/// their files. `build` names them, so two builds never make the same bytes.
fn attempt(sandbox: &Sandbox, number: u32, build: &str) -> Attempt {
    hand_over(sandbox, build);
    run_job(sandbox, "sign", number)
}

/// A first attempt whose upload stops once the draft holds `name`.
fn stops_uploading_after(sandbox: &Sandbox, name: &str) {
    sandbox.answer("upload-stops-after", name);
    let first = attempt(sandbox, 1, "the build");
    assert_eq!(first.failed, Some(ATTACH.into()), "{}", first.output);
    mend(sandbox, "upload-stops-after");
}

/// A rerun passes, the release is published, and the tap holds its cask.
fn finishes(sandbox: &Sandbox) {
    let rerun = attempt(sandbox, 2, "the build");
    assert_eq!(rerun.failed, None, "{}", rerun.output);
    assert!(is_published(sandbox));
    assert_eq!(assets(sandbox).len(), 11);
    assert!(tap_cask(sandbox).contains(&format!("version \"{WORKSPACE_VERSION}\"")));
}

/// A rerun finishes, and asks GitHub for no change to the published release.
fn leaves_the_release_and_finishes(sandbox: &Sandbox) {
    let before = sandbox.calls().len();
    finishes(sandbox);
    let calls = &sandbox.calls()[before..];
    for change in ["upload", "edit", "delete-asset", "create"] {
        assert!(!calls.contains(&format!("gh release {change}")), "{calls}");
    }
}

/// Runs the command that publish-release.sh names from the terminal, where it
/// only reads, to delete the draft's files that have to go.
fn deletes_what_the_check_names(sandbox: &Sandbox) {
    let check = terminal(sandbox, "publish-release.sh", &[&tag()]);
    assert!(!check.success, "{}", check.stdout);
    shell(sandbox, &delete_command(&check.stderr));
}

/// The command `refusal` names to delete the draft's files.
fn delete_command(refusal: &str) -> String {
    refusal
        .split('`')
        .find(|text| text.starts_with("for file in "))
        .unwrap_or_else(|| panic!("no command to delete the files: {refusal}"))
        .to_owned()
}

/// Runs the checkout's `script` as a person logged in to `gh` would, with no
/// token in the environment.
fn terminal(sandbox: &Sandbox, script: &str, args: &[&str]) -> Run {
    let script = checkout(sandbox).join("scripts/release").join(script);
    let mut command = sandbox.command(&script, args);
    command
        .env("TAP_REMOTE", sandbox.path().join("tap.git"))
        .env("RELEASE_TOOLS", stand_in("release-tools"))
        .env("BUILT_RELEASE_TOOLS", env!("CARGO_BIN_EXE_release-tools"));
    finds_stand_ins(&command, &["gh", "ssh"]);
    run(command)
}

/// Runs the steps of the job `name` with commands, as attempt `number`.
fn run_job(sandbox: &Sandbox, name: &str, number: u32) -> Attempt {
    let outputs = sandbox.path().join("github-output");
    std::fs::write(&outputs, "").unwrap();
    let mut done = Attempt {
        ran: Vec::new(),
        failed: None,
        output: String::new(),
    };
    for step in workflow::steps(name) {
        if step.run.is_empty()
            || ["Install Tauri's CLI", "Make release-tools executable"].contains(&&*step.name)
            || !holds(&step.condition, &std::fs::read_to_string(&outputs).unwrap())
        {
            continue;
        }
        let commands = sandbox.path().join("step.sh");
        std::fs::write(&commands, &step.run).unwrap();
        // As GitHub runs a step that names no shell: `bash -e <file>`.
        let mut command = sandbox.command(Path::new("-e"), &[commands.to_str().unwrap()]);
        command
            .current_dir(checkout(sandbox))
            .env("RELEASE_TAURI", stand_in("tauri"))
            .env("RELEASE_TOOLS", stand_in("release-tools"))
            .env("BUILT_RELEASE_TOOLS", env!("CARGO_BIN_EXE_release-tools"))
            .env("STAND_IN_ON_A_RUNNER", "1")
            .env("GITHUB_OUTPUT", &outputs)
            .env("GITHUB_REPOSITORY", "Hexsis-LLC/orc-notes")
            .env("GITHUB_RUN_ATTEMPT", number.to_string());
        for (name, value) in &step.env {
            command.env(name, value_of(value, sandbox));
        }
        finds_stand_ins(&command, &["gh", "ssh"]);
        let result = run(command);
        done.output.push_str(&result.stdout);
        done.output.push_str(&result.stderr);
        if !result.success {
            done.failed = Some(step.name);
            break;
        }
        done.ran.push(step.name);
    }
    done
}

/// Whether a step's `if:` holds, given the outputs of the step `release`.
fn holds(condition: &str, outputs: &str) -> bool {
    if condition.is_empty() {
        return true;
    }
    let next = outputs.trim().strip_prefix("next=").unwrap_or_default();
    let (left, equal, right) = match condition.split_once(" == ") {
        Some((left, right)) => (left, true, right),
        None => {
            let (left, right) = condition.split_once(" != ").unwrap();
            (left, false, right)
        }
    };
    assert_eq!(left, "steps.release.outputs.next", "{condition}");
    (right.trim_matches('\'') == next) == equal
}

/// What GitHub would put in a step's environment for `value`.
fn value_of(value: &str, sandbox: &Sandbox) -> String {
    let checkout = checkout(sandbox);
    match value {
        "${{ github.token }}" => "THE-RUNS-TOKEN".into(),
        "${{ github.ref_name }}" => tag(),
        "${{ secrets.ORCNOTES_UPDATER_KEY }}" => UPDATER_KEY.into(),
        "${{ secrets.ORCNOTES_UPDATER_KEY_PASSWORD }}" => PASSWORD.into(),
        "${{ secrets.HOMEBREW_TAP_DEPLOY_KEY }}" => TAP_KEY.into(),
        "${{ github.workspace }}/target/tmp" => {
            checkout.join("target/tmp").to_str().unwrap().into()
        }
        other => panic!("the test doesn't know the value {other}"),
    }
}

/// Puts the three builds where the job downloads them, on a fresh runner.
fn hand_over(sandbox: &Sandbox, build: &str) {
    let target = checkout(sandbox).join("target");
    if target.exists() {
        std::fs::remove_dir_all(&target).unwrap();
    }
    let commit = std::fs::read_to_string(sandbox.path().join("tag-commit")).unwrap();
    let tarball = format!("Orc.Notes_{WORKSPACE_VERSION}_linux_x86_64.tar.gz");
    let builds: [(&str, &str, &[&str], Option<&str>); 3] = [
        ("release-bundle", "macos-universal", &[&archive()], None),
        (
            "release-bundle-linux",
            "linux-x86_64",
            &[&tarball, "orc-notes_amd64.deb", "orc-notes.x86_64.rpm"],
            Some(LINUX_SUMS),
        ),
        (
            "release-bundle-windows",
            "windows-x86_64",
            &[INSTALLER],
            Some(WINDOWS_SUMS),
        ),
    ];
    for (folder, platform, names, sums) in builds {
        let folder = target.join(folder);
        std::fs::create_dir_all(&folder).unwrap();
        let mut listed = String::new();
        for name in names {
            let bytes = format!("{name} of {build}");
            listed.push_str(&format!("{}  {name}\n", sha256(&bytes)));
            std::fs::write(folder.join(name), bytes).unwrap();
        }
        if let Some(sums) = sums {
            std::fs::write(folder.join(sums), listed).unwrap();
        }
        std::fs::write(
            folder.join("build-info"),
            format!(
                "platform={platform}\nversion={WORKSPACE_VERSION}\ncommit={commit}clean=true\ndry_run=false\n"
            ),
        )
        .unwrap();
    }
}

/// Runs `command` as a person would at the terminal, with the stand-ins.
fn shell(sandbox: &Sandbox, command: &str) {
    let mut bash = sandbox.command(Path::new("-ec"), &[command]);
    finds_stand_ins(&bash, &["gh", "ssh"]);
    bash.current_dir(checkout(sandbox));
    let result = run(bash);
    assert!(result.success, "{command}: {}", result.stderr);
}

/// Replaces the draft's file `name`, and its digest in the draft's `sums`.
fn replace(sandbox: &Sandbox, name: &str, bytes: &str, sums: &str) {
    let old = sha256(&released(sandbox, name));
    let listed = released(sandbox, sums).replace(&old, &sha256(bytes));
    sandbox.answer(&format!("release-files/{name}"), bytes);
    sandbox.answer(&format!("release-files/{sums}"), &listed);
}

/// Takes away what made a stand-in fail.
fn mend(sandbox: &Sandbox, failure: &str) {
    std::fs::remove_file(sandbox.path().join(failure)).unwrap();
}

fn checkout(sandbox: &Sandbox) -> PathBuf {
    sandbox.path().join("checkout")
}

fn stand_in(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/support/release-run-stand-ins")
        .join(name)
}

fn tag() -> String {
    format!("v{WORKSPACE_VERSION}")
}

fn archive() -> String {
    format!("Orc.Notes_{WORKSPACE_VERSION}_universal.app.tar.gz")
}

fn is_published(sandbox: &Sandbox) -> bool {
    std::fs::read_to_string(sandbox.path().join("release-state")).unwrap() == "published\n"
}

/// The names of the release's files.
fn assets(sandbox: &Sandbox) -> Vec<String> {
    std::fs::read_to_string(sandbox.path().join("release-assets"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// The contents of the release's file `name`.
fn released(sandbox: &Sandbox, name: &str) -> String {
    std::fs::read_to_string(sandbox.path().join("release-files").join(name)).unwrap()
}

fn tap_cask(sandbox: &Sandbox) -> String {
    git(
        &sandbox.path().join("tap.git"),
        &["show", "main:Casks/orc-notes.rb"],
    )
}

fn signatures_made(sandbox: &Sandbox) -> usize {
    std::fs::read_to_string(sandbox.path().join("signatures-made"))
        .unwrap_or_default()
        .lines()
        .count()
}

fn sha256(bytes: &str) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
