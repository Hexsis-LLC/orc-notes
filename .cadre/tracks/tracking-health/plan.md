# Plan: Tracking health

- Track: `tracking-health`
- Spec revision: 1
- Plan revision: 1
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

## Approval

Pending owner approval.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
