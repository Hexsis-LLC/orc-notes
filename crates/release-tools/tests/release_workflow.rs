//! .github/workflows/release.yml keeps the updater's key, the tap's deploy
//! key, and the right to publish in one job that an owner approves once (the
//! owner's decision, "Build each release in GitHub Actions, approved by an
//! owner" in docs/product-decisions.md).
//! These read the file's text, since what they guard is what a reviewer would
//! otherwise have to notice in it. release_run.rs runs the job's steps.

mod support;

use support::workflow::{Step, job, read, steps, steps_in, workflow};

/// The permissions the job `name` names.
fn permissions(name: &str) -> Vec<String> {
    let job = job(name);
    let Some((_, block)) = job.split_once("\n    permissions:\n") else {
        return Vec::new();
    };
    block
        .lines()
        .take_while(|line| line.starts_with("      "))
        .map(|line| line.trim().to_owned())
        .collect()
}

// Its token can write, and no owner approved it: the check needs that token
// only to see the draft. So it does nothing else, and an addition here needs a
// person's review (ADR 0013).
mod given_the_job_that_checks_the_draft {
    use super::*;

    #[test]
    fn then_it_only_checks_out_and_runs_the_scripts_reading_mode() {
        let found: Vec<(String, String, String)> = steps("draft")
            .into_iter()
            .map(
                |Step {
                     name, uses, run, ..
                 }| (name, uses, run),
            )
            .collect();
        assert_eq!(
            found,
            [
                ("*checkout".to_owned(), String::new(), String::new()),
                (
                    "Check that the release can be finished".to_owned(),
                    String::new(),
                    "scripts/release/publish-release.sh \"$TAG\" --before-approval\n".to_owned(),
                ),
            ]
        );
    }

    #[test]
    fn then_it_installs_and_builds_nothing_and_uses_no_cache_or_artifact() {
        let job = job("draft");
        for word in ["uses:", "cache", "artifact", "cargo", "npm", "install"] {
            assert!(!job.contains(word), "the draft's check has {word}");
        }
    }

    // `*checkout` is the first job's step.
    #[test]
    fn then_the_checkout_doesnt_keep_the_token() {
        let tag = job("tag");
        let checkout = tag
            .split_once("- &checkout\n")
            .unwrap()
            .1
            .split("\n\n")
            .next()
            .unwrap();
        assert!(
            checkout.contains("persist-credentials: false"),
            "{checkout}"
        );
    }

    #[test]
    fn then_a_dry_run_skips_it() {
        assert!(job("draft").contains("\n    if: ${{ !inputs.dry_run }}\n"));
    }
}

mod given_the_release_workflow {
    use super::*;

    #[test]
    fn then_only_a_person_or_agent_starts_it_never_a_push_or_a_pull_request() {
        let text = workflow();
        let triggers = text
            .split_once("\non:\n")
            .unwrap()
            .1
            .split_once("\npermissions:")
            .unwrap()
            .0;
        let events: Vec<&str> = triggers
            .lines()
            .filter(|line| line.starts_with("  ") && !line.starts_with("   "))
            .map(str::trim)
            .filter(|line| !line.starts_with('#'))
            .collect();
        assert_eq!(events, ["workflow_dispatch:"]);
    }

    // However it's spelled: `secrets.NAME`, `secrets['NAME']`, or
    // `toJSON(secrets)`. GitHub reads the word in any case.
    #[test]
    fn then_no_expression_outside_the_signing_job_names_the_secrets() {
        let others = workflow().replace(&job("sign"), "");
        for expression in others.split("${{").skip(1) {
            let expression = expression.split("}}").next().unwrap();
            assert!(
                !expression.to_lowercase().contains("secrets"),
                "an expression outside `sign` names the secrets: {expression}"
            );
        }
    }

    // An owner is asked to approve only what can be attached.
    #[test]
    fn then_every_build_job_fails_when_its_build_changed_the_checkout() {
        for name in ["macos", "linux", "windows"] {
            assert!(
                job(name).contains("run: scripts/release/require-clean-build.sh target/"),
                "{name}"
            );
        }
    }

    #[test]
    fn then_the_dry_run_checks_every_platforms_files_as_attaching_them_would() {
        let dry_run = job("sign-dry-run");
        for script in ["publish-macos.sh", "publish-linux.sh", "publish-windows.sh"] {
            assert!(
                dry_run
                    .lines()
                    .any(|line| line.contains(script) && line.ends_with(" --check")),
                "{script}"
            );
        }
    }

    // Installed apps on both read one latest.json.
    #[test]
    fn then_both_signing_jobs_sign_the_macs_and_the_windows_update_together() {
        for name in ["sign", "sign-dry-run"] {
            assert!(
                job(name).contains(
                    "scripts/release/sign-updates.sh target/release-bundle target/release-bundle-windows\n"
                ),
                "{name}"
            );
        }
    }

    #[test]
    fn then_a_job_that_names_no_permission_has_none() {
        assert!(workflow().contains("\npermissions: {}\n"));
    }

    // The signing job publishes the release, and GitHub shows a draft only to a
    // token that can write; checking out needs only a read.
    #[test]
    fn then_every_job_can_only_read_but_the_signing_job_and_the_drafts_check() {
        for (name, permission) in [
            ("tag", "contents: read"),
            ("draft", "contents: write"),
            ("macos", "contents: read"),
            ("linux", "contents: read"),
            ("windows", "contents: read"),
            ("sign", "contents: write"),
            ("sign-dry-run", "contents: read"),
        ] {
            assert_eq!(permissions(name), [permission], "{name}");
        }
    }

    // GitHub asks for an approval for each job that names the environment, so
    // one approval per release means one job.
    #[test]
    fn then_only_the_signing_job_waits_in_the_release_environment() {
        assert!(job("sign").contains("\n    environment: release\n"));
        assert_eq!(workflow().matches("\n    environment:").count(), 1);
    }

    // A person approves a release only once every platform's build passed, and
    // the release can be finished.
    #[test]
    fn then_the_signing_job_waits_for_the_drafts_check_and_every_build() {
        assert!(job("sign").contains("\n    needs: [tag, draft, macos, linux, windows]\n"));
    }

    // Reviewed additions only: each secret reaches the one step, or the two,
    // that use it. However else the job named one, `toJSON(secrets)` or
    // `Secrets['NAME']`, it would be one more than these.
    #[test]
    fn then_each_secret_reaches_only_the_steps_that_use_it() {
        let holders: Vec<(String, String)> = steps("sign")
            .into_iter()
            .flat_map(|step| {
                let name = step.name;
                step.env
                    .into_iter()
                    .filter(|(secret, value)| *value == format!("${{{{ secrets.{secret} }}}}"))
                    .map(move |(secret, _)| (name.clone(), secret))
            })
            .collect();
        let signs = "Sign the Mac's and the Windows update";
        let expected = [
            (
                "Check that the tap's key can write to the tap",
                "HOMEBREW_TAP_DEPLOY_KEY",
            ),
            (signs, "ORCNOTES_UPDATER_KEY"),
            (signs, "ORCNOTES_UPDATER_KEY_PASSWORD"),
            (
                "Push the cask to the Homebrew tap",
                "HOMEBREW_TAP_DEPLOY_KEY",
            ),
        ];
        assert_eq!(
            holders,
            expected.map(|(step, secret)| (step.to_owned(), secret.to_owned()))
        );
        let named: usize = job("sign")
            .lines()
            .filter(|line| !line.trim_start().starts_with('#'))
            .map(|line| line.to_lowercase().matches("secrets").count())
            .sum();
        assert_eq!(named, expected.len());
    }

    // The container that runs release-tools sees the checkout, and TMPDIR is
    // where update-tap.sh puts the key's file.
    #[test]
    fn then_no_step_with_the_taps_key_keeps_temporary_files_in_the_checkout() {
        assert!(
            !job("sign")
                .split("    steps:")
                .next()
                .unwrap()
                .contains("TMPDIR")
        );
        for step in steps("sign") {
            let has = |wanted: &str| step.env.iter().any(|(name, _)| name == wanted);
            assert!(
                !(has("HOMEBREW_TAP_DEPLOY_KEY") && has("TMPDIR")),
                "{}",
                step.name
            );
        }
    }

    #[test]
    fn then_the_dry_run_checks_the_files_and_the_cask_as_publishing_them_would() {
        let dry_run = job("sign-dry-run");
        assert!(dry_run.contains(" --files "));
        assert!(dry_run.contains(
            "scripts/release/update-tap.sh target/release-bundle/orc-notes.rb --check\n"
        ));
    }

    // It has no key, and its token can only read.
    #[test]
    fn then_the_dry_run_has_no_step_that_publishes_or_pushes() {
        let dry_run = job("sign-dry-run");
        for word in ["--publish", "--push", "gh release", "environment"] {
            assert!(!dry_run.contains(word), "the dry run has {word}");
        }
    }

    // Its key and token must stay out of reach of the app's dependencies, and
    // of whatever another run cached.
    #[test]
    fn then_the_signing_job_neither_builds_nor_restores_a_cache() {
        let job = job("sign");
        for word in ["cargo ", "pnpm ", "actions/cache", "setup-tools", "*tools"] {
            assert!(!job.contains(word), "the signing job has {word}");
        }
    }

    #[test]
    fn then_no_command_holds_a_value_from_the_event_or_the_ref() {
        // A `run:` block's lines are indented deeper than its key.
        let text = workflow();
        let mut run_indent = None;
        for line in text.lines() {
            let indent = line.len() - line.trim_start().len();
            if run_indent.is_some_and(|at| !line.is_empty() && indent <= at) {
                run_indent = None;
            }
            let runs = line
                .trim_start()
                .trim_start_matches("- ")
                .starts_with("run:");
            assert!(
                !(runs || run_indent.is_some()) || !line.contains("${{"),
                "a command takes an expression: {line}"
            );
            if runs {
                run_indent = Some(indent);
            }
        }
    }
}

// Were the reader to pass over one, such as `continue-on-error`, no test would
// notice a job that goes on past a refusal.
mod given_a_job_with_a_key_the_tests_dont_know {
    use super::*;

    #[test]
    #[should_panic(expected = "don't know a step's `continue-on-error: true`")]
    fn when_a_step_has_it_then_reading_the_steps_fails() {
        steps_in("  draft:\n    steps:\n      - run: check\n        continue-on-error: true\n");
    }

    #[test]
    #[should_panic(expected = "don't know a job's continue-on-error")]
    fn when_the_job_has_it_then_reading_the_steps_fails() {
        steps_in("  draft:\n    continue-on-error: true\n    steps:\n      - run: check\n");
    }
}

#[test]
fn given_the_release_workflow_and_its_setup_then_every_action_is_pinned_to_a_commit_with_its_version()
 {
    for path in [
        ".github/workflows/release.yml",
        ".github/actions/setup-tools/action.yml",
    ] {
        for line in read(path).lines() {
            let Some((_, action)) = line.split_once("uses: ") else {
                continue;
            };
            if action.starts_with("./") {
                continue;
            }
            let pinned = action
                .split_once('@')
                .and_then(|(_, rest)| rest.split_once(" # v"))
                .is_some_and(|(commit, _)| {
                    commit.len() == 40 && commit.bytes().all(|b| b.is_ascii_hexdigit())
                });
            assert!(pinned, "{path}: {action}");
        }
    }
}
