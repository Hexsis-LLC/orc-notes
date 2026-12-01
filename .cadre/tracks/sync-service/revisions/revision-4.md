# Revision 4: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: 52ca90bd28bf0494176e0cbc35ff6b5ee627ef25
- Previous track revision: 3
- New track revision: 4
- Previous spec revision: 3
- New spec revision: 3
- Previous plan revision: 3
- New plan revision: 4
- Revision commit: pending

## Requested change

The fix round of PR #77 (phase 2) found three Medium issues that none of phase 2's code can reach, since nothing is sent until phase 3. The owner chose "Merge now, fix first in phase 3" (2026-12-02): merge #77 with its Lows fixed, and make the three Mediums phase 3's first tasks, recorded in the plan and as issues.

- [#82](https://github.com/Hexsis-LLC/orc-notes/issues/82): a workspace created after connecting gets no instruction floor.
- [#83](https://github.com/Hexsis-LLC/orc-notes/issues/83): a removed machine that disconnects keeps writing in a slot it no longer has. The orchestrator ruled, under decision 12 of "Build sync to the approved plan": disconnecting a removed connection means leaving, not a pause, and re-adding it is a fresh first connect, with a full snapshot and a new identity.
- [#84](https://github.com/Hexsis-LLC/orc-notes/issues/84): leaving a service for another and coming back loses writes and leaves a sequence gap.

## Proposed artifact changes

- `plan.md`: plan revision 4. Phase 3 gains T3.1, T3.2, and T3.3, one per issue, each in a new commit group (`instruction-floor`, `removed-leaves`, `service-return`). Phase 3's other tasks move after them, from T3.1 to T3.6 into T3.4 to T3.9, with their dependency references renumbered; T3.4, the service's operations, now depends on the three. One revision line under Approval.
- `plan.md`: the completed tasks carry the commits the execution journal records: T1.8 and phase 1's completion at `de70ef7`, T2.1 `43a3bdb`, T2.2 `f41577a`, T2.3 `9453fca`, and T2.4 and T2.5 `65cb15d`, written as the journal records them. Phase 1's completion is marked; phase 2's waits for T2.6.
- `learning.md`: the Pattern Seed's memory block and revision lines move to plan revision 4. The patterns, their hashes, and their applicability are unchanged.
- `dependency-context.json`: plan revision 4; no dependencies.
- `state.json`: track revision 4.
- `spec.md`: unchanged. The three tasks deliver FR-012, FR-014, and FR-015 as written.

## Affected work and provenance

- No completed task changes text. T1.1 to T1.8 and T2.1 to T2.5 keep their IDs, titles, dependencies, and commit groups, with their journal commits.
- T2.6, phase 2's manual verification, is still pending, for the owner's two-machine check, and phase 2 isn't complete. No phase 3 task has started.
- The running execution, `2026-11-30T19-55-25-272Z`, is superseded at this quiescent boundary: no worker runs, and T2.6 is pending. The next execution starts from T2.6 with the same modes.

## Review and verification impact

None. The track isn't in review. Phase 3's manual verification, now T3.9, covers the three new tasks with the rest of the phase; the phase barriers and the track-level barrier are unchanged.

## Cascading dependency impact

None. No track depends on `sync-service`, and it declares no dependencies.

## Approval

Pending. The owner chose "Merge now, fix first in phase 3" on 2026-12-02; the orchestrator approves this revision's exact proposal.
