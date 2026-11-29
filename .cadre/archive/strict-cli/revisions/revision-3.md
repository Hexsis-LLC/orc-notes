# Revision 3: strict-cli

- Source status: in_progress
- Target status: in_progress
- Base commit: fc08ec91c76b1481b98012c9754db41aedfbc486
- Previous track revision: 2
- New track revision: 3
- Previous spec revision: 2
- New spec revision: 3
- Previous plan revision: 3
- New plan revision: 4
- Revision commit: pending

## Requested change

Round 3 of the PR #27 review (review 6101383530) at `fc08ec9` found no High or Medium and two Lows. The orchestrator asked, under standing rules 2 and 4, for every outstanding Low to be fixed in one push:

- **Round 3 Low 1 (spec drift):** NFR-002 and the definition of "Refused" gain the one exception for a refused close; FR-017's first clause covers any pending instruction; FR-004's moments include `close`.
- **Round 3 Low 2 (decided under rule 4, option (a)):** stored close-moment rows hold only `session close` and edits or removals of that instruction, not the session's other writes, so an agent can do what a close instruction asks, then acknowledge and close.
- **The twelve deferred round-1 Lows** (reviews 6101201941, 6101207078, 6101208011), each with the review's suggested fix, taking the stricter option where one is offered.
- **The flaky `output_failure` test** (`then_it_exits_1`): a read-only file as standard output instead of a closed pipe.

## Proposed artifact changes

- `spec.md` (revision 3): FR-004 lists `close` among the pending moments; FR-011 refuses `--session` where no session is acted in or filtered, on `session` subcommands, and with `map --entry`; FR-016 and FR-017 limit stored close rows to holding `session close` and edits or removals of the instruction; FR-034 makes `any` an exact, reserved keyword and limits `--group` to the four groups; FR-036 records the already-stranded exemption and the `stranded` list; NFR-002 and the "Refused" definition record the refused-close exception; AC-023 extended.
- `plan.md` (revision 4): new Phase 16, review remediation 3 (T16.1 to T16.12 and its manual verification), before the final verification, which becomes Phase 17 (T17.1). Completed phases 1 to 15 are unchanged.
- `learning.md`, `dependency-context.json`: revision counters only. `state.json`: track revision 3.

## Affected work and provenance

No completed task changes; phases 1 to 15 keep their commits. The pending track-level verification (old Phase 16, T16.1) becomes Phase 17 (T17.1). Each new task has its own commit group, so each Low lands in its own commit, apart from T16.3 (two round-1 Lows about the `--session` flag) and T16.11 (two round-1 doc Lows). No schema change.

## Review and verification impact

The active execution `2026-11-29T03-59-52-700Z` (Phase 15 complete, its final verification not started) is superseded at this quiescent boundary; a new execution runs the revised graph. A full review round of the whole PR follows, then track-level verification and the owner's completion approval.

## Cascading dependency impact

None: no track depends on `strict-cli`. The desktop-app branch merges this branch. FR-036's `stranded` list adds one JSON field to `workflow show` and the workflow reference. Nothing else it reads changes.

## Approval

Orchestrator approval under standing rule 2 requested for the exact proposal digest.
