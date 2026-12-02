# Plan: Release Orc Notes as .deb and .rpm packages

- Track: `release-deb-rpm`
- Spec revision: 1
- Plan revision: 1
- Status: proposed

Every phase works on the branch `feat/add-deb-rpm-packages` in this checkout, with no `worktreePath` or `branch` recorded. Every test is Given/When/Then with the `gwt-tester` skill and follows `docs/development/writing-tests.md`. Run `task fmt`, `git add`, then `task check` before each phase's commit. No task runs `sudo`, a host package manager, or the app's window on the host (NFR-001).

## Phase 1: The decisions and the ADR

- Phase dependencies: none

### Outcome

The owner's two decisions are in the register, every doc agrees with them or carries a note, and ADR 0020 records the build, the dependencies, the asset names, the container check, and how the binaries tell which family they run on (FR-001; AC-001).

- [ ] T1.1 Load the `docs-governance` skill. Add the register entries "Release .deb and .rpm packages as downloads from each GitHub Release" (2026-11-30, with the owner's three choices and the 2026-12-01 maintainer, relayed by the orchestrator) and "Require Docker to build the .deb and .rpm" (2026-12-01, "Yes, require Docker"), and Changed notes on the decisions they narrow, including "Build the sync service in Rust, sharing the core". Run the agreement search over `docs/`, `README.md`, `GLOSSARY.md`, and `skills/`; amend each current doc, other than `README.md`, that says only macOS and Arch are released or that Docker is for the sync service only; add dated notes to records and ADRs; and list every doc found, the README included, with its outcome in the phase's learning. The `.cadre/` context files change only through a later Cadre refresh; list what they need.
  - Task dependencies: none
  - Commit group: decision-and-adr
- [ ] T1.2 Write `docs/adr/0020-deb-and-rpm-packages.md` with FR-002's build choice and its rejected options, FR-004's dependency rules, FR-005's floor, FR-006's version-less asset names, FR-007's run-time detection from os-release and its rejected options (build time, the package database, a marker file), and FR-010's container check in every build. Before naming a rejected option's limits, check them against that tool's documentation and record the sources. List it in `docs/adr/README.md`, and add a dated amendment note to ADR 0014 linking it.
  - Task dependencies: T1.1
  - Commit group: decision-and-adr
- [ ] T1.3 User Manual Verification

- Phase completion commit: pending

## Phase 2: Which package the binaries are in

- Phase dependencies: none

### Outcome

The core detects the Linux family from os-release, and every place that gives Linux install or update advice gives that family's commands; Arch and macOS give today's text (FR-007, NFR-003; AC-006, AC-007).

- [ ] T2.1 In `crates/orcnotes-core/src/updates.rs`, add the Linux package family (Arch, Debian, RPM, unknown), parsed from os-release text by a pure function that matches `ID`, then each word of `ID_LIKE`, and read once per process from `/etc/os-release`, else `/usr/lib/os-release`, or, in a debug build, the file `ORCNOTES_TEST_OS_RELEASE` names. Give each family its commands (FR-007), and build `install_advice`, `newest_release_advice`, the refusal's commands, and `Status.package_update_commands` from the detected family, keeping `DELIVERY` and the Arch text unchanged. Tests cover each family, `ID_LIKE` with several words, quoted values, a missing file, and the fallback file.
  - Task dependencies: none
  - Commit group: core-linux-family
- [ ] T2.2 Use the detected family's advice everywhere: `orcnotes update` and `update checks`, the app's update refusals (`updater.rs`, `commands.rs`, `ipc.rs`), `NOT_INSTALLED_CLI`, `SKILL_NEWER_THAN_CLI`, the skill gate, and the Linux text of `setup_prompt::install_cli`, keeping its Arch wording and its `setup_prompt_for` tests for Arch. Pin `UPDATES_FROM_PACKAGE_MANAGER`'s message and `details.commands` for every case in AC-006 in `crates/orcnotes/tests/update_linux.rs`, keeping the comment on why the advice isn't run. Add desktop and setup-prompt tests for the Debian and Fedora families, and keep every macOS test unchanged.
  - Task dependencies: T2.1
  - Commit group: advice-everywhere
- [ ] T2.3 Update `skills/orcnotes/SKILL.md`'s Linux install text and its `UPDATES_FROM_PACKAGE_MANAGER` and `SKILL_NEWER_THAN_CLI` rows for the three families, and update the front end's Linux fixtures and tests only where they assumed one family. Run the `svelte-autofixer` on any Svelte component that changes.
  - Task dependencies: T2.2
  - Commit group: advice-everywhere
- [ ] T2.4 User Manual Verification

- Phase completion commit: pending

## Phase 3: Building and checking the packages

- Phase dependencies: none

### Outcome

`build-linux.sh` builds a reproducible `.deb` and `.rpm` from the tarball's staged files, with dependencies proved from the binaries and the glibc floor enforced, and checks both in containers before it writes anything to publish (FR-002 to FR-006, FR-008, FR-010, NFR-006; AC-002 to AC-005, and AC-010's tests).

- [ ] T3.1 Add an ELF reader to `crates/release-tools`: each binary's `NEEDED` sonames, and the glibc and libgcc symbol versions it requires with each entry's weak flag. Add the dependency rules: the `.rpm`'s requirements, the `.deb`'s from a reviewed soname table in `packaging/deb/`, the refusals for an unmapped soname and a stale entry, and the glibc floor of 2.35. Tests use the test binary itself and small ELF fixtures made in the test.
  - Task dependencies: none
  - Commit group: elf-and-dependencies
- [ ] T3.2 Add `release-tools deb`: from the staged folder, the version, the commit time, and `packaging/deb/control.in`, write `orc-notes_amd64.deb` as an `ar` archive of `debian-binary`, `control.tar.gz` (with `control` and `md5sums`), and `data.tar.gz`, with FR-003's files and maintainer, root ownership, the commit's time, and `Installed-Size`. Tests read the archive back and check its members, control fields, file list, modes, and that two runs give the same bytes.
  - Task dependencies: T3.1
  - Commit group: deb-writer
- [ ] T3.3 Add `release-tools rpm`: write `orc-notes.x86_64.rpm` with the `rpm` crate, FR-003's files, licence flag, packager, and vendor, FR-004's requirements, the commit's time, and no scriptlets. Tests read it back with the `rpm` crate and check its name, version, release, architecture, packager, requirements, file list, modes, and reproducibility.
  - Task dependencies: T3.1
  - Commit group: rpm-writer
- [ ] T3.4 Write `scripts/release/try-linux-packages.sh <out dir>` and the check it runs in each container, with FR-010's systems and checks, `--rm` containers, the packages mounted read-only, and refusals for a missing Docker or an unreachable daemon. Test the host script's refusals, the images it runs, and its mounts with a stand-in `docker` in `crates/release-tools/tests/`. Where the check names the desktop file's second link scheme, add a line rule with its reason to `scripts/check-names.allow`.
  - Task dependencies: none
  - Commit group: container-check
- [ ] T3.5 Call the writers from `scripts/release/build-linux.sh` after the tarball, from the same staged files, before the stage is deleted; check their file lists and that their binaries match the tarball's; add both to `SHA256SUMS-linux-x86_64`; add Docker to the preflight; and run `try-linux-packages.sh` on the packages before writing `build-info`. Add `RELEASE_KEEP_PACKAGES=1` to `dry-run-linux.sh`. Extend `crates/release-tools/tests/build_linux.rs` with stand-ins for the new steps and refusals, including a failing container check that leaves nothing to publish.
  - Task dependencies: T3.2, T3.3, T3.4
  - Commit group: build-linux-packages
- [ ] T3.6 User Manual Verification

- Phase completion commit: pending

## Phase 4: Publishing the packages

- Phase dependencies: P3

### Outcome

The release scripts attach and check the four Linux files with today's guarantees (FR-009, NFR-005; AC-008, AC-009).

- [ ] T4.1 Extend `scripts/release/publish-linux.sh` to the four Linux files, with the digest check for each, and its tests in `crates/release-tools/tests/publish_linux.rs`: attach all, refuse other bytes before any upload, upload only what's missing, check each upload, and rerun with no change. Mutation-check each new guard, running `bash -n` on each mutated script.
  - Task dependencies: none
  - Commit group: publish-packages
- [ ] T4.2 Extend `scripts/release/publish-release.sh --publish` to accept all four Linux files or none, refusing a partial set naming `publish-linux.sh` and a digest that disagrees with `SHA256SUMS-linux-x86_64`, and confirm `update-aur.sh` reads the tarball's digest from the three-line file, with tests in `publish_release.rs` and `update_aur.rs`.
  - Task dependencies: T4.1
  - Commit group: publish-packages
- [ ] T4.3 User Manual Verification

- Phase completion commit: pending

## Phase 5: The dry run in containers

- Phase dependencies: P2, P3

### Outcome

A dry run on this machine builds both packages with the detected-family advice and passes the container check on all seven systems, and a dated record keeps the evidence (FR-010; AC-002, AC-003, AC-004, AC-010).

- [ ] T5.1 Run `scripts/release/dry-run-linux.sh` on this machine twice from one commit, with `RELEASE_KEEP_PACKAGES=1` on the second, and compare the two runs' packages byte for byte. Fix what it finds in the phase that owns it, through the plan.
  - Task dependencies: none
  - Commit group: container-evidence
- [ ] T5.2 Write `docs/qualification/linux-packages-<date>.md`, dated the run's day, with each image's digest, each check's result, the installed version, and the reproducibility comparison, and list it in `docs/README.md`.
  - Task dependencies: T5.1
  - Commit group: container-evidence
- [ ] T5.3 User Manual Verification

- Phase completion commit: pending

## Phase 6: Docs and the pull request

- Phase dependencies: P1, P4, P5

### Outcome

The install, release, and setup docs describe both packages and Docker, the README is unchanged, `task check` passes, and one pull request to `main` is open (FR-011, NFR-007; AC-011, AC-012).

- [ ] T6.1 Write the "Debian and Ubuntu" and "Fedora and RHEL" sections of `docs/operations/install.md`, the two packages and the container check in `docs/operations/release.md` (the parts, the published files, the refusals, the Linux build and dry run, and Cut a release), and Docker for the Linux build in `docs/development/setup.md`. Leave `README.md` unchanged, and write its proposed install text for the two packages into the phase's learning for the orchestrator's separate brief. Check every touched link and anchor resolves.
  - Task dependencies: none
  - Commit group: docs
- [ ] T6.2 Merge `origin/main` into the branch if it has moved, renumbering ADR 0020 if `main` has taken it. Run `task check`, read its result, and push only a head whose check passed; then open one pull request to `main`, its body ending with the Claude Code line. Don't merge it. Review it per `docs/agents/review.md` and fix what the review finds in the phase that owns it.
  - Task dependencies: T6.1
  - Commit group: pull-request
- [ ] T6.3 User Manual Verification

- Phase completion commit: pending

## Phase 7: Track-level User Manual Verification

### Outcome

The human verifies the complete track against the approved specification and acceptance criteria. The owner checks a package on a real Debian, Ubuntu, or Fedora desktop, from the dry run's kept packages or the next release, or waives the check (AC-013).

- [ ] T7.1 User Manual Verification

- Phase completion commit: pending

## Approval

Pending: the orchestrator's approval, with the spec.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
