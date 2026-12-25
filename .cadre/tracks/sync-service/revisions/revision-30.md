# Revision 30: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: cfa492642ef9eee470ade61535d0fe67c0a2a628
- Previous track revision: 29
- New track revision: 30
- Previous spec revision: 26
- New spec revision: 27
- Previous plan revision: 29
- New plan revision: 30
- Revision commit: pending

## Requested change

The owner said on 2026-12-25: "What I want you to do is get out project linking as soon as possible. All the different bugs and shit that you are finding are not relevant for what it needs to do. These are edge cases. You have probably solved the 99th percentile of issues, and don't get held up on the 1% of rare cases where things might break. We can fix that when we need to. Get it out as soon as possible. I want it yesterday."

And, the same day: "there are duplicate projects right now in my sync service across my machines, so ensure that there's a way for an agent to consolidate things. I don't want the platform itself to do it. [...] essentially we tell Orc Notes, 'Hey, these two projects are getting merged.' Then the agent consolidates any duplicate tasks, timelines, connections, whatever it is, or relationships between the two projects, fixes all of those things, and it's just synced between machines."

So linking ships first in a smaller form, in 0.8.0 ([decision](../../../../docs/product-decisions.md#ship-linking-first-in-a-smaller-form-in-080)).

## Proposed artifact changes

- `spec.md`: spec revision 27 adds FR-064, FR-065, AC-058, and AC-059 as phase 7, answers which release carries shared workspaces, and renumbers the old phases 7 to 12 as 8 to 13.
- `plan.md`: plan revision 30 adds phase 7, T7.1 to T7.6, depending on P5. The old phases 7 to 13 are 8 to 14. T8.1 to T8.3, T9.1, and T9.2 keep only what phase 7 leaves.
- `learning.md`, `dependency-context.json`, `state.json`: the new revisions. The patterns and their hashes are unchanged.

## Affected work and provenance

- **Completed tasks** keep their text, dependencies, commit groups, and commits.
- **Pending tasks:** none has started. T6.14 to T6.16 keep their numbers and are no longer a prerequisite of linking. Phase 8 waits for them and for phase 7.
- **T7.1:** its first commit, the read interface, is on the branch before this revision, as the orchestrator asked, so the app's builder can start.
- **Execution:** none is running.

## Review and verification impact

None to readiness, since the track isn't in review. AC-058 and AC-059 are checked by T7.6.

## Cascading dependency impact

None: no track declares `sync-service` as a dependency.

## Approval

Pending. The orchestrator approves this revision's exact proposal under the owner's standing rules.
