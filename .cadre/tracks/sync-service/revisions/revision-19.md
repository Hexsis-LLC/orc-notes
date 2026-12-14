# Revision 19: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: 259d3c9702548346b49a8d6280b1e2a9efb614fc
- Previous track revision: 18
- New track revision: 19
- Previous spec revision: 16
- New spec revision: 17
- Previous plan revision: 18
- New plan revision: 19
- Revision commit: pending

## Requested change

The review of PR #206's merge resolutions found [#224](https://github.com/Hexsis-LLC/orc-notes/issues/224). In a linked workspace, the mac and the pc each record friction on the same key, and the mac's operation reaches the sync service first. The pc's operation is then replayed after the mac's on both machines. `friction::add` finds the key row the mac made, so it makes no row of its own. But the pc's operation recorded a global ID for that row, so its replay ends with "made fewer rows than the operation recorded", and it becomes a sync conflict on both machines. This happens with both `friction add` and `checkpoint settle --friction-kind`. The orchestrator asked on 2026-12-14 for it to be fixed in phase 6, before the rest of the phase, so that both occurrences go on the one key and neither machine records a conflict.

## Proposed artifact changes

- `spec.md`: spec revision 17, with one Approval line.
  - FR-020 says two machines recording friction on one key, each before it has the other's, produce no conflict: both occurrences go on the one key, which every machine names by the same global ID.
  - AC-017 checks it for `friction add` and `checkpoint settle --friction-kind`.
- `plan.md`: plan revision 19 against spec revision 17, with one Approval line.
  - Phase 6 gains T6.7 (#224), in a new commit group, `friction-race`, depending on T6.4 and T6.6.
  - A friction key's global ID is derived from its workspace's global ID and the key. A replay that finds the key already made here passes over the global ID the write recorded for it. Operations from before the change, and every other kind, replay as before.
  - It lists the other write that makes a row only when it's missing, a status merge's redirected transition, for phase 7's T7.1, and amends ADR 0028.
  - The pending tasks after it become T6.8 to T6.11, with their dependencies renumbered to match, and the manual verification becomes T6.12. Their text, dependencies on completed tasks, and commit groups are unchanged.
- `learning.md`: the Pattern Seed moves to spec revision 17 and plan revision 19, with a reassessment line for `scope-guards-to-the-change`. The patterns and their hashes are unchanged.
- `dependency-context.json`: spec revision 17 and plan revision 19.
- `state.json`: track revision 19.

## Affected work and provenance

- **Completed tasks:** T6.1 to T6.6 keep their text, dependencies, commit groups and commits.
- **Pending tasks:** T6.7 is new. The old T6.7 to T6.11 become T6.8 to T6.12, with no other change. T6.10 now depends on T6.5 and T6.8, and T6.11 on T6.4 and T6.8, which are the same tasks as before under their new numbers.
- **Execution:** no execution has run since revision 11 superseded execution `2026-12-12T12-29-34-186Z`. The next one keeps the modes: phase approval and sequential scheduling. It starts with T6.7, whose pull request is cut from `main` after PR #206 merged.

## Review and verification impact

None to readiness, since the track isn't in review. Phase 6's manual verification, now T6.12, also waits for T6.7.

## Cascading dependency impact

None in Cadre: no track depends on `sync-service`, and it declares no dependencies. `agent-friction`'s `checkpoint.settle` at body version 2 records friction through the same `friction::add`, so T6.7 covers it without changing that track.

## Approval

Pending. The orchestrator approves this revision's exact proposal under the owner's standing rules.
