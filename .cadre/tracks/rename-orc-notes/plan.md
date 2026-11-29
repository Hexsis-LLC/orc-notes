# Plan: Rename OR Notes to Orc Notes

- Track: `rename-orc-notes`
- Spec revision: 1
- Plan revision: 1
- Status: proposed

Phase 1 records the owner's decision in the register now, in the planning pull request (`feat/rename-and-release`), and has no prerequisite. Every later phase starts only after PRs #22 and #38 have merged into `main` and the track branch has merged `main` (T2.1 checks and stops otherwise). Phase 2 does the mechanical rename behind one names module, so every later phase works on the new names. After Phase 2, two lanes run in parallel: **Lane A, the core and CLI** (Phase 3: the data-folder move and the strict refusals) and **Lane B, the desktop app** (Phase 4). Phase 5 (docs, ADRs, and the names check) joins both lanes. Phase 6 is the cutover: the repository rename, which the owner does, and the owner's machine. Before Phase 6's verification, the orchestrator runs a Cadre refresh that renames `.cadre/product.md`, `.cadre/guidelines.md`, `.cadre/tech-stack.md`, and the project's name, since a refresh needs no worker running; until then this spec overrides those files' names. Every refusal follows `.cadre/patterns/actionable-refusals.md`, every guard `.cadre/patterns/core-invariant-guards.md`, and every test `docs/development/writing-tests.md` and the `gwt-tester` skill. Every Svelte change uses the `svelte` MCP server and `svelte-autofixer`. Every phase ends with `task check` passing on its tree, and on the merged tree after the lanes join.

## Phase 1: Record the decision

- Phase dependencies: none

### Outcome

The register holds the owner's rename decision of 2026-11-29 and Changed notes on the decisions on `main` that name the product, so agents read the decision before the code changes. Manual verification: read the new entry and each note against the spec's FR-001; every heading kept its text; every relative link and anchor in `docs/product-decisions.md` resolves; `task check` passes.

- [ ] T1.1 Add "Rename OR Notes to Orc Notes" (accepted 2026-11-29) to `docs/product-decisions.md` with every name, the move with a backup, the strict handling of old installs, the order after PRs #22 and #38, and 0.3.0 as the first release; add dated Changed notes to "Host OR Notes on GitHub", "Track issues in GitHub Issues", "Give agents a CLI and nothing else", "Install and update the skill from the CLI", and "Build OR Notes as a Tauri desktop app and a Rust CLI over SQLite"; keep every heading (FR-001, AC-001).
  - Task dependencies: none
  - Commit group: register
- [ ] T1.2 Agreement search for the decision over every doc, `.cadre/` file, and the skill; list each doc that names the product, the CLI, the scheme, the identifier, or the repository, and record in the phase's learning that each is renamed by a later phase of this track (named), or keeps its text as a dated record (FR-001, FR-015).
  - Task dependencies: T1.1
  - Commit group: register
- [ ] T1.3 User Manual Verification

- Phase completion commit: pending

## Phase 2: One source for names and the mechanical rename

- Phase dependencies: P1

### Outcome

Every crate, package, binary, script, task, test, and the skill carry the new names, built from the core's `names` module, with the legacy names held apart for Phase 3. Nothing behaves differently yet except the names. Manual verification: build the CLI and the app from the branch; `orcnotes --version` prints `orcnotes 0.3.0` and the app opens as Orc Notes against a temporary `ORCNOTES_DATA_DIR`; read the T2.1 search list; `task check` passes.

- [ ] T2.1 Confirm PRs #22 and #38 have merged into `main`; merge `origin/main` into the track branch (never rebase); run `task setup` and `task check`; confirm the version is 0.3.0, `names.rs`, `store.rs`, `updates.rs`, `tauri.conf.json`, and the skill are where FR-010 says; run a search for `ornotes`, `OR Notes`, `or-notes`, `com.exaby73`, and `exaby73/or-notes` over tracked files and record the full list, grouped by FR-003, FR-010, FR-011, and history, in the phase's learning. Record whether PR #41 has merged. Stop and ask the owner if either pull request is still open (spec Dependencies, FR-010, FR-011).
  - Task dependencies: none
  - Commit group: start
- [ ] T2.2 Extend `names` with every name and legacy name FR-002 lists, and route `store` (`APP_IDENTIFIER`, `DATABASE_FILE`, the environment variable), `updates` (`RELEASE_REPOSITORY`, `REPOSITORY_URL`, `DISABLED_REASON`), the skill's install folder and frontmatter, the CLI's command name in advice and help, and the reference scheme through it; Given/When/Then tests that `tauri.conf.json`'s `productName`, `identifier`, window title, and schemes, the CLI's `[[bin]]` name, the skill's frontmatter name, and `RELEASE_REPOSITORY` agree with it (FR-002, AC-003).
  - Task dependencies: T2.1
  - Commit group: names
- [ ] T2.3 Rename the crate directories and packages (`crates/orcnotes-core`, `crates/orcnotes`, `orcnotes-desktop`, library names `orcnotes_core` and `orcnotes_desktop`), the binaries, `apps/desktop/package.json`'s name, `skills/orcnotes/`, `ORNOTES_DATA_DIR` to `ORCNOTES_DATA_DIR` and `ORNOTES_WRITE_FIXTURES` to `ORCNOTES_WRITE_FIXTURES` in code and tests, the database file name, every test's expected text, `Taskfile.yml`, `scripts/install-cli.sh` (installs `orcnotes`; its refusal names an `ornotes` in `~/.local/bin` with `cargo uninstall --root ~/.local ornotes`), and the bench scripts; regenerate `Cargo.lock` and `pnpm-lock.yaml` (FR-003).
  - Task dependencies: T2.2
  - Commit group: mechanical
- [ ] T2.4 Rename what PR #22 and PR #38 add per FR-010 and the T2.1 list: `tauri.conf.json`, the menu, `deep_link.rs`, the front end's references and copy, every visible string in components and routes (Settings and About included), fixtures and `setup-prompts.json`, the app log's name, the skill text and every refusal's `next_steps`, and the baseline's instruction texts; and PR #41's additions if T2.1 found it merged (FR-010, FR-011, AC-010).
  - Task dependencies: T2.3
  - Commit group: mechanical
- [ ] T2.5 User Manual Verification

- Phase completion commit: pending

## Phase 3: Lane A, the data-folder move and strict refusals

- Phase dependencies: P2

### Outcome

The core moves an old data folder once, safely, with a backup and a notice, and the CLI refuses old environment variables, old references, and old binaries and skills with advice that works. Manual verification: in a temporary `HOME`, seed an old data folder from a copy of a test database, run `orcnotes session list`, read the notice, inspect the new folder, the backup, and the marker file; set `ORNOTES_DATA_DIR` and follow the refusal; put a fake `ornotes` on `PATH` and an `ornotes` skill copy with the marker in a temporary `CLAUDE_CONFIG_DIR` and follow `LEGACY_INSTALL_FOUND`; run `orcnotes show ornotes://…` and follow its advice; `task check` passes.

- [ ] T3.1 Add `ENV_VAR_RENAMED`, `REFERENCE_SCHEME_RENAMED`, `LEGACY_INSTALL_FOUND`, `DATA_MOVE_FAILED`, and `DATA_FOLDERS_CONFLICT` to `ErrorCode` inside the range `skill_text.rs` reads, and their places in the refusal order (FR-009).
  - Task dependencies: none
  - Commit group: codes
- [ ] T3.2 Implement the move in the core as a function of the parent folder (FR-004's five steps under an exclusive lock, the online backup with `integrity_check`, the copied files, `moved-from-ornotes.json`, the renamed backup, the marker file, `0700`), returning what moved; resolve the default data folder through it in the CLI and the app; Given/When/Then tests in temporary folders for the move, its idempotence, the one-`stat` fast path, a WAL-mode source with uncheckpointed writes, and a failure injected after each step leaving both folders as NFR-002 requires; the test helper that fails a test whose resolved path leaves its temporary root (FR-004, NFR-001, NFR-002, AC-004, AC-005).
  - Task dependencies: T3.1
  - Commit group: data-move
- [ ] T3.3 Refuse with `DATA_FOLDERS_CONFLICT` when both folders hold a database, listing both with size and last change, and with `DATA_MOVE_FAILED` naming the step; the CLI's one `notice:` line and the JSON envelope's `data_moved` on the command that moved it; tests that a second command prints no notice and that following the conflict's advice succeeds (FR-005, NFR-004, AC-004, AC-006).
  - Task dependencies: T3.2
  - Commit group: data-move
- [ ] T3.4 Refuse any `ORNOTES_*` environment variable with `ENV_VAR_RENAMED` before the data folder is resolved, with `details.variables` and the exact `export`/`unset` advice; tests that no folder is created and that following the advice succeeds; `--help` and `--version` still work (FR-006, NFR-004, AC-007).
  - Task dependencies: T3.1
  - Commit group: old-inputs
- [ ] T3.5 Refuse `ornotes://` references on every CLI input that takes one with `REFERENCE_SCHEME_RENAMED` and the rewritten command; tests over each such input and an advice-running test (FR-007, NFR-004, AC-008).
  - Task dependencies: T3.1
  - Commit group: old-inputs
- [ ] T3.6 Refuse writes with `LEGACY_INSTALL_FOUND` for an `ornotes` executable on `PATH`, a marked `ornotes` global skill copy, and an `ornotes` project copy, with `details.items` and exact removal advice; exempt reads, the `skills` commands, `--help`, and `--version`; never name a folder without the marker; an advice-running test in temporary folders (FR-008, NFR-004, AC-009).
  - Task dependencies: T3.1
  - Commit group: old-installs
- [ ] T3.7 Update the skill text for the five codes and the move notice, and the pinned CLI contract tests for the new codes, the `data_moved` field, and the renamed environment variable (FR-009).
  - Task dependencies: T3.3, T3.4, T3.5, T3.6
  - Commit group: contract
- [ ] T3.8 User Manual Verification

- Phase completion commit: pending

## Phase 4: Lane B, the desktop app

- Phase dependencies: P2

### Outcome

The app is Orc Notes everywhere a person looks, opens old `ornotes://` links with a quiet notice, and tells the person once that their data moved. Manual verification: run the app from the branch against a temporary data folder that the move just populated; see the banner and the Settings > About entry; open an `orcnotes://` and an `ornotes://` link with `open`; check the window, menus, Settings, and About; `task check` passes, including the front end's checks.

- [ ] T4.1 Register both schemes in `tauri.conf.json`; route `ornotes://` links to the same place as `orcnotes://` and show the toast with Copy new link; treat both schemes as references in Markdown rendering; component and deep-link tests (FR-007, AC-008).
  - Task dependencies: none
  - Commit group: app-links
- [ ] T4.2 Show the move once in a dismissible banner on the workspace list and permanently in Settings > About, from `moved-from-ornotes.json` through a read-only Tauri command; component tests, including that nothing is offered that changes a session or entry (FR-005, AC-004).
  - Task dependencies: none
  - Commit group: app-move-notice
- [ ] T4.3 Check every visible string, the About panel, menus, and the "Add a project" prompt against the names module; the boundary tests still pass; run `svelte-autofixer` on every changed component (FR-010, AC-003).
  - Task dependencies: T4.1, T4.2
  - Commit group: app-copy
- [ ] T4.4 User Manual Verification

- Phase completion commit: pending

## Phase 5: Docs, ADRs, and the names check

- Phase dependencies: P3, P4

### Outcome

Every current doc uses the new names, ADR 0012 records the rename's engineering choices, dated records keep theirs with amendment notes, and `task check` fails on any old name outside an explained allowlist. Manual verification: read `AGENTS.md`, `GLOSSARY.md`, the overview, ADR 0012, and the amended ADRs against the spec; run `scripts/check-names.sh` and read every allowlist line's reason; every relative link and anchor resolves; `task check` passes.

- [ ] T5.1 Write ADR 0012, "Rename to Orc Notes: one source for names, the data-folder move, and old installs" (FR-002, FR-004 to FR-008, with the alternatives in the spec's Additional Information), list it in `docs/adr/README.md`, and add `Amended on` notes to ADRs 0002, 0003, 0004, 0006, 0007, 0008, 0009, 0010, and 0011; add the compatibility Changed notes to the register's rename entry and the Changed notes on PR #22's decisions FR-001 lists (FR-001, FR-015, AC-001).
  - Task dependencies: none
  - Commit group: adr
- [ ] T5.2 Rename the current docs: `AGENTS.md` and `CLAUDE.md`, `GLOSSARY.md` (opening line, **Orchestrator**, **Reference**, with the `domain-modeling` conventions), `docs/README.md`, `docs/product/overview.md`, `docs/development/`, `docs/agents/` (`issue-tracker.md`'s `--repo Hexsis-LLC/orc-notes`), `docs/operations/`, and `docs/design/`; finish the agreement search T1.2 started and record each doc's outcome (FR-013, FR-015).
  - Task dependencies: T5.1
  - Commit group: docs
- [ ] T5.3 Write `docs/operations/rename-from-or-notes.md`, the runbook FR-014 describes, including the app's reset local preferences and updating `git remote` URLs; list it in `docs/README.md` (FR-014).
  - Task dependencies: T5.2
  - Commit group: docs
- [ ] T5.4 Add `scripts/check-names.sh` and `scripts/check-names.allow` (each line with its reason) and run it from `task check`; Given/When/Then tests in a temporary Git repository that a stray old name fails it and an allowlisted one doesn't (FR-012, NFR-005, AC-002).
  - Task dependencies: T5.2
  - Commit group: names-check
- [ ] T5.5 User Manual Verification

- Phase completion commit: pending

## Phase 6: Cutover

- Phase dependencies: P5

### Outcome

The repository is `Hexsis-LLC/orc-notes`, the owner's machine runs Orc Notes on its moved data, and `.cadre/` names the product correctly. Manual verification: the owner confirms the repository rename and the redirect; the owner, or an agent the owner asks, follows the runbook on the owner's machine and the orchestrator resumes its session with `orcnotes`; the refresh's diff is read; `task bench` and `task check` pass.

- [ ] T6.1 Ask the owner to rename the repository to `Hexsis-LLC/orc-notes` and wait for confirmation; then point the workspace `repository` field and every doc link the T2.1 list holds at it, update this checkout's `origin`, and confirm `gh repo view Hexsis-LLC/or-notes` redirects (FR-013, AC-011).
  - Task dependencies: none
  - Commit group: repository
- [ ] T6.2 Run `task bench` and record the numbers against NFR-003; record in the phase's learning how PR #41 was handled (merged first and covered, or to be revised) (NFR-003, FR-011, AC-010).
  - Task dependencies: T6.1
  - Commit group: repository
- [ ] T6.3 User Manual Verification

- Phase completion commit: pending

## Phase 7: Track-level User Manual Verification

### Outcome

The human verifies the complete track against the approved specification and acceptance criteria, including AC-012 on the owner's machine and AC-013 after the Cadre refresh.

- [ ] T7.1 User Manual Verification

- Phase completion commit: pending

## Approval

Pending owner approval.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
