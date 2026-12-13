# Revision 17: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: b791eed49d8ce6abddf754a82fbd8329247774fe
- Previous track revision: 16
- New track revision: 17
- Previous spec revision: 14
- New spec revision: 15
- Previous plan revision: 16
- New plan revision: 17
- Revision commit: pending

## Requested change

The round-3 review of PR #215 at `b791eed4` found two gaps in revision 16's counts. The orchestrator asked for both to be fixed in one revision on 2026-12-13.

1. **The counts miss a checkpoint and its settles (Low).** A checkpoint and its items are fact rows, whose global IDs aren't among the other rows', and settling an item updates only its row, writing no history row. So a `checkpoint run` or a settle that only the replaced workspace held went uncounted.
   - The row count now covers every row with a global ID, fact rows included.
   - A third count names the checkpoint items settled here that the snapshot holds unsettled. Those items come back pending, so the session settles them again, its writes held with `CHECKPOINT_PENDING` until it does.
2. **"History rows" is defined (Low).** The loose "every row that records one change to it" also fits the sync bookkeeping's applied log. History rows are now the rows FR-014 gives an operation's ID, `written_on`, and `applied_at`.

## Proposed artifact changes

- `spec.md`: spec revision 15. FR-041's "Another service" bullet, AC-036, and one Approval line.
- `plan.md`: plan revision 17 against spec revision 15, with one Approval line. T6.7's text names the three counts and FR-014's history rows, with a `checkpoint run` and a settle only the replaced workspace held in its test. The graph, dependencies and commit groups are unchanged.
- `learning.md`: the Pattern Seed moves to spec revision 15 and plan revision 17, with a reassessment line. The patterns and their hashes are unchanged.
- `dependency-context.json`: spec revision 15 and plan revision 17.
- `state.json`: track revision 17.

## Affected work and provenance

- **Completed tasks:** T6.1 to T6.6 keep their text, dependencies, commit groups and commits.
- **Pending tasks:** both changes are T6.7's, which hasn't started. Neither is built in any PR yet, so no code in the stack changes.
- **Execution:** no execution has run since revision 11 superseded execution `2026-12-12T12-29-34-186Z`. The next one keeps the modes: phase approval and sequential scheduling.

## Review and verification impact

None to readiness, since the track isn't in review. T6.7 tests these test-first:
- a `checkpoint run` only the replaced workspace held is counted among the rows;
- a settle only it held is counted, and its item comes back pending, holding the session with `CHECKPOINT_PENDING`.

## Cascading dependency impact

None in Cadre: no track depends on `sync-service`, and it declares no dependencies.

## Approval

Pending. The orchestrator approves this revision's exact proposal under the owner's standing rules.
