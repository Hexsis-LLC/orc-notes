# Revision 2: session-overview-harness

- Source status: in_progress
- Target status: in_progress
- Base commit: c3c92ae9075357660cd1b59d07a1a55574ae3243
- Previous track revision: 1
- New track revision: 2
- Previous spec revision: 1
- New spec revision: 2
- Previous plan revision: 1
- New plan revision: 2
- Revision commit: pending

## Requested change

The owner approved the Overview prototype's Pane v3 on 2026-12-13 as shown: Overview first, then List, Map, Kanban, Activity, Instructions and Log. The orchestrator asked, in its thread on 2026-12-13, for FR-016's wording to say Overview comes first, before List, and for the register's matching entry to be fixed in the same revise.

## Proposed artifact changes

- `spec.md`: revision 2. The scope's Overview bullet and the owner's decision 2 say Overview comes first in the workspace's tab row whenever a session is chosen, recording that it first said beside the Log tab. FR-016 names the tab order (Overview, List, Map, Kanban, Activity, Instructions, Log), the header's 800 px and 600 px folds, and the View menu in the same order.
- `plan.md`: spec and plan revision 2. No task is added, removed or renamed. Completed tasks T1.1 to T3.6 gain their verified commit markers from the execution journal, and phases 1 to 3 their completion commits.
- `learning.md`: the memory block and Pattern Seed name revision 2; phase 3's note on FR-016 says this revision brings it into line. Pattern hashes are unchanged.
- `dependency-context.json`: spec and plan revision 2; no dependency.
- `state.json`: track revision 2.
- Outside Cadre, committed with this revision: `docs/product-decisions.md`'s entry "Show each session's overview in the app, and let agents register harnesses" gets decision 2 in its current form and a "Changed on 2026-12-13" note.

## Affected work and provenance

Phases 1 to 3 are complete, and the built app already shows Overview first (commit ecd6afcf4dd174d189d98ab7133a61c662faf1ae, checked by WorkspaceHeader.test.ts and the layout tests), so no completed work is invalidated and nothing is reverted. Phases 4 and 5 are pending and unchanged. The execution 2026-12-12T10-41-26-835Z is at a quiescent boundary (P3 complete, P4 not started); a new execution starts for the revised graph with the same modes.

## Review and verification impact

No review cycle has run; review readiness is unaffected. No manual verification changes: T3.6 already checked the tab order headless.

## Cascading dependency impact

None. The track has no dependencies, and no track depends on it.

## Approval

Pending: the orchestrator approves the exact digest under the owner's standing rules.
