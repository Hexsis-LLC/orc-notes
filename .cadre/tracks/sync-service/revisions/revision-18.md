# Revision 18: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: 24213512041922427783d6f2e8ecdc8020101262
- Previous track revision: 17
- New track revision: 18
- Previous spec revision: 15
- New spec revision: 16
- Previous plan revision: 17
- New plan revision: 18
- Revision commit: pending

## Requested change

`session-overview-harness` merged to `main` first ([PR #205](https://github.com/Hexsis-LLC/orc-notes/pull/205)) and took schema 10 for `harnesses`. The plan says phase 6 takes the next free schema number on `main`, and that whichever lands second renumbers. So phase 6's schemas are now 11 (the links, the applied and undo logs, and the sync conflicts) and 12 (the time each row was received). The merge of `main` into the phase 6 branch (`bff404e6`, with the docs in `24213512`) renumbered the migrations, the snapshot steps, the tests, and ADRs 0007 and 0028. The orchestrator asked on 2026-12-14 for the spec and plan to say the same.

## Proposed artifact changes

- `spec.md`: spec revision 16, with one Approval line. It changes:
  - FR-043: phase 6 takes schemas 11 and 12, names what schema 12 adds, and says each migration backs up first.
  - the schema-race risk now names only `wake-triggers-deadlines`;
  - the `session-overview-harness` dependency note says it is on `main` and that its schema 10 landed first.
- `plan.md`: plan revision 18 against spec revision 16, with one Approval line. Phase 6's schema note names 11 and 12. The graph, dependencies, commit groups and task text are unchanged.
- `learning.md`: the Pattern Seed moves to spec revision 16 and plan revision 18, with a reassessment line. The patterns and their hashes are unchanged.
- `dependency-context.json`: spec revision 16 and plan revision 18.
- `state.json`: track revision 18.

## Affected work and provenance

- **Completed tasks:** T6.1 to T6.6 keep their text, dependencies, commit groups and commits. Their code's schema numbers changed in the merge, which the merge's tests cover.
- **Pending tasks:** none change.
- **Execution:** no execution has run since revision 11 superseded execution `2026-12-12T12-29-34-186Z`. The next one keeps the modes: phase approval and sequential scheduling.

## Review and verification impact

None to readiness, since the track isn't in review. The merge ran the core, CLI and desktop suites at the new numbers.

## Cascading dependency impact

None in Cadre: no track depends on `sync-service`, and it declares no dependencies.

## Approval

Pending. The orchestrator approves this revision's exact proposal under the owner's standing rules.
