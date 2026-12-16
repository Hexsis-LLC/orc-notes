# Plan: Wake triggers, deadlines, and the waiting view

- Track: `wake-triggers-deadlines`
- Spec revision: 2
- Plan revision: 4
- Status: proposed

The track declares no Cadre dependency. It gates on sync phase 6 from phase 2 instead.

- **Phase 1** changes no schema and no sync operation. It starts at once.
- **Before phase 2:** sync phase 6's pull request ([#206](https://github.com/Hexsis-LLC/orc-notes/pull/206), schemas 11 and 12, ADRs 0027 and 0028) has merged on `main`, and `main` is merged into this track's branch. T2.1 checks both, and stops and reports if either isn't true.
- **Schema:** one step, in phase 2, taking the next free number when phase 2 starts: 13 if #206 has taken 11 and 12 and nothing else has landed, the number after the latest otherwise (sync phase 7 also takes one). T2.1 records the number taken in the ADR and the phase learning (spec FR-030 to FR-033).
- **Sync:** each changed kind takes its next body version when its phase starts: `entry.next`, `entry.touch`, and `entry.status` from 2, `entry.add` from 1, `workspace.set` from 2 unless sync phase 7 has moved it, and `entry.deadline` new at 1 (FR-032). Every new write replays under ADR 0028's rules (FR-034).
- **One pull request per phase** against `main`, each reviewed under `docs/agents/review.md` and ready only when CI's `task check` is green at its head. A phase builds on the previous phase's branch, and merges `main` in once that phase has merged. The track's Cadre bookkeeping travels in the phase's pull request.

Rules for every phase:

- Never run the CLI or the app against the owner's real data folder, `~/.claude`, or `~/.codex`, and never reach `https://orc.ex3.dev`. Every try-out uses temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`. Sync tests start the service in process.
- Never open anything on the owner's desktop or capture its screen. App screenshots come from a headless browser over the dev fixtures, with stand-in openers, in the machine's own time zone.
- Every User Manual Verification task is run by agents, headless and with test data, and its evidence is recorded in the execution record and the phase's pull request; the owner runs none (NFR-008). A part no agent can reach headless is recorded as not checked.
- Every test is Given/When/Then with `gwt-tester`, following `docs/development/writing-tests.md`, and asserts only what its name says. The CLI's commands, flags, JSON fields, and error codes are contract lists: pin each addition.
- Each CLI change updates `skills/orcnotes/SKILL.md` and the skill text tests in the same commit.
- Every Svelte change goes through the `svelte` MCP server's docs, and `svelte-autofixer` runs on each changed component until it reports nothing.
- Before each push, run the tests the change affects, lint and format for the touched files (`task fmt`), and `scripts/check-names.sh` after `git add`. CI runs `task check`; nothing merges until it is green at the head. Desktop crate tests run through `scripts/test-desktop.sh`.
- Bring `main` in by merge, never rebase; never force-push.

## Phase 1: Decisions and what waits on the human

- Phase dependencies: none

### Outcome

The register records the owner's decision of 2026-12-05; the glossary defines **Parked**, **Wake trigger**, **Park reason**, and **Deadline**, and narrows **Revisit time**. `orcnotes waiting` lists what waits on the human, each with how long it has waited and its human note's "What I need from you", for one session or the workspace, here, in a linked workspace, or from another machine's copy, and the skill carries the "Waiting on you" section rule. The core computes the waited-since time once, for the CLI now and the app in phase 5. No schema or sync change.

Manual verification (agents, headless): with temporary folders, an entry waiting on the human appears with its age and its note's need, and one whose note predates the shape rule shows the command that prints it; `--json`, `--session`, and `--machine` behave as specified; `task bench` passes with `orcnotes waiting` timed.

- [x] T1.1 Load `docs-governance` and `domain-modeling`. Add the dated register entry "Park entries until another entry finishes, and give them deadlines" quoting the owner's comment on #140, the skipped items 4 and 5, #102's app part, and the orchestrator's settled choices (spec, Settled engineering choices and Open questions as answered), with dated Changed notes on "Enforce the staleness rules agents declare" and "Run checkpoints for the agent and settle each item". Add the glossary terms. Run the agreement search and record each outcome in the phase learning. <!-- commit: 58e379a1 -->
  - Task dependencies: none
  - Commit group: decisions
- [x] T1.2 Core: `waiting.rs` with the waited-since computation from versions in version order by time written (FR-022), the "What I need from you" extraction through `note_shape.rs`'s parser, and the `Waiting on you` section, for this machine, linked workspaces, and read-only copies (FR-020, FR-021, and FR-025's `waiting_on_human`). Tests over versions with a status that leaves and re-enters the human's group, and over a linked workspace's other machine's session. <!-- commit: 5327f32f -->
  - Task dependencies: none
  - Commit group: waiting-core
- [x] T1.3 CLI and skill: `orcnotes waiting [--session] [--workspace] [--machine]` text and JSON with its first section; the skill's "Waiting on you" section rule and how to build it from the command (FR-026); contract and skill text tests; `scripts/bench-cli.sh` times it (NFR-004). <!-- commit: 57d622fa -->
  - Task dependencies: T1.2
  - Commit group: waiting-cli
- [x] T1.4 User Manual Verification <!-- commit: 57d622fa -->

- Phase completion commit: `b5dd2b02513ef2db39fc6b858eb4ffdc434c8a34`

## Phase 2: Schema step and wake triggers

- Phase dependencies: P1

### Outcome

The schema step migrates a database from the schema before with a backup, and brings a snapshot from the schema before to the new one on arrival. `--wake-on` parks an entry until another finishes, adding the blocker link when missing; every park records a reason; unlink and the clearing writes clear the park; a parked entry is neither overdue nor `next_step_stale`, in checkpoints, `ENTRIES_OVERDUE`, `entry list --overdue`, and the retro; the trigger's finish raises `blocker_finished`; `entry show` and `entry list` print the park. Every write syncs and replays under ADR 0028, conflicts included. A new ADR records the step, the derived park, the bodies, and their replay rules.

Manual verification (agents, headless): a copy of a database at the schema before, in a temporary folder, migrates with a backup and unchanged entries; park an entry on another, finish the trigger, and see `blocker_finished` at the next checkpoint; run every new refusal's advice; replay on a second in-process machine, in a linked workspace and in a copy.

- [x] T2.1 Check the gate: #206 is merged on `main` and `main` is merged into this branch; stop and report if not. Record the schema number and body versions taken. Add the ADR (the next free number, 0029 unless another lands first), listed in `docs/adr/README.md`, with the options considered, and link it from the register entry. Schema step (FR-030, FR-031, FR-033): `entries.wake_on_id` as a foreign key to `entries`, `entries.park_reason`, `entries.deadline_at`, `workspaces.deadline_warning_secs` and its threshold-history name, and the checkpoint item kinds `deadline_near` and `deadline_passed` with the outcomes `on-track` and `still-needed`, rebuilding `checkpoint_items` and `workspace_setting_events` with every trigger and index they had (global-ID, history, and sync phase 6's received-time triggers); the version snapshot's `wake_on`, `park_reason`, and `deadline_at` with serde defaults and `FIELDS`; the snapshot step from the schema before in `sync/snapshot.rs` and the machine-share step. Tests: migration backup, no invented park or deadline, the rebuilt tables' triggers and indexes, old versions read as none, snapshot arrival. <!-- commit: 7ebb5d50 -->
  - Task dependencies: none
  - Commit group: schema
- [x] T2.2 Core: `park.rs` (extending `revisit.rs`) with the derived parked state over revisit and trigger, the trigger's checks (`WAKE_ON_FINISHED`, self, workspace), the link added under `link.rs`'s rules, the park reason, and clearing on the writes FR-006 names and on unlink (FR-001 to FR-009). Staleness, checkpoint kinds, and the retro's overdue time use the derived state, counting from the trigger's finish (FR-008, FR-010). New `ErrorCode::WakeOnFinished`. Follow `patterns/core-invariant-guards.md` and `patterns/scope-guards-to-the-change.md`. <!-- commit: d9c97465 -->
  - Task dependencies: T2.1
  - Commit group: wake-core
- [x] T2.3 Sync: `entry.next`, `entry.touch`, and `entry.status` at their next body version with `wake_on` (and `entry.next`'s `reason`); replay applies them and `entry.unlink`'s clearing deterministically, rechecking only what FR-034 names. Tests on two in-process machines in a linked workspace and a copy: a loop through the other machine's earlier link becomes the same sync conflict on both; a trigger the other machine finished first leaves the park ended and raises `blocker_finished`; a rewind of the trigger's creation sets aside and restores the park by global ID; a body at the new version is refused by a build that knows only the one before (FR-032, FR-034, NFR-005, AC-016). <!-- commit: d4fae501 -->
  - Task dependencies: T2.2
  - Commit group: wake-sync
- [x] T2.4 CLI and skill: `--wake-on` on `entry touch`, `entry next`, and `entry status`; `--reason` on `entry next`; `REASON_REQUIRED` on a park without a reason, with advice that runs (`patterns/actionable-refusals.md`); the park in `entry show` and `entry list` text and JSON (FR-011); `sync settle --redo` carrying the new flags if sync phase 7 has landed; the skill's Next steps, Checkpoints, Order of refusals, and Error codes; contract and skill text tests. <!-- commit: 1ab25402 -->
  - Task dependencies: T2.2
  - Commit group: wake-cli
- [x] T2.5 User Manual Verification <!-- commit: 0480ea50e56944b2a1da2abc8c191c706b07f95a -->

- Phase completion commit: `0480ea50e56944b2a1da2abc8c191c706b07f95a`

## Phase 3: Deadlines

- Phase dependencies: P2

### Outcome

An entry carries a deadline set by `entry add --deadline` or `entry deadline set|clear`; the workspace's deadline warning is a user-said threshold; checkpoints raise `deadline_near` and `deadline_passed` beside other items, parked entries included; `session resume` and `session show` list near and passed deadlines; `entry show` and `entry list` print them. Every write syncs and replays under ADR 0028.

Manual verification (agents, headless): with temporary folders and a shifted clock in tests, set a deadline inside the warning, see `deadline_near` at the next checkpoint beside a parked entry's other item, settle it each way, and see `deadline_passed` once it passes; replay a deadline change on a second in-process machine.

- [x] T3.1 Core: `deadline.rs` with set, move (reason), clear (reason), `NO_CHANGE`, finished-entry refusal, met or missed; the workspace threshold with `--user-said` history; the two checkpoint kinds raised beside the entry's item once per deadline value, with their settle outcomes and commands (FR-012 to FR-017); the `deadlines` section of `session resume` and `session show` (FR-018). <!-- commit: 135362aa -->
  - Task dependencies: none
  - Commit group: deadline-core
- [x] T3.2 Sync: `entry.add` at its next body version with `deadline`, the new kind `entry.deadline` at 1, and `workspace.set` at its next body version; replay tests on two in-process machines in a linked workspace and a copy, including a deadline change on an entry the other machine finished first becoming a sync conflict and a repeated change applying as nothing (FR-032, FR-034, AC-016). <!-- commit: b3d7fcc8 -->
  - Task dependencies: T3.1
  - Commit group: deadline-sync
- [x] T3.3 CLI and skill: `entry add --deadline`, `entry deadline set|clear`, `workspace set --deadline-warning|--clear-deadline-warning`, `checkpoint settle --outcome on-track|still-needed`, the deadline in `entry show`, `entry list`, `workspace show`, and `session resume|show` (FR-019); `sync settle --redo` carrying the new flags if sync phase 7 has landed; the skill's Entries, Checkpoints, Sessions and workspaces, and JSON sections; contract and skill text tests. <!-- commit: c42d9602753d2f00d32e79d731d067473e6c4d36 -->
  - Task dependencies: T3.1
  - Commit group: deadline-cli
- [x] T3.4 User Manual Verification <!-- commit: d6e43a20ce8864465250e65f0bddb4a73b417a41 -->

- Phase completion commit: `d6e43a20ce8864465250e65f0bddb4a73b417a41`

## Phase 4: The whole waiting view

- Phase dependencies: P3

### Outcome

`orcnotes waiting` adds its `Parked` and `Deadlines` sections, and each waiting item its deadline, in text and JSON (FR-023 to FR-025), here, in a linked workspace, or from another machine's copy. The product docs describe parks, wake triggers, deadlines, and `orcnotes waiting`. `task bench` still passes.

Manual verification (agents, headless): with temporary folders, an entry waiting on the human, a parked one, and one past its deadline appear in their sections with the fields FR-021 to FR-025 name; `--json`, `--session`, and `--machine` behave as specified; `task bench` passes.

- [x] T4.1 Core: the `Parked` and `Deadlines` sections and the waiting items' `deadline_at` and `deadline_state` in `waiting.rs`, for this machine, linked workspaces, and read-only copies (FR-023 to FR-025). <!-- commit: 7ca043f4 -->
  - Task dependencies: none
  - Commit group: waiting-sections-core
- [x] T4.2 CLI and skill: the two sections in `orcnotes waiting`'s text and JSON; the skill's report of parked entries and near deadlines from the same output (FR-026); contract and skill text tests; the bench still passes. <!-- commit: 1f4dc107 -->
  - Task dependencies: T4.1
  - Commit group: waiting-sections-cli
- [x] T4.3 Docs: `docs/product/overview.md` describes parks, wake triggers, deadlines, and `orcnotes waiting`; `docs/development/cli.md` if its try-out steps change. <!-- commit: 7594549f2ed530f532216632a6901efadc0cd991 -->
  - Task dependencies: T4.2
  - Commit group: waiting-docs
- [x] T4.4 User Manual Verification <!-- commit: 0d8067c31dbb2a2b7a28570348b8fec3a8cc4134 -->

- Phase completion commit: `0d8067c31dbb2a2b7a28570348b8fec3a8cc4134`

## Phase 5: The desktop app

- Phase dependencies: P4

### Outcome

The app's Waiting on you shows each entry's age and deadline, and the entry view shows an entry's park and deadline, read-only, for this machine's work, linked workspaces, and other machines' copies, with no new command or permission. Dev fixtures cover each state.

Manual verification (agents, headless): screenshots from a headless browser over the dev fixtures, in the machine's own time zone, at 360 and 1200 pixels wide, light and dark, of Waiting on you with ages and a near and a passed deadline, and of an entry view with a park on a trigger and a deadline; the read-only boundary tests pass.

- [x] T5.1 Tauri and core reads: the waiting and entry reads carry `waiting_since`, `deadline_at`, `deadline_state`, `parked`, `revisit_at`, `wake_on`, and `park_reason` (FR-029); command tests through `scripts/test-desktop.sh`, the command list and permissions unchanged; `bench_reads` within budget. <!-- commit: ba37652f926a81ef5060e3c5863df7b4222c2c13 -->
  - Task dependencies: none
  - Commit group: app-reads
- [x] T5.2 Front end: Waiting on you's age and deadline (FR-027) and the entry view's park and deadline (FR-028), following `docs/design/desktop-app.md` and the quiet-neutral prototypes, with times in the person's local time zone as the app shows every time; fixtures in `apps/desktop/src/lib/api/fixtures`; Vitest component tests; the svelte MCP server and `svelte-autofixer` on each changed component; `docs/design/desktop-app.md` updated. <!-- commit: 58943b7a81e12f9ef3e6f9b8bb482141043d546d -->
  - Task dependencies: T5.1
  - Commit group: app-views
- [x] T5.3 User Manual Verification <!-- commit: 279e208a08d0923a1e2585ba80c803d5f8ab47f5 -->

- Phase completion commit: `279e208a08d0923a1e2585ba80c803d5f8ab47f5`

## Phase 6: Track-level User Manual Verification

### Outcome

Agents verify the complete track against the approved specification and acceptance criteria, headless and with test data, and record the evidence (NFR-008).

- [x] T6.1 User Manual Verification <!-- commit: 5161febce25db19d1084e6576a64b33766fd37a9 -->

- Phase completion commit: `5161febce25db19d1084e6576a64b33766fd37a9`

## Phase 7: Review remediation 1, the retro's overdue time and the app's clock

- Phase dependencies: P6

### Outcome

Review cycle 1's two bugs (`bugs/review-1.md`) are fixed. The retro's overdue time follows the rule checkpoints, `ENTRIES_OVERDUE` and `entry list --overdue` follow: a park ends at the earlier of its revisit time and its trigger's finish, and the staleness rule then counts from the latest of the last check and whichever of the two had passed by each moment (FR-001, FR-008, FR-010). With a view open and no data change, the app's Waiting on you and entry view move a deadline into near and end a park whose revisit time passes, as they already move a deadline into passed (FR-027, FR-028). This phase starts from `main` on its own branch and merges through its own pull request with a merge commit.

Manual verification (agents, headless):
- BUG-001's reproduction, on temporary data: the retro's overdue time for e1 is one hour, the time `entry list --overdue` held it overdue, and the order where the revisit time passes before the trigger finishes gives the time that rule gives too;
- BUG-002's reproduction, in component tests with fake timers over the dev fixtures: the deadline takes the accent once within the warning, and the entry view stops showing the park once its revisit time passes, with no new command or permission;
- the touched crates' and the app's tests pass, and CI's `task check` is green at the pull request's head.

- [x] T7.1 Test first, Given/When/Then with `gwt-tester`, in `crates/orcnotes-core/tests/retro.rs`: given an entry under a one-hour rule parked on another with `--revisit 1d`, checked three hours ago, whose trigger finished two hours ago, when its retro is read, then its overdue time is one hour; given the same park whose revisit time passed three hours ago and whose trigger finished an hour ago, then its overdue time is what the live rule gives (overdue from the revisit time plus the rule until the trigger finished, then from the finish plus the rule). Then make `retro::overdue_time` judge each version's span with the same rule as `park::ParkTimes` (`is_parked` and `counts_from`), counting only the revisit time and trigger finish that had passed at each moment, preferably through one shared function rather than a second copy (BUG-001, `retro-overdue-trigger-before-revisit`, FR-008, FR-010). <!-- commit: 987f054b665c1d4c48fb937a8e41f9b3712a1166 -->
  - Task dependencies: none
  - Commit group: retro-overdue
- [x] T7.2 Test first, Vitest component tests with fake timers: with the view open and no data change, a deadline read as `later` takes the near style once within the workspace's deadline warning, and the entry view's Parked row goes once its revisit time passes. Then give the front end what it needs to judge that, such as the time a deadline turns near on the reads the app already makes, and use it in `Deadline.svelte`, `deadlineNow`, and `EntryDetail.svelte`, keeping the app's command list and permissions unchanged (NFR-003). Use the `svelte` MCP server's docs and run `svelte-autofixer` on each changed component until it reports nothing; update `docs/design/desktop-app.md` if it describes the states (BUG-002, `app-clock-park-and-near`, FR-027, FR-028, FR-029). <!-- commit: a4c13eb0accf42197e46cd3e19adcc4f18063163 -->
  - Task dependencies: none
  - Commit group: app-clock
- [x] T7.3 Run the affected checks: the tests these tasks touch (desktop crate tests through `scripts/test-desktop.sh`), `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, the app's lint and Vitest, and `scripts/check-names.sh` after `git add`. Push, open the phase's pull request to `main` saying what was and wasn't checked, read CI's `task check` conclusion at its head with `gh`, and fix until it is green. <!-- commit: 4b63afdc3369d2ce7f4e423dd9a1d6cf462bf4c9 -->
  - Task dependencies: T7.1, T7.2
  - Commit group: p7-pull-request
- [x] T7.4 User Manual Verification <!-- commit: 4b63afdc3369d2ce7f4e423dd9a1d6cf462bf4c9 -->

- Phase completion commit: `4b63afdc3369d2ce7f4e423dd9a1d6cf462bf4c9`

## Phase 8: Track-level User Manual Verification

### Outcome

Agents verify the complete track again, after review remediation 1, against the approved specification and acceptance criteria, headless and with test data, as Phase 6 did, with the two reproductions in `bugs/review-1.md` now giving the approved results and CI's `task check` green at `main`'s head after Phase 7's merge (NFR-008).

- [x] T8.1 User Manual Verification <!-- commit: 27a74a2e45801b8b4e542da27f8bdbb902ddee6b -->

- Phase completion commit: `27a74a2e45801b8b4e542da27f8bdbb902ddee6b`

## Phase 9: Review remediation 2, the retro's count after versions that aren't a check

- Phase dependencies: P8

### Outcome

Review cycle 2's bug (`bugs/review-2.md`) is fixed. The retro's overdue time counts each version's staleness rule from the entry's last check, as checkpoints, `ENTRIES_OVERDUE`, and `entry list --overdue` do. A version that doesn't restart the last check keeps the previous check's time:

- a deadline write (`entry deadline set` or `clear`);
- a link write, the unlink that clears a wake trigger included.

So the retro reports the overdue time the session was held to after such a write (FR-008, FR-010). This phase starts from `main` on its own branch and merges through its own pull request with a merge commit.

Manual verification (agents, headless):
- BUG-001's two reproductions in `bugs/review-2.md`, on temporary data:
  - after an unlink that ends a trigger-only park, the retro's overdue time and its ongoing flag agree with `entry list --overdue`;
  - they agree too after a deadline write on an entry not yet overdue;
- cycle 1's reproductions in `bugs/review-1.md` still give their approved results;
- the touched crates' tests pass, and CI's `task check` is green at the pull request's head.

- [x] T9.1 Test first, Given/When/Then with `gwt-tester`, in `crates/orcnotes-core/tests/retro.rs`, covering both reproductions of `bugs/review-2.md`, each pinning that the retro's overdue time, and whether it lists the entry as still overdue, agree with what `staleness::list_overdue` gives: an entry under a one-hour rule, parked on another with no revisit time and checked three hours ago, unlinked from its trigger 30 minutes ago; and an entry under a one-hour rule, checked 90 minutes ago, whose deadline was set 40 minutes ago. Then make `retro::overdue_time` carry each entry's last check across versions that aren't a check, and pass it to `ParkTimes::is_parked_at` and `counts_from_at` in place of the version's time (BUG-001, `retro-counts-non-check-versions`, FR-008, FR-010). Prefer telling the versions apart from data the retro already reads, such as a version's `changed` fields; a schema change, if needed, takes the next free schema number and an ADR note. <!-- commit: da3e7b899f3f8055f81478b1d0cf71f0d7ec0fd5 -->
  - Task dependencies: none
  - Commit group: retro-checks
- [x] T9.2 Run the affected checks: the core tests this task touches, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, and `scripts/check-names.sh` after `git add`. Push, open the phase's pull request to `main` saying what was and wasn't checked, read CI's `task check` conclusion at its head with `gh`, and fix until it is green. <!-- commit: 051336e49cd1ea5c1dd5bdd769d1a8fa1f86c7df -->
  - Task dependencies: T9.1
  - Commit group: p9-pull-request
- [x] T9.3 User Manual Verification <!-- commit: 051336e49cd1ea5c1dd5bdd769d1a8fa1f86c7df -->

- Phase completion commit: `051336e49cd1ea5c1dd5bdd769d1a8fa1f86c7df`

## Phase 10: Track-level User Manual Verification

### Outcome

Agents verify the complete track again, after review remediation 2, against the approved specification and acceptance criteria, headless and with test data, as Phases 6 and 8 did. The reproductions in `bugs/review-1.md` and `bugs/review-2.md` give their approved results, and CI's `task check` is green at `main`'s head after Phase 9's merge (NFR-008).

- [x] T10.1 User Manual Verification <!-- commit: 0ba4e84cd170642d6cf5a2e1204eff74a80c3d66 -->

- Phase completion commit: `0ba4e84cd170642d6cf5a2e1204eff74a80c3d66`

## Approval

Pending. The orchestrator approves under the owner's standing rules, in its thread, with this proposal's digest.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
