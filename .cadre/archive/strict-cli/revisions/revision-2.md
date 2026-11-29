# Revision 2: strict-cli

- Source status: in_progress
- Target status: in_progress
- Base commit: 00e8a692d44c2bebd54824cd80268f178f60943b
- Previous track revision: 1
- New track revision: 2
- Previous spec revision: 1
- New spec revision: 2
- Previous plan revision: 2
- New plan revision: 3
- Revision commit: pending

## Requested change

Round 2 of the PR #27 review (review 6101318575) at `00e8a69` closed round 1's Mediums and found one Medium and one Low. The orchestrator asked, under standing rules 2 and 4:

- **Low (spec drift):** bring FR-004, FR-019, and FR-039 in line with the delivered behaviour of review remediation 1: schema version 4 with its `backup-v3` file; pending instructions can't be removed or edited; overdue is measured from `entries.checked_at`.
- **Medium (close instructions dodge, `crates/ornotes-core/src/instruction.rs:521`):** close instructions were never stored as pending, so after a refused `session close` the agent could remove the close instruction, or edit it to another cadence, and close. Decided under rule 4: a refused close stores the session's unacknowledged close instructions as pending; the pending-instruction refusal then covers removing and editing them; `instructions ack` clears them; with no close attempted, close instructions stay editable. The reviewer's broader fix (refuse while any open session hasn't acknowledged them) was rejected as paralysing long-lived sessions.

## Proposed artifact changes

- `spec.md` (revision 2): FR-004 adds schema version 4 (`entries.checked_at`, `close` as a pending moment, `backup-v3`); FR-017 stores a refused close's unacknowledged close instructions as pending; FR-019 replaces "a removed instruction that was pending stops blocking it" with the refusal to remove or edit a pending instruction, and global/harness changes given `--session` acting in that session; FR-039 measures overdue from `checked_at`; AC-004, AC-023, AC-025, and AC-046 extended to match.
- `plan.md` (revision 3): new Phase 15, review remediation 2 (T15.1 and its manual verification), before the final verification, which becomes Phase 16 (T16.1). Completed phases 1 to 14 are unchanged.
- `learning.md` and `dependency-context.json`: revision counters only.
- `state.json`: track revision 2.

## Affected work and provenance

No completed task changes. Phases 1 to 14 keep their commits. The pending track-level verification (old Phase 15, T15.1) is renumbered to Phase 16 (T16.1); it had no work. T15.1 adds one product commit, group `close-instructions-pending`. The schema change rides on schema version 4, which hasn't shipped: no installed database is at version 4 (the orchestrator's real database is at version 3), so migration 4 gains the `pending_instructions.moment` change instead of a fifth migration.

## Review and verification impact

The active remediation execution `2026-11-29T03-19-09-408Z` (Phase 14 complete, its final verification not started) is superseded at this quiescent boundary; a new execution runs the revised graph. Track-level verification runs after Phase 15. Review readiness follows the Autonomous loop.

## Cascading dependency impact

None: no track depends on `strict-cli`. The desktop-app branch merges this branch; schema 4 already required it to move with the CLI, and this adds no further read change.

## Approval

Orchestrator approval under standing rule 2 requested for the exact proposal digest.
