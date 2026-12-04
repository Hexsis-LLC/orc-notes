# Plan: Wake triggers, deadlines, and the waiting view

- Track: `wake-triggers-deadlines`
- Spec revision: 1
- Plan revision: 1
- Status: proposed

The track declares no Cadre dependency. It gates on sync phase 5 instead.

- **Before phase 1:** sync phase 5's pull request ([#142](https://github.com/Hexsis-LLC/orc-notes/pull/142), schema 9) has merged on `main`, and `main` is merged into `feat/wake-triggers-deadlines`. T1.1 checks both, and stops if either isn't true. Building does not start until the orchestrator says so.
- **Schema:** yes, one step, schema 10, on top of #142's schema 9 (spec FR-030 to FR-032). If another schema step has reached `main` first, this track's step takes the next number and T1.1 records it.
- **Sync:** `entry.next`, `entry.touch`, and `entry.status` go to body version 3, `entry.add` to 2, `workspace.set` to 3, and `entry.deadline` is a new kind at 1 (FR-031).
- **One pull request** from `feat/wake-triggers-deadlines` to `main`, reviewed under `docs/agents/review.md`, after the track-level verification.

Rules for every phase:

- Never run the CLI or the app against the owner's real data folder, `~/.claude`, or `~/.codex`, and never reach `https://orc.ex3.dev`. Every try-out uses temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`. Sync tests start the service in process.
- Never open anything on the owner's desktop or capture its screen. App screenshots come from a headless browser over the dev fixtures, with stand-in openers.
- Every test is Given/When/Then with `gwt-tester`, following `docs/development/writing-tests.md`, and asserts only what its name says. The CLI's commands, flags, JSON fields, and error codes are contract lists: pin each addition.
- Each CLI change updates `skills/orcnotes/SKILL.md` and the skill text tests in the same commit.
- Every Svelte change goes through the `svelte` MCP server's docs, and `svelte-autofixer` runs on each changed component until it reports nothing.
- Before each push, run the tests the change affects, lint and format for the touched files (`task fmt`), and `scripts/check-names.sh` after `git add`. CI runs `task check`; nothing merges until it is green at the head. Desktop crate tests run through `scripts/test-desktop.sh`.
- Bring `main` in by merge, never rebase; never force-push.

## Phase 1: Decisions and schema 10

- Phase dependencies: none

### Outcome

The register records the owner's decision of 2026-12-05; the glossary defines **Parked**, **Wake trigger**, **Park reason**, and **Deadline**, and narrows **Revisit time**; a new ADR (the next free number, 0026 unless one lands first) records schema 10, the derived park, and the sync bodies. Schema 10 migrates a schema 9 database and brings a schema 9 workspace snapshot to 10 on arrival. No behaviour changes yet.

Manual verification: a copy of a schema 9 database in a temporary folder migrates with a backup and unchanged entries; the register, glossary, and ADR read correctly.

- [ ] T1.1 Check the gate: #142 is merged on `main` and `main` is merged into this branch, and confirm the next schema number; stop and report if not. Load `docs-governance` and `domain-modeling`. Add the dated register entry "Park entries until another entry finishes, and give them deadlines" quoting the owner's comment on #140, the skipped items 4 and 5, #102's app part, and the orchestrator's settled choices (spec, Settled engineering choices and Open questions as answered), with dated Changed notes on "Enforce the staleness rules agents declare" and "Run checkpoints for the agent and settle each item". Add the glossary terms, and the ADR listed in `docs/adr/README.md`.
  - Task dependencies: none
  - Commit group: decisions
- [ ] T1.2 Schema 10 (FR-030, FR-032): `entries.wake_on_id`, `entries.park_reason`, `entries.deadline_at`, `workspaces.deadline_warning_secs` and its threshold-history name, and the checkpoint item kinds `deadline_near` and `deadline_passed` (rebuilding the tables whose CHECK lists them, as schema 7 did); the version snapshot's `wake_on`, `park_reason`, and `deadline_at` with serde defaults and `FIELDS`; the snapshot step 9 to 10 in `sync/snapshot.rs` and the machine-share step. Tests: migration backup, no invented park or deadline, old versions read as none, snapshot arrival.
  - Task dependencies: T1.1
  - Commit group: schema-10
- [ ] T1.3 User Manual Verification

- Phase completion commit: pending

## Phase 2: Wake triggers and park reasons

- Phase dependencies: P1

### Outcome

`--wake-on` parks an entry until another finishes, adding the blocker link when missing; every park records a reason; unlink and the clearing writes clear the park; a parked entry is neither overdue nor `next_step_stale`, in checkpoints, `ENTRIES_OVERDUE`, `entry list --overdue`, and the retro; the trigger's finish raises `blocker_finished`; `entry show` and `entry list` print the park. Every write syncs and replays.

Manual verification: with temporary folders, park an entry on another, finish the trigger, and see `blocker_finished` at the next checkpoint; run every new refusal's advice; replay on a second in-process machine.

- [ ] T2.1 Core: `park.rs` (extending `revisit.rs`) with the derived parked state over revisit and trigger, the trigger's checks (`WAKE_ON_FINISHED`, self, workspace), the link added under `link.rs`'s rules, the park reason, and clearing on the writes FR-006 names and on unlink (FR-001 to FR-009). Staleness, checkpoint kinds, and the retro's overdue time use the derived state, counting from the trigger's finish (FR-008, FR-010). New `ErrorCode::WakeOnFinished`. Follow `patterns/core-invariant-guards.md` and `patterns/scope-guards-to-the-change.md`.
  - Task dependencies: none
  - Commit group: wake-core
- [ ] T2.2 Sync: `entry.next`, `entry.touch`, and `entry.status` at body version 3 with `wake_on` (and `entry.next`'s `reason`); replay applies them and `entry.unlink`'s clearing deterministically; tests on two in-process machines, and that a version 3 body is refused by a build that knows only 2 (FR-031, NFR-005).
  - Task dependencies: T2.1
  - Commit group: wake-sync
- [ ] T2.3 CLI and skill: `--wake-on` on `entry touch`, `entry next`, and `entry status`; `--reason` on `entry next`; `REASON_REQUIRED` on a park without a reason, with advice that runs (`patterns/actionable-refusals.md`); the park in `entry show` and `entry list` text and JSON (FR-011); the skill's Next steps, Checkpoints, Order of refusals, and Error codes; contract and skill text tests.
  - Task dependencies: T2.1
  - Commit group: wake-cli
- [ ] T2.4 User Manual Verification

- Phase completion commit: pending

## Phase 3: Deadlines

- Phase dependencies: P2

### Outcome

An entry carries a deadline set by `entry add --deadline` or `entry deadline set|clear`; the workspace's deadline warning is a user-said threshold; checkpoints raise `deadline_near` and `deadline_passed` beside other items, parked entries included; `session resume` and `session show` list near and passed deadlines; `entry show` and `entry list` print them. Every write syncs and replays.

Manual verification: with temporary folders and a shifted clock in tests, set a deadline inside the warning, see `deadline_near` at the next checkpoint beside a parked entry's other item, settle it each way, and see `deadline_passed` once it passes.

- [ ] T3.1 Core: `deadline.rs` with set, move (reason), clear (reason), `NO_CHANGE`, finished-entry refusal, met or missed; the workspace threshold with `--user-said` history; the two checkpoint kinds raised beside the entry's item once per deadline value, with their settle outcomes and commands (FR-012 to FR-017); the `deadlines` section of `session resume` and `session show` (FR-018).
  - Task dependencies: none
  - Commit group: deadline-core
- [ ] T3.2 Sync: `entry.add` at body version 2 with `deadline`, the new kind `entry.deadline`, and `workspace.set` at body version 3; replay tests on two in-process machines (FR-031).
  - Task dependencies: T3.1
  - Commit group: deadline-sync
- [ ] T3.3 CLI and skill: `entry add --deadline`, `entry deadline set|clear`, `workspace set --deadline-warning|--clear-deadline-warning`, `checkpoint settle --outcome on-track|still-needed`, the deadline in `entry show`, `entry list`, `workspace show`, and `session resume|show` (FR-019); the skill's Entries, Checkpoints, Sessions and workspaces, and JSON sections; contract and skill text tests.
  - Task dependencies: T3.1
  - Commit group: deadline-cli
- [ ] T3.4 User Manual Verification

- Phase completion commit: pending

## Phase 4: The waiting view

- Phase dependencies: P3

### Outcome

`orcnotes waiting` lists what waits on the human with its age and "What I need from you", the parked entries, and the near or passed deadlines, in text and JSON, for one session or the workspace, here or from another machine's copy. The core's read serves the CLI and the app. The skill carries the "Waiting on you" section rule. `task bench` times the new read.

Manual verification: with temporary folders, an entry waiting on the human, a parked one, and one past its deadline appear in their sections with the fields FR-021 to FR-025 name; `--json`, `--session`, and `--machine` behave as specified; `task bench` passes.

- [ ] T4.1 Core: `waiting.rs` with the waited-since computation from versions (FR-022), the "What I need from you" extraction through `note_shape.rs`'s parser, and the three sections, for this machine and read-only copies (FR-020 to FR-025).
  - Task dependencies: none
  - Commit group: waiting-core
- [ ] T4.2 CLI and skill: `orcnotes waiting [--session] [--workspace] [--machine]` text and JSON; the skill's "Waiting on you" section rule and how to build it from the command (FR-026); contract and skill text tests; `scripts/bench-cli.sh` times it (NFR-004).
  - Task dependencies: T4.1
  - Commit group: waiting-cli
- [ ] T4.3 Docs: `docs/product/overview.md` describes parks, wake triggers, deadlines, and `orcnotes waiting`; `docs/development/cli.md` if its try-out steps change.
  - Task dependencies: T4.2
  - Commit group: waiting-docs
- [ ] T4.4 User Manual Verification

- Phase completion commit: pending

## Phase 5: The desktop app

- Phase dependencies: P4

### Outcome

The app's Waiting on you shows each entry's age and deadline, and the entry view shows an entry's park and deadline, read-only, for this machine's work and other machines' copies, with no new command or permission. Dev fixtures cover each state.

Manual verification: headless screenshots over the dev fixtures, at desktop and phone widths, light and dark, of Waiting on you with ages and a near and a passed deadline, and of an entry view with a park on a trigger and a deadline; the read-only boundary tests pass.

- [ ] T5.1 Tauri and core reads: the waiting and entry reads carry `waiting_since`, `deadline_at`, `deadline_state`, `parked`, `revisit_at`, `wake_on`, and `park_reason` (FR-029); command tests through `scripts/test-desktop.sh`, the command list and permissions unchanged; `bench_reads` within budget.
  - Task dependencies: none
  - Commit group: app-reads
- [ ] T5.2 Front end: Waiting on you's age and deadline (FR-027) and the entry view's park and deadline (FR-028), following `docs/design/desktop-app.md` and the quiet-neutral prototypes; fixtures in `apps/desktop/src/lib/api/fixtures`; Vitest component tests; the svelte MCP server and `svelte-autofixer` on each changed component; `docs/design/desktop-app.md` updated.
  - Task dependencies: T5.1
  - Commit group: app-views
- [ ] T5.3 User Manual Verification

- Phase completion commit: pending

## Phase 6: Track-level User Manual Verification

### Outcome

The human verifies the complete track against the approved specification and acceptance criteria.

- [ ] T6.1 User Manual Verification

- Phase completion commit: pending

## Approval

Pending. The orchestrator approves under the owner's standing rules, in its thread, with this proposal's digest.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
