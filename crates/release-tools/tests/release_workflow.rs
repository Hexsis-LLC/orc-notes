//! .github/workflows/release.yml keeps the updater's key and the right to
//! write to releases in one job that an owner approves (the owner's
//! decision, "Build each release in GitHub Actions, approved by an owner" in
//! docs/product-decisions.md).
//! These read the file's text, since what they guard is what a reviewer would
//! otherwise have to notice in it.

mod support;

use std::path::Path;

fn read(path: &str) -> String {
    std::fs::read_to_string(Path::new(support::ROOT).join(path)).unwrap()
}

fn workflow() -> String {
    read(".github/workflows/release.yml")
}

/// The text of the job `name`, up to the next job.
fn job(name: &str) -> String {
    let text = workflow();
    let jobs = text.split_once("\njobs:\n").unwrap().1;
    let start = jobs.find(&format!("  {name}:\n")).unwrap();
    let mut lines = jobs[start..].lines();
    let mut found = format!("{}\n", lines.next().unwrap());
    for line in lines {
        let next_job = line.starts_with("  ") && !line.starts_with("   ") && line.ends_with(':');
        if next_job {
            break;
        }
        found.push_str(line);
        found.push('\n');
    }
    found
}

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

    // The signing job writes to the draft; checking out needs only a read.
    #[test]
    fn then_every_job_can_only_read_but_the_signing_job_which_can_write_contents() {
        for (name, permission) in [
            ("tag", "contents: read"),
            ("macos", "contents: read"),
            ("linux", "contents: read"),
            ("windows", "contents: read"),
            ("sign", "contents: write"),
            ("sign-dry-run", "contents: read"),
        ] {
            assert_eq!(permissions(name), [permission], "{name}");
        }
    }

    #[test]
    fn then_the_signing_job_waits_in_the_release_environment() {
        assert!(job("sign").contains("\n    environment: release\n"));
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
