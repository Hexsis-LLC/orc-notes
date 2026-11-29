# Review Bugs: tracking-health @ 2026-11-29

- Review cycle: 1
- Status: approved
- Reviewed commit range: `fec87d03e1650acbba10352982db5c767f317762..484537a01cf3625781ca28b683e00677d66b6e9c`

Main's Autonomous review of the whole track, with four read-only review passes split by area (next steps, drift, and follow-ups; checkpoints and the write protocol; friction, settings, instructions, and the migration; docs, the skill, the contract, and acceptance-criteria coverage). It also takes in the orchestrator's two findings from the AC-050 dogfood check, which passed. There are no High findings. Nine Medium findings are each a wrong result or advice that can't be followed as written. The Low findings are grouped by area; the repository's review rule fixes Lows before merge.

## BUG-001: A status, workflow, or restore change that repeats the next step clears drift

- Finding ID: `drift-bypass-same-next-step`
- Severity: Medium
- Evidence: `crates/ornotes-core/src/entry.rs:846` (`ChangeNotes::write_next_step`), called from `set_status_with` (`:1664`), `set_workflow_with` (`:1811`), and `restore_with` (`:2609`); the `ENTRY_DRIFTING` wording at `crates/ornotes-core/src/drift.rs:162`.
- Impact: FR-015 lets a write to a drifting entry through only when it changes the entry's next step or finishes it. Repeating the same pair on a status change resets `next_step_changed_at` and `next_step_log_mark`, so a status round trip ends drift for good without the next step changing; it also resets the next step's age for `next_step_stale`. The refusal text says any change giving `--next-step` goes through, which `entry edit` with the same pair contradicts.
- Reproduction: e1 in `work/doing` with next step "Do A", named by three log lines; `entry edit e1 --append x` is refused with `ENTRY_DRIFTING`; `entry status e1 waiting --next-step "Do A" --next-by agent` succeeds and e1 no longer drifts.
- Approved remediation acceptance criteria: a status, workflow, or restore change into an unfinished status with the same next step and owner writes neither `next_step_changed_at` nor `next_step_log_mark`, and on a drifting entry is refused with `ENTRY_DRIFTING` and changes nothing; a new pair, or finishing, still goes through; the refusal says a change that gives a new next step goes through; Given/When/Then tests for both, failing before the fix.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.

## BUG-002: A follow-up into a status that needs the human gets advice `log add` can't follow

- Finding ID: `follow-up-needs-human-advice-unfollowable`
- Severity: Medium
- Evidence: `crates/ornotes-core/src/log.rs:228` (`check_follow_ups`), then `entry::add_in` and `ensure_human_note_written`.
- Impact: `log add --follow-up … --follow-up-status needs-human` (or `question/asked`) is refused with `HUMAN_NOTE_REQUIRED`, advising `--human-note` or `--human-note-file`, which `log add` and `checkpoint settle --outcome follow-up` don't accept, so following the advice exits 2. Deferring a question to the user is the natural follow-up.
- Reproduction: `log add "Will ask the user about X" --follow-up "Ask about X" --follow-up-next Ask --follow-up-by human --follow-up-workflow work --follow-up-status needs-human --session s1`.
- Approved remediation acceptance criteria: a follow-up status that needs the human is refused before anything is written, with advice that works as written: create the follow-up in an unfinished status that doesn't need the human (the refusal names them), then move it with `ornotes entry status <id> <status> --human-note-file <path> --next-step <text> --next-by <owner> --session <name>`. The same applies to `checkpoint settle --outcome follow-up`. A test runs the advice in order.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.

## BUG-003: A pending instruction and an open checkpoint or pending friction send the agent in a loop

- Finding ID: `instruction-hold-advice-loop`
- Severity: Medium
- Evidence: `crates/ornotes-core/src/session_work.rs:123-128` and `:166-175`; `crates/ornotes-core/src/instruction.rs:979`.
- Impact: a write that the checkpoint lets through (a write on an item's subject, `friction add`, or the opening write) can bring an `every:<N>` instruction due while a checkpoint is open. `checkpoint settle` is then refused with `INSTRUCTIONS_PENDING`, which says to do the work or use `--for`; the work (`log add … --for i3`) is refused with `CHECKPOINT_PENDING`, which says to settle. The only way out, acknowledging first, is never advised. `friction settle` against `FRICTION_PENDING` loops the same way. The refusal also calls settling a write.
- Reproduction: c2 open; add i3 `every:1` asking for a log line; `entry edit e1 …` on c2's item entry; `checkpoint settle c2.N --outcome none` is refused with `INSTRUCTIONS_PENDING`; `log add "…" --for i3` is refused with `CHECKPOINT_PENDING`.
- Approved remediation acceptance criteria: `INSTRUCTIONS_PENDING` refusing `checkpoint settle`, `checkpoint run`, or `friction settle` says to acknowledge each pending instruction now with `ornotes instructions ack <id> --session <name>`, settle, and then do what it asked, and doesn't call settling a write; a write with `--for` refused by `FRICTION_PENDING` or `CHECKPOINT_PENDING` gives the same order; a test follows the advice from that state to a settled checkpoint and an acknowledged instruction.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.

## BUG-004: `--outcome recorded` misses friction recorded by the write that opened the checkpoint

- Finding ID: `friction-recorded-misses-opening-write`
- Severity: Medium
- Evidence: `crates/ornotes-core/src/checkpoint.rs:1452-1456` (`recorded_since` counts only `recorded_at > opened_at`).
- Impact: when `friction add` is the write that opens a checkpoint, its occurrence answers the checkpoint's question, but `--outcome recorded` is refused and its advice makes the agent record the same friction again, inflating the key's count toward a false `FRICTION_PENDING`.
- Reproduction: a session's first write is `friction add shell --key k`; `checkpoint settle c1.1 --outcome recorded` is refused.
- Approved remediation acceptance criteria: occurrences recorded by the opening write count for `recorded` (a mark taken before the write's work, with no schema change); a test where `friction add` opens the checkpoint and `recorded` then succeeds without another occurrence.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.

## BUG-005: Writes on a pending item's entry are refused, against FR-037 and the refusal's own text

- Finding ID: `subject-writes-held-by-checkpoint`
- Severity: Medium
- Evidence: `crates/ornotes/src/commands/entry.rs:259` (`entry delete` names no subject), `crates/ornotes/src/commands/log.rs:21` and `crates/ornotes/src/commands/fog.rs:16` (`log add --entry`, `fog add --entry`), and the refusal text at `crates/ornotes-core/src/checkpoint.rs:1109`.
- Impact: `entry delete e1 --reason …` on a pending `entry_not_updated` item's entry is refused with `CHECKPOINT_PENDING`, although deleting is an entry-level change that resolves the item and the refusal says writes on the item's entry go through. `log add --entry` and `fog add --entry` on that entry are refused too.
- Reproduction: c2 has a pending `entry_not_updated` item about e1; `entry delete e1 --reason obsolete` is refused.
- Approved remediation acceptance criteria: `entry delete` of a pending item's entry goes through and settles its item as `resolved`; the refusal names exactly which writes go through (entry commands on the item's entry and fog commands on the item's fog item; `log add` never, as AC-034 requires, and `fog add --entry` is said either way); tests for the delete and for the wording.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.

## BUG-006: Carrying out a combined-cadence instruction with `--for` makes it pending again at once

- Finding ID: `for-ack-repends-combined-cadence`
- Severity: Medium
- Evidence: `crates/ornotes-core/src/carry_out.rs:52-56` with `crates/ornotes-core/src/instruction.rs:766-812` (`due_within`).
- Impact: `take_carried_out` deletes the pending row before the write, `count_write` then measures the `every:<N>/<duration>` instruction from its previous acknowledgement, which is due by construction, and makes it pending again before the new acknowledgement is written. The next write is refused for the instruction just carried out, every time, so O3 and O4 can't be used together.
- Reproduction: `instructions add "Say hi" --layer workspace --cadence every:2/1s`; age the start event; write twice so it's pending; `log add hi --for i3` prints it due again and the next write is refused with `INSTRUCTIONS_PENDING: i3`.
- Approved remediation acceptance criteria: an instruction carried out with `--for` counts as last due at the write that carries it out, so it doesn't come due again until N more writes and the duration have passed; a core test of `--for` on a combined-cadence instruction.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.

## BUG-007: A combined-cadence instruction fails every write in a session with no start event

- Finding ID: `combined-cadence-no-start-event-storage-error`
- Severity: Medium
- Evidence: `crates/ornotes-core/src/instruction.rs:814-821` (`latest_start` uses `query_row` without `.optional()`).
- Impact: a session started before schema version 3 (no backfilled `session_events`) and never resumed fails every session write with `STORAGE: Query returned no rows` once any `every:<N>/<duration>` instruction applies, including one global instruction, with no advice.
- Reproduction: delete a session's `session_events` rows (as a pre-v3 session has none) with `every:2/1s` applying; `log add "in s2" --session s2` fails with `STORAGE`.
- Approved remediation acceptance criteria: with no start event, the cadence counts from the session's first write and creation time; a test with a session that has no start event.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.

## BUG-008: The skill names baseline instruction IDs that differ in every database

- Finding ID: `skill-baseline-instruction-ids`
- Severity: Medium
- Evidence: `skills/ornotes/SKILL.md:51` (baseline instructions `i1` and `i2`) and `:278` (`--for i1`).
- Impact: instruction IDs are numbered across the database, so a second workspace's baseline gets other IDs (the owner's database is past i16); an agent copying `--for i1` names an instruction that isn't pending or belongs to another workspace.
- Reproduction: create a second workspace; its baseline instructions are `i4` and `i5`.
- Approved remediation acceptance criteria: the skill names no fixed instruction ID and says to take each ID from `ornotes instructions pending --session <name>`; `skill_text.rs` checks the skill doesn't name a baseline instruction ID.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.

## BUG-009: The skill tells agents to rerun commands with flags those commands don't take

- Finding ID: `skill-next-step-required-advice`
- Severity: Medium
- Evidence: `skills/ornotes/SKILL.md:334` (the `NEXT_STEP_REQUIRED` row says first to rerun "the same command again with `--next-step <text> --next-by <owner>`").
- Impact: FR-012 refuses `entry touch`, `entry link`, `entry unlink`, `entry move`, `entry human-note set`, `fog add --entry`, and `log add --entry`, none of which takes the pair, so following the skill exits 2.
- Reproduction: on an entry with no next step, `entry touch e1 --note x --next-step y --next-by agent` exits 2.
- Approved remediation acceptance criteria: the skill says to add the pair only on `entry add`, `entry status`, `entry workflow`, `entry restore`, `entry edit`, and `fog promote`, and otherwise to run the refusal's `ornotes entry next …` command first.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.

## BUG-010: Writes that attach to a drifting entry from the other side go through

- Finding ID: `drift-guard-destination-writes`
- Severity: Low
- Evidence: `crates/ornotes-core/src/fog.rs:450` (`move_to` with `--entry`), `crates/ornotes-core/src/link.rs:233` (the link target).
- Impact: with e1 drifting, `fog add --entry e1` is refused but `fog move f1 --to-session s1 --entry e1 --reason …` attaches open fog to e1; `entry link e2 --related-to e1` writes a version on e1 while `entry link e1 --related-to e2` is refused.
- Approved remediation acceptance criteria: `fog move --entry` onto a drifting entry, or one with no next step, is refused as `fog add --entry` is; ADR 0010 says link targets aren't subjects of the write; tests.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.

## BUG-011: Checkpoint advice and text: the dogfood findings and two refusals that don't work as written

- Finding ID: `checkpoint-advice-and-text`
- Severity: Low
- Evidence: the orchestrator's dogfood findings (a) and (b); `crates/ornotes-core/src/checkpoint.rs:932` (`Ways::of`), `:1075-1115`; `crates/ornotes/src/output.rs` (`detail_lines`); `crates/ornotes/src/cli.rs:313`; `crates/ornotes/src/commands/checkpoint.rs:161`.
- Impact:
  - (a) Every `CHECKPOINT_PENDING` refusal prints every item's full advice twice (prose, then `items:` lines), about 3 to 5 KB, repeated by each later command in a batch.
  - (b) `checkpoint list`, `show`, and `changes` label the checkpoint a session's first write opened "on the cadence".
  - An `overdue` item about an entry with no next step, or one that drifts, advises `entry touch`, which those entries refuse.
  - The `--for` refusal on `checkpoint run`, `checkpoint settle`, and `friction settle` advises `ornotes instructions ack <id>` without `--session`.
- Approved remediation acceptance criteria:
  - The text refusal is a short header (the count, and a pointer to `ornotes checkpoint show --session <name>` for every way) and one line per item with its id, kind, subject, and first settle command; the friction item's line also shows `recorded`; JSON details keep every way.
  - A `cadence` checkpoint with no earlier one is labelled as opened on the session's first write, in display only, with no schema or JSON change.
  - An `overdue` item about an entry with no next step, or one that drifts, advises `entry next` first.
  - The `--for` refusals' advice includes `--session <name>`.
  - Tests for each, with the advice-running tests kept.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.

## BUG-012: Every session write scans every checkpoint item ever stored

- Finding ID: `checkpoint-resolve-scan`
- Severity: Low
- Evidence: `crates/ornotes-core/src/checkpoint.rs:1159` (`resolve_by_write`) and the fog query after it.
- Impact: with 600,000 settled items, an `entry touch` went from about 10 ms to 66 ms (debug build), and it grows with history; the bench has no checkpoint history to catch it.
- Approved remediation acceptance criteria: resolution queries start from open checkpoints only; `scripts/bench-cli.sh` seeds settled checkpoint history and still meets NFR-001.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.

## BUG-013: Cadence, friction-state, and threshold displays say what isn't so

- Finding ID: `cadence-and-settings-display`
- Severity: Low
- Evidence: `crates/ornotes-core/src/instruction.rs:111`; `crates/ornotes-core/src/friction.rs:444-448`; `crates/ornotes-core/src/workspace.rs` (`set_settings`); `crates/ornotes/src/cli.rs:1343`.
- Impact:
  - `every:2/60m` is stored and shown as `every:2/1h`, against FR-053's "shown as written".
  - After the threshold is lowered below a key's count, `friction list` shows "2 of 1 … below threshold".
  - `workspace set --friction-after 3` at the default records an event "3 (was 3, the default)" and drops "(default)".
  - `friction settle --cadence` help omits `every:<N>/<duration>`.
- Approved remediation acceptance criteria:
  - A combined cadence keeps the duration text as given.
  - A key at or over a lowered threshold isn't labelled below it, and says the next occurrence makes it pending.
  - Setting a threshold to its current effective value is refused with `NO_CHANGE`.
  - The help names the combined cadence.
  - Tests for each.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.

## BUG-014: Smaller inaccuracies in the skill, ADR 0006, the overview, and the upgrade steps

- Finding ID: `docs-and-skill-accuracy`
- Severity: Low
- Evidence: `skills/ornotes/SKILL.md:185-187`, `:244`, `:265`; `docs/adr/0006-acknowledgement-model.md:60-61`; `docs/product/overview.md:74`; `docs/development/cli.md:47-49`.
- Impact:
  - The skill says the text map shows next steps (only JSON carries them).
  - The skill's settle table omits writes that settle `overdue`, `drifting`, and `next_step_missing` items.
  - The skill and `cli.md` keep "CLI updates never change an existing workspace", which the register narrowed.
  - ADR 0006 doesn't list `entry next`'s check-5 skip or `checkpoint run`'s checks.
  - The overview doesn't say a session's first write opens a checkpoint.
  - The upgrade steps say "each start instruction" where every pending instruction holds writes.
- Approved remediation acceptance criteria:
  - Each statement matches the built CLI and the register.
  - A test covers `entry next` on an overdue entry while a checkpoint is open.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.

## BUG-015: Acceptance criteria with partial evidence

- Finding ID: `ac-test-gaps`
- Severity: Low
- Evidence:
  - AC-011: no assertion on the drift count after `workflow move-entries`.
  - AC-027: `dismissed` isn't tested under `instruct`.
  - AC-047: `skill_text.rs` checks only top-level commands.
  - AC-001: the agreement-search record isn't kept in the repository.
  - The contract pins `instructions ack <id>` and `checkpoint settle <items>` without arity.
- Impact: these criteria can't be shown from the repository alone.
- Approved remediation acceptance criteria:
  - Tests cover AC-011's drift count and AC-027's `dismissed` under `instruct`.
  - `skill_text.rs` also checks the new subcommands (`entry next`, `session show`, `friction add|settle|list|show|policy`, `checkpoint run|settle|show|list`).
  - The contract pins both commands as taking several IDs.
  - The agreement-search record from Phase 1 is kept in the track's learning.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.
