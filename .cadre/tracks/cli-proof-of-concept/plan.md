# Plan: CLI proof of concept

- Track: `cli-proof-of-concept`
- Spec revision: 1
- Plan revision: 4
- Status: proposed

Phases 3 and 4 run in parallel after Phase 2, and Phases 6 and 7 run in parallel after Phase 5. Phase 2 lands the whole schema, so the parallel core phases add no migrations of their own. Every test follows `docs/development/writing-tests.md` and the `gwt-tester` skill, and every phase ends with `task check` passing.

## Phase 1: Scaffold and architecture records

- Phase dependencies: none

### Outcome

The Cargo workspace builds, `task check` runs, the Rust Given/When/Then convention is documented, and ADRs 0002 to 0004 record the schema shape, the reference format and IDs, and the CLI output contract before any code depends on them. Manual verification: `task check` passes on the empty workspace, and the three ADRs agree with the spec and are listed in `docs/adr/README.md`.

- [x] T1.1 Create the Cargo workspace: root `Cargo.toml` (edition 2024, resolver 3, shared `rust-version`, workspace lints), `crates/ornotes-core` (library `ornotes_core`), `crates/ornotes` (binary `ornotes`, printing its version), `rust-toolchain.toml` pinning 1.100.1 with rustfmt and clippy, `target/` in `.gitignore`, and the committed `Cargo.lock`. <!-- commit: af4754dde282060920bd018a9fc68d17b2847add -->
  - Task dependencies: none
  - Commit group: scaffold
- [x] T1.2 Add the Taskfile `check` task (`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`) and a `fmt` task, and update `AGENTS.md`'s "Check your work" section to name `task check`; check `readlink CLAUDE.md` still prints `AGENTS.md`. <!-- commit: af4754dde282060920bd018a9fc68d17b2847add -->
  - Task dependencies: T1.1
  - Commit group: scaffold
- [x] T1.3 Add a Rust section to `docs/development/writing-tests.md`: Given/When/Then as nested `given_…` and `when_…` modules with `then_…` test functions, setup helpers, and shared test utilities in each crate's `tests/support/`; add one smoke test per crate that follows it. <!-- commit: bd6b6f954b1ae520c1c41249d72d6d55a33d455b -->
  - Task dependencies: T1.1
  - Commit group: test-convention
- [x] T1.4 Write ADR 0002, the storage location and schema shape: the `com.exaby73.ornotes` app-data folder and `ORNOTES_DATA_DIR`, WAL and busy timeout, forward-only migrations with a backup, and the tables for workspaces, sessions (harness, write count, closed and deleted marks), workflows and their history, statuses, transitions (including from-any), entries, whole entry versions with links in each snapshot, links, fog items, and instructions with layer and cadence. <!-- commit: 700b60cfedc9c81c8a1ba857f8f5616dbe048694 -->
  - Task dependencies: none
  - Commit group: adrs
- [x] T1.5 Write ADR 0003, references and IDs: `e<N>`, `f<N>`, and `i<N>` IDs per workspace and never reused, `<entry>@<n>` version points, workspace slugs, and every `ornotes://` form in FR-028 with its percent-encoding. <!-- commit: 700b60cfedc9c81c8a1ba857f8f5616dbe048694 -->
  - Task dependencies: none
  - Commit group: adrs
- [x] T1.6 Write ADR 0004, the CLI output contract: text by default, the `--json` success and error envelopes, stable error codes, exit codes 0, 1, and 2, the `instructions` and `notices` arrays and their text forms, and semantic versioning of the contract; list ADRs 0002 to 0004 in `docs/adr/README.md`. <!-- commit: 700b60cfedc9c81c8a1ba857f8f5616dbe048694 -->
  - Task dependencies: T1.4, T1.5
  - Commit group: adrs
- [x] T1.7 User Manual Verification <!-- commit: 700b60cfedc9c81c8a1ba857f8f5616dbe048694 -->

- Phase completion commit: `700b60cfedc9c81c8a1ba857f8f5616dbe048694`

## Phase 2: Core store, workspaces, and sessions

- Phase dependencies: P1

### Outcome

The core opens the database safely, holds the whole v1 schema, detects workspaces, creates them from the Baseline, nothing, or a copy, and manages sessions. Manual verification: with `ORNOTES_DATA_DIR` set to a temporary folder, core tests show `init` creating the exact Baseline, a linked worktree resolving to the main worktree's workspace, and sessions starting, resuming, listing, reopening, deleting, and restoring.

- [x] T2.1 Build the store: data-folder resolution with the `ORNOTES_DATA_DIR` override and user-only permissions, connection setup (WAL, busy timeout of at least 5 s, foreign keys), a write API that runs each command in one `BEGIN IMMEDIATE` transaction, forward-only migrations keyed on `user_version` with a backup before upgrading an existing database, and the core error type with stable codes (FR-001, FR-002, NFR-002, NFR-003, NFR-007). <!-- commit: 995216fbdd999d0df4bef10524fae970e029a358 -->
  - Task dependencies: none
  - Commit group: store
- [x] T2.2 Add schema migration 1 with every table ADR 0002 names, and tests that a new database reaches the newest version and that an older one is backed up first (AC-001, AC-002). <!-- commit: 995216fbdd999d0df4bef10524fae970e029a358 -->
  - Task dependencies: T2.1
  - Commit group: store
- [x] T2.3 Implement workspace detection from the filesystem: the main worktree root through a `.git` directory, or a `.git` file and `commondir`, with the `--workspace` override and the error outside a repository; test it against real repositories and linked worktrees (FR-003, AC-003, AC-004). <!-- commit: 7557cf468c4f02f47486383e46d2317fe82a5fb3 -->
  - Task dependencies: none
  - Commit group: workspace-detection
- [x] T2.4 Implement workspaces: slug names with `-2` suffixes and `--name`, list and show, and `init` from the exact Baseline of FR-006, from nothing, or as a copy of another workspace's workflows and workspace instructions, refusing an existing workspace (FR-004, FR-005, FR-006, AC-005, AC-006). <!-- commit: 4d6422c3aeed838bbd1583cf89a397c15a951204 -->
  - Task dependencies: T2.2, T2.3
  - Commit group: workspaces
- [x] T2.5 Implement sessions: start with a harness slug and unique names, resume (recording a new harness), list with last activity and unfinished and fog counts, reopen, delete and restore of closed sessions, acting-session validation, and the per-session write count (FR-007 to FR-011). <!-- commit: 0207646c19e536c8f1cea51dc5847609f8db0414 -->
  - Task dependencies: T2.4
  - Commit group: sessions
- [x] T2.6 User Manual Verification <!-- commit: 0207646c19e536c8f1cea51dc5847609f8db0414 -->

- Phase completion commit: `0207646c19e536c8f1cea51dc5847609f8db0414`

## Phase 3: Core workflows, entries, and fog

- Phase dependencies: P2

### Outcome

The core enforces agent-defined workflows, versions every change to an entry, refuses link loops, and manages fog items and session closing. Manual verification: core tests show a refused transition listing the allowed statuses, a status removal migrating every entry or nothing, versions with diffs, loop refusals, fog promotion, and a refused session close.

- [x] T3.1 Implement workflows: create, rename, and delete with a target for its entries; statuses added, renamed, reordered, regrouped, marked as needing the human, merged, and removed with a target status; transitions between two statuses or from any status; `move-entries` between workflows; each change in one transaction, kept in the workflow's history, with a new version for every affected entry (FR-012, FR-014, AC-011, AC-012). <!-- commit: c0564449da073359a685c40abce439c31bea3947 -->
  - Task dependencies: none
  - Commit group: workflows
- [x] T3.2 Implement entries and versions: `e<N>` IDs, add with workflow, status, and body, edit title, body, or append, status changes enforced by transitions with the allowed list in the refusal, workflow changes, whole versions with changed fields and acting session, show by version, history, field and line diffs, list with filters, and changes since a time, duration, or version (FR-013, FR-015, FR-017, FR-018, FR-019, AC-010, AC-013, AC-014, AC-015). <!-- commit: 23fcc42be78bbc20f11d4bf6de76e73cc1e80e92 -->
  - Task dependencies: T3.1
  - Commit group: entries
- [x] T3.3 Implement links: part of (one parent), blocked by, and related to, with unlink, self-link and loop refusal for part of and blocked by, and links recorded in each version (FR-020, AC-016). <!-- commit: 49329eb6da1d6bdce2ed76aec353c3035ce89d70 -->
  - Task dependencies: T3.2
  - Commit group: links
- [x] T3.4 Implement fog items: `f<N>` IDs, add at a session's top level or on an entry with children, list, edit, promote to an entry part of the fog's entry, move to another session's top level or a named entry there, and remove (FR-022, AC-019). <!-- commit: 534205b241dcdd0484c6039df90e3eb149ce35a7 -->
  - Task dependencies: T3.3
  - Commit group: fog
- [x] T3.5 Implement entry delete and restore, hidden from lists and unfinished counts with history kept, and moving an entry to another session with its attached fog in one transaction (FR-016, FR-021, AC-017, AC-018). <!-- commit: ae4ed9fdbefc6cc8c726df9e8b2ba5b54eb3d480 -->
  - Task dependencies: T3.4
  - Commit group: entry-lifecycle
- [x] T3.6 Implement the session close rule listing every unfinished entry and fog item, the resume summary (unfinished entries, fog, 10 most recent versions), and the map query for the workspace, a session, or an entry (FR-008, FR-010, FR-023, AC-007, AC-008, AC-020). <!-- commit: 494f80f91bec449a09744ea5392ce41b320fd6d4 -->
  - Task dependencies: T3.5
  - Commit group: session-close-and-map
- [x] T3.7 User Manual Verification <!-- commit: 494f80f91bec449a09744ea5392ce41b320fd6d4 -->

- Phase completion commit: `494f80f91bec449a09744ea5392ce41b320fd6d4`

## Phase 4: Core instructions and references

- Phase dependencies: P2

### Outcome

The core stores instructions in three layers, works out which are due, generates the workflow reference, and builds and parses `ornotes://` references. Manual verification: core tests show due instructions by layer, harness, and cadence, the generated reference naming a newly added status, and every reference form round-tripping.

- [x] T4.1 Implement instructions: global, harness, and workspace layers with `i<N>` IDs, add, edit, remove, and list, and cadence parsing for `start`, `every:<N>` with N of at least 1, and `close` (FR-024, FR-025, AC-022). <!-- commit: 672ab431b0b82a62bd12f6127c8c424400d2d0f4 -->
  - Task dependencies: none
  - Commit group: instructions
- [x] T4.2 Implement due-instruction evaluation: `start` on session start and resume, `every:<N>` when N divides the session's new write count, and `close` on every close attempt, drawn from the global layer, the session's harness, and its workspace (FR-026, AC-021). <!-- commit: 672ab431b0b82a62bd12f6127c8c424400d2d0f4 -->
  - Task dependencies: T4.1
  - Commit group: instructions
- [x] T4.3 Generate the workflow reference from the live workflow tables (statuses with groups and needing-the-human marks, and transitions) and assemble the full instructions view for a session or a harness (FR-027, AC-023). <!-- commit: 36b2fe4c08df2939cd5765f32fda1e30f5298d72 -->
  - Task dependencies: T4.1
  - Commit group: workflow-reference
- [x] T4.4 Implement references: build and parse every form in ADR 0003 with percent-encoding, and reject malformed ones with a clear error (FR-028, FR-029). <!-- commit: 5b6f8c61fb40da8f997253bbd45545b54eee6d67 -->
  - Task dependencies: none
  - Commit group: references
- [x] T4.5 User Manual Verification <!-- commit: 5b6f8c61fb40da8f997253bbd45545b54eee6d67 -->

- Phase completion commit: `60c4a1ca8051b910c44117803e4e6220b87b90d8`

## Phase 5: CLI foundation and workspace, session, and instruction commands

- Phase dependencies: P3, P4

### Outcome

The `ornotes` binary has its global flags, output contract, and the commands for workspaces, sessions, and instructions, with due instructions in its output. Manual verification: in a temporary repository with `ORNOTES_DATA_DIR` set, run `ornotes init`, `session start`, `session resume`, `session close`, and `instructions`, each with and without `--json`, and check the instructions due, the error shapes, and the exit codes.

- [x] T5.1 Build the CLI foundation: clap command tree, global `--json`, `--workspace`, `--session` with the `ORNOTES_SESSION` fallback, and `--verbose`; the text and JSON envelopes with `instructions` and `notices`; error mapping to codes and exit codes 0, 1, and 2; due instructions appended after each write; and an integration-test harness that runs the built binary against a temporary data folder and repository (FR-011, FR-030, FR-031, FR-032). <!-- commit: bf6a82428c3bd31f567769d628aaab520cfb71c0 -->
  - Task dependencies: none
  - Commit group: cli-foundation
- [x] T5.2 Add `init` (`--empty`, `--from`, `--name`) and `workspace list` and `workspace show`, with integration tests (AC-003, AC-004, AC-005, AC-006). <!-- commit: 0890e65aab7d63cfe5500f35a266378d8db24d5a -->
  - Task dependencies: T5.1
  - Commit group: cli-workspace
- [x] T5.3 Add `session start`, `resume`, `list`, `close`, `reopen`, `delete`, and `restore`, with their due instructions and integration tests (AC-007, AC-008, AC-009). <!-- commit: 3f44d5ec7447046c16fd17f70f4518fe4f68efba -->
  - Task dependencies: T5.1
  - Commit group: cli-session
- [x] T5.4 Add `instructions` and `instructions add`, `edit`, `remove`, and `list`, with integration tests (AC-021, AC-022, AC-023). <!-- commit: b90f0fbcd8924a61d1381d09c8e015a0b5da53ba -->
  - Task dependencies: T5.1
  - Commit group: cli-instructions
- [x] T5.5 User Manual Verification <!-- commit: b90f0fbcd8924a61d1381d09c8e015a0b5da53ba -->

- Phase completion commit: `b90f0fbcd8924a61d1381d09c8e015a0b5da53ba`

## Phase 6: CLI workflow, entry, fog, map, and reference commands

- Phase dependencies: P5

### Outcome

Every remaining command an agent needs to track work exists, in text and JSON. Manual verification: in a temporary repository, create entries, move them through allowed and refused transitions, link them (including a refused loop), read history and a diff, add and promote fog, print a map, list changes since a version, and build and open each kind of reference from outside the repository.

- [x] T6.1 Add the `workflow` commands (list, show, create, rename, delete, status add, rename, set, merge, and remove, transition add and remove, and move-entries), with integration tests (AC-011, AC-012). <!-- commit: 1006e04ebc84ada250e9e9623d45a282b4a2e366 -->
  - Task dependencies: none
  - Commit group: cli-workflow
- [x] T6.2 Add the `entry` commands (add, show, list, edit, status, transitions, workflow, move, history, diff, delete, and restore) with `--body-file -` reading standard input, and integration tests (AC-010, AC-013, AC-015, AC-017, AC-018). <!-- commit: 24ab881c50800e18cb0290442ddb62ec811bd943 -->
  - Task dependencies: T6.1
  - Commit group: cli-entry
- [x] T6.3 Add `entry link` and `entry unlink`, the `fog` commands, and `map`, with integration tests (AC-016, AC-019, AC-020). <!-- commit: a2b28c4830755c892f165d85b55aae8253c0a0f2 -->
  - Task dependencies: T6.2
  - Commit group: cli-links-fog-map
- [x] T6.4 Add `changes --since` for times, durations, and versions, with integration tests (AC-014). <!-- commit: 5e8df5eb12440bca0fd9612d493f7f2e207d8b78 -->
  - Task dependencies: T6.2
  - Commit group: cli-changes
- [x] T6.5 Add `link` for every reference form and `show` resolving any reference from any folder, with integration tests (AC-024). <!-- commit: 00d6f676294ab4db05bc5e8bc869a6fa9223430f -->
  - Task dependencies: T6.3, T6.4
  - Commit group: cli-references
- [x] T6.6 User Manual Verification <!-- commit: 00d6f676294ab4db05bc5e8bc869a6fa9223430f -->

- Phase completion commit: `00d6f676294ab4db05bc5e8bc869a6fa9223430f`

## Phase 7: Skill install and refresh

- Phase dependencies: P5

### Outcome

The CLI embeds the skill, installs it into Claude Code's global skill folder, and refreshes an installed copy when the CLI version changes. Manual verification: with `CLAUDE_CONFIG_DIR` set to a temporary folder, run `skills install` and `skills status`, edit the installed marker to an older version, run any command, and see the copy rewritten with a notice.

- [x] T7.1 Add `skills/ornotes/SKILL.md` with its frontmatter (name and a description that triggers for orchestrators) and an outline, embed it in the binary, and add `skills install` (writing the copy with a version marker under `CLAUDE_CONFIG_DIR` or `~/.claude`) and `skills status`, with integration tests (FR-033, FR-034). <!-- commit: 5b7b58f -->
  - Task dependencies: none
  - Commit group: skills-install
- [x] T7.2 Refresh an installed copy on every run when its marker differs from the CLI version, with a notice, never creating a missing copy and turning a failed refresh into a notice; integration tests (FR-035, AC-027). <!-- commit: 5ba6d7a -->
  - Task dependencies: T7.1
  - Commit group: skills-refresh
- [x] T7.3 User Manual Verification <!-- commit: 5ba6d7a -->

- Phase completion commit: `9b40a4839639b28d46ad8ad00a8590c30af46e16`

## Phase 8: Skill content, contracts, and dogfood readiness

- Phase dependencies: P6, P7

### Outcome

The skill describes the finished CLI, the CLI contract and non-functional requirements are pinned by tests, the response-time targets are measured, and the Cadre context changes are handed off for the refresh. Manual verification: read `SKILL.md` as an agent would, run the benchmark, and run `task check`.

- [x] T8.1 Write the full `SKILL.md`: when to use OR Notes, the Baseline, how to use each command group and `--json`, harness names, when to reread `ornotes instructions`, and the stale-session check at the start of an agent conversation; add tests that it names every Baseline workflow and status and every top-level command (FR-033, AC-026). <!-- commit: 73d8d29fc5ade23e3634dbe59bd4b6c2b1459d68 -->
  - Task dependencies: none
  - Commit group: skill-content
- [x] T8.2 Add the contract tests that pin the command and flag tree and each command's JSON data fields and error codes exactly, each saying why the list is pinned (NFR-005, AC-025). <!-- commit: ae53a9caffb88aacf3f6d195bb1214f05b8d4a1d -->
  - Task dependencies: none
  - Commit group: contract-tests
- [x] T8.3 Add the non-functional tests: 8 concurrent processes adding 25 entries each, a failing write leaving the database unchanged, and `Cargo.lock` naming no HTTP client crate (NFR-001, NFR-002, NFR-003, AC-028, AC-029). <!-- commit: a4834e93b814e7aa4626d3473e10a88215b549a4 -->
  - Task dependencies: none
  - Commit group: nfr-tests
- [x] T8.4 Add `scripts/bench-cli.sh` and a `task bench` that build a release binary, seed a temporary workspace of 1,000 entries, and time 100 reads and 100 writes; run it and record the results in the phase handoff (NFR-004, AC-030). <!-- commit: 81d4de6e625a8193017984c30fe53b2e805ea4d4 -->
  - Task dependencies: none
  - Commit group: bench
- [x] T8.5 Record in the phase handoff the exact Cadre refresh changes this track needs, without editing `.cadre/`: `guidelines.md`'s commands section naming `task check` and what it runs today, `product.md`'s numeric targets from NFR-004, and `tech-stack.md`'s pinned toolchain in place of rustc 1.86; then run `task check` and confirm it passes (NFR-008, AC-031). <!-- commit: f7d45f7ab961df78c9d1c810c55f3876482c3cdc -->
  - Task dependencies: T8.1, T8.2, T8.3, T8.4
  - Commit group: handoff
- [x] T8.6 User Manual Verification <!-- commit: f7d45f7ab961df78c9d1c810c55f3876482c3cdc -->

- Phase completion commit: `f7d45f7ab961df78c9d1c810c55f3876482c3cdc`

## Phase 9: Track-level User Manual Verification

### Outcome

The human verifies the complete track against the approved specification and acceptance criteria. The dogfood check of AC-032 is the deciding step: on the owner's Mac, from a clean checkout of the track's branch, run `cargo install --path crates/ornotes`, then `ornotes skills install`, and confirm `~/.claude/skills/ornotes/SKILL.md` exists; then, in this repository, run `ornotes init`, `ornotes session start <name> --harness claude-code`, add entries, move them through transitions (including a refused one), link them, add and promote a fog item, read `ornotes instructions`, build a reference with `ornotes link` and open it with `ornotes show`, and close the session. The track passes when the orchestrator can track its own work in OR Notes this way.

- [x] T9.1 User Manual Verification <!-- commit: f7d45f7ab961df78c9d1c810c55f3876482c3cdc -->

- Phase completion commit: `f7d45f7ab961df78c9d1c810c55f3876482c3cdc`

## Phase 10: Review remediation 1

- Phase dependencies: P9

### Outcome

The three findings of review cycle 1 (`bugs/review-1.md`) are fixed: closed sessions stay free of unfinished entries and fog, instruction commands run in one transaction, and a session's map includes its entries whose parent is in another session. Manual verification: `task check` passes, and the reproduction in BUG-001 is refused with `SESSION_CLOSED`.

- [x] T10.1 Refuse entry status changes, workflow changes, and restores that would leave an entry of a closed session outside the done group, and fog added to an entry whose session is closed, with `SESSION_CLOSED`; core tests for each refusal and for a done-to-done move in a closed session (BUG-001, `closed-session-stays-done`). <!-- commit: b5151871f5538a0c2e6ef88039c1fa10b3051587 -->
  - Task dependencies: none
  - Commit group: closed-session-stays-done
- [x] T10.2 Run `instructions add`, `edit`, `remove`, and `list` in exactly one transaction each, resolving the optional workspace, the instruction's layer, and the acting session inside it (BUG-002, `instructions-one-transaction`). <!-- commit: 12fa6fdc2e22b4b7eee3ac1d09413ceeb0cf5d3c -->
  - Task dependencies: none
  - Commit group: instructions-one-transaction
- [x] T10.3 Make an entry whose parent belongs to another session a top-level entry of its own session's map, with a core test (BUG-003, `session-map-cross-session-children`). <!-- commit: 73726e64e35bc0121348ee9e32ac604b557d5028 -->
  - Task dependencies: none
  - Commit group: session-map-cross-session-children
- [x] T10.4 User Manual Verification <!-- commit: 73726e64e35bc0121348ee9e32ac604b557d5028 -->

- Phase completion commit: `73726e64e35bc0121348ee9e32ac604b557d5028`

## Phase 11: Track-level User Manual Verification

### Outcome

The complete track, including review remediation 1, is verified against the approved specification and acceptance criteria: `task check` passes on the final head and the AC-032 dogfood loop still works.

- [x] T11.1 User Manual Verification <!-- commit: 73726e64e35bc0121348ee9e32ac604b557d5028 -->

- Phase completion commit: `73726e64e35bc0121348ee9e32ac604b557d5028`

## Phase 12: Review remediation 2

- Phase dependencies: P11

### Outcome

The five findings of review cycle 2 (`bugs/review-2.md`, from the pull-request review of PR #4) are fixed. Manual verification: `task check` passes, and each finding's reproduction now behaves as its acceptance criteria say.

- [x] T12.1 Refuse a workflow change (regroup, status remove, status merge, move-entries, workflow delete) that leaves an entry of a closed session outside the done group, with `SESSION_CLOSED` listing the entries and rolling back; a core test per path and one for a done-to-done regroup (BUG-004, `closed-session-stays-done`). <!-- commit: 099302e7531c388744ddfe0464d7f63008061e4a -->
  - Task dependencies: none
  - Commit group: workflow-closed-session
- [x] T12.2 Resolve a gitdir without `commondir` as the common git folder so separate-git-dir and submodule worktrees share their main checkout's workspace; a `detect` test for the separate-git-dir layout with a linked worktree (BUG-005, `worktree-separate-git-dir`). <!-- commit: 2a5ea31885afada5ae8c8f8f5e96509b43eb8bf0 -->
  - Task dependencies: none
  - Commit group: worktree-separate-git-dir
- [x] T12.3 Build and subtract `--since` durations with checked arithmetic, returning `INVALID_INPUT` on overflow; tests for both reproductions (BUG-006, `since-duration-overflow`). <!-- commit: e357e32dd3c4c2acab1595475c171b88023ac190 -->
  - Task dependencies: none
  - Commit group: since-duration-overflow
- [x] T12.4 Skip the skill refresh with a notice, and refuse `skills install`, when the skill folder or `SKILL.md` is a symlink; tests for a symlinked folder and file (BUG-007, `skill-refresh-symlink`). <!-- commit: 60936cdb91a1e40668f2dcb92df82c347edc6f44 -->
  - Task dependencies: none
  - Commit group: skill-refresh-symlink
- [x] T12.5 Give the session resume test an unfinished entry and a fog item and assert their IDs in `unfinished`, `fog`, and `recent` (BUG-008, `session-resume-test-name`). <!-- commit: 36e0f25f5b44727fa0c245837559dbd7ee7a0b8a -->
  - Task dependencies: none
  - Commit group: session-resume-test-name
- [x] T12.6 User Manual Verification <!-- commit: 36e0f25f5b44727fa0c245837559dbd7ee7a0b8a -->

- Phase completion commit: `36e0f25f5b44727fa0c245837559dbd7ee7a0b8a`

## Phase 13: Track-level User Manual Verification

### Outcome

The complete track, including review remediations 1 and 2, is verified against the approved specification and acceptance criteria: `task check` passes on the final head and the AC-032 dogfood loop still works.

- [x] T13.1 User Manual Verification <!-- commit: 36e0f25f5b44727fa0c245837559dbd7ee7a0b8a -->

- Phase completion commit: `36e0f25f5b44727fa0c245837559dbd7ee7a0b8a`

## Phase 14: Review remediation 3

- Phase dependencies: P13

### Outcome

The finding of review cycle 3 (`bugs/review-3.md`, from round 2 of the pull-request review of PR #4) is fixed: a refusal caused by a deleted session tells the agent to restore it first. Manual verification: `task check` passes and the reproduction's message names `ornotes session restore`.

- [x] T14.1 Select whether each stranded entry's session is deleted, mark deleted sessions in the refusal's `details` (`deleted_sessions`), and tell the agent to run `ornotes session restore <session>` first when any are deleted; a core test for the deleted-session case (BUG-009, `closed-session-deleted-advice`). <!-- commit: 2e7285961fdd399976034b95e1a66d9da8081e6d -->
  - Task dependencies: none
  - Commit group: closed-session-deleted-advice
- [x] T14.2 User Manual Verification <!-- commit: 2e7285961fdd399976034b95e1a66d9da8081e6d -->

- Phase completion commit: `2e7285961fdd399976034b95e1a66d9da8081e6d`

## Phase 15: Track-level User Manual Verification

### Outcome

The complete track, including review remediations 1 to 3, is verified against the approved specification and acceptance criteria: `task check` passes on the final head and the AC-032 dogfood loop still works.

- [x] T15.1 User Manual Verification <!-- commit: 2e7285961fdd399976034b95e1a66d9da8081e6d -->

- Phase completion commit: `2e7285961fdd399976034b95e1a66d9da8081e6d`

## Approval

Pending the owner's single approval of the specification and this plan.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
