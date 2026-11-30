# Plan: Release Orc Notes through Homebrew

- Track: `release-homebrew`
- Spec revision: 3
- Plan revision: 3
- Status: approved

Phase 1 (complete) reviewed and recorded the release scaffolding built ahead of approval. Revision 2 follows the owner's decisions of 2026-11-30: no CI, releases built and uploaded from the owner's Mac, the tap created by the orchestrator, and the updater on with the owner's key. Phase 2 replaces the GitHub Actions workflow with local scripts and docs. Phase 3 switches the updater on and adds `orcnotes update`. Phase 4 runs the local dry run through a throwaway tap and adds the secrets scan. Phase 5 is the first release, which the orchestrator runs with the owner's go. Phases 2 to 4 stack on `feat/rename-and-release` (PR #44) until it merges into `main`; the branch merges it, then `origin/main`, never rebasing. Before Phase 5, the orchestrator runs a Cadre refresh that adds Homebrew to `.cadre/tech-stack.md` and the release to `.cadre/product.md`. No builder creates the tap, pushes a tag, uploads or publishes a release, pushes to the tap, or changes the repository's visibility; the builders prepare the exact commands. Tests and dry runs never touch the owner's real data, `~/.claude`, `~/.local/bin`, `/Applications`, or real taps, and never launch a built app (NFR-005). Every refusal follows `.cadre/patterns/actionable-refusals.md`, every test `docs/development/writing-tests.md` and the `gwt-tester` skill, and every Svelte change uses the `svelte` MCP server and `svelte-autofixer`. Every phase ends with `task check` passing.

## Phase 1: Release scaffolding, docs, and the decision

- Phase dependencies: none

### Outcome

The register records the owner's release decision, the operations docs say how to install and how to release, and the workflow, scripts, cask template, and `release-tools` exist and are tested, with a dry-run mode that builds and packages without publishing. Manual verification: read the register entry, `docs/operations/release.md`, and `docs/operations/install.md` against the spec; read the workflow and scripts; run `cargo test -p release-tools`; run the dry run (on a `macos-26` runner once billing allows, or on a Mac with the desktop app merged into a throwaway branch, without `try-cask.sh`); `task check` passes.

- [x] T1.1 Review the register entry "Release Orc Notes unsigned through our own Homebrew tap", add a dated Changed note recording the owner's answers of 2026-11-29 (the spec's Additional Information), and review its Changed notes on "Ship one bundle from GitHub Releases, macOS first", "Host OR Notes on GitHub", and "Build OR Notes as a Tauri desktop app and a Rust CLI over SQLite", and the Open question, against FR-001; run the agreement search over every doc and `.cadre/` file and record each outcome; amend `docs/product/overview.md`'s Distribution section and `update` line to agree (FR-001, AC-001). <!-- commit: 367082878bae4b607cfb8a1f0ea1d7637815b6e7 -->
  - Task dependencies: none
  - Commit group: decision
- [x] T1.2 Review `crates/release-tools` (version and tag, manifest with both architectures' keys, cask with exactly two placeholders, signature check against Tauri's base64 minisign format) and its Given/When/Then tests and fixtures against FR-002, FR-005, FR-009, and NFR-004; fix what doesn't match (AC-002). <!-- commit: cab156f24563baf0e7d5fb89f90d86c42bcd7f3b -->
  - Task dependencies: none
  - Commit group: tools
- [x] T1.3 Review `packaging/homebrew/orc-notes.rb.in` against FR-002 and FR-003, and confirm it passes `brew style` and `brew audit --cask --strict` in a throwaway local tap (FR-002). <!-- commit: cab156f24563baf0e7d5fb89f90d86c42bcd7f3b -->
  - Task dependencies: T1.2
  - Commit group: tools
- [x] T1.4 Review `.github/workflows/release.yml`, `.github/actions/setup-macos-build`, `scripts/release/build-macos.sh`, `try-cask.sh`, `publish-release.sh`, and `update-tap.sh` against FR-004 to FR-008 and NFR-001 to NFR-003: triggers, the `dry-run`, `build`, and `publish` jobs and the `release` environment, pinned actions, permissions, the asdf bootstrap, the refusals, the dry run's throwaway key and local install, the draft-then-publish release and its safe rerun, and the token's handling; run the dry run as the phase outcome says and record its result, including any failure only a runner can show (FR-004 to FR-007, AC-003). <!-- commit: dde405e80a1526546ac453fe53c816dec6c03c1d -->
  - Task dependencies: T1.3
  - Commit group: workflow
- [x] T1.5 Review `docs/operations/release.md` and `docs/operations/install.md` against FR-003, FR-008, and FR-012, with every secret's exact creation steps, and their entries in `docs/README.md`; write ADR 0013, "Release pipeline: universal build, ad-hoc signing, static updater manifest, and the tap", and list it in `docs/adr/README.md` (FR-003, FR-008, FR-012, AC-004). <!-- commit: c33a07bf1c05a797f6850021e116ac2e2dfdd0e9 -->
  - Task dependencies: T1.4
  - Commit group: docs
- [x] T1.6 User Manual Verification <!-- commit: c33a07bf1c05a797f6850021e116ac2e2dfdd0e9 -->

- Phase completion commit: `c33a07bf1c05a797f6850021e116ac2e2dfdd0e9`


## Phase 2: Release from the owner's Mac

- Phase dependencies: P1

### Outcome

A release is built, checked, uploaded as a draft, published, and pushed to the tap by local scripts on the owner's Mac, with the updater's key read from the owner's files and never shown; the GitHub Actions workflow and its action are gone; the register, ADR 0013, and the operations docs say so. Manual verification: read the register's 2026-11-30 notes against the owner's words, `docs/operations/release.md`'s command list, and the scripts; run `cargo test -p release-tools`; `task check` passes.

- [x] T2.1 Confirm PR #22 has merged into `main` and the branch stacks on `origin/feat/rename-and-release` (PR #44) with the final names (`Orc Notes`, `orcnotes`, `com.hexsis.orcnotes`, `Hexsis-LLC/orc-notes`); run `task setup` and `task check`; add a dated Changed note to "Release Orc Notes unsigned through our own Homebrew tap" quoting the owner's three decisions of 2026-11-30 in their exact words, with notes on the entries they touch; run the agreement search over every doc and `.cadre/` file and record each outcome; amend `docs/product/overview.md`'s Distribution section to agree (FR-001, AC-001). <!-- commit: 580ffa9 -->
  - Task dependencies: none
  - Commit group: local-decision
- [x] T2.2 Test-first: Given/When/Then tests in `crates/release-tools` with stand-in `gh` and `git` for each script refusal and the tap and publish flows; then change `build-macos.sh` (the key and password read from `ORCNOTES_UPDATER_KEY_FILE` and `ORCNOTES_UPDATER_KEY_PASSWORD_FILE`, defaulting to `~/.orcnotes-release/`, a set `TAURI_SIGNING_PRIVATE_KEY` refused, a real release needing a clean tree and `packaging/updater/update-key.pub`, the build record, `RELEASE_DRY_RUN`, the release mark kept), `publish-release.sh` (the owner's `gh` login, the build record and tag checks, the private-repository refusal, a draft by default and `--publish` after checking its files), and `update-tap.sh` (`gh` as Git's credential helper, the missing-tap and logged-out refusals, the owner's Git identity) (FR-004, FR-005, FR-007, FR-008, FR-009, NFR-003, NFR-004, NFR-007, AC-002). <!-- commit: 460a25a -->
  - Task dependencies: T2.1
  - Commit group: local-scripts
- [x] T2.3 Test-first: change `try-cask.sh` to install into a temporary `--appdir`, refuse when Orc Notes is already installed through Homebrew or `$(brew --prefix)/bin/orcnotes` exists, run the CLI with a temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`, and always uninstall, untrust, and untap; add `scripts/release/dry-run.sh`, which makes a throwaway key in a temporary folder and runs the build as a dry run, then `try-cask.sh` (FR-006, NFR-005). <!-- commit: 460a25a -->
  - Task dependencies: T2.2
  - Commit group: local-scripts
- [x] T2.4 Delete `.github/workflows/release.yml` and `.github/actions/setup-macos-build` after confirming nothing else uses them; rewrite `docs/operations/release.md` for the local release (the parts, what is published, what each script refuses, the local dry run, the updater's key and its backup, the order before the first release, every command of a release in order, recovery, signing later); amend ADR 0013 with a dated note and `docs/operations/install.md` where it disagrees; check `docs/README.md` and every link (FR-004, FR-009, FR-012, AC-001, AC-004). <!-- commit: 201f7c9 -->
  - Task dependencies: T2.3
  - Commit group: local-docs
- [x] T2.5 User Manual Verification <!-- commit: 201f7c9 -->

- Phase completion commit: `201f7c9`

## Phase 3: Switch the updater on and add `orcnotes update`

- Phase dependencies: P2

### Outcome

The app checks for, verifies, downloads, and installs updates from the latest GitHub Release, and `orcnotes update` hands off to it, with the CLI making no network request. Manual verification: read the counting-source and once-a-day tests and the signature refusal; run `orcnotes update` from a copy of the CLI inside a temporary `Orc Notes.app` and from a `task install` build, with temporary `HOME` and `ORCNOTES_DATA_DIR`, and follow each refusal; `task check` passes.

- [x] T3.1 Commit the contents of `~/.orcnotes-release/updater.key.pub` as `packaging/updater/update-key.pub`, never reading the private key; make `updates::UPDATER_PUBLIC_KEY` read it at compile time; set `UPDATER_ENDPOINT`; a test that the release's signature check and the app read the same file (FR-009, FR-010). <!-- commit: c9af41a -->
  - Task dependencies: none
  - Commit group: updater
- [x] T3.2 Set `updates::ENABLED` to true; connect `AppReleaseSource` to the plugin's check; register the plugin with the endpoint and key; run the check at most once a day while the switch is on, writing the newest release to `settings.json`; add download and install with progress and a restart prompt to Settings; enable Settings' update actions and show the reason only for checks turned off; keep the CSP and capabilities free of remote origins and the network test passing; tests with a counting release source (FR-010, NFR-006, AC-005). <!-- commit: c9af41a -->
  - Task dependencies: T3.1
  - Commit group: updater
- [x] T3.3 Handle `orcnotes://update` in the app: open Settings and start the check, download, verification, and install, then ask the person to restart; deep-link and component tests, including that nothing changes a session or entry (FR-011). <!-- commit: bf17d18 -->
  - Task dependencies: T3.2
  - Commit group: update-handoff
- [x] T3.4 Test-first: add `orcnotes update`: read the newest release from `settings.json`, hand off with `orcnotes://update` to the app bundle the CLI is inside, print and return `{handed_off, from, to}`; refuse with `UPDATES_OFF`, `NOT_BUNDLED_CLI`, and `NO_CHANGE`; add the codes inside `skill_text.rs`'s range and the command to `Command::kind()`; advice-running tests; update the skill, the pinned contract, and `docs/development/cli.md` (FR-011, AC-006). <!-- commit: bf17d18 -->
  - Task dependencies: T3.2
  - Commit group: update-handoff
- [x] T3.5 Add the Changed note on "Show every update setting, built and switched off", and amend ADR 0011; amend the overview's CLI section for `orcnotes update` (FR-001, FR-011). <!-- commit: 2b10456 -->
  - Task dependencies: T3.3, T3.4
  - Commit group: update-docs
- [x] T3.6 User Manual Verification <!-- commit: 753d83a -->

- Phase completion commit: `753d83a`

## Phase 4: The local dry run and the secrets scan

- Phase dependencies: P3

### Outcome

A dry run passes on the owner's Mac with the final names, through a throwaway tap and a temporary app folder, and gitleaks is pinned through asdf with a dated scan of every ref. Manual verification: read the dry run's log, including `brew style`, `brew audit --cask --strict`, and Gatekeeper's assessment, and confirm the throwaway tap is gone; read the scan's record; `task check` passes.

- [x] T4.1 Run `scripts/release/dry-run.sh` on the branch with the final names; fix what it finds; record the result and Gatekeeper's assessment in the phase's learning, and correct `docs/operations/install.md` if the dry run shows behaviour it doesn't describe (FR-002, FR-006, AC-003). <!-- commit: 337aa75 -->
  - Task dependencies: none
  - Commit group: dry-run
- [x] T4.2 Add gitleaks to `.tool-versions` and `scripts/bootstrap.sh` (plugin repository, commit, and command) and `docs/development/setup.md`; scan every branch, tag, and pull-request ref and write `docs/qualification/secrets-scan-YYYY-MM-DD.md` with counts and paths only; bring every finding to the orchestrator for the owner to rotate (FR-013, AC-007). <!-- commit: 2ce4bca -->
  - Task dependencies: none
  - Commit group: secrets-scan
- [x] T4.3 User Manual Verification <!-- commit: 9b1db7d -->

- Phase completion commit: `9b1db7d`

## Phase 5: The first release

- Phase dependencies: P4

### Outcome

Orc Notes is published at the workspace version and installs with `brew install --cask hexsis-llc/tap/orc-notes`. Manual verification: on a Mac without Orc Notes (or a fresh user account), install, open as `docs/operations/install.md` says, and run `orcnotes --version`; read the release and the tap's commit.

- [x] T5.1 With the owner's go, after the rename and this track merge into `main`: the orchestrator creates the public tap `Hexsis-LLC/homebrew-tap`, reruns the secrets scan on `main` and has any finding rotated, and makes the repository public; confirm with `gh repo view --json visibility` (FR-013, FR-014, NFR-001). <!-- commit: 74ae0df1ddced7bf8d5976896193ec73fe0b940f -->
  - Task dependencies: none
  - Commit group: first-release
- [x] T5.2 With the owner's go: tag `v<workspace version>` on `main` and push the tag; build with `scripts/release/build-macos.sh`; upload the draft with `publish-release.sh`, publish it with `--publish`, and push the cask with `update-tap.sh --push`; confirm the release's files and the tap's cask (FR-014, AC-008). <!-- commit: 74ae0df1ddced7bf8d5976896193ec73fe0b940f -->
  - Task dependencies: T5.1
  - Commit group: first-release
- [x] T5.3 Install from the tap on a clean Mac, follow `docs/operations/install.md`, and correct it where macOS 26 differs; record an Orc Notes follow-up entry for AC-009, verifying the updater from the first release at the next one (FR-003, FR-014, AC-008, AC-009). <!-- commit: 74ae0df1ddced7bf8d5976896193ec73fe0b940f -->
  - Task dependencies: T5.2
  - Commit group: first-release
- [x] T5.4 User Manual Verification <!-- commit: 74ae0df1ddced7bf8d5976896193ec73fe0b940f -->

- Phase completion commit: `74ae0df1ddced7bf8d5976896193ec73fe0b940f`

## Phase 6: Track-level User Manual Verification

### Outcome

The human verifies the complete track against the approved specification and acceptance criteria.

- [x] T6.1 User Manual Verification <!-- commit: 74ae0df1ddced7bf8d5976896193ec73fe0b940f -->

- Phase completion commit: `74ae0df1ddced7bf8d5976896193ec73fe0b940f`

## Approval

The owner approved revision 1 on 2026-11-29. Revision 2 carries the owner's decisions of 2026-11-30, relayed by the orchestrator, who approves it under them. Revision 3 changes no task: it records Phases 2 to 4's commits and the orchestrator's rulings of 2026-11-30 in the spec, and is approved by the orchestrator under standing rule 2.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
