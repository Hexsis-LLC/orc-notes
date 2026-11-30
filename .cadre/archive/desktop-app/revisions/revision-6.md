# Revision 6: desktop-app

- Source status: in_progress
- Target status: in_progress
- Base commit: 4867fb0d80be970bc20324515b9bb36be7900102
- Previous track revision: 5
- New track revision: 6
- Previous spec revision: 4
- New spec revision: 4
- Previous plan revision: 5
- New plan revision: 6
- Revision commit: pending

## Requested change

Revision 5 aimed to let Phases 5 to 8 run while track `strict-cli` is in progress, by making them depend on P4 only. A phase dependency, though, waits for the whole phase, including Phase 4's User Manual Verification (T4.8), which needs Phase 3. So the new execution still held Phases 5 to 8. This revision finishes that reorder, still with no change to scope, requirements, or acceptance criteria.

## Proposed artifact changes

- **plan.md (revision 6):**
  - Phases 5, 6, 7, and 8 declare P1 as their phase dependency. The introduction and each phase's outcome say their code builds on Phase 4's completed build tasks (T4.1 to T4.7), which are already done, and why the dependency is declared on P1.
  - Their manual verification still waits for Phase 3 to be integrated, like T4.8.
  - Phase 9 declares P3 and P4 beside P5 to P8, so it still runs only after the backend and the whole of Phase 4, as it did when P5 to P8 implied them.
  - No task, task dependency, or commit group changes.
- **spec.md:** unchanged (revision 4).
- **learning.md, dependency-context.json:** plan revision 6.
- **state.json:** track revision 6; status stays `in_progress`.

## Affected work and provenance

Execution `2026-11-29T00-58-40-328Z` has just started and no node has run, so the boundary is quiescent. Every completed task keeps its commit and evidence, and nothing is invalidated. The execution is superseded, and a new one starts with the inherited Autonomous mode and parallel scheduling.

## Review and verification impact

No review cycle exists. Barriers are unchanged. Phase 9's explicit P3 and P4 dependencies keep the hardening phase after every earlier phase.

## Cascading dependency impact

No Cadre track depends on `desktop-app`, and it declares none.

## Approval

The orchestrator approved this reorder under standing rule 2. This revision carries out the same approved intent, which revision 5 didn't fully achieve.
