# Plan: CLI proof of concept

- Track: `cli-proof-of-concept`
- Spec revision: 1
- Plan revision: 1
- Status: proposed

Phases 3 and 4 run in parallel after Phase 2, and Phases 6 and 7 run in parallel after Phase 5. Phase 2 lands the whole schema, so the parallel core phases add no migrations of their own. Every test follows `docs/development/writing-tests.md` and the `gwt-tester` skill, and every phase ends with `task check` passing.

## Phase 1: Scaffold and architecture records

- Phase dependencies: none

### Outcome

The Cargo workspace builds, `task check` runs, the Rust Given/When/Then convention is documented, and ADRs 0002 to 0004 record the schema shape, the reference format and IDs, and the CLI output contract before any code depends on them. Manual verification: `task check` passes on the empty workspace, and the three ADRs agree with the spec and are listed in `docs/adr/README.md`.

- [ ] T1.1 Create the Cargo workspace: root `Cargo.toml` (edition 2024, resolver 3, shared `rust-version`, workspace lints), `crates/ornotes-core` (library `ornotes_core`), `crates/ornotes` (binary `ornotes`, printing its version), `rust-toolchain.toml` pinning 1.100.1 with rustfmt and clippy, `target/` in `.gitignore`, and the committed `Cargo.lock`.
  - Task dependencies: none
  - Commit group: scaffold
- [ ] T1.2 Add the Taskfile `check` task (`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`) and a `fmt` task, and update `AGENTS.md`'s "Check your work" section to name `task check`; check `readlink CLAUDE.md` still prints `AGENTS.md`.
  - Task dependencies: T1.1
  - Commit group: scaffold
- [ ] T1.3 Add a Rust section to `docs/development/writing-tests.md`: Given/When/Then as nested `given_…` and `when_…` modules with `then_…` test functions, setup helpers, and shared test utilities in each crate's `tests/support/`; add one smoke test per crate that follows it.
  - Task dependencies: T1.1
  - Commit group: test-convention
- [ ] T1.4 Write ADR 0002, the storage location and schema shape: the `com.exaby73.ornotes` app-data folder and `ORNOTES_DATA_DIR`, WAL and busy timeout, forward-only migrations with a backup, and the tables for workspaces, sessions (harness, write count, closed and deleted marks), workflows and their history, statuses, transitions (including from-any), entries, whole entry versions with links in each snapshot, links, fog items, and instructions with layer and cadence.
  - Task dependencies: none
  - Commit group: adrs
- [ ] T1.5 Write ADR 0003, references and IDs: `e<N>`, `f<N>`, and `i<N>` IDs per workspace and never reused, `<entry>@<n>` version points, workspace slugs, and every `ornotes://` form in FR-028 with its percent-encoding.
  - Task dependencies: none
  - Commit group: adrs
- [ ] T1.6 Write ADR 0004, the CLI output contract: text by default, the `--json` success and error envelopes, stable error codes, exit codes 0, 1, and 2, the `instructions` and `notices` arrays and their text forms, and semantic versioning of the contract; list ADRs 0002 to 0004 in `docs/adr/README.md`.
  - Task dependencies: T1.4, T1.5
  - Commit group: adrs
- [ ] T1.7 User Manual Verification

- Phase completion commit: pending

## Phase 2: Core store, workspaces, and sessions

- Phase dependencies: P1

### Outcome

The core opens the database safely, holds the whole v1 schema, detects workspaces, creates them from the Baseline, nothing, or a copy, and manages sessions. Manual verification: with `ORNOTES_DATA_DIR` set to a temporary folder, core tests show `init` creating the exact Baseline, a linked worktree resolving to the main worktree's workspace, and sessions starting, resuming, listing, reopening, deleting, and restoring.

- [ ] T2.1 Build the store: data-folder resolution with the `ORNOTES_DATA_DIR` override and user-only permissions, connection setup (WAL, busy timeout of at least 5 s, foreign keys), a write API that runs each command in one `BEGIN IMMEDIATE` transaction, forward-only migrations keyed on `user_version` with a backup before upgrading an existing database, and the core error type with stable codes (FR-001, FR-002, NFR-002, NFR-003, NFR-007).
  - Task dependencies: none
  - Commit group: store
- [ ] T2.2 Add schema migration 1 with every table ADR 0002 names, and tests that a new database reaches the newest version and that an older one is backed up first (AC-001, AC-002).
  - Task dependencies: T2.1
  - Commit group: store
- [ ] T2.3 Implement workspace detection from the filesystem: the main worktree root through a `.git` directory, or a `.git` file and `commondir`, with the `--workspace` override and the error outside a repository; test it against real repositories and linked worktrees (FR-003, AC-003, AC-004).
  - Task dependencies: none
  - Commit group: workspace-detection
- [ ] T2.4 Implement workspaces: slug names with `-2` suffixes and `--name`, list and show, and `init` from the exact Baseline of FR-006, from nothing, or as a copy of another workspace's workflows and workspace instructions, refusing an existing workspace (FR-004, FR-005, FR-006, AC-005, AC-006).
  - Task dependencies: T2.2, T2.3
  - Commit group: workspaces
- [ ] T2.5 Implement sessions: start with a harness slug and unique names, resume (recording a new harness), list with last activity and unfinished and fog counts, reopen, delete and restore of closed sessions, acting-session validation, and the per-session write count (FR-007 to FR-011).
  - Task dependencies: T2.4
  - Commit group: sessions
- [ ] T2.6 User Manual Verification

- Phase completion commit: pending

## Phase 3: Core workflows, entries, and fog

- Phase dependencies: P2

### Outcome

The core enforces agent-defined workflows, versions every change to an entry, refuses link loops, and manages fog items and session closing. Manual verification: core tests show a refused transition listing the allowed statuses, a status removal migrating every entry or nothing, versions with diffs, loop refusals, fog promotion, and a refused session close.

- [ ] T3.1 Implement workflows: create, rename, and delete with a target for its entries; statuses added, renamed, reordered, regrouped, marked as needing the human, merged, and removed with a target status; transitions between two statuses or from any status; `move-entries` between workflows; each change in one transaction, kept in the workflow's history, with a new version for every affected entry (FR-012, FR-014, AC-011, AC-012).
  - Task dependencies: none
  - Commit group: workflows
- [ ] T3.2 Implement entries and versions: `e<N>` IDs, add with workflow, status, and body, edit title, body, or append, status changes enforced by transitions with the allowed list in the refusal, workflow changes, whole versions with changed fields and acting session, show by version, history, field and line diffs, list with filters, and changes since a time, duration, or version (FR-013, FR-015, FR-017, FR-018, FR-019, AC-010, AC-013, AC-014, AC-015).
  - Task dependencies: T3.1
  - Commit group: entries
- [ ] T3.3 Implement links: part of (one parent), blocked by, and related to, with unlink, self-link and loop refusal for part of and blocked by, and links recorded in each version (FR-020, AC-016).
  - Task dependencies: T3.2
  - Commit group: links
- [ ] T3.4 Implement fog items: `f<N>` IDs, add at a session's top level or on an entry with children, list, edit, promote to an entry part of the fog's entry, move to another session's top level or a named entry there, and remove (FR-022, AC-019).
  - Task dependencies: T3.3
  - Commit group: fog
- [ ] T3.5 Implement entry delete and restore, hidden from lists and unfinished counts with history kept, and moving an entry to another session with its attached fog in one transaction (FR-016, FR-021, AC-017, AC-018).
  - Task dependencies: T3.4
  - Commit group: entry-lifecycle
- [ ] T3.6 Implement the session close rule listing every unfinished entry and fog item, the resume summary (unfinished entries, fog, 10 most recent versions), and the map query for the workspace, a session, or an entry (FR-008, FR-010, FR-023, AC-007, AC-008, AC-020).
  - Task dependencies: T3.5
  - Commit group: session-close-and-map
- [ ] T3.7 User Manual Verification

- Phase completion commit: pending

## Phase 4: Core instructions and references

- Phase dependencies: P2

### Outcome

The core stores instructions in three layers, works out which are due, generates the workflow reference, and builds and parses `ornotes://` references. Manual verification: core tests show due instructions by layer, harness, and cadence, the generated reference naming a newly added status, and every reference form round-tripping.

- [ ] T4.1 Implement instructions: global, harness, and workspace layers with `i<N>` IDs, add, edit, remove, and list, and cadence parsing for `start`, `every:<N>` with N of at least 1, and `close` (FR-024, FR-025, AC-022).
  - Task dependencies: none
  - Commit group: instructions
- [ ] T4.2 Implement due-instruction evaluation: `start` on session start and resume, `every:<N>` when N divides the session's new write count, and `close` on every close attempt, drawn from the global layer, the session's harness, and its workspace (FR-026, AC-021).
  - Task dependencies: T4.1
  - Commit group: instructions
- [ ] T4.3 Generate the workflow reference from the live workflow tables (statuses with groups and needing-the-human marks, and transitions) and assemble the full instructions view for a session or a harness (FR-027, AC-023).
  - Task dependencies: T4.1
  - Commit group: workflow-reference
- [ ] T4.4 Implement references: build and parse every form in ADR 0003 with percent-encoding, and reject malformed ones with a clear error (FR-028, FR-029).
  - Task dependencies: none
  - Commit group: references
- [ ] T4.5 User Manual Verification

- Phase completion commit: pending

## Phase 5: CLI foundation and workspace, session, and instruction commands

- Phase dependencies: P3, P4

### Outcome

The `ornotes` binary has its global flags, output contract, and the commands for workspaces, sessions, and instructions, with due instructions in its output. Manual verification: in a temporary repository with `ORNOTES_DATA_DIR` set, run `ornotes init`, `session start`, `session resume`, `session close`, and `instructions`, each with and without `--json`, and check the instructions due, the error shapes, and the exit codes.

- [ ] T5.1 Build the CLI foundation: clap command tree, global `--json`, `--workspace`, `--session` with the `ORNOTES_SESSION` fallback, and `--verbose`; the text and JSON envelopes with `instructions` and `notices`; error mapping to codes and exit codes 0, 1, and 2; due instructions appended after each write; and an integration-test harness that runs the built binary against a temporary data folder and repository (FR-011, FR-030, FR-031, FR-032).
  - Task dependencies: none
  - Commit group: cli-foundation
- [ ] T5.2 Add `init` (`--empty`, `--from`, `--name`) and `workspace list` and `workspace show`, with integration tests (AC-003, AC-004, AC-005, AC-006).
  - Task dependencies: T5.1
  - Commit group: cli-workspace
- [ ] T5.3 Add `session start`, `resume`, `list`, `close`, `reopen`, `delete`, and `restore`, with their due instructions and integration tests (AC-007, AC-008, AC-009).
  - Task dependencies: T5.1
  - Commit group: cli-session
- [ ] T5.4 Add `instructions` and `instructions add`, `edit`, `remove`, and `list`, with integration tests (AC-021, AC-022, AC-023).
  - Task dependencies: T5.1
  - Commit group: cli-instructions
- [ ] T5.5 User Manual Verification

- Phase completion commit: pending

## Phase 6: CLI workflow, entry, fog, map, and reference commands

- Phase dependencies: P5

### Outcome

Every remaining command an agent needs to track work exists, in text and JSON. Manual verification: in a temporary repository, create entries, move them through allowed and refused transitions, link them (including a refused loop), read history and a diff, add and promote fog, print a map, list changes since a version, and build and open each kind of reference from outside the repository.

- [ ] T6.1 Add the `workflow` commands (list, show, create, rename, delete, status add, rename, set, merge, and remove, transition add and remove, and move-entries), with integration tests (AC-011, AC-012).
  - Task dependencies: none
  - Commit group: cli-workflow
- [ ] T6.2 Add the `entry` commands (add, show, list, edit, status, transitions, workflow, move, history, diff, delete, and restore) with `--body-file -` reading standard input, and integration tests (AC-010, AC-013, AC-015, AC-017, AC-018).
  - Task dependencies: T6.1
  - Commit group: cli-entry
- [ ] T6.3 Add `entry link` and `entry unlink`, the `fog` commands, and `map`, with integration tests (AC-016, AC-019, AC-020).
  - Task dependencies: T6.2
  - Commit group: cli-links-fog-map
- [ ] T6.4 Add `changes --since` for times, durations, and versions, with integration tests (AC-014).
  - Task dependencies: T6.2
  - Commit group: cli-changes
- [ ] T6.5 Add `link` for every reference form and `show` resolving any reference from any folder, with integration tests (AC-024).
  - Task dependencies: T6.3, T6.4
  - Commit group: cli-references
- [ ] T6.6 User Manual Verification

- Phase completion commit: pending

## Phase 7: Skill install and refresh

- Phase dependencies: P5

### Outcome

The CLI embeds the skill, installs it into Claude Code's global skill folder, and refreshes an installed copy when the CLI version changes. Manual verification: with `CLAUDE_CONFIG_DIR` set to a temporary folder, run `skills install` and `skills status`, edit the installed marker to an older version, run any command, and see the copy rewritten with a notice.

- [ ] T7.1 Add `skills/ornotes/SKILL.md` with its frontmatter (name and a description that triggers for orchestrators) and an outline, embed it in the binary, and add `skills install` (writing the copy with a version marker under `CLAUDE_CONFIG_DIR` or `~/.claude`) and `skills status`, with integration tests (FR-033, FR-034).
  - Task dependencies: none
  - Commit group: skills-install
- [ ] T7.2 Refresh an installed copy on every run when its marker differs from the CLI version, with a notice, never creating a missing copy and turning a failed refresh into a notice; integration tests (FR-035, AC-027).
  - Task dependencies: T7.1
  - Commit group: skills-refresh
- [ ] T7.3 User Manual Verification

- Phase completion commit: pending

## Phase 8: Skill content, contracts, and dogfood readiness

- Phase dependencies: P6, P7

### Outcome

The skill describes the finished CLI, the CLI contract and non-functional requirements are pinned by tests, the response-time targets are measured, and the Cadre context changes are handed off for the refresh. Manual verification: read `SKILL.md` as an agent would, run the benchmark, and run `task check`.

- [ ] T8.1 Write the full `SKILL.md`: when to use OR Notes, the Baseline, how to use each command group and `--json`, harness names, when to reread `ornotes instructions`, and the stale-session check at the start of an agent conversation; add tests that it names every Baseline workflow and status and every top-level command (FR-033, AC-026).
  - Task dependencies: none
  - Commit group: skill-content
- [ ] T8.2 Add the contract tests that pin the command and flag tree and each command's JSON data fields and error codes exactly, each saying why the list is pinned (NFR-005, AC-025).
  - Task dependencies: none
  - Commit group: contract-tests
- [ ] T8.3 Add the non-functional tests: 8 concurrent processes adding 25 entries each, a failing write leaving the database unchanged, and `Cargo.lock` naming no HTTP client crate (NFR-001, NFR-002, NFR-003, AC-028, AC-029).
  - Task dependencies: none
  - Commit group: nfr-tests
- [ ] T8.4 Add `scripts/bench-cli.sh` and a `task bench` that build a release binary, seed a temporary workspace of 1,000 entries, and time 100 reads and 100 writes; run it and record the results in the phase handoff (NFR-004, AC-030).
  - Task dependencies: none
  - Commit group: bench
- [ ] T8.5 Record in the phase handoff the exact Cadre refresh changes this track needs, without editing `.cadre/`: `guidelines.md`'s commands section naming `task check` and what it runs today, `product.md`'s numeric targets from NFR-004, and `tech-stack.md`'s pinned toolchain in place of rustc 1.86; then run `task check` and confirm it passes (NFR-008, AC-031).
  - Task dependencies: T8.1, T8.2, T8.3, T8.4
  - Commit group: handoff
- [ ] T8.6 User Manual Verification

- Phase completion commit: pending

## Phase 9: Track-level User Manual Verification

### Outcome

The human verifies the complete track against the approved specification and acceptance criteria. The dogfood check of AC-032 is the deciding step: on the owner's Mac, from a clean checkout of the track's branch, run `cargo install --path crates/ornotes`, then `ornotes skills install`, and confirm `~/.claude/skills/ornotes/SKILL.md` exists; then, in this repository, run `ornotes init`, `ornotes session start <name> --harness claude-code`, add entries, move them through transitions (including a refused one), link them, add and promote a fog item, read `ornotes instructions`, build a reference with `ornotes link` and open it with `ornotes show`, and close the session. The track passes when the orchestrator can track its own work in OR Notes this way.

- [ ] T9.1 User Manual Verification

- Phase completion commit: pending

## Approval

Pending the owner's single approval of the specification and this plan.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
