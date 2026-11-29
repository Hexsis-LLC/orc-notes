# Review Bugs: strict-cli @ 2026-11-29

- Review cycle: 1
- Status: approved
- Reviewed commit range: `f586fbdc85c995f8c7cdb802b98a5750791f1aba..e34bc9fa7a0a9ac9b8b3d230f681003a4479b617`

These are the four Medium findings of round 1 of the PR #27 review (reviews 6101201941, 6101207078, 6101208011). The round's twelve Low findings are deferred by the orchestrator to one later push after round 2 comes back clean, and are not part of this cycle.

## BUG-001: `entry workflow` skips transitions and reason marks

- Finding ID: `entry-workflow-skips-transitions`
- Severity: Medium
- Evidence: `crates/ornotes-core/src/entry.rs:1068` (`set_workflow_with`) refuses only an unchanged workflow and status, and checks a reason only when the entry is finished; PR #27 inline comment 4729836920.
- Impact: `entry workflow <entry> <its own workflow> --status <any>` moves an entry between any two statuses with no transition check, and a move to a status that requires a reason needs none, breaking FR-013, FR-024, and ADR 0005.
- Reproduction: add `blocked` (waiting, `--requires-reason`) to `work` with `doing -> blocked`; with e1 in `todo`, `entry status e1 blocked` is refused `TRANSITION_NOT_ALLOWED`, but `entry workflow e1 work --status blocked` succeeds with no reason; `entry workflow e1 work --status todo --reason x` takes a dropped entry back to `todo`.
- Approved remediation acceptance criteria: `entry workflow` to the entry's own workflow is refused (`INVALID_INPUT`) and points to `ornotes entry status`; a move to another workflow whose target status requires a reason is refused with `REASON_REQUIRED` without `--reason`; moving a finished entry still needs `--reason`; refused-and-unchanged tests (status, workflow, version) for each; the test fails before the fix.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.

## BUG-002: A finished entry can end up blocked by, or holding, unfinished work

- Finding ID: `finished-entry-under-unfinished-work`
- Severity: Medium
- Evidence: `crates/ornotes-core/src/link.rs:47` (`apply`), `entry::add_in`, `link::replace_parent`, and reopening/restoring/workflow moves of children and blockers; the fixture at `crates/ornotes-core/tests/finish_checks.rs:196` relies on the gap; PR #27 inline comment 4729836924.
- Impact: the finish checks (FR-020) guard only moves into the done group, so linking afterwards, or reopening a child or blocker, reaches the state they forbid. By the orchestrator's rule-4 decision from the strictness principle, the invariant "a finished entry has no unfinished blocker and no unfinished child" holds on every path.
- Reproduction: with e1 `done` and e2 `todo`: `entry link e1 --blocked-by e2`, `entry add Child --part-of e1 --status todo`, and `entry link e2 --part-of e1` all succeed; `map` shows `e1 [done]` blocked by e2 with unfinished children.
- Approved remediation acceptance criteria: refused with `ENTRY_BLOCKED` (from the finished entry's side, naming it): `entry link <finished> --blocked-by <unfinished>`; refused with `ENTRY_HAS_UNFINISHED_CHILDREN` (naming the finished parent): an unfinished child added under a finished entry by `entry link --part-of`, `entry link --replace`, `entry add --part-of`, and `fog promote` into a finished entry (if not already refused); reopening, restoring, or moving to another workflow an entry into an unfinished status while it is a child or a blocker of a finished entry is refused, naming the finished entry and saying to reopen it first; each refusal changes nothing and writes no version; the `finish_checks.rs` fixture no longer relies on the gap; ADR text and the skill's Finish checks section state the invariant; each test fails before the fix.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2 (invariant decided under rule 4).

## BUG-003: Unrelated changes restart an entry's staleness clock

- Finding ID: `overdue-clock-moves-on-unrelated-changes`
- Severity: Medium
- Evidence: `crates/ornotes-core/src/staleness.rs:47` measures overdue from `entries.updated_at`, which every version moves, including versions swept onto every entry by `workflow rename`, `status rename`, or needs-human marks, and the version a `related_to` link writes on its target; PR #27 inline comment 4729841808.
- Impact: any session can clear every overdue entry in the workspace by renaming a workflow or status and back, or by linking to it, bypassing FR-040's `entry touch` without a record.
- Reproduction: s1 holds e1 in `doing` (check within 1d), last changed two days ago; s2 runs `workflow rename work work2` then `workflow rename work2 work`; e1 is no longer overdue and s1's writes are no longer held.
- Approved remediation acceptance criteria: overdue is measured from a clock that moves only on entry-level changes to that entry (status, workflow, body, title, human note, a session move) or `entry touch`; workflow-wide changes and links made from other entries don't move it; a workflow rename and back, a status rename and back, and a related-to link from another entry each leave an overdue entry overdue (tests that fail before the fix); if the clock needs a column, it comes in its own forward migration with a backup that sets it sensibly for existing rows; ADR 0005 states the rule.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.

## BUG-004: A pending global or harness instruction can be removed instead of acknowledged

- Finding ID: `pending-instruction-removable`
- Severity: Medium
- Evidence: `crates/ornotes/src/commands/instructions.rs:163` and `crates/ornotes-core/src/instruction.rs:467`: only workspace-layer changes go through `session_write`; global and harness changes run with no gate and `acting: None`, even with `--session`; PR #27 review 6101208011, finding 1.
- Impact: a session held by `INSTRUCTIONS_PENDING` can drop a pending machine-wide instruction with `instructions remove`, and nothing records who removed it, against FR-016 and FR-019.
- Reproduction: add a global `start` instruction, start s1, see writes refused listing it; `instructions remove i4 --reason noise` (with or without `--session s1`) exits 0, the instruction is no longer pending, and `removed_session` and the event's session are null.
- Approved remediation acceptance criteria: `instructions remove` (and `instructions edit`, where it would have the same effect) of an instruction pending in any open session is refused with `INSTRUCTIONS_PENDING` naming the sessions, changing nothing; a global or harness change given `--session` runs through `session_work::session_write` and records that session as the actor (`removed_session`, the event's session, the envelope's `session`); tests fail before the fix.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.
