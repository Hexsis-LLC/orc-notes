# Revision 7: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: f1ea71471ad2d8e41b5f59d67e82beaa79be1dac
- Previous track revision: 6
- New track revision: 7
- Previous spec revision: 5
- New spec revision: 6
- Previous plan revision: 6
- New plan revision: 7
- Revision commit: pending

## Requested change

The owner answered revision 6's two questions on 2026-12-04, relayed by the orchestrator:

1. **"Everything in 0.5.1."** Phase 5 (#116, instruction scopes across machines) ships in 0.5.1 too. `workspace-rename` is built through its phase 2 on `track/workspace-rename`, with schema 8 and the migration of an older snapshot on arrival (its T1.5, PR #123), and goes to `main` in 0.5.1. So phase 5 takes schema 9, adds the step from 8 to 9 on top of rename's migration, and starts once that migration is on `main`.
2. **"Number by machine slot."** This is FR-035 as revision 6 specified it, so it changes nothing.

## Proposed artifact changes

- `spec.md`: spec revision 6.
  - The phases table and the paragraph after it put phase 5 in 0.5.1, on schema 9 after `workspace-rename`.
  - FR-033's "Before it ships" becomes "Schema 9, after `workspace-rename`".
  - NFR-010 becomes "No schema change in phase 4", noting that 0.5.1 carries schemas 8 and 9.
  - Dependencies and Dependent-track impact name the gate.
  - One Approval line.
- `plan.md`: plan revision 7.
  - Intro item 5 and phase 5's gate paragraph change.
  - T5.1 now adds the step from 8 to 9 on rename's migration, rather than building the migration if it's missing.
  - T5.2 says schema 9.
  - T4.1 to T4.3 carry their commits from the execution journal.
  - One Approval line.
  - The graph is unchanged: no task or dependency is added, removed, or moved.
- `learning.md`: the Pattern Seed moves to spec revision 6 and plan revision 7, with a reassessment line.
- `dependency-context.json`: spec revision 6 and plan revision 7.
- `state.json`: track revision 7.
- **The execution:** execution `2026-12-04T13-36-24-866Z` is superseded, and its node evidence is unchanged.

## Affected work and provenance

- **Completed tasks:** none changes. T4.1 (`586a72e`), T4.2 (`bf81375`) and T4.3 (`39c7688`) carry their journal commits. T3.1 to T3.9 keep theirs.
- **Phase 5:** no task has started.
- **Phase 4:** T4.4, T4.5 and T4.6 are pending and unchanged.
- **The execution:** no worker runs. The next execution keeps the modes: phase approval and sequential scheduling.

## Review and verification impact

None. The track isn't in review, and every barrier is unchanged.

## Cascading dependency impact

- **No Cadre track depends on `sync-service`.**
- **`workspace-rename`:** none to its plan. Its schema 8 and migration on arrival land first, and phase 5 builds on them. It no longer needs to take a later schema number.

## Approval

Pending. The owner answered on 2026-12-04. The orchestrator approves this revision's exact proposal under the owner's standing rules.
