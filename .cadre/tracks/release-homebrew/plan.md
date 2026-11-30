# Plan: Release Orc Notes through Homebrew

- Track: `release-homebrew`
- Spec revision: 1
- Plan revision: 1
- Status: proposed

Phase 1 runs now, in the planning pull request (`feat/rename-and-release`): it reviews, finishes, and records the release scaffolding the orchestrator asked for before approval, which needs no unmerged code. Phase 2 waits for PR #22 and the track `rename-orc-notes`: it switches the updater on and adds `orcnotes update`. Phase 3 waits for the owner's setup (the tap, the secrets, the public key, and working GitHub Actions billing) and runs the dry run on `main` and the secrets scan. Phase 4 is the first release, after the owner makes the repository public and gives the go to tag. Before Phase 4, the orchestrator runs a Cadre refresh that adds GitHub Actions and Homebrew to `.cadre/tech-stack.md` and the release to `.cadre/product.md`. No agent creates the tap, sets or reads a secret's value, makes the repository public, or pushes a release tag without the owner's go in that moment. Every refusal follows `.cadre/patterns/actionable-refusals.md`, every test `docs/development/writing-tests.md` and the `gwt-tester` skill, and every Svelte change uses the `svelte` MCP server and `svelte-autofixer`. Every phase ends with `task check` passing.

## Phase 1: Release scaffolding, docs, and the decision

- Phase dependencies: none

### Outcome

The register records the owner's release decision, the operations docs say how to install and how to release, and the workflow, scripts, cask template, and `release-tools` exist and are tested, with a dry-run mode that builds and packages without publishing. Manual verification: read the register entry, `docs/operations/release.md`, and `docs/operations/install.md` against the spec; read the workflow and scripts; run `cargo test -p release-tools`; run the dry run (on a `macos-26` runner once billing allows, or on a Mac with the desktop app merged into a throwaway branch, without `try-cask.sh`); `task check` passes.

- [ ] T1.1 Review the register entry "Release Orc Notes unsigned through our own Homebrew tap", add a dated Changed note recording the owner's answers of 2026-11-29 (the spec's Additional Information), and review its Changed notes on "Ship one bundle from GitHub Releases, macOS first", "Host OR Notes on GitHub", and "Build OR Notes as a Tauri desktop app and a Rust CLI over SQLite", and the Open question, against FR-001; run the agreement search over every doc and `.cadre/` file and record each outcome; amend `docs/product/overview.md`'s Distribution section and `update` line to agree (FR-001, AC-001).
  - Task dependencies: none
  - Commit group: decision
- [ ] T1.2 Review `crates/release-tools` (version and tag, manifest with both architectures' keys, cask with exactly two placeholders, signature check against Tauri's base64 minisign format) and its Given/When/Then tests and fixtures against FR-002, FR-005, FR-009, and NFR-004; fix what doesn't match (AC-002).
  - Task dependencies: none
  - Commit group: tools
- [ ] T1.3 Review `packaging/homebrew/orc-notes.rb.in` against FR-002 and FR-003, and confirm it passes `brew style` and `brew audit --cask --strict` in a throwaway local tap (FR-002).
  - Task dependencies: T1.2
  - Commit group: tools
- [ ] T1.4 Review `.github/workflows/release.yml`, `.github/actions/setup-macos-build`, `scripts/release/build-macos.sh`, `try-cask.sh`, `publish-release.sh`, and `update-tap.sh` against FR-004 to FR-008 and NFR-001 to NFR-003: triggers, the `dry-run`, `build`, and `publish` jobs and the `release` environment, pinned actions, permissions, the asdf bootstrap, the refusals, the dry run's throwaway key and local install, the draft-then-publish release and its safe rerun, and the token's handling; run the dry run as the phase outcome says and record its result, including any failure only a runner can show (FR-004 to FR-007, AC-003).
  - Task dependencies: T1.3
  - Commit group: workflow
- [ ] T1.5 Review `docs/operations/release.md` and `docs/operations/install.md` against FR-003, FR-008, and FR-012, with every secret's exact creation steps, and their entries in `docs/README.md`; write ADR 0013, "Release pipeline: universal build, ad-hoc signing, static updater manifest, and the tap", and list it in `docs/adr/README.md` (FR-003, FR-008, FR-012, AC-004).
  - Task dependencies: T1.4
  - Commit group: docs
- [ ] T1.6 User Manual Verification

- Phase completion commit: pending

## Phase 2: Switch the updater on and add `orcnotes update`

- Phase dependencies: P1

### Outcome

The app checks for, verifies, downloads, and installs updates from the latest GitHub Release, and `orcnotes update` hands off to it, with the CLI making no network request. Manual verification: run the AC-005 test build against a local manifest and install a newer test bundle, then refuse one signed with another key; run `orcnotes update` from a bundled CLI and from a `task install` build and follow each refusal; `task check` passes.

- [ ] T2.1 Confirm PR #22 has merged and the track `rename-orc-notes` is completed; merge `origin/main` into the track branch (never rebase); run `task setup` and `task check`; confirm the names (`Orc Notes`, `orcnotes`, `com.hexsis.orcnotes`, `Hexsis-LLC/orc-notes`) and the files ADR 0011 names. Stop and ask the owner if either isn't true (spec Dependencies).
  - Task dependencies: none
  - Commit group: start
- [ ] T2.2 Ask the owner for the updater's public key (the contents of the `.pub` file `pnpm tauri signer generate` wrote, never the private key); commit it as `packaging/updater/update-key.pub`; make `updates::UPDATER_PUBLIC_KEY` read it at compile time; set `UPDATER_ENDPOINT`; a test that the release's signature check and the app read the same file (FR-008, FR-009).
  - Task dependencies: T2.1
  - Commit group: updater
- [ ] T2.3 Set `updates::ENABLED` to true; connect `AppReleaseSource` to the plugin's check; register the plugin; run the check at most once a day while the switch is on, writing the newest release to `settings.json`; enable Settings' update actions and keep `DISABLED_REASON` for checks turned off; keep the CSP and capabilities free of remote origins and the network test passing; tests with a counting release source, and the AC-005 test build (FR-009, NFR-006, AC-005).
  - Task dependencies: T2.2
  - Commit group: updater
- [ ] T2.4 Handle `orcnotes://update` in the app: check, download, verify, install, and ask the person to restart, showing progress in Settings; component and deep-link tests, including that nothing changes a session or entry (FR-010).
  - Task dependencies: T2.3
  - Commit group: update-handoff
- [ ] T2.5 Add `orcnotes update`: read the newest release from `settings.json`, hand off with `orcnotes://update`, print and return `{handed_off, from, to}`; refuse with `UPDATES_OFF`, `NOT_BUNDLED_CLI`, and `NO_CHANGE`; add the codes inside `skill_text.rs`'s range and the command to `Command::kind()`; advice-running tests; update the skill, the pinned contract, and `docs/development/cli.md` (FR-010, AC-006).
  - Task dependencies: T2.3
  - Commit group: update-handoff
- [ ] T2.6 Add the Changed note on "Show every update setting, built and switched off", and amend ADR 0011; amend the overview's CLI section for `orcnotes update` (FR-001, FR-010).
  - Task dependencies: T2.4, T2.5
  - Commit group: update-docs
- [ ] T2.7 User Manual Verification

- Phase completion commit: pending

## Phase 3: Owner setup, the dry run on `main`, and the secrets scan

- Phase dependencies: P2

### Outcome

The tap exists, the secrets are set, GitHub Actions can run macOS jobs, a dry run passes on `main` with the final names, and a dated scan shows no secret in the repository's history. Manual verification: the owner confirms each setup step; read the dry run's log, including Gatekeeper's assessment; read the scan's record; `task check` passes.

- [ ] T3.1 Ask the owner to: fix GitHub Actions billing for macOS runners; create the public tap `Hexsis-LLC/homebrew-tap` with a README; create the protected `release` environment; make the updater key and add `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, and `HOMEBREW_TAP_TOKEN` as `docs/operations/release.md` says. Wait for each confirmation; never handle a secret's value (FR-008, NFR-001).
  - Task dependencies: none
  - Commit group: owner-setup
- [ ] T3.2 Run the dry run on `main` with the final names (`gh workflow run release.yml --ref main`); fix what it finds; record the result and Gatekeeper's assessment in the phase's learning, and correct `docs/operations/install.md` if the runner shows behaviour it doesn't describe (FR-006, AC-003).
  - Task dependencies: T3.1
  - Commit group: dry-run
- [ ] T3.3 Add gitleaks to `.tool-versions` and `scripts/bootstrap.sh` (plugin repository, commit, and command), scan every branch, tag, and pull-request ref, and write `docs/qualification/secrets-scan-YYYY-MM-DD.md` with counts and paths only; bring every finding to the owner to rotate (FR-011, AC-007).
  - Task dependencies: T3.1
  - Commit group: secrets-scan
- [ ] T3.4 User Manual Verification

- Phase completion commit: pending

## Phase 4: The first release, 0.3.0

- Phase dependencies: P3

### Outcome

Orc Notes 0.3.0 is published and installs with `brew install --cask hexsis-llc/tap/orc-notes`. Manual verification: on a Mac without Orc Notes (or a fresh user account), install, open as `docs/operations/install.md` says, and run `orcnotes --version`; read the release and the tap's commit.

- [ ] T4.1 Ask the owner to make the repository public, after the scan's findings are rotated; confirm with `gh repo view --json visibility` (FR-011, FR-013, NFR-001).
  - Task dependencies: none
  - Commit group: first-release
- [ ] T4.2 Confirm the workspace version on `main` is 0.3.0; ask the owner's go; tag `v0.3.0` on `main` and push the tag; watch the workflow; confirm the release's files and the tap's cask (FR-013, AC-008).
  - Task dependencies: T4.1
  - Commit group: first-release
- [ ] T4.3 Install from the tap on a clean Mac, follow `docs/operations/install.md`, and correct it where macOS 26 differs; record an OR Notes follow-up entry for AC-009, verifying the updater from 0.3.0 at the next release (FR-003, FR-013, AC-008, AC-009).
  - Task dependencies: T4.2
  - Commit group: first-release
- [ ] T4.4 User Manual Verification

- Phase completion commit: pending

## Phase 5: Track-level User Manual Verification

### Outcome

The human verifies the complete track against the approved specification and acceptance criteria.

- [ ] T5.1 User Manual Verification

- Phase completion commit: pending

## Approval

Pending owner approval.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
