# Revision 20: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: de5e5db8c623df13e188d3654b83328fb6ee7ce5
- Previous track revision: 19
- New track revision: 20
- Previous spec revision: 17
- New spec revision: 18
- Previous plan revision: 19
- New plan revision: 20
- Revision commit: pending

## Requested change

Building T6.7 found [#227](https://github.com/Hexsis-LLC/orc-notes/issues/227). In a linked workspace, a replay can make fewer rows than its operation recorded. When that happens, the replay is recorded as a sync conflict, but the rows it made stay applied. The check that a replay used every global ID and number it recorded runs only after the command's write has committed its transaction, or released its catch-up savepoint. A replay that makes more rows fails inside the write and rolls back, but one that makes fewer can't. So `sync settle --redo` would apply the change a second time, and `--drop` wouldn't take it back. The orchestrator asked on 2026-12-14 for this to be fixed in phase 6, after T6.7 and before 0.7.0.

## Proposed artifact changes

- `spec.md`: spec revision 18, with one Approval line.
  - FR-020 says a replay that doesn't do what its operation recorded, making more rows or fewer, changes nothing. It's recorded as a sync conflict over a change that wasn't applied, so `sync settle --redo` applies it once and `--drop` leaves nothing of it.
  - AC-017 checks that a replay making fewer rows than recorded leaves none of them, records its conflict, and that `--redo` then applies it exactly once.
- `plan.md`: plan revision 20 against spec revision 18, with one Approval line.
  - T6.7 is checked, with its commit `d85dfe3d5f1d951a1ae8cf432a4adeb2cfbc0900` from execution `2026-12-14T00-06-17-690Z`.
  - Phase 6 gains T6.8 (#227), in a new commit group, `replay-divergence`, depending on T6.4, T6.6 and T6.7.
  - T6.8 covers both cases: applying another machine's operation, and applying an own operation again after a rewind. It covers this machine's database and a copy, and leaves nothing of the replay in the undo log.
  - Its failing test uses `log`, a kind other than friction. Every replay that does what it recorded, and every refusal, already-so and moot verdict, applies as before. It amends ADR 0028.
  - The pending tasks after it become T6.9 to T6.12, with their dependencies renumbered to match, and the manual verification becomes T6.13.
- `learning.md`: the Pattern Seed moves to spec revision 18 and plan revision 20, with a reassessment line for `core-invariant-guards` and `scope-guards-to-the-change`. The patterns and their hashes are unchanged.
- `dependency-context.json`: spec revision 18 and plan revision 20.
- `state.json`: track revision 20.
- `executions/execution-2026-12-14T00-06-17-690Z.json`: the execution that completed T6.7, superseded by this revision at a quiescent boundary. T6.7 is completed and no task is running.

## Affected work and provenance

- **Completed tasks:** T6.1 to T6.7 keep their text, dependencies, commit groups and commits. T6.7's commit comes from the execution journal, and #226 delivers it.
- **Pending tasks:** T6.8 is new. The old T6.8 to T6.12 become T6.9 to T6.13, with no other change. T6.11 now depends on T6.5 and T6.9, and T6.12 on T6.4 and T6.9, which are the same tasks as before under their new numbers.
- **Execution:** `2026-12-14T00-06-17-690Z` is superseded. The next execution keeps its modes, phase approval and sequential scheduling, and starts with T6.8. T6.8's branch holds #226, merged to `main` as `2437687b`, and its pull request targets `main`.

## Review and verification impact

None to readiness, since the track isn't in review. Phase 6's manual verification, now T6.13, also waits for T6.8.

## Cascading dependency impact

None in Cadre: no track depends on `sync-service`, and it declares no dependencies.

## Approval

Pending. The orchestrator approves this revision's exact proposal under the owner's standing rules.
