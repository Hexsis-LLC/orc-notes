# Plan: Release Orc Notes as .deb and .rpm packages

- Track: `release-deb-rpm`
- Spec revision: 3
- Plan revision: 3
- Status: proposed

Every phase works on the branch `feat/add-deb-rpm-packages` in this checkout, with no `worktreePath` or `branch` recorded. Every test is Given/When/Then with the `gwt-tester` skill and follows `docs/development/writing-tests.md`. Run `task fmt`, `git add`, then `task check` before each phase's commit. No task runs `sudo`, a host package manager, or the app's window on the host (NFR-001).

## Phase 1: The decisions and the ADR

- Phase dependencies: none

### Outcome

The owner's two decisions are in the register, every doc agrees with them or carries a note, and ADR 0020 records the build, the dependencies, the asset names, the container check, and how the binaries tell which family they run on (FR-001; AC-001).

- [x] T1.1 Load the `docs-governance` skill. Add the register entries "Release .deb and .rpm packages as downloads from each GitHub Release" (2026-11-30, with the owner's three choices and the 2026-12-01 maintainer, relayed by the orchestrator) and "Require Docker to build the .deb and .rpm" (2026-12-01, "Yes, require Docker"), and Changed notes on the decisions they narrow, including "Build the sync service in Rust, sharing the core". Run the agreement search over `docs/`, `README.md`, `GLOSSARY.md`, and `skills/`; amend each current doc, other than `README.md`, that says only macOS and Arch are released or that Docker is for the sync service only; add dated notes to records and ADRs; and list every doc found, the README included, with its outcome in the phase's learning. The `.cadre/` context files change only through a later Cadre refresh; list what they need. <!-- commit: c694f6b46ac2163baa3e62c2602475f5d8760a7a -->
  - Task dependencies: none
  - Commit group: decision-and-adr
- [x] T1.2 Write `docs/adr/0020-deb-and-rpm-packages.md` with FR-002's build choice and its rejected options, FR-004's dependency rules, FR-005's floor, FR-006's version-less asset names, FR-007's run-time detection from os-release and its rejected options (build time, the package database, a marker file), and FR-010's container check in every build. Before naming a rejected option's limits, check them against that tool's documentation and record the sources. List it in `docs/adr/README.md`, and add a dated amendment note to ADR 0014 linking it. <!-- commit: c694f6b46ac2163baa3e62c2602475f5d8760a7a -->
  - Task dependencies: T1.1
  - Commit group: decision-and-adr
- [x] T1.3 User Manual Verification <!-- commit: c694f6b46ac2163baa3e62c2602475f5d8760a7a -->

- Phase completion commit: `c694f6b46ac2163baa3e62c2602475f5d8760a7a`

## Phase 2: Which package the binaries are in

- Phase dependencies: none

### Outcome

The core detects the Linux family from os-release, and every place that gives Linux install or update advice gives that family's commands; Arch and macOS give today's text (FR-007, NFR-003; AC-006, AC-007).

- [x] T2.1 In `crates/orcnotes-core/src/updates.rs`, add the Linux package family (Arch, Debian, RPM, unknown), parsed from os-release text by a pure function that matches `ID`, then each word of `ID_LIKE`, and read once per process from `/etc/os-release`, else `/usr/lib/os-release`, or, in a debug build, the file `ORCNOTES_TEST_OS_RELEASE` names. Give each family its commands (FR-007), and build `install_advice`, `newest_release_advice`, the refusal's commands, and `Status.package_update_commands` from the detected family, keeping `DELIVERY` and the Arch text unchanged. Tests cover each family, `ID_LIKE` with several words, quoted values, a missing file, and the fallback file. <!-- commit: a40b6dd33287e2f363fd17f7cc5d6c02547965e4 -->
  - Task dependencies: none
  - Commit group: core-linux-family
- [x] T2.2 Use the detected family's advice everywhere: `orcnotes update` and `update checks`, the app's update refusals (`updater.rs`, `commands.rs`, `ipc.rs`), `NOT_INSTALLED_CLI`, `SKILL_NEWER_THAN_CLI`, the skill gate, and the Linux text of `setup_prompt::install_cli`, keeping its Arch wording and its `setup_prompt_for` tests for Arch. Pin `UPDATES_FROM_PACKAGE_MANAGER`'s message and `details.commands` for every case in AC-006 in `crates/orcnotes/tests/update_linux.rs`, keeping the comment on why the advice isn't run. Add desktop and setup-prompt tests for the Debian and Fedora families, and keep every macOS test unchanged. <!-- commit: d57efd4058a37bb402ca43802c8c26ca27a9c849 -->
  - Task dependencies: T2.1
  - Commit group: advice-everywhere
- [x] T2.3 Update `skills/orcnotes/SKILL.md`'s Linux install text and its `UPDATES_FROM_PACKAGE_MANAGER` and `SKILL_NEWER_THAN_CLI` rows for the three families, and update the front end's Linux fixtures and tests only where they assumed one family. Run the `svelte-autofixer` on any Svelte component that changes. <!-- commit: d57efd4058a37bb402ca43802c8c26ca27a9c849 -->
  - Task dependencies: T2.2
  - Commit group: advice-everywhere
- [x] T2.4 User Manual Verification <!-- commit: d57efd4058a37bb402ca43802c8c26ca27a9c849 -->

- Phase completion commit: `d57efd4058a37bb402ca43802c8c26ca27a9c849`

## Phase 3: Building and checking the packages

- Phase dependencies: none

### Outcome

`build-linux.sh` builds a reproducible `.deb` and `.rpm` from the tarball's staged files, with dependencies proved from the binaries and the glibc floor enforced, and checks both in containers before it writes anything to publish (FR-002 to FR-006, FR-008, FR-010, NFR-006; AC-002 to AC-005, and AC-010's tests).

- [x] T3.1 Add an ELF reader to `crates/release-tools`: each binary's `NEEDED` sonames, and the glibc and libgcc symbol versions it requires with each entry's weak flag. Add the dependency rules: the `.rpm`'s requirements, the `.deb`'s from a reviewed soname table in `packaging/deb/`, the refusals for an unmapped soname and a stale entry, and the glibc floor of 2.35. Tests use the test binary itself and small ELF fixtures made in the test. <!-- commit: 3853e3130fd50f2e7242d401729a150a25d130cd -->
  - Task dependencies: none
  - Commit group: elf-and-dependencies
- [x] T3.2 Add `release-tools deb`: from the staged folder, the version, the commit time, and `packaging/deb/control.in`, write `orc-notes_amd64.deb` as an `ar` archive of `debian-binary`, `control.tar.gz` (with `control` and `md5sums`), and `data.tar.gz`, with FR-003's files and maintainer, root ownership, the commit's time, and `Installed-Size`. Tests read the archive back and check its members, control fields, file list, modes, and that two runs give the same bytes. <!-- commit: 55dca751a7aae4bc5dd239a9a526ec42b6cfeab6 -->
  - Task dependencies: T3.1
  - Commit group: deb-writer
- [x] T3.3 Add `release-tools rpm`: write `orc-notes.x86_64.rpm` with the `rpm` crate, FR-003's files, licence flag, packager, and vendor, FR-004's requirements, the commit's time, and no scriptlets. Tests read it back with the `rpm` crate and check its name, version, release, architecture, packager, requirements, file list, modes, and reproducibility. <!-- commit: 04abbe7c3865b01e0881b83be30aef97dcd63b72 -->
  - Task dependencies: T3.1
  - Commit group: rpm-writer
- [x] T3.4 Write `scripts/release/try-linux-packages.sh <out dir>` and the check it runs in each container, with FR-010's systems and checks, `--rm` containers, the packages mounted read-only, and refusals for a missing Docker or an unreachable daemon. Test the host script's refusals, the images it runs, and its mounts with a stand-in `docker` in `crates/release-tools/tests/`. Where the check names the desktop file's second link scheme, add a line rule with its reason to `scripts/check-names.allow`. <!-- commit: 359fc2f5a8dcbd88f00aed097909be86b1997e7c -->
  - Task dependencies: none
  - Commit group: container-check
- [x] T3.5 Call the writers from `scripts/release/build-linux.sh` after the tarball, from the same staged files, before the stage is deleted; check their file lists and that their binaries match the tarball's; add both to `SHA256SUMS-linux-x86_64`; add Docker to the preflight; and run `try-linux-packages.sh` on the packages before writing `build-info`. Add `RELEASE_KEEP_PACKAGES=1` to `dry-run-linux.sh`. Extend `crates/release-tools/tests/build_linux.rs` with stand-ins for the new steps and refusals, including a failing container check that leaves nothing to publish. <!-- commit: 6c8960f63efd330212835c9456f7ddf49b3c0746 -->
  - Task dependencies: T3.2, T3.3, T3.4
  - Commit group: build-linux-packages
- [x] T3.6 User Manual Verification <!-- commit: 4b33b38856cb4978eb30ec56315faa8e4f4f46ed -->

- Phase completion commit: `4b33b38856cb4978eb30ec56315faa8e4f4f46ed`

## Phase 4: Publishing the packages

- Phase dependencies: P3

### Outcome

The release scripts attach and check the four Linux files with today's guarantees (FR-009, NFR-005; AC-008, AC-009).

- [x] T4.1 Extend `scripts/release/publish-linux.sh` to the four Linux files, with the digest check for each, and its tests in `crates/release-tools/tests/publish_linux.rs`: attach all, refuse other bytes before any upload, upload only what's missing, check each upload, and rerun with no change. Mutation-check each new guard, running `bash -n` on each mutated script. <!-- commit: e684eaf7c2e22f3699893ddde0e954334d550e0b -->
  - Task dependencies: none
  - Commit group: publish-packages
- [x] T4.2 Extend `scripts/release/publish-release.sh --publish` to accept all four Linux files or none, refusing a partial set naming `publish-linux.sh` and a digest that disagrees with `SHA256SUMS-linux-x86_64`, and confirm `update-aur.sh` reads the tarball's digest from the three-line file, with tests in `publish_release.rs` and `update_aur.rs`. <!-- commit: e684eaf7c2e22f3699893ddde0e954334d550e0b -->
  - Task dependencies: T4.1
  - Commit group: publish-packages
- [x] T4.3 User Manual Verification <!-- commit: e684eaf7c2e22f3699893ddde0e954334d550e0b -->

- Phase completion commit: `e684eaf7c2e22f3699893ddde0e954334d550e0b`

## Phase 5: The dry run in containers

- Phase dependencies: P2, P3

### Outcome

A dry run on this machine builds both packages with the detected-family advice and passes the container check on all seven systems, and a dated record keeps the evidence (FR-010; AC-002, AC-003, AC-004, AC-010).

- [x] T5.1 Run `scripts/release/dry-run-linux.sh` on this machine twice from one commit, with `RELEASE_KEEP_PACKAGES=1` on the second, and compare the two runs' packages byte for byte. Fix what it finds in the phase that owns it, through the plan. <!-- commit: da89954d2f72ec483990d06b28eb42b12e42e421 -->
  - Task dependencies: none
  - Commit group: container-evidence
- [x] T5.2 Write `docs/qualification/linux-packages-<date>.md`, dated the run's day, with each image's digest, each check's result, the installed version, and the reproducibility comparison, and list it in `docs/README.md`. <!-- commit: da89954d2f72ec483990d06b28eb42b12e42e421 -->
  - Task dependencies: T5.1
  - Commit group: container-evidence
- [x] T5.3 User Manual Verification <!-- commit: da89954d2f72ec483990d06b28eb42b12e42e421 -->

- Phase completion commit: `da89954d2f72ec483990d06b28eb42b12e42e421`

## Phase 6: Docs and the pull request

- Phase dependencies: P1, P4, P5

### Outcome

The install, release, and setup docs describe both packages and Docker, the README is unchanged, review round 1's findings are fixed and the packages checked again in containers, `task check` passes, and one pull request to `main` is open (FR-003, FR-005, FR-007, FR-010, FR-011, NFR-003, NFR-007; AC-006, AC-010, AC-011, AC-012).

- [x] T6.1 Write the "Debian and Ubuntu" and "Fedora and RHEL" sections of `docs/operations/install.md`, the two packages and the container check in `docs/operations/release.md` (the parts, the published files, the refusals, the Linux build and dry run, and Cut a release), and Docker for the Linux build in `docs/development/setup.md`. Leave `README.md` unchanged, and write its proposed install text for the two packages into the phase's learning for the orchestrator's separate brief. Check every touched link and anchor resolves. <!-- commit: 5f52acd600dafddd0f325c3efda8895ceaa33250 -->
  - Task dependencies: none
  - Commit group: docs
- [x] T6.2 Fix PR #88 review round 1's code findings, each with a Given/When/Then test, in `task check`: H1, gate every test that reads the test binary as ELF to Linux, or give it an ELF fixture it builds, and check nothing else in the PR assumes Linux; M2, add the RHEL-like family (`ID` or `ID_LIKE` `rhel`, not Fedora itself), whose `UPDATES_FROM_PACKAGE_MANAGER` message, not its commands, says EPEL and CRB must be enabled, pointing at `install.md`, and update the skill; L1, count documented `GLIBC_ABI_*` markers by the version that introduced them (`GLIBC_ABI_DT_RELR` as 2.36) and refuse any other strong `GLIBC_*` name that isn't numbered; L2, make the `.rpm` own `/usr/share/licenses/orc-notes`; L3, refuse `TRY_LINUX_IMAGES` in `build-linux.sh` unless `RELEASE_DRY_RUN=1`; L4, give a Fedora Atomic system (`/run/ostree-booted`, or the file `ORCNOTES_TEST_OSTREE_BOOTED` names in a debug build) the release page's advice; L9, test that `build-linux.sh` with no `docker` on `PATH` refuses with the pacman command and builds nothing; L10, test `status_on` on the Debian family; L11, install with the advice's own `apt install -y ./…` in the container check. <!-- commit: 0481f699f44daef9cc77ddc2dd95fc60790dcf4c -->
  - Task dependencies: T6.1
  - Commit group: review-1-code
- [x] T6.3 Fix review round 1's doc findings: M2, RHEL 10's own CRB and EPEL commands (`subscription-manager repos --enable codeready-builder-for-rhel-10-$(arch)-rpms`, EPEL's release package, a link to EPEL's getting-started page) beside AlmaLinux's and Rocky's in `install.md`; L4, Fedora's Atomic variants unsupported in `install.md`; L5, "the four Linux files" in `release.md`; L6, link this track and its spec from the Docker decision; L7, "with EPEL and CRB" in the register, the overview, the skill, and the PR body; L8, `docs/README.md`'s entries for `install.md` and `setup.md`; L12, ADR 0020's reproducibility (no build time in the front end) and the learning's notes on T2.1's and T3.2's handoff digests. Document `TRY_LINUX_IMAGES` in `release.md`. <!-- commit: e3a1e6c0b8fe940b84194d79cdeefbdcc8b56ca8 -->
  - Task dependencies: T6.2
  - Commit group: review-1-docs
- [x] T6.4 Run `scripts/release/dry-run-linux.sh` on this machine again, since T6.2 changes the `.rpm` and the container check, and append a dated section to `docs/qualification/linux-packages-2026-12-02.md` with its image digests, results, and package digests, keeping the first run's evidence as it is. <!-- commit: c9210794759d6c3492bb4454e8a9cba7cd6518ed -->
  - Task dependencies: T6.2
  - Commit group: review-1-evidence
- [x] T6.5 Build the owner's answer to M1, "Always require Linux": `publish-release.sh --publish` publishes only when the draft holds the Mac's files and all four Linux files with matching digests, with no Mac-only path, refusing with `publish-linux.sh` and the Linux build steps; tests that it refuses the Mac's files alone and a partial Linux set and publishes all of them, with a mutation check of the guard. Record the decision in `docs/product-decisions.md` with the `docs-governance` skill, with a Changed note on the earlier text that allowed a Mac-only publish, and update `release.md`'s Cut a release and "If a step fails" so the draft waits for the Linux build, keeping `publish-linux.sh`'s attach to a published release for releases from before the rule. <!-- commit: 1c3cd7a2288093f5dcba01ff87512087c739e178 -->
  - Task dependencies: T6.4
  - Commit group: require-linux
- [x] T6.6 Merge `origin/main` into the branch if it has moved, renumbering ADR 0020 if `main` has taken it. Run `task check`, read its result, and push only a head whose check passed; open the pull request to `main` or update it, its body ending with the Claude Code line, and update its body for the changes. Don't merge it. Its review comes from the orchestrator's reviewer; fix what the review finds in the phase that owns it, through the plan. <!-- commit: 6078c86bea057cc522c62a6abe5bd1ac56694033 -->
  - Task dependencies: T6.1, T6.3, T6.4, T6.5
  - Commit group: pull-request
- [x] T6.7 User Manual Verification <!-- commit: 6078c86bea057cc522c62a6abe5bd1ac56694033 -->

- Phase completion commit: `2c61c5543064951e3d57df172557e3ba3ef67a33`

## Phase 7: Track-level User Manual Verification

### Outcome

The human verifies the complete track against the approved specification and acceptance criteria. The owner checks a package on a real Debian, Ubuntu, or Fedora desktop, from the dry run's kept packages or the next release, or waives the check (AC-013).

- [x] T7.1 User Manual Verification <!-- commit: 9bbb25d7 -->

- Phase completion commit: `9bbb25d7`

## Approval

Revision 1: the orchestrator approved digest `d445de61843aa47725acfa886dccc002d21633d8441c2ed0d5a4009a10a16d6d` on 2026-12-01, with the spec.

Revision 2, 2026-12-02: review round 1 of PR #88 adds T6.2 to T6.4 before the pull-request task (now T6.5), approved by the orchestrator under the owner's standing approval. The owner's answer to M1 may need another revision.

Revision 3, 2026-12-02: the owner's answer to M1, "Always require Linux", adds T6.5 before the pull-request task, now T6.6, approved by the orchestrator under the owner's standing approval.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
