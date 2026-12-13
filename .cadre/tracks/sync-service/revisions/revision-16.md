# Revision 16: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: 074a4460623c4538d22a039adcf3a1b2d6e405a6
- Previous track revision: 15
- New track revision: 16
- Previous spec revision: 13
- New spec revision: 14
- Previous plan revision: 15
- New plan revision: 16
- Revision commit: pending

## Requested change

The round-2 review of PR #215 at `074a4460` found three gaps in revision 15's FR-041. The orchestrator asked for all three to be fixed in one revision on 2026-12-13.

1. **The replacement counts operations as well as rows (Medium).** Only the rows of `GLOBAL_ID_TABLES` have a global ID, so a write that changes a row both copies hold, such as A's status move on e5, adds no row the count sees. If B's snapshot wins and lacks that move, the log says 0. Each history row carries the `op` that wrote it, and a snapshot carries the history rows. So the log also counts the operations named by the workspace's history rows here that no history row in the snapshot names.
2. **The losing machine takes the first snapshot at its place in the order (Low).** Revision 15 said a machine that shared waits until its catch-up reaches its own snapshot, "since only then does it know". Read literally, that drops writes numbered between the two snapshots. Take B's snapshot at 10, B's write e9 at 11 and A's snapshot at 12. If A decided only at 12, it would apply 11 onto its own W and then replace W with 10, losing e9. Instead, a machine that shared takes the first snapshot of the workspace when its catch-up reaches it, at that snapshot's place. Later operations apply on top of it, and its own snapshot applies as nothing. Only a machine whose catch-up reaches its own snapshot first is the owning machine.
3. **The replacement's backup has its own name (Low).** It is `orcnotes.db.backup-replace-<time>` in the same folder, made with `VACUUM INTO`, with ADR 0002's `-2`, `-3` suffixes when the name is taken. FR-022 lists it as never sent, beside schema backups.

## Proposed artifact changes

- `spec.md`: spec revision 14. FR-041's "Another service" bullet, FR-022's never-sent list, AC-036, and one Approval line.
- `plan.md`: plan revision 16 against spec revision 14, with one Approval line. T6.7's text names the place in the order and a write between the two snapshots, the backup's name, and both counts with a status move only the replaced workspace held. T6.7 also amends ADR 0002 and cites FR-022. The graph, dependencies and commit groups are unchanged.
- `learning.md`: the Pattern Seed moves to spec revision 14 and plan revision 16, with a reassessment line. The patterns and their hashes are unchanged.
- `dependency-context.json`: spec revision 14 and plan revision 16.
- `state.json`: track revision 16.

## Affected work and provenance

- **Completed tasks:** T6.1 to T6.6 keep their text, dependencies, commit groups and commits.
- **Pending tasks:** all three changes are T6.7's, which hasn't started. None is built in any PR yet, so no code in the stack changes.
- **Execution:** no execution has run since revision 11 superseded execution `2026-12-12T12-29-34-186Z`. The next one keeps the modes: phase approval and sequential scheduling.

## Review and verification impact

None to readiness, since the track isn't in review. T6.7 tests these test-first:
- a write numbered between the two snapshots ends up on the losing machine;
- the replacement's backup has its name and stays local;
- a status move only the replaced workspace held appears in the operations count.

## Cascading dependency impact

None in Cadre: no track depends on `sync-service`, and it declares no dependencies.

## Approval

Pending. The orchestrator approves this revision's exact proposal under the owner's standing rules.
