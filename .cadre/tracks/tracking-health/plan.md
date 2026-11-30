# Plan: Tracking health

- Track: `tracking-health`
- Spec revision: 3
- Plan revision: 7
- Status: proposed

Phase 1 records the owner's decisions and the ADRs, and Phase 2 lands schema version 5, every new error code, and the workspace settings, so no later phase adds a migration or an error code. After Phase 2, three lanes run in parallel, split by the area of code they change:

- **Lane A, entries and the log:** Phase 3 (next step) → Phase 4 (drift) → Phase 5 (follow-ups).
- **Lane B, friction:** Phase 6.
- **Lane C, instructions (optional O1, O3, O4):** Phase 8.

Phase 7 (checkpoint) joins lanes A and B. Phase 9 (optional O2 and O5, read views) follows Phase 7. Phase 10 (app reads, skill, contract, and 0.3.0) joins everything, and Phase 11 hardens it and prepares the dogfood check. If the owner cuts an optional item, its tasks are removed and the plan is prepared again before approval.

Every new guard follows `.cadre/patterns/core-invariant-guards.md` and `.cadre/patterns/scope-guards-to-the-change.md`: in the core, on every path that can break its rule, inside the command's transaction, a full rollback on refusal, and the command that clears a blocker skipping it for its own target. Every new refusal follows `.cadre/patterns/actionable-refusals.md`. Every test is Given/When/Then with the `gwt-tester` skill and follows `docs/development/writing-tests.md`. Each task updates the pinned contract lists and the CLI's integration tests for the commands it changes. Every phase ends with `task check` passing on its tree; after integrating parallel lanes, `task check` runs on the merged tree before any push. `main` comes into the track branch by merge, never rebase.

## Phase 1: Decisions and architecture records

- Phase dependencies: none

### Outcome

The owner's six decisions of 2026-11-29, and each approved optional item, are in the register; every doc agrees with them; and ADR 0010 records the schema, the rules, and the desktop app's read contract before code depends on them. Manual verification: read the register, overview, glossary, and ADRs against the spec; every relative link and anchor resolves; `task check` passes.

- [x] T1.1 Run `task setup`, then record D1 to D5 as register entries and D6 as a Changed note on "Give each session harness-aware instructions", dated 2026-11-29, and one entry or Changed note per approved optional item, following docs-governance (FR-001, AC-001). <!-- commit: 2b86ef56f853b5eeeaee582a36a370126be95414 -->
  - Task dependencies: none
  - Commit group: register
- [x] T1.2 Run the agreement search of FR-002 and amend `docs/product/overview.md` (Entries, Instructions, Maps and fog, The CLI), the decisions it names, and `GLOSSARY.md` (Next step, Drift, Follow-up, Checkpoint, Friction, Friction policy; amend Session log and Cadence) with the `domain-modeling` conventions; record every doc that mentions each topic and whether it agrees, was amended, or got a note (FR-002, AC-001, AC-003). <!-- commit: 4baff4a2cd45db9ef470ec4821fb5bdb800420c5 -->
  - Task dependencies: T1.1
  - Commit group: docs-agreement
- [x] T1.3 Write ADR 0010: schema version 5 (every column and table of FR-006), the drift count and its log mark, checkpoint item kinds with their priority and settlement, friction counting, pending, and policy resolution, the `--user-said` record, the read contract for the desktop app (FR-048), and the considered options from the spec's Additional Information (FR-003, FR-006, FR-048, AC-002). <!-- commit: c3163bab6592faa6dda9aec3baa31002c042d7a5 -->
  - Task dependencies: T1.1
  - Commit group: adrs
- [x] T1.4 Add Amended notes to ADRs 0004 (new error codes and JSON fields), 0005 (pointer to ADR 0010), and 0006 (the refusal order of FR-042 and the exemptions of FR-043, rewritten in its current text), and list ADR 0010 in `docs/adr/README.md` (FR-003, FR-042, FR-043, AC-002). <!-- commit: c3163bab6592faa6dda9aec3baa31002c042d7a5 -->
  - Task dependencies: T1.3
  - Commit group: adrs
- [x] T1.5 User Manual Verification <!-- commit: c3163bab6592faa6dda9aec3baa31002c042d7a5 -->

- Phase completion commit: `c3163bab6592faa6dda9aec3baa31002c042d7a5`

## Phase 2: Schema version 5, error codes, and workspace settings

- Phase dependencies: P1

### Outcome

The core migrates any database to version 5 with a backup, knows every new error code, and reads and changes the workspace thresholds with their defaults and recorded user words. Manual verification: with `ORNOTES_DATA_DIR` pointing at a copy of a version-4 database, run `ornotes entry list` and check the backup file, `user_version` 5, and that the data reads back; run `ornotes workspace show` and see the four default thresholds; `task check` passes.

- [x] T2.1 Add migration 5 exactly as ADR 0010 records it, with core tests that a new database reaches version 5 and that a version-4 fixture holding sessions, entries, versions, fog, instructions, pending instructions, and log lines is backed up to `ornotes.db.backup-v4-<time>`, keeps every row, and gains no next step, checkpoint, or friction row (FR-006, AC-004, NFR-004). <!-- commit: 35e8c35d9d69679a51c1f215f25b6cf7dd9a5310 -->
  - Task dependencies: none
  - Commit group: schema-v5
- [x] T2.2 Add the eight error codes of FR-005 to `ErrorCode`, `ErrorCode::ALL` (between `NOT_INSTALLED_CLI` and `STALE_SESSIONS`), and `as_str`, and update the contract test that pins the code list (FR-005). <!-- commit: 56d334fce612ddafd04035603334604bdff0dc93 -->
  - Task dependencies: none
  - Commit group: error-codes
- [x] T2.3 Add the workspace settings: effective `drift_after`, `friction_after`, `checkpoint_every`, and `checkpoint_min_interval_secs` with their defaults; `workspace set --drift-after`, `--friction-after`, `--checkpoint-every`, `--checkpoint-min-interval`, their `--clear-…` forms, and the always-required `--user-said`; a `workspace_setting_events` row per change; `NO_CHANGE` for an unchanged value; and `workspace show` printing each effective value and whether it is the default. Core and CLI tests (FR-016, FR-028, FR-039, AC-017). <!-- commit: 37983aff9e878b9979b4091361ab43b627972abe -->
  - Task dependencies: T2.1
  - Commit group: workspace-settings
- [x] T2.4 User Manual Verification <!-- commit: 37983aff9e878b9979b4091361ab43b627972abe -->

- Phase completion commit: `2b0856bccfb1b17ab3008e8c53089955d1398d3d`

## Phase 3: Next step

- Phase dependencies: P2

### Outcome

Every unfinished entry made or moved through a status change carries a next step and its owner, finishing clears it, `entry next` changes it, and every view shows it. Manual verification: in a temporary repository, add an entry, move it through `doing` and `done` with and without the pair, run `entry next`, and read `entry list`, `entry show`, and `session resume` in text and JSON.

- [x] T3.1 In the core, add the next step and its owner (validated as FR-007) to `entry add`, `fog promote`, `entry status`, `entry workflow`, and `entry restore` into unfinished statuses, refusing with `NEXT_STEP_REQUIRED` without it and `INVALID_INPUT` with it into a done status; clear it when an entry finishes on any path; add `entry::set_next_step` for `entry next` and `entry edit`, with `NO_CHANGE` and the finished-entry refusal; keep it on workflow-level changes and `entry move`; set `next_step_changed_at` and `next_step_log_mark`; include both fields in the version snapshot and `changed`; core tests for each path, including that a refusal writes no version (FR-007, FR-008, FR-009, FR-010, FR-013, AC-007, AC-008, AC-009, AC-010, AC-011, NFR-003). <!-- commit: 7c8e6c13fc4f02507c29efbc0ad3e42b8d5418de -->
  - Task dependencies: none
  - Commit group: next-step-core
- [x] T3.2 Refuse every write whose subject is a live unfinished entry with no next step with `NEXT_STEP_REQUIRED`, except a command that sets its next step or finishes it, on every path that writes an entry; core tests for a migrated entry (FR-012, AC-012). <!-- commit: 5a65866be8e5c93eb840f823d4d52536764db088 -->
  - Task dependencies: T3.1
  - Commit group: next-step-guard
- [x] T3.3 In the CLI, add `--next-step` and `--next-by` to `entry add`, `fog promote`, `entry status`, `entry workflow`, `entry restore`, and `entry edit`, and the `entry next` command (classified as a write in `Command::kind()`); print the next step in `entry list`, `entry show`, and `session resume`; add `next_step`, `next_by`, `next_step_changed_at`, and `drifting` (false until Phase 4) to every JSON entry summary; pin the commands, flags, and fields; integration tests (FR-007, FR-008, FR-009, FR-011, AC-006, AC-013). <!-- commit: 51dd3e6ecce5564eb66a6841d9f0e0500ea81682 -->
  - Task dependencies: T3.1, T3.2
  - Commit group: next-step-cli
- [x] T3.4 User Manual Verification <!-- commit: 51dd3e6ecce5564eb66a6841d9f0e0500ea81682 -->

- Phase completion commit: `51dd3e6ecce5564eb66a6841d9f0e0500ea81682`

## Phase 4: Drift refusal

- Phase dependencies: P3

### Outcome

An entry the log keeps naming without its next step changing is refused writes until the next step changes, and the refusal's advice works. Manual verification: log three lines naming an entry, see the next edit refused with `ENTRY_DRIFTING`, follow its advice, and see the edit succeed; change the threshold with `--user-said` and see the effect.

- [x] T4.1 In the core, compute the drift count from `next_step_log_mark` and the workspace's `drift_after`, and refuse every write whose subject is a drifting entry (each command FR-015 lists, `log add --entry` included) with `ENTRY_DRIFTING` and `details.lines`, unless it sets the next step or finishes the entry; let `entry next` skip `ENTRIES_OVERDUE` for its entry; core tests for each refused path, each exemption, and a drifting entry that is also overdue (FR-014, FR-015, FR-017, FR-043, AC-014, AC-015, AC-016, AC-018). <!-- commit: 4f8585073f3dad29a62c4015070372930f41812b -->
  - Task dependencies: none
  - Commit group: drift-core
- [x] T4.2 In the CLI, print the refusal with the entry, next step, count, lines, and the exact `entry next` command; set `drifting` in JSON summaries; show the effective drift threshold in `workspace show`; an integration test that runs the advice and then the refused command (FR-015, FR-016, AC-014, AC-017, AC-045). <!-- commit: e19c35fc3f673f833391e6dadbfb183d57a1c2ac -->
  - Task dependencies: T4.1
  - Commit group: drift-cli
- [x] T4.3 User Manual Verification <!-- commit: e19c35fc3f673f833391e6dadbfb183d57a1c2ac -->

- Phase completion commit: `e19c35fc3f673f833391e6dadbfb183d57a1c2ac`

## Phase 5: Follow-ups from the log

- Phase dependencies: P4

### Outcome

A log line that promises something creates its follow-up entries in the same command, and the log shows them. Manual verification: run `log add` with two follow-ups and a named entry, then read `ornotes log`, `entry show` on each follow-up, and `session resume`; try mismatched counts and a done status and see nothing written.

- [x] T5.1 In the core, extend `log::add` to create each follow-up as `entry add` would (the line's text as its body, related to each named entry) and record it in `log_line_follow_ups`, all in one transaction that any refusal rolls back; exclude the creating line from a follow-up's own drift count; core tests (FR-014, FR-018, FR-019, AC-019, AC-020, AC-021, NFR-003). <!-- commit: e201df746d3246d0204ef0288a520281d2282d0f -->
  - Task dependencies: none
  - Commit group: follow-ups-core
- [x] T5.2 In the CLI, add `--follow-up`, `--follow-up-next`, `--follow-up-by`, `--follow-up-workflow`, and `--follow-up-status` to `log add`, with a usage error naming the counts when they differ and when the workflow or status is missing; print follow-ups in `ornotes log` and `session resume` and add `follow_ups` to JSON log lines; pin them; integration tests (FR-018, FR-020, AC-019, AC-020). <!-- commit: 94b43bd5996cc0aa71dd8ddd26a30b8676c2d8f0 -->
  - Task dependencies: T5.1
  - Commit group: follow-ups-cli
- [x] T5.3 User Manual Verification <!-- commit: 94b43bd5996cc0aa71dd8ddd26a30b8676c2d8f0 -->

- Phase completion commit: `94b43bd5996cc0aa71dd8ddd26a30b8676c2d8f0`

## Phase 6: Friction tracking

- Phase dependencies: P2

### Outcome

Agents record friction by kind and stable key; a key that reaches the threshold holds the session until it is settled under the user's stored policy, and every settlement and policy change is recorded. Manual verification: record a key three times, see `Friction due:` and the hold, try a wrong outcome, settle it, set a workspace policy with `--user-said`, and settle the next one with the outcome that policy allows; read `friction list`, `friction show`, `friction policy`, and `changes`.

- [x] T6.1 In the core, add friction keys and occurrences: the closed kind set with `FRICTION_KIND_UNKNOWN`, key validation, a key's fixed kind, counting since the last settlement across the workspace's sessions, and the pending state in the acting session at `friction_after`, with no second pending while one stands; core tests (FR-022, FR-023, AC-022, AC-029). <!-- commit: e7bcabc7a46eefdd770d7d4e1bd37e454d08d805 -->
  - Task dependencies: none
  - Commit group: friction-core
- [x] T6.2 In the core, add settlement and policy: the four outcomes with their required fields, the `instruction` outcome adding the instruction in the same transaction, `FRICTION_NOT_PENDING`, policy resolution in the order of FR-026 with `FRICTION_OUTCOME_NOT_ALLOWED`, and policy set and clear with the required user's words, `NO_CHANGE`, and policy events; settling isn't counted as a write; core tests (FR-025, FR-026, FR-027, AC-024, AC-025, AC-026, AC-027, AC-028). <!-- commit: 94dd96c00998b4a3595200e35054662c6118ad85 -->
  - Task dependencies: T6.1
  - Commit group: friction-settle
- [x] T6.3 Add `FRICTION_PENDING` to `session_work::session_write` after `INSTRUCTIONS_PENDING` and before `ENTRIES_OVERDUE`, with `friction settle` and `friction add` exempt as FR-043 says, and to `session close`; core tests that another session isn't held and that each exemption passes (FR-024, FR-040, FR-042, FR-043, AC-023, AC-040). <!-- commit: 6f300f0df01094148a098fb68a5cea54d78a2200 -->
  - Task dependencies: T6.1
  - Commit group: friction-hold
- [x] T6.4 In the CLI, add `friction add`, `friction settle`, `friction list`, `friction show`, `friction policy`, `friction policy set|clear|history`, the `Friction due:` block, and the `Friction` section of `changes`; classify each in `Command::kind()`; pin commands, flags, codes, and fields; integration tests, including one that runs the `FRICTION_PENDING` and `FRICTION_OUTCOME_NOT_ALLOWED` advice (FR-022, FR-025, FR-027, FR-028, FR-029, FR-030, AC-022, AC-024, AC-025, AC-026, AC-027, AC-028, AC-029, AC-030, AC-045). <!-- commit: 4fa970e5a988bbc3a43e15a689f058668ac5d000 -->
  - Task dependencies: T6.2, T6.3
  - Commit group: friction-cli
- [x] T6.5 User Manual Verification <!-- commit: 4fa970e5a988bbc3a43e15a689f058668ac5d000 -->

- Phase completion commit: `3b9320c`

## Phase 7: Checkpoint

- Phase dependencies: P5, P6

### Outcome

OR Notes opens checkpoints on the combined cadence or on demand, raises one item per thing that may have slipped plus the friction question, holds the session until each item is settled one by one, and the baseline no longer carries the every-10 instruction. Manual verification: in a temporary repository, reach a due checkpoint, read its items, see a write refused, settle items by writes and by outcomes (including a follow-up and the friction question), try to settle the wrong kind, and run `checkpoint run`, `checkpoint show`, and `checkpoint list`; `ornotes init` in a new repository has two baseline instructions.

- [x] T7.1 In the core, add checkpoints: the cadence of FR-032 measured from the last opening and the last full settlement, `checkpoint::run`, and item computation with the kinds, one item per entry in FR-034's priority, the single `friction` item, and the first-checkpoint rule after the migration; the opening runs inside the write that makes it due; core tests that age rows instead of using a clock override (FR-032, FR-033, FR-034, AC-031, AC-032, AC-033, AC-043). <!-- commit: de3c16a5f9ec2f82c207128aa5ceb676364426e1 -->
  - Task dependencies: none
  - Commit group: checkpoint-open
- [x] T7.2 In the core, add settlement: `resolved` items settled in the transaction of the entry or fog write that clears them, with the version or fog event; explicit outcomes per kind (FR-035); the `follow-up` outcome through the Phase 5 follow-up code; the `recorded` outcome requiring a friction occurrence since the opening; multi-ID settling of named items only, with `CHECKPOINT_ITEM_NOT_PENDING` and `INVALID_INPUT` naming each offending item and recording nothing; settling isn't counted as a write; core tests (FR-035, FR-036, AC-034, AC-035, AC-036, AC-037, AC-038). <!-- commit: 138daebd2fedbb564a501d5f4f83d14d256a798f -->
  - Task dependencies: T7.1
  - Commit group: checkpoint-settle
- [x] T7.3 Add `CHECKPOINT_PENDING` to `session_work::session_write` in the order of FR-042, with a write on a pending item's entry or fog item, `friction add`, `friction settle`, and `checkpoint settle` exempt as FR-043 says, and to `session close`; core tests for every pair of holds and every exemption (FR-037, FR-040, FR-042, FR-043, AC-040, AC-044). <!-- commit: d35e72344e3c1c690946b7ff7555a12f91fad825 -->
  - Task dependencies: T7.2
  - Commit group: checkpoint-hold
- [x] T7.4 In the CLI, add `checkpoint run`, `checkpoint settle`, `checkpoint show`, and `checkpoint list`, the `Checkpoint c<N> due:` block, the open checkpoint and pending friction in `session resume`, and the `Checkpoints` section of `changes`; drop the every-10 instruction from the baseline; pin everything; integration tests, including ones that run the `CHECKPOINT_PENDING` and `CHECKPOINT_ITEM_NOT_PENDING` advice (FR-030, FR-033, FR-036, FR-038, FR-041, AC-039, AC-041, AC-042, AC-045). <!-- commit: f9727f8956447340bcd01155c36d3ab7ec49316b -->
  - Task dependencies: T7.3
  - Commit group: checkpoint-cli
- [x] T7.5 User Manual Verification <!-- commit: f9727f8956447340bcd01155c36d3ab7ec49316b -->

- Phase completion commit: `f9727f8956447340bcd01155c36d3ab7ec49316b`

## Phase 8: Instruction acknowledgement and cadence (optional O1, O3, O4)

- Phase dependencies: P2

### Outcome

Several named instructions can be acknowledged in one call, a write that carries out a pending instruction acknowledges it with evidence, and instructions can use the combined cadence. Manual verification: acknowledge two instructions at once and see a bad ID refuse the whole call; carry out an instruction with `log add --for`; add an `every:3/10m` instruction and watch when it comes due.

- [x] T8.1 (O1) Let `instructions ack` take several IDs, refusing the whole call with `INSTRUCTION_NOT_PENDING` naming each ID that isn't pending; core and CLI tests (FR-050, AC-051). <!-- commit: 20c9295e77f1b787a5de842895fab599a5581303 -->
  - Task dependencies: none
  - Commit group: ack-many
- [x] T8.2 (O3) Add `--for <instruction>` to every session write: pass `INSTRUCTIONS_PENDING` only when every pending start or write instruction is named, acknowledge each in the same transaction with the command's result as evidence, and refuse an ID that isn't pending; core and CLI tests (FR-052, AC-053). <!-- commit: 610ff2ee3eeb6de032c083d09a456ded86856c0d -->
  - Task dependencies: T8.1
  - Commit group: ack-for
- [x] T8.3 (O4) Add the `every:<N>/<duration>` cadence: parsing, display, due computation from the last time it came due in the session, and `instructions add|edit`; core and CLI tests (FR-053, AC-054). <!-- commit: 33bfa8fa7f74ac95e99acba26828a570991236b3 -->
  - Task dependencies: none
  - Commit group: combined-cadence
- [x] T8.4 User Manual Verification <!-- commit: 33bfa8fa7f74ac95e99acba26828a570991236b3 -->

- Phase completion commit: `75e4c23050d42303a5f7dd6cb1a983b8d0439cb9`

## Phase 9: Read views (optional O2, O5)

- Phase dependencies: P7

### Outcome

Agents can re-read their session without re-arming its start instructions, and maps roll up what sits beneath each parent. Manual verification: run `session show` and confirm no event and no new pending instruction; read `ornotes map` with a parent holding waiting, done, and fogged children.

- [x] T9.1 (O2) Add `ornotes session show <name>`, a read sharing the resume summary's code (next steps, follow-ups, the open checkpoint, and pending friction included) that records nothing; classify it as a read; integration tests (FR-051, AC-052). <!-- commit: e6d54b522ffbcdccec81b5714465db2990b60ccd -->
  - Task dependencies: none
  - Commit group: session-show
- [x] T9.2 (O5) Add roll-ups to the core's map nodes and to `ornotes map` text and JSON, counting live descendants and open fog only; core and CLI tests (FR-054, AC-055). <!-- commit: 82cce8f95a507e735a89d9aa76a5225237307b0c -->
  - Task dependencies: none
  - Commit group: map-rollups
- [x] T9.3 User Manual Verification <!-- commit: 82cce8f95a507e735a89d9aa76a5225237307b0c -->

- Phase completion commit: `82cce8f95a507e735a89d9aa76a5225237307b0c`

## Phase 10: App reads, skill, contract, and 0.3.0

- Phase dependencies: P4, P7, P8, P9

### Outcome

The core offers the reads the desktop app needs, the skill teaches everything this track added, the contract is pinned, and the CLI, core, and skill are 0.3.0 with upgrade steps written. Manual verification: read the rewritten skill end to end against the spec; run `ornotes skills status` from a fresh build in temporary folders; check ADR 0010's read contract against the core's reads; `task check` passes.

- [x] T10.1 Add `friction::overview` and `checkpoint::for_session` to the core with the fields of FR-048, make the CLI's JSON for the same data use the same names, and test both (FR-048, FR-049, AC-048). <!-- commit: c1442cf9b6455ce4d1b820378ad3bd2e4fdc8adb -->
  - Task dependencies: none
  - Commit group: app-reads
- [x] T10.2 Rewrite `skills/ornotes/SKILL.md` for 0.3.0 as FR-044 says, with the pre-0.3.0 section of FR-045, the friction guidance of FR-031, the follow-up rule of FR-021, and an error-code row for each new code; make `crates/ornotes/tests/skill_text.rs` pass (FR-021, FR-031, FR-044, FR-045, AC-047). <!-- commit: b17a3173ae9c138bafd81365e7ae227312d5162a -->
  - Task dependencies: none
  - Commit group: skill
- [x] T10.3 Bump the workspace version to 0.3.0; audit the contract pins for every new command, flag, code, and field; write the upgrade steps of FR-046 in `docs/development/cli.md`; record the breaking-change list for the pull request and the `.cadre/` refresh handoff of FR-004 in the phase handoff; file a GitHub issue for the desktop app naming the read-contract changes of FR-048 (FR-004, FR-046, AC-005, NFR-006). <!-- commit: 5f023cc982221ddec67465fd2a560cdac2e46eef -->
  - Task dependencies: T10.1, T10.2
  - Commit group: release-0-3-0
- [x] T10.4 User Manual Verification <!-- commit: 5f023cc982221ddec67465fd2a560cdac2e46eef -->

- Phase completion commit: `5f023cc982221ddec67465fd2a560cdac2e46eef`

## Phase 11: Hardening and dogfood readiness

- Phase dependencies: P10

### Outcome

Every new refusal provably changes nothing and has advice that works, the CLI meets its speed targets with the new checks, and the dogfood check and the D6 retirement are ready to run. Manual verification: run `task bench` and read the averages; read the dogfood procedure; `task check` passes.

- [x] T11.1 Add, for each new error code, a test that runs the refusal's backticked advice in order and then the original command, and a test that the refused command left every table it touches unchanged; fill any gap (NFR-003, NFR-005, AC-045, AC-046). <!-- commit: cecdf37d73aebfebccd74355159896e5af0cc2e5 -->
  - Task dependencies: none
  - Commit group: advice-tests
- [x] T11.2 Audit every new guard against the three patterns (every path, inside the transaction, full rollback, resolving command exempt for its target); extend `task bench` to the NFR-001 workspace with a checkpoint-opening write and a `log add` with two follow-ups, run it, and record the averages; extend the offline test to the new commands (NFR-001, NFR-002, AC-049). <!-- commit: c967c8d0a757ed4ff8cb712a5e626ca44a94752f -->
  - Task dependencies: T11.1
  - Commit group: bench-and-audit
- [x] T11.3 Write the dogfood check procedure in `docs/development/cli.md`: migrate the real database with the installed 0.3.0, the session steps that must each happen once (a drift refusal, a follow-up, a fully settled checkpoint, a friction settlement), and the D6 retirement of FR-047 for i12, i13, i15, and i16 with the user's agreement; record it in the phase handoff (FR-047, AC-050). <!-- commit: 66cc155fe0e801def414e29e1a9977a83578c45b -->
  - Task dependencies: T11.2
  - Commit group: dogfood-prep
- [x] T11.4 User Manual Verification <!-- commit: 66cc155fe0e801def414e29e1a9977a83578c45b -->

- Phase completion commit: `66cc155fe0e801def414e29e1a9977a83578c45b`

## Phase 12: Track-level User Manual Verification

### Outcome

The human verifies the complete track against the approved specification and acceptance criteria, and the orchestrator runs the dogfood check of AC-050 on its real database, including the D6 retirement with the user's agreement.

- [x] T12.1 User Manual Verification <!-- commit: 484537a01cf3625781ca28b683e00677d66b6e9c -->

- Phase completion commit: `484537a01cf3625781ca28b683e00677d66b6e9c`

## Phase 13: Review remediation 1, next steps, drift, and follow-ups

- Phase dependencies: P12

### Outcome

The review cycle 1 findings in next steps, drift, and follow-ups (`bugs/review-1.md`) are fixed, each with a test that fails before the fix. Manual verification: `task check` passes, and each finding's reproduction is refused or now works as its acceptance criteria say.

- [x] T13.1 A status, workflow, or restore change into an unfinished status that repeats the next step and owner writes neither `next_step_changed_at` nor `next_step_log_mark`, and on a drifting entry is refused with `ENTRY_DRIFTING`; reword the refusal to "a new next step"; tests (BUG-001, `drift-bypass-same-next-step`). <!-- commit: f950c7ddc7ae23c2272cf52c1a9b864b2323da9b -->
  - Task dependencies: none
  - Commit group: drift-same-next-step
- [x] T13.2 Refuse a follow-up status that needs the human before anything is written, with advice that works as written (an unfinished status that doesn't need the human, then `entry status … --human-note-file …`), for `log add` and `checkpoint settle --outcome follow-up`; a test that runs the advice (BUG-002, `follow-up-needs-human-advice-unfollowable`). <!-- commit: cfb16bece89e6be6f3fd1a8cd920e75b25b9501c -->
  - Task dependencies: none
  - Commit group: follow-up-needs-human
- [x] T13.3 Refuse `fog move --entry` onto a drifting entry or one with no next step, as `fog add --entry` is, and state in ADR 0010 that link targets aren't subjects of a write; tests (BUG-010, `drift-guard-destination-writes`). <!-- commit: 0ebb3d018277137221679a05af8dcebf7d8a8a8b -->
  - Task dependencies: none
  - Commit group: drift-destination-writes
- [x] T13.4 User Manual Verification <!-- commit: 0ebb3d018277137221679a05af8dcebf7d8a8a8b -->

- Phase completion commit: `0ebb3d018277137221679a05af8dcebf7d8a8a8b`

## Phase 14: Review remediation 1, checkpoints and holds

- Phase dependencies: P12

### Outcome

The review cycle 1 findings in checkpoints and the write protocol are fixed, including the orchestrator's two dogfood findings, each with a test that fails before the fix. Manual verification: `task check` and `task bench` pass, a hold refusal prints one line per item, the first checkpoint is labelled as opened on the first write, and each finding's reproduction now works.

- [x] T14.1 When `INSTRUCTIONS_PENDING` refuses `checkpoint settle`, `checkpoint run`, or `friction settle`, or `FRICTION_PENDING` or `CHECKPOINT_PENDING` refuses a write with `--for`, advise acknowledging first with `ornotes instructions ack <id> --session <name>`, then settling, then doing the work, without calling settling a write; a test follows the advice to a settled checkpoint and an acknowledged instruction (BUG-003, `instruction-hold-advice-loop`). <!-- commit: d88ca800946874c97437108c08839b129f363061 -->
  - Task dependencies: none
  - Commit group: hold-advice-loop
- [x] T14.2 Count friction occurrences recorded by the write that opened the checkpoint toward `--outcome recorded`, from a mark taken before the write's work; a test (BUG-004, `friction-recorded-misses-opening-write`). <!-- commit: 56d54655e0c8eb7860bcf4e39a74624853787bc8 -->
  - Task dependencies: none
  - Commit group: recorded-opening-write
- [x] T14.3 Let `entry delete` of a pending item's entry through the checkpoint hold and settle its item as `resolved`, and make the refusal name exactly which writes go through; tests (BUG-005, `subject-writes-held-by-checkpoint`). <!-- commit: 090b43f186a3529c9940000e9e1e6120f8cd808b -->
  - Task dependencies: T14.1
  - Commit group: subject-writes
- [x] T14.4 Make the `CHECKPOINT_PENDING` text a short header with one line per item (its first settle command; the friction item also shows `recorded`) and a pointer to `ornotes checkpoint show`, keeping every way in JSON details; label a `cadence` checkpoint with no earlier one as opened on the session's first write, in display only; advise `entry next` first for an `overdue` item about an entry with no next step or one that drifts; add `--session <name>` to the `--for` refusals' advice; tests (BUG-011, `checkpoint-advice-and-text`). <!-- commit: 79bb1020a050a11c9830f085625032d7badf3f6a -->
  - Task dependencies: T14.3
  - Commit group: checkpoint-advice-text
- [x] T14.5 Start checkpoint resolution queries from open checkpoints only, and seed settled checkpoint history in `scripts/bench-cli.sh`; run `task bench` (BUG-012, `checkpoint-resolve-scan`). <!-- commit: 6e22c3819687270558409acfb71e9eafb53f60a8 -->
  - Task dependencies: none
  - Commit group: resolve-scan
- [x] T14.6 User Manual Verification <!-- commit: 6e22c3819687270558409acfb71e9eafb53f60a8 -->

- Phase completion commit: `2c57a9ae7bf140dc40a788648295783f30ec72b6`

## Phase 15: Review remediation 1, instructions, friction, and settings

- Phase dependencies: P12

### Outcome

The review cycle 1 findings in instructions, friction, and workspace settings are fixed, each with a test that fails before the fix. Manual verification: `task check` passes, and each finding's reproduction now works.

- [x] T15.1 An instruction carried out with `--for` counts as last due at the write that carries it out, so a combined-cadence instruction doesn't come due again at once; a core test (BUG-006, `for-ack-repends-combined-cadence`). <!-- commit: cc421d50fa7e9861847fe07fc05ac89b75111523 -->
  - Task dependencies: none
  - Commit group: for-combined-cadence
- [x] T15.2 With no start event, a combined cadence counts from the session's first write and creation time; a test with a session that has no start event (BUG-007, `combined-cadence-no-start-event-storage-error`). <!-- commit: f4f5e80b71cfd73eb753faabafdc7d78a89787f2 -->
  - Task dependencies: T15.1
  - Commit group: cadence-no-start-event
- [x] T15.3 Keep a combined cadence's duration text as given; don't label a key at or over a lowered threshold as below it; refuse a threshold set to its current effective value with `NO_CHANGE`; name the combined cadence in `friction settle --cadence` help; tests (BUG-013, `cadence-and-settings-display`). <!-- commit: bf61f54b34f1b79871f6df08887d7c8cf43bb880 -->
  - Task dependencies: T15.2
  - Commit group: cadence-settings-display
- [x] T15.4 User Manual Verification <!-- commit: bf61f54b34f1b79871f6df08887d7c8cf43bb880 -->

- Phase completion commit: `de86042283336ed9cc3a097946de0775ad103cfc`

## Phase 16: Review remediation 1, skill, docs, and coverage

- Phase dependencies: P13, P14, P15

### Outcome

The skill and docs match the remediated CLI, and every acceptance criterion has evidence in the repository. Manual verification: read the skill's changed sections against `--help`; `task check` passes.

- [x] T16.1 Remove fixed instruction IDs from the skill (take them from `ornotes instructions pending`), and correct the `NEXT_STEP_REQUIRED` advice to add the pair only on the commands that take it; `skill_text.rs` checks no baseline instruction ID is named (BUG-008, `skill-baseline-instruction-ids`; BUG-009, `skill-next-step-required-advice`). <!-- commit: 022347761e3cd19bf232d7ace251ef831ec17ed9 -->
  - Task dependencies: none
  - Commit group: skill-medium-fixes
- [x] T16.2 Correct the skill's map and settle-table statements and the "never change an existing workspace" wording in the skill and `docs/development/cli.md`, list `entry next`'s check-5 skip and `checkpoint run`'s checks in ADR 0006, say in the overview that a session's first write opens a checkpoint, fix the upgrade steps' pending-instruction wording, document the Phases 13 to 15 changes in the skill and ADRs, and add a test of `entry next` on an overdue entry while a checkpoint is open (BUG-014, `docs-and-skill-accuracy`). <!-- commit: 4968e840630fadf29f7ff5ef6c2e64dde82989b2 -->
  - Task dependencies: T16.1
  - Commit group: docs-accuracy
- [x] T16.3 Add tests for AC-011's drift count after `workflow move-entries` and AC-027's `dismissed` under `instruct`, extend `skill_text.rs` to the new subcommands, and pin `instructions ack` and `checkpoint settle` as taking several IDs; main records Phase 1's agreement-search record in the track's learning (BUG-015, `ac-test-gaps`). <!-- commit: ba39f91ca9afec1452d55f551bb0481730c635ab -->
  - Task dependencies: T16.2
  - Commit group: ac-coverage
- [x] T16.4 User Manual Verification <!-- commit: 4968e840630fadf29f7ff5ef6c2e64dde82989b2 -->

- Phase completion commit: `4968e840630fadf29f7ff5ef6c2e64dde82989b2`

## Phase 17: Track-level User Manual Verification

### Outcome

The human verifies the complete track, with review cycle 1's remediation, against the approved specification and acceptance criteria.

- [x] T17.1 User Manual Verification <!-- commit: 4968e840630fadf29f7ff5ef6c2e64dde82989b2 -->

- Phase completion commit: `4968e840630fadf29f7ff5ef6c2e64dde82989b2`

## Phase 18: Review remediation 2, advice gaps

- Phase dependencies: P17

### Outcome

The four Low findings of review cycle 2 (`bugs/review-2.md`) are fixed in one change, each refusal's advice working as written with a test that follows it. Manual verification: `task check` passes, and the diff changes only what the four findings name.

- [x] T18.1 Add `--reason <text>` to the follow-up refusal's advice when the target status requires one; add `--session <name>` to the `NEXT_STEP_REQUIRED` advice of `entry status`, `entry workflow`, and `entry restore`; name `entry next` first in `ENTRIES_OVERDUE` for an entry with no next step or one that drifts; say in the skill and ADR 0010 that moving a fog item to another session settles its `open_fog` item, and in the skill and `docs/development/cli.md` that an overdue entry with no next step raises `overdue`; tests that follow each refusal's advice (BUG-016 `follow-up-needs-human-advice-unfollowable`, BUG-017 `next-step-required-advice-no-session`, BUG-018 `entries-overdue-advice-omits-entry-next`, BUG-019 `skill-settle-text-gaps`). <!-- commit: 8296beb500ee67d064a47600605d8b1d350bee7a -->
  - Task dependencies: none
  - Commit group: advice-gaps
- [x] T18.2 User Manual Verification <!-- commit: 8296beb500ee67d064a47600605d8b1d350bee7a -->

- Phase completion commit: `8296beb500ee67d064a47600605d8b1d350bee7a`

## Phase 19: Track-level User Manual Verification

### Outcome

The human verifies the complete track, with review cycles 1 and 2's remediation, against the approved specification and acceptance criteria.

- [x] T19.1 User Manual Verification <!-- commit: 8296beb500ee67d064a47600605d8b1d350bee7a -->

- Phase completion commit: `8296beb500ee67d064a47600605d8b1d350bee7a`

## Phase 20: PR review remediation 1

- Phase dependencies: P19

### Outcome

The ten findings of PR #38's separate review round 1 at `f6aca4a` (reviews 6103597672, 6103602668, 6103619541: 1 Medium, 9 Low) are fixed, each with a test that fails before its fix, in one `fix:` commit per finding or small group, and the two FR-053 and FR-043 amendments of spec revision 2 are built. Manual verification: `task check` passes, the Medium's state is followed to success by a test, and each fix commit changes only what its finding names.

- [x] T20.1 Let `entry next`, and any write that gives its subject a new next step, through the checkpoint hold for that entry (FR-043 as revised), and drop `next_step::ensure_current` from `log::follow_up` unless a stated reason requires it; a test from the review's exact state (a pending `log_line` item naming an entry that then drifts or loses its next step) that follows the advice to a settled item (AC-058; review 6103602668, `log.rs:218`, Medium). <!-- commit: 388785c19ef4c3ceb0fdba61f4db35a6ffb0b681 -->
  - Task dependencies: none
  - Commit group: follow-up-settle-deadlock
- [x] T20.2 Give `NEXT_STEP_REQUIRED` one details shape (`entry`, `title`, `session` at the top level for one entry, `entries` for several), as `ENTRY_DRIFTING` has; pin both shapes of both codes, and document `ENTRY_DRIFTING`'s `details.entries[]` in the skill and ADR 0010 (reviews 6103602668 `next_step.rs:276`, 6103597672 `SKILL.md:77`/`:335`, ADR 0010 line 56). <!-- commit: e8e8008ae95201184ecaf32c522c56db3a19a528 -->
  - Task dependencies: T20.1
  - Commit group: refusal-detail-shapes
- [x] T20.3 Refuse a threshold flag of `workspace set` given its current value with `NO_CHANGE`, naming it, and refuse a combined `workspace set` as a whole when any flag changes nothing; print a "Set …" line only for a value that changed; make the skill and ADR 0010 match (review 6103597672 `SKILL.md:41`, `workspace.rs:124`). <!-- commit: 67f27eecc4f2a68f038222c964bb541923078a58 -->
  - Task dependencies: T20.2
  - Commit group: workspace-set-no-op
- [x] T20.4 Make the backup and rollback steps in `docs/development/cli.md` say to quit every `ornotes` process and the desktop app first, and to back up with `sqlite3 <db> '.backup <file>'` (or delete the `-wal` and `-shm` files before restoring) (review 6103597672, `cli.md:41`, `:53`). <!-- commit: 2088f300328a29139a3fca435107f977f8ebaf63 -->
  - Task dependencies: T20.3
  - Commit group: backup-steps
- [x] T20.5 Settle as `resolved` every kind of checkpoint item about an entry moved out of the checkpoint's session, as `overdue` is (review 6103619541, `checkpoint.rs:1386`). <!-- commit: efda3e5d40419c6c8f80679086873b2d21628335 -->
  - Task dependencies: T20.4
  - Commit group: moved-entry-items
- [x] T20.6 Build FR-053 as revised: an `every:<N>/<duration>` instruction's first due counts from the later of the session's latest start and the instruction's addition or cadence edit, with the session's write count then; after a plain `instructions ack`, the duration counts from the acknowledgement; ADR 0010 says so (AC-054, AC-056, AC-057; review 6103619541, `instruction.rs:867`, `:868`). <!-- commit: 7666b54501251062fc6dde6474db438dbb1faffd -->
  - Task dependencies: T20.5
  - Commit group: cadence-timing
- [x] T20.7 Make the `--for` evidence of `friction add` and `friction policy set|clear` name the occurrence or policy event written; update ADR 0010 and the contract test (review 6103619541, `carry_out.rs:101`). <!-- commit: fc27a78ec0e1af7814a0b3db4555fc40f33d0841 -->
  - Task dependencies: T20.6
  - Commit group: for-friction-evidence
- [x] T20.8 User Manual Verification <!-- commit: 7666b54501251062fc6dde6474db438dbb1faffd -->

- Phase completion commit: `7666b54501251062fc6dde6474db438dbb1faffd`

## Phase 21: Track-level User Manual Verification

### Outcome

The human verifies the complete track, with PR review round 1's remediation and spec revision 2, against the approved specification and acceptance criteria.

- [x] T21.1 User Manual Verification <!-- commit: 7666b54501251062fc6dde6474db438dbb1faffd -->

- Phase completion commit: `7666b54501251062fc6dde6474db438dbb1faffd`

## Phase 22: Review remediation 3, the adding write

- Phase dependencies: P21

### Outcome

The Low finding of review cycle 3 (`bugs/review-3.md`) is fixed with a test that fails before the fix. Manual verification: `task check` passes, and the diff changes only what the finding names.

- [x] T22.1 Record the acting session's write count as the count after the adding or editing write in `cadence_start`, so an `every:<N>/<duration>` instruction added or edited with `--session` comes due only after N further writes; a CLI test with `--session` (BUG-020, `adding-write-counts-toward-cadence`). <!-- commit: e5b8fa2b4abaa4aea15c47880600eda1716c2aca -->
  - Task dependencies: none
  - Commit group: adding-write
- [x] T22.2 User Manual Verification <!-- commit: e5b8fa2b4abaa4aea15c47880600eda1716c2aca -->

- Phase completion commit: `e5b8fa2b4abaa4aea15c47880600eda1716c2aca`

## Phase 23: Track-level User Manual Verification

### Outcome

The human verifies the complete track, with every review cycle's remediation and spec revision 2, against the approved specification and acceptance criteria.

- [x] T23.1 User Manual Verification <!-- commit: e5b8fa2b4abaa4aea15c47880600eda1716c2aca -->

- Phase completion commit: `e5b8fa2b4abaa4aea15c47880600eda1716c2aca`

## Phase 24: Narrow the checkpoint exemption to `entry next`

- Phase dependencies: P23

### Outcome

FR-043 as revised in spec revision 3: only `entry next` gets past an open checkpoint for its entry; a write that merely carries `--next-step` stays held unless its subject is a pending item's entry. Manual verification: `task check` passes, the follow-up settle deadlock test still follows its advice to success, and `entry edit e1 --next-step …` on an entry with no pending item is refused while a checkpoint is open.

- [x] T24.1 Restrict the check-5 skip to `entry next` (not `entry edit`, `entry status`, `entry workflow`, `entry restore`, or follow-ups carrying a next step); keep the deadlock test of AC-058 passing; add the AC-059 test; update ADR 0006, ADR 0010, and the skill to match (FR-043 revision 3, AC-058, AC-059). <!-- commit: eaabca81267c54ef0b2e09bbb713e19355436ba4 -->
  - Task dependencies: none
  - Commit group: entry-next-only
- [x] T24.2 User Manual Verification <!-- commit: eaabca81267c54ef0b2e09bbb713e19355436ba4 -->

- Phase completion commit: `eaabca81267c54ef0b2e09bbb713e19355436ba4`

## Phase 25: Track-level User Manual Verification

### Outcome

The human verifies the complete track, with spec revision 3, against the approved specification and acceptance criteria.

- [x] T25.1 User Manual Verification <!-- commit: eaabca81267c54ef0b2e09bbb713e19355436ba4 -->

- Phase completion commit: `eaabca81267c54ef0b2e09bbb713e19355436ba4`

## Phase 26: Review remediation 4, the skill's checkpoint holds

- Phase dependencies: P25

### Outcome

The Low finding of review cycle 4 (`bugs/review-4.md`, PR #38 review 6103944308) is fixed in one push. Manual verification: `task check` passes, and the diff against `1868287` changes only the skill's "Holds" bullet and its test.

- [x] T26.1 Reword the skill's checkpoint "Holds" bullet to name `entry next` with a new next step on any entry of the session, and a pending item's own subject, as what goes through, matching FR-043 revision 3; a `skill_text.rs` test (BUG-021, `skill-holds-bullet-stale`). <!-- commit: 4529b06df85fba6872cec245b2f5353055ba1646 -->
  - Task dependencies: none
  - Commit group: skill-holds-bullet
- [x] T26.2 User Manual Verification <!-- commit: 4529b06df85fba6872cec245b2f5353055ba1646 -->

- Phase completion commit: `4529b06df85fba6872cec245b2f5353055ba1646`

## Phase 27: Track-level User Manual Verification

### Outcome

The human verifies the complete track against the approved specification (revision 3) and acceptance criteria.

- [x] T27.1 User Manual Verification <!-- commit: 4529b06df85fba6872cec245b2f5353055ba1646 -->

- Phase completion commit: `4529b06df85fba6872cec245b2f5353055ba1646`

## Approval

Pending owner approval.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
