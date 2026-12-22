# Revision 25: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: e5d48a9d6afb9710e516b57ef34478be0b0dacaa
- Previous track revision: 24
- New track revision: 25
- Previous spec revision: 21
- New spec revision: 22
- Previous plan revision: 24
- New plan revision: 25
- Revision commit: pending

## Requested change

The orchestrator relayed the owner's decision of 2026-12-21, after round 15 of [PR #268](https://github.com/Hexsis-LLC/orc-notes/pull/268)'s review. Asked whether, on a first move to another service, a machine's writes made on the old service after the owning machine left should become a sync conflict or stay backup-only, the owner chose "Conflict, like a return (Recommended)": "The writes the snapshot lacks become a WORKSPACE_SHARED_FIRST conflict on every machine; the agent redoes or drops them. Same rule as a return, nothing disappears silently. FR-041 and AC-036 change through Cadre. The machine settles before its next move (Settle first)."

FR-041 said of a replacing snapshot on another service that "None of it is kept as a sync conflict", and AC-036 that the linking machine "sends none", so on a first move what the owning machine's snapshot lacked of a waiting machine's writes was kept by the replacement's backup alone. Round 14 of #268's review, H-B, had already kept it as a later share on a return; round 15's M1 narrowed that to returns to keep to FR-041's wording, and the owner's decision reverses that narrowing. No requirement is dropped, deferred or narrowed.

## Proposed artifact changes

- `spec.md`: spec revision 22.
  - FR-041's **Another service** bullet: a machine that links a workspace another machine first shared sends no snapshot of it, "but for a later share of what that snapshot lacks (below)"; what the owning machine hadn't received from the old service stays there, "and a machine that holds it keeps it as a sync conflict (below)"; and the sentence "None of it is kept as a sync conflict: since nothing waited unsent, each is a write the old service numbered that the snapshot's machine hadn't received, and no sync conflict holds a session over it." becomes: what this machine holds beyond the snapshot, written on the old service after the snapshot's machine last fetched there, is kept as a sync conflict too, on a first move as on a return; this machine records its own share then, so it's a `WORKSPACE_SHARED_FIRST` conflict at its place in the order, which every machine holding the workspace lists, a copy included, and this machine's agent settles with `--redo` or `--drop`; until it does, this machine's next connect to another service is refused with `SYNC_CONFLICT_PENDING`.
  - AC-036: "the linking machine sends none" becomes "the linking machine sends no snapshot of it", and a sentence after the replacement's counts: on a first move as on a return, what a linking machine that waited held beyond the snapshot, such as a line it logged on the old service after the owning machine moved, is a `WORKSPACE_SHARED_FIRST` conflict every machine lists, a copy included, holding that line; after `--redo` every machine holds it, after `--drop` none does, every database alike either way; until it settles its next connect to another service is refused with `SYNC_CONFLICT_PENDING`, and once it has, the connect goes ahead.
  - A revision line for revision 22, quoting the decision.
- `plan.md`: plan revision 25 against spec revision 22, with a revision line. Every task's text, dependencies, commit groups and commits are unchanged; T6.18, which #268 delivers, builds the change.
- `learning.md`: the Pattern Seed moves to spec revision 22 and plan revision 25, with a reassessment line. The patterns and their hashes are unchanged.
- `dependency-context.json`: spec revision 22, plan revision 25.
- `state.json`: track revision 25.
- `executions/execution-2026-12-17T01-15-20-650Z.json`: superseded by this revision.

## Affected work and provenance

- **Completed tasks:** T6.1 to T6.13 and T6.17 keep their text, dependencies, commit groups and commits.
- **Pending tasks:** T6.14 to T6.16, T6.18 and T6.19 keep their numbers, text, dependencies and commit groups. T6.18 is delivered by #268, not yet complete in Cadre; its branch builds the change, with tests that the first move raises the conflict on every machine, the box linking and as a copy, that `--redo` keeps the line and `--drop` lets it go by value, and that the next connect is refused with `SYNC_CONFLICT_PENDING` until it settles.
- **"Settle first" stays whole:** the conflict is one more that a machine settles before its next move.
- **Execution:** `2026-12-17T01-15-20-650Z` is superseded at a quiescent boundary: no task is running. The next execution keeps its modes, phase approval and sequential scheduling, and goes on with T6.18.

## Review and verification impact

None to readiness, since the track isn't in review. Phase 6's manual verification, T6.19, and phase 8's track check verify FR-041 and AC-036 as revised.

## Cascading dependency impact

None in Cadre: no track depends on `sync-service`, and it declares no dependencies.

## Approval

Pending. The orchestrator approves this revision's exact proposal under the owner's standing rules.
