//! scripts/release/publish-release.sh checks the tag's draft release and,
//! with --publish, makes it the latest release: only when the draft holds
//! exactly every platform's files, each with the digest its checksum file
//! gives, and an update installed apps can take, in a public repository
//! (release-homebrew FR-007; release-arch-linux FR-014, AC-011;
//! release-deb-rpm FR-009, AC-009; windows-release FR-014; windows-updater
//! FR-007, AC-004), and no newer release is out. With --before-approval and
//! --before-signing it says what is left to do, or refuses a release that
//! couldn't be finished.
//! There is no build folder: a stand-in `gh` and a stand-in release-tools
//! answer, and nothing reaches GitHub.
//!
//! Not on Windows, where Git Bash finds the stand-in `gh` only through how it
//! happens to read a `PATH` joined with `:`. Were it missed, the real one
//! would publish a real draft.
#![cfg(not(windows))]

mod support;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use support::{Run, Sandbox, finds_stand_ins, run, script};

const COMMIT: &str = "1111111111111111111111111111111111111111";
const ARCHIVE: &str = "Orc.Notes_0.3.0_universal.app.tar.gz";
const LINUX_TARBALL: &str = "Orc.Notes_0.3.0_linux_x86_64.tar.gz";
const LINUX_DEB: &str = "orc-notes_amd64.deb";
const LINUX_RPM: &str = "orc-notes.x86_64.rpm";
const LINUX_SUMS: &str = "SHA256SUMS-linux-x86_64";
const WINDOWS_INSTALLER: &str = "orc-notes_x64-setup.exe";
const WINDOWS_SIGNATURE: &str = "orc-notes_x64-setup.exe.sig";
const WINDOWS_SUMS: &str = "SHA256SUMS-windows-x86_64";

/// Every file a release's draft must hold, in no order that matters.
const FILES: [&str; 11] = [
    ARCHIVE,
    "Orc.Notes_0.3.0_universal.app.tar.gz.sig",
    "latest.json",
    "SHA256SUMS",
    LINUX_TARBALL,
    LINUX_DEB,
    LINUX_RPM,
    LINUX_SUMS,
    WINDOWS_INSTALLER,
    WINDOWS_SIGNATURE,
    WINDOWS_SUMS,
];

/// The files one run of sign-updates.sh decides, which are only ever replaced
/// together: latest.json, among the Mac's, carries both signatures.
const UPDATE_FILES: [&str; 7] = [
    WINDOWS_INSTALLER,
    WINDOWS_SIGNATURE,
    WINDOWS_SUMS,
    ARCHIVE,
    "Orc.Notes_0.3.0_universal.app.tar.gz.sig",
    "latest.json",
    "SHA256SUMS",
];

/// latest.json as a release has it.
fn manifest() -> Value {
    let entry = |file: &str, signature: &str| {
        json!({
            "signature": signature,
            "url": format!("https://github.com/Hexsis-LLC/orc-notes/releases/download/v0.3.0/{file}"),
        })
    };
    let macos = entry(ARCHIVE, "signature");
    json!({
        "version": "0.3.0",
        "platforms": {
            "darwin-aarch64": macos,
            "darwin-aarch64-app": macos,
            "darwin-x86_64": macos,
            "darwin-x86_64-app": macos,
            "windows-x86_64": entry(WINDOWS_INSTALLER, "windows signature"),
        },
    })
}

/// The draft with latest.json's value at `pointer` replaced.
fn drafted_with(pointer: &str, value: Value) -> Sandbox {
    let mut manifest = manifest();
    *manifest.pointer_mut(pointer).unwrap() = value;
    drafted_with_manifest(&manifest.to_string())
}

/// A public repository with the tag on GitHub, and no release yet.
fn tagged() -> Sandbox {
    let sandbox = Sandbox::new();
    sandbox.answer("repos/Hexsis-LLC__orc-notes", "PUBLIC\n");
    sandbox.answer("tag-commit", &format!("{COMMIT}\n"));
    sandbox
}

/// The tag's draft, holding every platform's files as they should be.
fn drafted() -> Sandbox {
    drafted_with_manifest(&manifest().to_string())
}

/// The same, with `manifest` as its latest.json.
fn drafted_with_manifest(manifest: &str) -> Sandbox {
    let sandbox = tagged();
    sandbox.answer("release-state", "draft");
    holding(&sandbox, &FILES);
    let platforms: [(&str, &[(&str, &str)]); 3] = [
        (
            "SHA256SUMS",
            &[
                (ARCHIVE, "archive"),
                (FILES[1], "signature"),
                ("latest.json", manifest),
            ],
        ),
        (
            LINUX_SUMS,
            &[
                (LINUX_TARBALL, "linux archive"),
                (LINUX_DEB, "linux deb"),
                (LINUX_RPM, "linux rpm"),
            ],
        ),
        (
            WINDOWS_SUMS,
            &[
                (WINDOWS_INSTALLER, "installer"),
                (WINDOWS_SIGNATURE, "windows signature"),
            ],
        ),
    ];
    for (sums, packages) in platforms {
        let mut listed = String::new();
        for (name, bytes) in packages {
            sandbox.answer(&format!("release-files/{name}"), bytes);
            listed.push_str(&format!("{}  {name}\n", sha256(bytes)));
        }
        sandbox.answer(&format!("release-files/{sums}"), &listed);
    }
    sandbox
}

fn sha256(bytes: &str) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Lists only `names` as the draft's files.
fn holding(sandbox: &Sandbox, names: &[&str]) {
    sandbox.answer("release-assets", &format!("{}\n", names.join("\n")));
}

fn publish(sandbox: &Sandbox, args: &[&str]) -> Run {
    publish_with(sandbox, args, &[])
}

fn publish_with(sandbox: &Sandbox, args: &[&str], env: &[(&str, &str)]) -> Run {
    let mut command = sandbox.command(&script("publish-release.sh"), args);
    command.env(
        "RELEASE_TOOLS",
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/support/stand-ins/release-tools"
        ),
    );
    for (name, value) in env {
        command.env(name, value);
    }
    finds_stand_ins(&command, &["gh"]);
    run(command)
}

fn published(sandbox: &Sandbox) -> bool {
    sandbox.calls().contains("gh release edit")
}

mod given_a_draft_with_every_platforms_files {
    use super::*;

    mod when_checking {
        use super::*;

        #[test]
        fn then_it_passes() {
            let result = publish(&drafted(), &["v0.3.0"]);
            assert!(result.success, "{}", result.stderr);
        }

        #[test]
        fn then_it_doesnt_publish_the_draft() {
            let sandbox = drafted();
            publish(&sandbox, &["v0.3.0"]);
            assert!(!published(&sandbox));
        }
    }

    mod when_publishing {
        use super::*;

        fn act() -> (Sandbox, Run) {
            let sandbox = drafted();
            let result = publish(&sandbox, &["v0.3.0", "--publish"]);
            (sandbox, result)
        }

        #[test]
        fn then_it_makes_the_draft_the_latest_release() {
            let (sandbox, result) = act();
            assert!(result.success, "{}", result.stderr);
            assert!(
                sandbox
                    .calls()
                    .lines()
                    .any(|line| line.starts_with("gh release edit v0.3.0")
                        && line.contains("--draft=false")
                        && line.contains("--latest")),
                "{}",
                sandbox.calls()
            );
        }

        #[test]
        fn then_it_checks_both_signatures_with_the_key_the_app_embeds() {
            let (sandbox, _) = act();
            let calls = sandbox.calls();
            for update in [ARCHIVE, WINDOWS_INSTALLER] {
                assert!(
                    calls.lines().any(|line| line.starts_with(
                        "release-tools verify-signature --public-key-file packaging/updater/update-key.pub"
                    ) && line.ends_with(&format!("/{update}"))),
                    "{update}\n{calls}"
                );
            }
        }
    }

    #[test]
    fn when_publishing_logged_out_then_it_refuses_naming_gh_auth_login() {
        let sandbox = drafted();
        sandbox.answer("logged-out", "");
        refuses(&sandbox, "`gh auth login`");
    }

    #[test]
    fn when_publishing_from_a_private_repository_then_it_refuses() {
        let sandbox = drafted();
        sandbox.answer("repos/Hexsis-LLC__orc-notes", "PRIVATE\n");
        refuses(&sandbox, "private");
    }

    #[test]
    fn when_publishing_without_the_tag_on_github_then_it_refuses_naming_the_push() {
        let sandbox = drafted();
        std::fs::remove_file(sandbox.path().join("tag-commit")).unwrap();
        refuses(&sandbox, "`git push origin v0.3.0`");
    }
}

// There is no way to publish without a platform's files: the owner's "Always
// require Linux" (2026-12-02, release-deb-rpm FR-009, AC-009) and "alongside
// linux and mac" (2026-12-25, windows-release FR-014).
mod given_a_draft_that_lacks_files {
    use super::*;

    fn lacking(names: &[&str]) -> Sandbox {
        let sandbox = drafted();
        let left: Vec<&str> = FILES
            .into_iter()
            .filter(|name| !names.contains(name))
            .collect();
        holding(&sandbox, &left);
        sandbox
    }

    #[test]
    fn when_it_lacks_the_manifest_then_publishing_refuses_naming_it_and_publish_macos() {
        let sandbox = lacking(&["latest.json"]);
        refuses(&sandbox, "lacks latest.json,");
        refuses(
            &sandbox,
            "`scripts/release/publish-macos.sh target/release-bundle v0.3.0`",
        );
    }

    #[test]
    fn when_it_lacks_the_linux_files_then_publishing_refuses_naming_all_four() {
        refuses(
            &lacking(&[LINUX_TARBALL, LINUX_DEB, LINUX_RPM, LINUX_SUMS]),
            &format!("lacks {LINUX_TARBALL} {LINUX_DEB} {LINUX_RPM} {LINUX_SUMS},"),
        );
    }

    #[test]
    fn when_it_lacks_the_deb_and_rpm_then_publishing_refuses_naming_them_and_publish_linux() {
        let sandbox = lacking(&[LINUX_DEB, LINUX_RPM]);
        refuses(&sandbox, &format!("lacks {LINUX_DEB} {LINUX_RPM},"));
        refuses(
            &sandbox,
            "`scripts/release/publish-linux.sh target/release-bundle-linux v0.3.0`",
        );
    }

    #[test]
    fn when_it_lacks_the_windows_files_then_publishing_refuses_naming_them_and_publish_windows() {
        let sandbox = lacking(&[WINDOWS_INSTALLER, WINDOWS_SIGNATURE, WINDOWS_SUMS]);
        refuses(
            &sandbox,
            &format!("lacks {WINDOWS_INSTALLER} {WINDOWS_SIGNATURE} {WINDOWS_SUMS},"),
        );
        refuses(
            &sandbox,
            "`scripts/release/publish-windows.sh target/release-bundle-windows v0.3.0`",
        );
    }

    #[test]
    fn when_it_lacks_the_windows_signature_then_publishing_refuses_naming_it_and_sign_updates() {
        let sandbox = lacking(&[WINDOWS_SIGNATURE]);
        refuses(&sandbox, &format!("lacks {WINDOWS_SIGNATURE},"));
        refuses(&sandbox, "`scripts/release/sign-updates.sh ");
    }

    // The upload stopped between the platforms. Signing again changes the
    // Windows signature, so the Windows files there go too.
    #[test]
    fn when_it_lacks_only_the_macs_files_then_publishing_refuses_naming_the_windows_ones_to_delete()
    {
        let (windows, macos) = UPDATE_FILES.split_at(3);
        let sandbox = lacking(macos);
        refuses(&sandbox, &format!("lacks {},", macos.join(" ")));
        refuses_replacing_both(&sandbox, windows);
    }

    #[test]
    fn when_it_lacks_only_the_windows_files_then_publishing_refuses_naming_the_macs_to_delete() {
        let (windows, macos) = UPDATE_FILES.split_at(3);
        refuses_replacing_both(&lacking(windows), macos);
    }

    #[test]
    fn when_it_lacks_both_platforms_files_then_publishing_refuses_with_nothing_to_delete() {
        let result = publish(&lacking(&UPDATE_FILES), &["v0.3.0", "--publish"]);
        assert!(
            !result.success && !result.stderr.contains("delete"),
            "{}",
            result.stderr
        );
    }

    // A new run starts only from a draft without files, so once there are
    // some, the run that attached them goes on.
    #[test]
    fn when_it_holds_some_files_then_the_refusal_names_the_rerun() {
        refuses(
            &lacking(&[LINUX_DEB]),
            "`gh run rerun <run id> --failed --repo Hexsis-LLC/orc-notes`",
        );
    }

    #[test]
    fn when_it_holds_no_file_then_the_refusal_names_the_workflow() {
        refuses(
            &lacking(&FILES),
            "`gh workflow run release.yml --repo Hexsis-LLC/orc-notes --ref v0.3.0`",
        );
    }
}

mod given_a_draft_whose_files_are_wrong {
    use super::*;

    #[test]
    fn when_it_also_holds_another_file_then_publishing_refuses_naming_it() {
        let sandbox = drafted();
        let mut names = FILES.to_vec();
        names.push("notes.txt");
        holding(&sandbox, &names);
        refuses(&sandbox, "beyond the release's own: notes.txt");
    }

    #[test]
    fn when_the_archive_isnt_what_its_sums_give_then_publishing_refuses_replacing_both_updates() {
        let sandbox = drafted();
        sandbox.answer(&format!("release-files/{ARCHIVE}"), "another archive");
        refuses(&sandbox, &format!("holds a {ARCHIVE} whose digest"));
        refuses_replacing_both(&sandbox, &UPDATE_FILES);
    }

    #[test]
    fn when_the_rpm_isnt_what_its_sums_give_then_publishing_refuses_naming_its_delete() {
        let sandbox = drafted();
        sandbox.answer(&format!("release-files/{LINUX_RPM}"), "another rpm");
        refuses(
            &sandbox,
            &format!(
                "`gh release delete-asset v0.3.0 {LINUX_RPM} --repo Hexsis-LLC/orc-notes --yes`"
            ),
        );
    }

    #[test]
    fn when_the_installer_isnt_what_its_sums_give_then_publishing_refuses_replacing_both_updates() {
        let sandbox = drafted();
        sandbox.answer(
            &format!("release-files/{WINDOWS_INSTALLER}"),
            "another installer",
        );
        refuses(
            &sandbox,
            &format!("holds a {WINDOWS_INSTALLER} whose digest"),
        );
        refuses_replacing_both(&sandbox, &UPDATE_FILES);
    }

    #[test]
    fn when_the_windows_signature_isnt_what_its_sums_give_then_publishing_refuses_naming_it() {
        let sandbox = drafted();
        sandbox.answer(
            &format!("release-files/{WINDOWS_SIGNATURE}"),
            "another signature",
        );
        refuses(
            &sandbox,
            &format!("holds a {WINDOWS_SIGNATURE} whose digest"),
        );
    }

    #[test]
    fn when_the_macs_signature_doesnt_verify_then_publishing_refuses_naming_the_apps_key() {
        let sandbox = drafted();
        sandbox.answer("bad-signature", ARCHIVE);
        refuses(&sandbox, &format!("{ARCHIVE} that isn't signed by the key"));
        refuses(&sandbox, "packaging/updater/update-key.pub");
    }

    #[test]
    fn when_the_windows_signature_doesnt_verify_then_publishing_refuses_naming_the_apps_key() {
        let sandbox = drafted();
        sandbox.answer("bad-signature", WINDOWS_INSTALLER);
        refuses(
            &sandbox,
            &format!("{WINDOWS_INSTALLER} that isn't signed by the key"),
        );
        refuses(&sandbox, "packaging/updater/update-key.pub");
    }

    #[test]
    fn when_either_signature_doesnt_verify_then_publishing_refuses_replacing_both_updates() {
        for update in [ARCHIVE, WINDOWS_INSTALLER] {
            let sandbox = drafted();
            sandbox.answer("bad-signature", update);
            refuses_replacing_both(&sandbox, &UPDATE_FILES);
        }
    }
}

// Each platform's updater reads its own entry, so one wrong entry leaves that
// platform's installed apps unable to update.
mod given_a_draft_whose_manifest_is_wrong {
    use super::*;

    #[test]
    fn when_it_names_another_version_then_publishing_refuses_naming_it() {
        let sandbox = drafted_with("/version", json!("9.9.9"));
        refuses(&sandbox, "a latest.json that is wrong in version:");
    }

    #[test]
    fn when_an_entry_names_another_file_then_publishing_refuses_naming_the_platform() {
        for platform in ["darwin-aarch64", "windows-x86_64"] {
            let sandbox = drafted_with(
                &format!("/platforms/{platform}/url"),
                json!("https://example.com/other"),
            );
            refuses(
                &sandbox,
                &format!("a latest.json that is wrong in {platform}:"),
            );
        }
    }

    #[test]
    fn when_an_entry_holds_another_signature_then_publishing_refuses_naming_the_platform() {
        for platform in ["darwin-x86_64-app", "windows-x86_64"] {
            let sandbox = drafted_with(
                &format!("/platforms/{platform}/signature"),
                json!("another"),
            );
            refuses(
                &sandbox,
                &format!("a latest.json that is wrong in {platform}:"),
            );
        }
    }

    // As after signing again and attaching only the Mac's files.
    #[test]
    fn when_the_windows_signature_isnt_the_drafts_then_publishing_refuses_replacing_both_updates() {
        let sandbox = drafted_with("/platforms/windows-x86_64/signature", json!("another"));
        refuses_replacing_both(&sandbox, &UPDATE_FILES);
    }

    #[test]
    fn when_windows_has_the_macs_entry_then_publishing_refuses_naming_it() {
        let macos = manifest()["platforms"]["darwin-aarch64"].clone();
        let sandbox = drafted_with("/platforms/windows-x86_64", macos);
        refuses(&sandbox, "wrong in windows-x86_64:");
    }

    #[test]
    fn when_it_has_no_windows_entry_then_publishing_refuses_naming_it() {
        let mut manifest = manifest();
        manifest["platforms"]
            .as_object_mut()
            .unwrap()
            .remove("windows-x86_64");
        let sandbox = drafted_with_manifest(&manifest.to_string());
        refuses(&sandbox, "wrong in windows-x86_64:");
    }

    // On Linux the system package manager delivers updates.
    #[test]
    fn when_it_has_an_entry_for_linux_then_publishing_refuses_naming_it() {
        let mut manifest = manifest();
        let macos = manifest["platforms"]["darwin-aarch64"].clone();
        manifest["platforms"]["linux-x86_64"] = macos;
        let sandbox = drafted_with_manifest(&manifest.to_string());
        refuses(&sandbox, "wrong in linux-x86_64:");
    }

    #[test]
    fn when_it_isnt_json_then_publishing_refuses_naming_it() {
        refuses(
            &drafted_with_manifest("not JSON"),
            "a latest.json that is wrong in its JSON:",
        );
    }
}

#[test]
fn given_no_release_when_publishing_then_it_refuses_naming_how_to_make_the_draft() {
    refuses(
        &tagged(),
        "`gh release create v0.3.0 --repo Hexsis-LLC/orc-notes --draft",
    );
}

#[test]
fn given_the_release_published_when_publishing_again_then_it_succeeds_changing_nothing() {
    let sandbox = drafted();
    sandbox.answer("release-state", "published");
    let result = publish(&sandbox, &["v0.3.0", "--publish"]);
    assert!(result.success && !published(&sandbox), "{}", result.stderr);
}

// Publishing makes a release the latest, which people install. Compared as
// text, 0.9.0 would be newer than 0.12.0.
mod given_the_draft_and_other_published_releases {
    use super::*;

    fn with_releases(tags: &str) -> Sandbox {
        let sandbox = drafted();
        sandbox.answer("release-notes", "What changed.");
        sandbox.answer("releases", tags);
        sandbox
    }

    #[test]
    fn when_a_newer_one_is_out_then_publishing_refuses_naming_it_and_what_to_do() {
        let sandbox = with_releases("v0.2.0\nv0.12.0\nv0.9.0\n");
        refuses(&sandbox, "v0.12.0 is already published and is newer");
        refuses(&sandbox, "release its changes as a version after 0.12.0");
        refuses(
            &sandbox,
            "`gh release delete v0.3.0 --repo Hexsis-LLC/orc-notes --yes`",
        );
    }

    #[test]
    fn when_a_newer_one_is_out_then_the_check_before_signing_refuses_naming_it() {
        let result = publish(&with_releases("v0.12.0\n"), &["v0.3.0", "--before-signing"]);
        assert!(
            !result.success && result.stderr.contains("v0.12.0 is already published"),
            "{}",
            result.stderr
        );
    }

    // Another tag's run publishes while this one downloads and checks.
    #[test]
    fn when_a_newer_one_comes_out_during_the_checks_then_publishing_refuses_naming_it() {
        let sandbox = with_releases("v0.2.0\n");
        sandbox.answer("releases-later", "v0.12.0\nv0.2.0\n");
        refuses(&sandbox, "v0.12.0 is already published and is newer");
    }

    #[test]
    fn when_only_older_ones_are_out_then_it_publishes() {
        let sandbox = with_releases("v0.2.9\nv0.0.12\n");
        let result = publish(&sandbox, &["v0.3.0", "--publish"]);
        assert!(result.success && published(&sandbox), "{}", result.stderr);
    }
}

// Each is refused before an owner is asked, and again before anything is
// signed.
mod given_a_draft_before_signing {
    use super::*;

    /// The tag's draft with notes and `names` as its files.
    fn holding_files(names: &[&str]) -> Sandbox {
        let sandbox = drafted();
        sandbox.answer("release-notes", "What changed.");
        if names.is_empty() {
            sandbox.answer("release-assets", "");
        } else {
            holding(&sandbox, names);
        }
        sandbox
    }

    fn check(sandbox: &Sandbox, attempt: &str) -> Run {
        check_with(sandbox, "--before-signing", attempt)
    }

    fn check_with(sandbox: &Sandbox, option: &str, attempt: &str) -> Run {
        publish_with(
            sandbox,
            &["v0.3.0", option],
            &[("GITHUB_RUN_ATTEMPT", attempt), ("GITHUB_RUN_ID", "42")],
        )
    }

    fn check_refuses(sandbox: &Sandbox, attempt: &str, reason: &str) {
        refused(check(sandbox, attempt), reason);
    }

    fn refused(result: Run, reason: &str) {
        assert!(
            !result.success && result.stdout.is_empty() && result.stderr.contains(reason),
            "{}{}",
            result.stdout,
            result.stderr
        );
    }

    #[test]
    fn when_there_is_none_then_it_refuses_naming_how_to_make_it() {
        check_refuses(
            &tagged(),
            "1",
            "`gh release create v0.3.0 --repo Hexsis-LLC/orc-notes --draft",
        );
    }

    #[test]
    fn when_its_notes_are_blank_then_it_refuses_naming_how_to_add_them() {
        let sandbox = holding_files(&[]);
        sandbox.answer("release-notes", " \n\n");
        check_refuses(
            &sandbox,
            "1",
            "`gh release edit v0.3.0 --repo Hexsis-LLC/orc-notes --notes-file <notes>`",
        );
    }

    #[test]
    fn when_it_holds_no_file_then_the_release_is_to_be_signed() {
        let result = check(&holding_files(&[]), "1");
        assert_eq!(result.stdout, "sign\n", "{}", result.stderr);
    }

    #[test]
    fn when_it_holds_a_file_that_isnt_the_releases_then_it_refuses_naming_it() {
        check_refuses(
            &holding_files(&["notes.txt"]),
            "2",
            "beyond the release's own: notes.txt",
        );
    }

    // Another build made it, and a run publishes only its own.
    #[test]
    fn when_a_first_attempt_finds_a_file_then_it_refuses_naming_the_ways_on() {
        let sandbox = holding_files(&[LINUX_DEB]);
        for way in [
            "`gh run rerun <run id> --failed --repo Hexsis-LLC/orc-notes`",
            "`scripts/release/publish-release.sh v0.3.0 --publish`",
            "`for file in orc-notes_amd64.deb; do gh release delete-asset v0.3.0",
            "`gh run rerun 42 --failed --repo Hexsis-LLC/orc-notes`",
        ] {
            check_refuses(&sandbox, "1", way);
        }
    }

    #[test]
    fn when_a_rerun_finds_only_linux_files_then_the_release_is_to_be_signed() {
        let result = check(&holding_files(&[LINUX_TARBALL, LINUX_DEB]), "2");
        assert_eq!(result.stdout, "sign\n", "{}", result.stderr);
    }

    #[test]
    fn when_a_rerun_finds_all_seven_signed_files_then_the_release_is_to_be_published() {
        let result = check(&holding_files(&UPDATE_FILES), "2");
        assert_eq!(result.stdout, "publish\n", "{}", result.stderr);
    }

    #[test]
    fn when_a_rerun_finds_some_signed_files_then_it_refuses_naming_them_to_delete() {
        check_refuses(
            &holding_files(&[LINUX_DEB, WINDOWS_INSTALLER, WINDOWS_SIGNATURE]),
            "2",
            &format!(
                "`for file in {WINDOWS_INSTALLER} {WINDOWS_SIGNATURE}; do gh release delete-asset"
            ),
        );
    }

    #[test]
    fn when_a_rerun_finds_it_published_then_only_the_tap_may_be_left() {
        let sandbox = holding_files(&FILES);
        sandbox.answer("release-state", "published");
        assert_eq!(check(&sandbox, "2").stdout, "published\n");
    }

    #[test]
    fn when_a_first_attempt_finds_it_published_then_it_refuses_naming_the_taps_command() {
        let sandbox = holding_files(&FILES);
        sandbox.answer("release-state", "published");
        check_refuses(
            &sandbox,
            "1",
            "`scripts/release/update-tap.sh v0.3.0 --push`",
        );
    }

    // The check an owner's approval waits for: only its own builds could be
    // attached later, so a rerun changes nothing.
    #[test]
    fn when_a_rerun_of_the_check_before_the_approval_finds_a_file_then_it_refuses_naming_the_delete()
     {
        refused(
            check_with(&holding_files(&[LINUX_DEB]), "--before-approval", "2"),
            "`for file in orc-notes_amd64.deb; do gh release delete-asset v0.3.0",
        );
    }

    #[test]
    fn when_a_rerun_of_the_check_before_the_approval_finds_it_published_then_it_refuses() {
        let sandbox = holding_files(&FILES);
        sandbox.answer("release-state", "published");
        refused(
            check_with(&sandbox, "--before-approval", "2"),
            "`scripts/release/update-tap.sh v0.3.0 --push`",
        );
    }

    #[test]
    fn when_it_is_checked_then_nothing_is_written_to_github() {
        let sandbox = holding_files(&[]);
        check(&sandbox, "1");
        check_with(&sandbox, "--before-approval", "1");
        let calls = sandbox.calls();
        for write in ["edit", "upload", "create", "delete"] {
            assert!(!calls.contains(&format!("gh release {write}")), "{calls}");
        }
    }
}

// GitHub lists such a file, though nobody can download it. The command must
// clear all that has to go, since each further refusal can cost an approval.
mod given_a_draft_with_a_file_whose_upload_broke_off {
    use super::*;

    /// The full draft with notes, whose files `names` broke off.
    fn setup(names: &[&str]) -> Sandbox {
        let sandbox = drafted();
        sandbox.answer("release-notes", "What changed.");
        sandbox.answer("release-broken", &format!("{}\n", names.join("\n")));
        sandbox
    }

    fn refuses_deleting(sandbox: &Sandbox, args: &[&str], broken: &str, deleted: &[&str]) {
        let result = publish_with(sandbox, args, &[("GITHUB_RUN_ATTEMPT", "2")]);
        let command = format!(
            "`for file in {}; do gh release delete-asset",
            deleted.join(" ")
        );
        assert!(
            !result.success
                && result
                    .stderr
                    .contains(&format!("holds {broken}, whose upload broke off"))
                && result.stderr.contains(&command),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_a_rerun_finds_a_signed_one_then_it_refuses_naming_every_signed_file_to_delete() {
        refuses_deleting(
            &setup(&["SHA256SUMS"]),
            &["v0.3.0", "--before-signing"],
            "SHA256SUMS",
            &UPDATE_FILES,
        );
    }

    #[test]
    fn when_a_rerun_finds_a_linux_one_then_it_refuses_naming_only_that_one_to_delete() {
        refuses_deleting(
            &setup(&[LINUX_RPM]),
            &["v0.3.0", "--before-signing"],
            LINUX_RPM,
            &[LINUX_RPM],
        );
    }

    #[test]
    fn when_both_kinds_broke_off_then_checking_names_all_of_them_to_delete_at_once() {
        refuses_deleting(
            &setup(&[LINUX_RPM, "latest.json"]),
            &["v0.3.0"],
            &format!("latest.json {LINUX_RPM}"),
            &[&[LINUX_RPM], UPDATE_FILES.as_slice()].concat(),
        );
    }

    #[test]
    fn when_checking_then_it_refuses_naming_the_delete() {
        refuses_deleting(
            &setup(&[WINDOWS_INSTALLER]),
            &["v0.3.0"],
            WINDOWS_INSTALLER,
            &UPDATE_FILES,
        );
    }

    #[test]
    fn when_publishing_then_it_refuses_and_publishes_nothing() {
        refuses(&setup(&[LINUX_DEB]), "whose upload broke off");
    }

    // Another build made them all.
    #[test]
    fn when_checking_before_the_approval_then_it_refuses_naming_every_file_to_delete() {
        let files = [
            &FILES[..4],
            &[LINUX_TARBALL, LINUX_DEB, LINUX_RPM, LINUX_SUMS],
            &[WINDOWS_INSTALLER, WINDOWS_SIGNATURE, WINDOWS_SUMS],
        ]
        .concat();
        refuses_deleting(
            &setup(&[LINUX_DEB]),
            &["v0.3.0", "--before-approval"],
            LINUX_DEB,
            &files,
        );
    }
}

// The release workflow's dry run has builds, and no draft.
mod given_built_files_and_no_draft {
    use super::*;

    /// Checks the draft's files as a build's folder, with `env`.
    fn check(sandbox: &Sandbox, env: &[(&str, &str)]) -> Run {
        let folder = sandbox.path().join("release-files");
        publish_with(
            sandbox,
            &["v0.3.0", "--files", folder.to_str().unwrap()],
            env,
        )
    }

    #[test]
    fn when_they_are_complete_then_checking_them_passes_without_asking_github() {
        let sandbox = drafted();
        let result = check(&sandbox, &[]);
        assert!(
            result.success && !sandbox.calls().contains("gh "),
            "{}{}",
            result.stderr,
            sandbox.calls()
        );
    }

    #[test]
    fn when_one_is_missing_then_checking_them_refuses_naming_it() {
        let sandbox = drafted();
        std::fs::remove_file(sandbox.path().join("release-files").join(LINUX_RPM)).unwrap();
        let result = check(&sandbox, &[]);
        assert!(
            !result.success && result.stderr.contains(&format!("lacks {LINUX_RPM},")),
            "{}",
            result.stderr
        );
    }

    #[test]
    fn when_a_throwaway_key_is_named_then_it_checks_the_signatures_with_that_one() {
        let sandbox = drafted();
        check(&sandbox, &[("RELEASE_PUBLIC_KEY_FILE", "throwaway.pub")]);
        assert!(
            sandbox
                .calls()
                .contains("release-tools verify-signature --public-key-file throwaway.pub"),
            "{}",
            sandbox.calls()
        );
    }
}

// Only a dry run's files may be checked with another key than the app's.
#[test]
fn given_a_draft_when_publishing_with_another_key_named_then_it_still_uses_the_apps() {
    let sandbox = drafted();
    publish_with(
        &sandbox,
        &["v0.3.0", "--publish"],
        &[("RELEASE_PUBLIC_KEY_FILE", "throwaway.pub")],
    );
    let calls = sandbox.calls();
    assert!(
        calls.contains("--public-key-file packaging/updater/update-key.pub")
            && !calls.contains("throwaway.pub"),
        "{calls}"
    );
}

/// Publishing refuses, saying to delete `held`, the files of either update the
/// draft holds, sign once, and attach both platforms' files.
fn refuses_replacing_both(sandbox: &Sandbox, held: &[&str]) {
    for step in [
        format!(
            "`for file in {}; do gh release delete-asset v0.3.0 \"$file\" --repo Hexsis-LLC/orc-notes --yes; done`",
            held.join(" ")
        ),
        "rerun the release run's `sign and publish` job".to_owned(),
        "sign once with `scripts/release/sign-updates.sh target/release-bundle target/release-bundle-windows`".to_owned(),
        "`scripts/release/publish-windows.sh target/release-bundle-windows v0.3.0`".to_owned(),
        "`scripts/release/publish-macos.sh target/release-bundle v0.3.0`".to_owned(),
    ] {
        refuses(sandbox, &step);
    }
}

/// Publishing refuses, saying `reason`, and publishes nothing.
fn refuses(sandbox: &Sandbox, reason: &str) {
    let result = publish(sandbox, &["v0.3.0", "--publish"]);
    assert!(
        !result.success && result.stderr.contains(reason) && !published(sandbox),
        "{}",
        result.stderr
    );
}
