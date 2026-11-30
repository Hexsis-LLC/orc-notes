# Revision 5: desktop-app

- Source status: in_progress
- Target status: in_progress
- Base commit: 4748c889d23ae6f95373fd063c3990af81537196
- Previous track revision: 4
- New track revision: 5
- Previous spec revision: 4
- New spec revision: 4
- Previous plan revision: 4
- New plan revision: 5
- Revision commit: pending

## Requested change

The orchestrator asked, under standing rule 2, that the desktop track stop waiting idle on track `strict-cli`. The command contract in `docs/design/desktop-app.md` is fixed, and Phase 4 delivered the typed client and the dev-only fixture backend. So the views in Phases 5 to 8 can be built and tested against them now. Only the order changes, with no change to scope, requirements, or acceptance criteria.

## Proposed artifact changes

- **plan.md (revision 5):**
  - Phases 5, 6, 7, and 8 depend on P4 only, instead of P3 and P4.
  - The plan's introduction says the views build and test against the contract through the typed client and the fixture backend, whose data keeps the contract's shapes exactly, so swapping in the real commands in Phase 3 changes no view code.
  - Each of the four phases' outcome says its manual verification (in `task app:dev` against the read-only database) waits for Phase 3 to be integrated, like T4.8.
  - Phase 4's completed tasks carry their verified commit markers: T4.1 `dc28719`, T4.2 `6c43551`, T4.3 `8a02ff3`, T4.4 `81d4cde`, T4.5 `17e271a`, T4.6 `0401264`, and T4.7 `89d49e3`.
  - No task, task dependency, or commit group changes.
- **spec.md:** unchanged (revision 4).
- **learning.md, dependency-context.json:** plan revision 5; spec revision, patterns, and dependencies unchanged.
- **state.json:** track revision 5; status stays `in_progress`.

## Affected work and provenance

- Execution `2026-11-29T00-16-14-382Z` is at a quiescent boundary: Phase 1 and T4.1 to T4.7 are complete, T4.8 is blocked on Phase 3, and no worker runs.
- Every completed task keeps its commit and evidence, and no work is invalidated or reverted.
- The execution is superseded, and a new one starts with the inherited Autonomous mode and parallel scheduling.

## Review and verification impact

No review cycle exists. Every phase keeps its derived User Manual Verification barrier. The barriers of Phases 5 to 8 still need the real database, so each is recorded as waiting for Phase 3 when its build tasks finish, as T4.8 is. Phase 9 still depends on Phases 5 to 8, and the track-level verification on every phase.

## Cascading dependency impact

No Cadre track depends on `desktop-app`, and it declares none. Track `strict-cli` is unaffected.

## Approval

The orchestrator approves under standing rule 2: the revision changes only the order of approved work and stays within the specification.
