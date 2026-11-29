# Incremental Learning: Tracking health

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":2,"planRevision":4,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"25492e7b8588c3941d78d1c30646b131978fecbd1fcced38839bb3e045f5b6e6"},{"path":"patterns/core-invariant-guards.md","sha256":"7a71457e731df41da27d66271132227620b0f542b8c36d2a9527618e0ead79e2"},{"path":"patterns/scope-guards-to-the-change.md","sha256":"cc2c8f4eb6a50fcdf79bd9b59d140545563c8a26562f94bbf2d8e65820bb5db3"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 2
- Plan revision: 4

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | Every new refusal (`NEXT_STEP_REQUIRED`, `ENTRY_DRIFTING`, `CHECKPOINT_PENDING`, `CHECKPOINT_ITEM_NOT_PENDING`, `FRICTION_PENDING`, `FRICTION_NOT_PENDING`, `FRICTION_OUTCOME_NOT_ALLOWED`, `FRICTION_KIND_UNKNOWN`) tells the agent what to do next, often through another hold (a friction key while a checkpoint is open, an overdue entry that is also drifting). | Advice gives exact backticked `ornotes …` commands from where the agent stands, lists every item in `error.details`, never blocks the only command that clears it (list the exemptions with the rule in ADR 0006), gives an order that works when several holds stack, and is proven by a test that runs the advice and then the original command (NFR-005, AC-045). |
| `patterns/core-invariant-guards.md` | The next-step, drift, checkpoint, and friction rules are core rules that many commands can break: every entry write, `fog promote`, `log add` with follow-ups, workflow-level changes, and the settle commands. | Put each check in `ornotes-core`, run it inside the command's transaction, find every path that changes the guarded fields (including workflow-level and bulk changes, FR-010), check only operations that can break the rule, and test each refused path for no change, including no version (NFR-003, AC-046). |
| `patterns/scope-guards-to-the-change.md` | Drift and missing next steps can already hold for old data (FR-012, the migration), checkpoint and friction holds must let their resolving commands through (FR-043), and the checkpoint compares state since a mark. | The command that clears a blocker skips that blocker for its own target (`entry next` for drift, missing next step, and overdue; a write on a pending item's subject for `CHECKPOINT_PENDING`; the settle commands for their holds); older violations don't block unrelated changes beyond what FR-012 requires; test each boundary both ways. |
<!-- cadre:pattern-seed:end -->

## Phase 1: Decisions and architecture records

### Inputs read

Pattern Seed; spec revision 1; `docs/product-decisions.md`, `docs/product/overview.md`, `GLOSSARY.md`, ADRs 0002, 0004, 0005, 0006.

### Task observations

- T1.1 (`2b86ef5`): D1 to D5 recorded as register entries; D6 and O1 to O5 as Changed notes on the decisions they change.
- T1.2 (`4baff4a`): the overview gained a "Checkpoints and friction" section; the glossary gained six terms in a group "Catching what slips"; both owner-accepted narrowings are Changed notes.
- T1.3 and T1.4 (`c3163ba`): ADR 0010 written; ADR 0006's refusal order and exemptions rewritten to FR-042 and FR-043; ADRs 0002, 0004, 0005 noted.

### Decisions and corrections

- ADR 0010 adds `instruction_acks.write_count` and `instruction_acks.evidence` to schema version 5, beyond FR-006's list, because O3 (`--for` evidence) and O4 (`every:<N>/<duration>` last-due count) can't be built without them and Phase 2 is the only migration. Engineering detail inside FR-052 and FR-053.
- The first checkpoint after the migration needs no stored mark: each session's first checkpoint opens at its first write after the migration.
- An entry with no next step is never drifting; it meets `NEXT_STEP_REQUIRED`. Clearing the next step on finish also resets its change time and log mark.
- JSON envelope (main's decision for Phases 6 and 7): beside `instructions`, the envelope gains `checkpoint` (null, or the checkpoint the command opened, with its items) and `friction_due` (an array of keys the command made pending, empty when none). Record it in ADR 0004 when those phases land.

### Reusable pattern candidates

- Check every optional requirement's stored state against the single migration before schema work.

### Phase completion

- Commit: `c3163bab6592faa6dda9aec3baa31002c042d7a5`
- Human verification: automated verification under persisted Autonomous mode; not a human approval.

## Phase 2: Schema version 5, error codes, and workspace settings

### Inputs read

Phase 1 learning; ADR 0010; `schema.rs`, `store.rs`, `error.rs`, `workspace.rs`.

### Task observations

- T2.1 (`35e8c35`): migration 5 per ADR 0010, plus indexes on `workspace_setting_events`, `friction_settlements`, `friction_policy_events`. Checkpoint item outcomes are CHECKed with hyphenated spellings (`no-update-needed`, `still-current`, `still-open`, `no-promise`, `follow-up`).
- T2.2 (`56d334f`): the eight codes sit between `INSTRUCTION_NOT_PENDING` and `ENTRY_BLOCKED`; the skill's error table gained one line each.
- T2.3 (`37983af`): `workspace::settings(conn, &ws) -> TrackingSettings`; `types::UserSaid::new` validates `--user-said`; `--user-said` without a threshold flag is a usage error; JSON `settings` keyed by threshold `{value, default, last_change}`.

### Decisions and corrections

- Default means stored NULL; setting the default value explicitly is a change.
- Main merged `origin/main` (PRs #37 structured human notes, #39 session-exists advice) at `9800326` before the lanes started; human notes in tests must follow the six-heading shape (`HUMAN_NOTE_INVALID`).

### Phase completion

- Commit: `37983aff9e878b9979b4091361ab43b627972abe`
- Human verification: automated verification under persisted Autonomous mode; not a human approval.

## Phase 3: Next step

### Inputs read

Phase 2 learning; patterns; `entry.rs`, `version.rs`, `fog.rs`, `workflow.rs`, CLI entry commands.

### Task observations

- T3.1 (`7c8e6c1`): `next_step.rs` (NextStep, NextBy); finishing clears the next step inside `version::write_version_with`, so every finishing path clears it; the snapshot gains `next_step`/`next_by` with serde defaults; minimal CLI flags landed here so `task check` stayed green. CLI test support fills a next step by default (`Env.fill_next_steps`); core tests use `support::next_step()`.
- T3.2 (`5a65866`): `next_step::ensure_present(conn, rows)` guards FR-015's subject list; `fog move --entry` isn't a subject.
- T3.3 (`51dd3e6`): `entry next` (resolving its own overdue entry), `next (<owner>): <text>` lines, `next: none` for entries without one.

### Decisions and corrections

- `entry next` skips `ENTRIES_OVERDUE` for its entry already (planned for T4.1).
- `drifting` is `false` everywhere until Phase 4: `const DRIFTING` in `entry.rs`, hard-coded in `map.rs`.
- Drift can hook at exactly the `ensure_present` call sites.

### Phase completion

- Commit: `51dd3e6ecce5564eb66a6841d9f0e0500ea81682`
- Human verification: automated verification under persisted Autonomous mode; not a human approval.

## Phase 6: Friction tracking

### Inputs read

Phase 2 learning; ADR 0010, 0006, 0004; `session_work.rs`, `instruction.rs`.

### Task observations

- T6.1 (`e7bcabc`), T6.2 (`94dd96c`), T6.3 (`6f300f0`), T6.4 (`4fa970e`): `friction.rs` (kinds, keys, counts, pending, settle, policies); `session_work::settle_friction` meets check 3 only and isn't counted; `FRICTION_PENDING` is check 4 in `session_write`, with a slot comment for check 5; `session close` checks friction after pending instructions and before `SESSION_NOT_EMPTY`, with a slot for the checkpoint.
- The envelope's `friction_due` is in success and error envelopes (`[]` on errors) and in ADR 0004.

### Decisions and corrections

- `friction add` stays held by `FRICTION_PENDING` in the pending session (ADR 0006 exempts it only from check 5): settle first, then record more.
- Settling a key pending in another session is refused with `NOT_IN_ACTING_SESSION`.
- Integration (`3b9320c`): the friction hold test's entry needed a next step after P3.
- For Phase 7: `session_write` takes only `resolving`; `friction add` must skip check 5, so the checkpoint needs an exemption option; occurrences since time T: `SELECT id FROM friction_occurrences WHERE session_id = ? AND recorded_at > ?`.

### Phase completion

- Commit: `4fa970e5a988bbc3a43e15a689f058668ac5d000` (integrated as `3b9320c`)
- Human verification: automated verification under persisted Autonomous mode; not a human approval.

## Phase 8: Instruction acknowledgement and cadence

### Inputs read

Phase 2 learning; ADR 0010, 0006; `instruction.rs`, `session_work.rs`.

### Task observations

- T8.1 (`20c9295`): `instructions ack <id>...`; JSON `acknowledgements[]`.
- T8.2 (`610ff2e`): global `--for`; `carry_out::session_write_for` wraps `session_write` (its body unchanged); evidence JSON names the command and the rows it wrote; `Command::refuses_carry_out()` is an exhaustive match.
- T8.3 (`33bfa8f`): `every:<N>/<duration>`; start/resume/reopen events store `{write_count}` in `details`, removed on read.

### Decisions and corrections

- Integration fix (`50bcbae`): `refuses_carry_out` now classifies `friction add` and `friction policy set|clear` (take `--for`, through `session_write_for`), `friction settle` (refuses it), and `entry next` (takes it). Every new session-write command in later phases must be classified there and should go through `ctx.session_write` to get `--for`.

### Phase completion

- Commit: `33bfa8fa7f74ac95e99acba26828a570991236b3` (integrated as `75e4c23`, fixed in `50bcbae`)
- Human verification: automated verification under persisted Autonomous mode; not a human approval.

## Phase 4: Drift refusal

### Inputs read

Phase 3 learning; ADR 0010; `next_step.rs`, `entry.rs`, `link.rs`, `fog.rs`, `log.rs`, `map.rs`.

### Task observations

- T4.1 (`4f85850`): `drift.rs` with one `COUNTED` fragment shared by the count and `details.lines`; `next_step::ensure_current` runs `NEXT_STEP_REQUIRED` then `ENTRY_DRIFTING` at every former `ensure_present` site, `log add` before the line is inserted; the count comes as extra columns in list and map queries.
- T4.2 (`e19c35f`): the drift marker after the next-step line; `entry edit` with a next step resolves its own overdue entry (`Context::session_write_resolving_if`); the skill's `ENTRY_DRIFTING` row corrected.

### Decisions and corrections

- An edit skips drift only when its `--next-step` differs from the current pair; status, workflow, and restore into an unfinished status always rewrite the next step and reset the mark.
- For Phase 7: any write reaching `next_step::write` clears drift, the natural place to settle a `drifting` item; a suggested `drift::drifting_in_session(conn, session_id)` reuses `drift::COLUMNS`.

### Phase completion

- Commit: `e19c35fc3f673f833391e6dadbfb183d57a1c2ac`
- Human verification: automated verification under persisted Autonomous mode; not a human approval.

## Phase 5: Follow-ups from the log

### Inputs read

Phase 4 learning; ADR 0010; `log.rs`, `entry.rs`, `drift.rs`, CLI log commands.

### Task observations

- T5.1 (`e201df7`): `log::add_with_follow_ups(..) -> Logged {line, follow_ups}`; `log::follow_up(conn, ws, acting, line_row, &FollowUps)` creates follow-ups for an existing line (refuses another session's line, runs `ensure_current` on its live named entries); drift's `COUNTED` excludes a follow-up's creating line.
- T5.2 (`94b43bd`): `--follow-up*` flags flattened into `log add`; a count mismatch is a clap usage error built in `main` (an `ErrorCode::Usage` returned from a command exits 1, not 2); `→ follow-ups:` lines in `log` and `session resume`.

### Decisions and corrections

- For Phase 7: lines without follow-ups since mark M: `SELECT l.id FROM log_lines l WHERE l.session_id = ? AND l.id > ? AND NOT EXISTS (SELECT 1 FROM log_line_follow_ups f WHERE f.log_line_id = l.id)`; reuse `log::follow_up` and the CLI's `follow_ups_from` for `checkpoint settle --outcome follow-up` (extend `cli::usage_error`).

### Phase completion

- Commit: `94b43bd5996cc0aa71dd8ddd26a30b8676c2d8f0`
- Human verification: automated verification under persisted Autonomous mode; not a human approval.

## Phase 7: Checkpoint

### Inputs read

Learning of Phases 3 to 6 and 8; ADR 0010, 0006, 0004; `session_work.rs`, `friction.rs`, `drift.rs`, `next_step.rs`, `log.rs`, `carry_out.rs`.

### Task observations

- T7.1 (`de3c16a`): `checkpoint.rs`; `session_write(conn, ws, acting, &WriteOptions, work) -> Written<T> {value, due, checkpoint}`; every session's first session write opens its first checkpoint (new sessions too, per the spec); item IDs `c<N>.<M>` per session. Test support settles the first checkpoint through the core API (core `start_session`, CLI `Env` after `session start`); checkpoint tests opt out.
- T7.2 (`138daeb`): resolution by marks taken after the work, in the same transaction; `--outcome follow-up` settles one item per call; an unknown item is `CHECKPOINT_ITEM_NOT_PENDING`.
- T7.3 (`d35e723`): check 5 with `Subject::{Entry, Fog}` exemptions and `skips_checkpoint` for `friction add`; `settle_checkpoint` and `run_checkpoint` meet checks 3 and 4 only.
- T7.4 (`74fe7e2`, `f9727f8`): the four `checkpoint` commands, the envelope `checkpoint` field with items `{id, kind, subject, text, settle, alternatives}` (settle is the action-first way), `session resume` sections, `changes` Checkpoints, the baseline without the every-10 instruction (the close instruction is now `i2`).

### Decisions and corrections

- Main's smoke test found a `log_line` item advising only `no-promise`; T7.4's second commit lists every way to settle each kind, action first.
- `next_step_stale` counts 2+ versions at or after `next_step_changed_at`, or a counted log line; an entry linked as a follow-up's related entry gets a version and can read as stale.
- Bench at T7.4: reads 7.3 ms, writes 6.8 ms average; `checkpoint run` with 1,000 entries and 5,000 log lines took 0.046 s (release). The bench doesn't time a checkpoint-opening write yet (Phase 11).
- For Phase 11: `SESSION_NOT_EMPTY`'s advice still gives `fog promote` without `--next-step`/`--next-by`; the wrong-outcome refusal says "a entry_not_updated item". For Phase 10: `SKILL.md` still describes three baseline instructions; `session_work::summary` already carries `checkpoint` and `pending_friction`, with text sections in `commands::session`.

### Phase completion

- Commit: `f9727f8956447340bcd01155c36d3ab7ec49316b`
- Human verification: automated verification under persisted Autonomous mode; not a human approval.

## Phase 9: Read views

### Inputs read

Phase 7 learning; `session_work.rs`, `map.rs`, CLI session and map commands.

### Task observations

- T9.1 (`e6d54b5`): `session show <name>`, a read sharing `SessionView` with resume (`Resumption` = view + harness change); it reads closed sessions too and skips the stale-sessions refusal; JSON is resume's minus `harness_changed`.
- T9.2 (`82cce8f`): map nodes with children carry `rollup {waiting_on_human, open_fog, done, total}` over live descendants in one recursive pass; `waiting_on_human` counts unfinished needs-human entries, matching the resume summary.

### Decisions and corrections

- For Phase 10: the skill and ADR 0004 must mention `session show` (resume starts a conversation, show re-reads), `rollup`, and the `checkpoint`/`friction_due` envelope fields' item shape.

### Phase completion

- Commit: `82cce8f95a507e735a89d9aa76a5225237307b0c`
- Human verification: automated verification under persisted Autonomous mode; not a human approval.

## Phase 10: App reads, skill, contract, and 0.3.0

### Inputs read

Every earlier phase's learning; ADR 0010, 0004, 0006; `SKILL.md`; `skill_text.rs`; `docs/development/cli.md`.

### Task observations

- T10.1 (`c1442cf`): `friction::overview` returns `{keys, policies}`; `checkpoint::for_session` returns `{checkpoint, checkpoints}` (renamed from `open` to match the CLI); a CLI test compares the CLI's JSON names with the core reads through `ornotes_core::Store`.
- T10.2 (`b17a317`): the skill rewritten for 0.3.0 (57 KB, up from 39 KB); tests tie "nothing slipped" to `ornotes checkpoint run` and check the FR-045 removal command.
- T10.3 (`5f023cc`): version 0.3.0; 10 new contract pins (session summary checkpoint/pending friction, eight refusal detail shapes); upgrade steps in `docs/development/cli.md`; ADR 0004's 0.3.0 note complete. Main filed the desktop-app issue as #40.

### Decisions and corrections

- Still unpinned (Phase 11): the `follow_ups` item shape in `checkpoint settle --outcome follow-up`, and `friction settle --outcome instruction`'s `instruction` object.
- `.cadre/` refresh handoff (FR-004), for the next Cadre refresh:
  - `guidelines.md` line 7 (domain list): add next steps, drift, follow-ups, checkpoints, friction keys, and friction policies.
  - `guidelines.md` line 8 (refusal list): add `NEXT_STEP_REQUIRED`, `ENTRY_DRIFTING`, writes while friction or a checkpoint is pending, and closing a session while either is pending.
  - `guidelines.md` line 11 (session-write protocol): `session_work::session_write` refuses while a start or write instruction is pending, then a friction key, then a checkpoint item, then an overdue entry; it then does the work, settles the items the write resolved, opens a checkpoint when one is due, and counts the write. Exemptions as ADR 0006 lists them.
  - `guidelines.md` line 43: a refused command also leaves no log line, follow-up, item settlement, friction occurrence, settlement, or policy change.
  - `guidelines.md` line 52: "and 0.3.0 for tracking health".
  - `product.md`: evidence line (0.3.0, schema 5); outcomes (checkpoints settled item by item replace "checking often"); scope list (next step per entry; drift, follow-ups, checkpoints, friction with policies; `every:<N>/<duration>`, multi-ID ack, `--for`; a two-instruction baseline); domain language (Next step, Drift, Follow-up, Checkpoint, Friction, Friction policy); settled targets (Phase 11's bench numbers).

### Phase completion

- Commit: `5f023cc982221ddec67465fd2a560cdac2e46eef`
- Human verification: automated verification under persisted Autonomous mode; not a human approval.

## Phase 11: Hardening and dogfood readiness

### Inputs read

Every earlier phase's learning; the three patterns; ADR 0006, 0010; `scripts/bench-cli.sh`; `offline.rs`.

### Task observations

- T11.1 (`cecdf37`): advice-running tests confirmed for all eight new codes; `refusals_change_nothing.rs` snapshots every table around each refusal; every advice that moves an entry into an unfinished status or promotes fog now carries `--next-step`/`--next-by` (the test helper's `fill_next_steps` had hidden the gap); the two unpinned shapes are pinned.
- T11.2 (`c967c8d`): the guard audit found a deadlock (an entry that went overdue after a checkpoint opened: `ENTRIES_OVERDUE` and `CHECKPOINT_PENDING` blocked each other's way out); a write that resolves an overdue entry of the session now also skips the checkpoint hold, in ADR 0006 and the skill. Bench at 1,000 entries and 5,000 log lines (main's run): list 10.3 ms, show 5.1, add 7.1, status 7.3, `log add` with two follow-ups 8.1, `log add` opening a checkpoint 27.8; reads 7.7 ms, writes 12.6 ms average.
- T11.3 (`66cc155`): "Run the 0.3.0 dogfood check" in `docs/development/cli.md`.

### Decisions and corrections

- Advice fixes for `REGROUP_CHANGES_DONE` and `ENTRY_DELETED` have no follow-the-advice test; the other fixes do.

### Reusable pattern candidates

- Tests that follow refusal advice must turn off helpers that fill in required flags, or the advice can be wrong and still pass.
- When holds are checked in a fixed order, test states where an earlier hold became true after a later one was raised: a later hold can block the only way out of an earlier one.

### Phase completion

- Commit: `66cc155fe0e801def414e29e1a9977a83578c45b`
- Human verification: automated verification under persisted Autonomous mode; not a human approval.

## Phase 13: Review remediation 1, next steps, drift, and follow-ups

### Inputs read

`bugs/review-1.md`; learning of Phases 3 to 5 and 11.

### Task observations

- T13.1 (`f950c7d`): `ChangeNotes::write_next_step` writes only a changed pair; a repeated pair runs `next_step::ensure_current` after the status, workflow, or undelete update, so restore counts drift and a refusal rolls back.
- T13.2 (`cfb16be`): `check_follow_ups` refuses a follow-up status that needs the human with `INVALID_INPUT`, naming the statuses to use and the `entry status … --human-note-file …` step after.
- T13.3 (`0ebb3d0`): `fog move --entry` guards its target; ADR 0010 says link targets aren't subjects.

### Decisions and corrections

- Reverses two earlier notes: `fog move --entry` is now a subject (Phase 3), and status, workflow, and restore no longer always reset the mark (Phase 4).
- A check on a derived property that excludes deleted rows must run after an undelete, or restore escapes it.

### Phase completion

- Commit: `0ebb3d018277137221679a05af8dcebf7d8a8a8b`
- Human verification: automated verification under persisted Autonomous mode; not a human approval.

## Phase 14: Review remediation 1, checkpoints and holds

### Inputs read

`bugs/review-1.md`; learning of Phases 6 to 8 and 11.

### Task observations

- T14.1 (`d88ca80`): `instruction::ensure_none_pending_to_settle` advises acknowledging first for the settle commands; `WriteOptions.carrying_out` gives the holds the same order for `--for` writes, which still meet every hold.
- T14.2 (`56d5465`): the friction item stores `{occurrence_mark}` in `details`, hidden while pending.
- T14.3 (`090b43f`): `entry delete` passes its entry as subject; `checkpoint::GOES_THROUGH` names what passes; `fog add --entry` stays held.
- T14.4 (`79bb102`): compact `CHECKPOINT_PENDING` text (header, one line per item, tail), no duplicate detail lines for the two hold refusals; `checkpoint::opened_label` in the core; `entry next` first for overdue items needing a next step; `--for` refusals carry `--session`.
- T14.5 (`6e22c38`): resolution starts from each session's latest open checkpoint; bench seeds about 106,000 settled items (writes 12.5 ms, reads 9.2 ms average).

### Decisions and corrections

- Through commands, a pending item's entry is always unfinished, so `entry delete` there meets `ENTRY_UNFINISHED` after passing the hold.

### Phase completion

- Commit: `6e22c3819687270558409acfb71e9eafb53f60a8` (integrated as `2c57a9a`)
- Human verification: automated verification under persisted Autonomous mode; not a human approval.

## Phase 15: Review remediation 1, instructions, friction, and settings

### Inputs read

`bugs/review-1.md`; learning of Phases 2, 6, and 8.

### Task observations

- T15.1 (`cc421d5`): a `--for` acknowledgement is recorded before the work with this write's count and time (fixes issue #43 too).
- T15.2 (`f4f5e80`): no start event falls back to the session's first write and creation time.
- T15.3 (`bf61f54`): combined cadences keep their duration unit; friction state `threshold_reached`; unchanged thresholds are refused with `NO_CHANGE` (reverses Phase 2's "setting the default value explicitly is a change"); help names the combined cadence.

### Decisions and corrections

- Issue #42 (a `tracked` outcome for `log_line` items) changes FR-034 or FR-035, so it waits for a revise or follow-up work after the merge.

### Phase completion

- Commit: `bf61f54b34f1b79871f6df08887d7c8cf43bb880` (integrated as `de86042`)
- Human verification: automated verification under persisted Autonomous mode; not a human approval.

## Phase 16: Review remediation 1, skill, docs, and coverage

### Inputs read

`bugs/review-1.md`; learning of Phases 13 to 15; the skill, ADRs 0004, 0006, 0010, the overview, and `docs/development/cli.md`.

### Task observations

- T16.1 (`0223477`): the skill names no instruction ID; `NEXT_STEP_REQUIRED` advice adds the pair only on the six commands that take it.
- T16.2 (`26e6622`, `4968e84`): the skill, ADRs 0004, 0006, 0010, the overview, and the upgrade steps match the remediated CLI; `checkpoint::GOES_THROUGH` also names the overdue-resolving write; bench with 106,102 settled items: reads 9.2 ms, writes 13.0 ms, checkpoint-opening write 22.0 ms.
- T16.3 (`ba39f91`): AC-011 and AC-027 tests; `skill_text.rs` checks the 14 new subcommands; the contract pins `instructions ack <id>...`, `checkpoint settle <items>...`, and the friction states.

### Decisions and corrections

- The skill is 61.7 KB. Progressive disclosure is a later choice.

### Agreement-search record (AC-001, from Phase 1's T1.2)

Searched every tracked Markdown file outside `.cadre/` for: threshold, checkpoint, friction, drift, follow-up, next step, every 10, list unfinished, never change an existing, routine check, roll-up, session show, instructions ack, refusal order, resume.

| Doc | Topic | Result |
| --- | --- | --- |
| `docs/product-decisions.md`, Let agents define and evolve their own workflows | no built-in threshold; CLI updates never change a workspace | Changed note (both narrowings) |
| same, Enforce the staleness rules agents declare | built-in thresholds rejected; overdue order | Changed note |
| same, Keep the orchestrator's log in OR Notes | resume summary; follow-ups; "checkpoint file" | Changed notes (O2, summary) |
| same, Organise work into resumable orchestration sessions | close refusals | Changed note |
| same, Give each session harness-aware instructions | D6; cadence | Changed notes (D6, O4) |
| same, Have agents acknowledge due instructions | acknowledgement | Changed notes (O1, O3) |
| same, Borrow wayfinder's map and fog | map | Changed note (O5) |
| same, Version every change to an entry; Make the CLI as strict as possible; Build a CLI proof of concept and dogfood it; Let the orchestrator approve routine changes; Keep the desktop app read-only; Require a reason; Make every write explicit; Add human notes | related | Agree |
| `docs/product/overview.md` | Sessions, Entries, Workflows, Instructions, Maps and fog, The CLI, desktop app, Out of scope | Amended, plus "Checkpoints and friction" |
| `GLOSSARY.md` | Session log, Cadence, Staleness rule, six new terms | Amended |
| `docs/README.md` | overview description | Amended |
| ADR 0002 | snapshot fields | Note |
| ADR 0004 | codes, JSON fields | Note |
| ADR 0005 | entry-level change list; "CLI updates never change…" | Note |
| ADR 0006 | refusal order, exemptions, acknowledgement, cadence | Notes; order and exemptions rewritten |
| ADRs 0001, 0003; `docs/agents/*`; `docs/development/setup.md`, `writing-tests.md`, `manage-agent-skills.md`; `AGENTS.md` | none | Agree |
| `skills/ornotes/SKILL.md` | baseline, thresholds, resume, acknowledgement | Rewritten in Phase 10, corrected in Phase 16 |
| `docs/development/cli.md` | upgrade steps, bench | Changed in Phases 10, 11, and 16 |

### Phase completion

- Commit: `4968e840630fadf29f7ff5ef6c2e64dde82989b2`
- Human verification: automated verification under persisted Autonomous mode; not a human approval.

## Phase 20: PR review remediation 1

### Inputs read

Revision 2; PR #38 reviews 6103597672, 6103602668, 6103619541; learning of Phases 13 to 16.

### Task observations

- T20.1 (`388785c`): `WriteOptions.next_step` lets a write that gives its subject a new next step skip the checkpoint hold for it; `log::follow_up` no longer checks the line's entries (they are link targets).
- T20.2 (`e8e8008`): `NEXT_STEP_REQUIRED` details use one entry at the top level, several under `entries`, like `ENTRY_DRIFTING`; both pinned.
- T20.3 (`67f27ee`): any `workspace set` flag that changes nothing refuses the whole call with `NO_CHANGE`, naming it in `details.flags`.
- T20.4 (`2088f30`): backup with `sqlite3 ".backup"` after quitting every `ornotes` process and the desktop app; rollback deletes `-wal` and `-shm` first.
- T20.5 (`efda3e5`): an entry moved out of the checkpoint's session settles its item of any kind.
- T20.6 (`a3baf86`, `7666b54`): FR-053 revision 2, with each open session's write count stored in the instruction's add and edit events; the register's Changed note records it.
- T20.7 (`fc27a78`): `--for` evidence names friction occurrences and policy events.

### Decisions and corrections

- Spec revision 2 (FR-043, FR-053) went through `cadre:revise`, approved by the orchestrator under standing rules 2 and 5; the seven defect fixes rode in the same revision.

### Phase completion

- Commit: `7666b54501251062fc6dde6474db438dbb1faffd`
- Human verification: automated verification under persisted Autonomous mode; not a human approval.
