# Revision 10: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: c1178a60305a5d2e3fe9bb823aac1c00e8bab406
- Previous track revision: 9
- New track revision: 10
- Previous spec revision: 7
- New spec revision: 8
- Previous plan revision: 9
- New plan revision: 10
- Revision commit: pending

## Requested change

The orchestrator asked for a revise of phases 6 and 7 under the owner's six decisions of 2026-12-12, relayed by the orchestrator:

1. Sharing is per checkout: a checkout joins another machine's workspace with `orcnotes workspace link`, fixing [#193](https://github.com/Hexsis-LLC/orc-notes/issues/193); unlinked workspaces stay as in 0.6.0.
2. Build merging now: two existing workspaces for one repository, one made on each machine, can merge, designed with care.
3. Any linked machine can rename a shared workspace (agents) and delete it (a person only); a delete erases it everywhere.
4. Agents settle ordinary sync conflicts; only a conflict over the owner's words needs them, and only those reach Waiting on you.
5. Measure first: done (T3.10, 2026-12-12).
6. Phases 6 and 7 ship together as 0.7.0; the service and both machines upgrade together, and copies fold into one database where linked.

The orchestrator then relayed the owner's answers of 2026-12-12 to the revision's questions, and decided two more under the owner's standing rules: merging is the agents', with the owner's words ("Agents, with your words."); a backup on every machine, with no unmerge, is enough ("Backups are enough."); unlinking is built now ("Build unlink now."), designed in the spec; `workspace link` requires `--reason` (the orchestrator); and `--abandon-unsent` is a person's, at a terminal, refused to an agent with `HUMAN_ONLY` (the orchestrator).

And to fix [#202](https://github.com/Hexsis-LLC/orc-notes/issues/202): keep a command's whole network budget under 1.5 seconds. The coordination with `session-overview-harness` (`harness.add`, registered harnesses, `HARNESS_REQUIRED`, schema 10) and `wake-triggers-deadlines` (a planned schema step) is part of the request.

## Proposed artifact changes

- `spec.md`: spec revision 8.
  - A new section before phase 6 quotes the six decisions and the measurements.
  - Phase 6 is rewritten: FR-019 to FR-022 for linked workspaces, and FR-037 to FR-043 new (the decisions and ADRs, one network budget, `workspace link`, routing, fresh connects, the app, and the schema step).
  - Phase 7 is rewritten: FR-023 kept, FR-044 to FR-049 new (conflicts over the owner's words, rename and delete from any linked machine, merging, its schema and service changes, the app), FR-050 for 0.7.0, and FR-051, unlinking a checkout into a fork.
  - NFR-004 cites the measurements and counts every network step; NFR-011 is new (0.6.0 compatibility).
  - AC-017 to AC-020 are rewritten, AC-020 run headless by the agents; AC-032 to AC-044 are new, AC-044 for unlinking.
  - The phases table, the out-of-scope line, the risks, the dependent-track impact, and one Approval line.
- `plan.md`: plan revision 10 against spec revision 8.
  - T3.10, T4.6, and T5.5 and phases 3, 4, and 5 carry `d4884de93051ba03c54c2e8b5069f0257b93ee2d` from the execution journal, as PR #203 recorded them.
  - Phase 6 becomes T6.1 to T6.10, phase 7 T7.1 to T7.8, with T7.5 for unlinking, and phase 8 the agents' headless track check. Every phase 6 and 7 task is new or rewritten, under new commit groups (`unlink` among them) except `workflow-ops`, `settings-ops`, `walkthroughs`, `replay`, `history`, `conflicts`, `sessions`, and `interleavings`, which no task had started.
  - The intro says phases 6 and 7 ship together as 0.7.0, one pull request per commit group.
- `learning.md`: the Pattern Seed moves to spec revision 8 and plan revision 10, with a reassessment line.
- `dependency-context.json`: spec revision 8 and plan revision 10.
- `state.json`: track revision 10.
- **The execution:** execution `2026-12-07T18-21-03-666Z` is superseded, its node evidence unchanged.

## Affected work and provenance

- **Completed tasks:** none changes. Phases 1 to 5 keep their text, dependencies, commit groups, and commits; T3.10, T4.6, and T5.5 carry their journal commit.
- **Pending:** phases 6, 7, and 8 had no started task, so they're replaced without any disposition.
- **The next execution** keeps the modes: phase approval and sequential scheduling.

## Review and verification impact

None to readiness: the track isn't in review. Phase 6 gains T6.10, phase 7 T7.8, and phase 8 T8.1, each run headless by the agents under the owner's decision of 2026-12-11.

## Cascading dependency impact

None in Cadre: no track depends on `sync-service`, and it declares no dependencies. `session-overview-harness` and `wake-triggers-deadlines` each plan a schema step; whichever lands second renumbers (spec FR-043, FR-048). `session-overview-harness`'s harness registry works on a shared workspace as the spec's dependent-track impact says; its plan doesn't change.

## Approval

Pending. The orchestrator approves this revision's exact proposal under the owner's standing rules.
