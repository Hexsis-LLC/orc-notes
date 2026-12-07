# Revision 8: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: adcb9365c5c0774b7b586c6e733d04b35b57a980
- Previous track revision: 7
- New track revision: 8
- Previous spec revision: 6
- New spec revision: 6
- Previous plan revision: 7
- New plan revision: 8
- Revision commit: pending

## Requested change

The orchestrator asked on 2026-12-04 for phase 5 (#116) to start on top of phase 4, for 0.5.1, now that `workspace-rename`'s schema 8 and its migration of an older snapshot on arrival are on `main` (`bd402838`).

The graph doesn't let phase 5 start: it depends on P4, and P4 completes only with T4.6, the owner's check on 0.5.1 on both machines. Phase 5 ships in that same release. Phase 4 had the same problem with phase 3's T3.10, and revision 6 solved it by making phase 4 depend on P2. This revision does the same for phase 5.

## Proposed artifact changes

- `plan.md`: plan revision 8, against spec revision 6.
  - **The dependency:** phase 5's dependency moves from P4 to P2, and a paragraph in phase 5 says why.
  - **Completed tasks:** T4.4 and T4.5 carry their commits from the execution journal. T4.1 to T4.3 already carry theirs.
  - One Approval line.
  - No task is added, removed, or changed.
- `learning.md`: the Pattern Seed moves to plan revision 8, with a reassessment line.
- `dependency-context.json`: plan revision 8.
- `state.json`: track revision 8.
- **The execution:** execution `2026-12-04T14-07-09-882Z` is superseded, and its node evidence is unchanged.

## Affected work and provenance

- **No completed task changes.** T4.1 to T4.5 keep their IDs, text, dependencies, commit groups, and journal commits.
- **T4.6, phase 4's manual check:** pending and unchanged.
- **Phase 5:** no task has started.
- **The next execution** keeps the modes: phase approval and sequential scheduling.

## Review and verification impact

None. Every barrier is unchanged. T3.10, T4.6, and T5.5 are all checked by the owner on 0.5.1.

## Cascading dependency impact

None. No Cadre track depends on `sync-service`, and it declares no dependencies.

## Approval

Pending. The orchestrator approves this revision's exact proposal under the owner's standing rules.
