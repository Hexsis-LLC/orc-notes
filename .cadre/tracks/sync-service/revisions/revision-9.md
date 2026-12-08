# Revision 9: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: 0dc236f71cc377b8a3d27d6c77ff6a11fc2433a4
- Previous track revision: 8
- New track revision: 9
- Previous spec revision: 6
- New spec revision: 7
- Previous plan revision: 8
- New plan revision: 9
- Revision commit: pending

## Requested change

The orchestrator asked for one revise that brings the spec into line with what phases 4 and 5 built and decided:

1. **FR-030:** the Other machines page keeps a read-only summary of each machine's instructions and friction policies, as the orchestrator decided for N3 in review round 2 of the phase 4 pull requests, rather than moving them all to the Instructions screen. From phase 5, the Instructions screen shows the instructions this machine keeps.
2. **FR-033:** a machine instruction is stored as `global` with its `scope_machine`, and one for one harness on one machine as `harness` with it, while the model, the CLI, the app, and the operation bodies say `machine`. The orchestrator approved this encoding on 2026-12-04.
3. **L4, review round 1 of PR #142:** once the sync service no longer lists the machine that owns instructions kept here, they stop applying and stop being pending, `orcnotes instructions` shows them as removed and not applied, and `sync status` names them; if the machine is added again and shares, they apply again. The orchestrator decided this where the spec was silent.

## Proposed artifact changes

- `spec.md`: spec revision 7.
  - FR-030's Reading and Instructions bullets.
  - FR-033's Columns bullet.
  - FR-034 gains "A machine no longer listed", and AC-029 gains its test.
  - One Approval line.
- `plan.md`: plan revision 9 against spec revision 7.
  - T5.1 to T5.4 carry their commits from the execution journal.
  - One Approval line.
  - No task is added, removed, or changed; the graph is unchanged. L4 is built as part of PR #142's round 1 fixes, in T5.3's commit group.
- `learning.md`: the Pattern Seed moves to spec revision 7 and plan revision 9, with a reassessment line; a Phase 5 section records T5.1 to T5.4 and review round 1 of PR #142, including the storage encoding.
- `dependency-context.json`: spec revision 7 and plan revision 9.
- `state.json`: track revision 9.
- **The execution:** execution `2026-12-04T15-52-33-295Z` is superseded, and its node evidence is unchanged.

## Affected work and provenance

- **Completed tasks:** none changes text, dependencies, or commit group. T5.1 (`5b00919`), T5.2 (`79cde3f`), T5.3 (`afed316`), and T5.4 (`0f1b274`) carry their journal commits; T4.1 to T4.5 keep theirs.
- **Pending:** T3.10, T4.6, and T5.5, the owner's checks on 0.5.1, are unchanged.
- **The next execution** keeps the modes: phase approval and sequential scheduling.

## Review and verification impact

None to readiness: the track isn't in review, and every barrier is unchanged. T5.5's manual check covers the L4 behaviour with the rest of phase 5.

## Cascading dependency impact

None. No Cadre track depends on `sync-service`, and it declares no dependencies.

## Approval

Pending. The orchestrator approves this revision's exact proposal under the owner's standing rules.
