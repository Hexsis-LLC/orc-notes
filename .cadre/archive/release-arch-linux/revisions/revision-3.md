# Revision 3: release-arch-linux

- Source status: in_progress
- Target status: in_progress
- Base commit: 8bc40d657faeba553c0bab757b9b465211eb1553
- Previous track revision: 2
- New track revision: 3
- Previous spec revision: 2
- New spec revision: 3
- Previous plan revision: 2
- New plan revision: 3
- Revision commit: pending

## Requested change

The orchestrator's ruling of 2026-11-30, approved under the owner's standing rule 4 (a simple change that follows existing decisions): drop `libayatana-appindicator` from FR-012's reviewed extra dependencies. Since Tauri 2.13 the tray speaks StatusNotifierItem itself, through the `linux-ksni` feature (`24a59e3`), and loads no tray library.

## Proposed artifact changes

- `spec.md`: Revision 3.
  - FR-012's reviewed extras are `xdg-utils` and `hicolor-icon-theme`.
  - The Risks note's sentence on Tauri's tray loading `libayatana-appindicator` at runtime is removed.
  - One revision line under Approval.
- `plan.md`: spec and plan revision 3. Pending task T5.2's reviewed extras are `xdg-utils` and `hicolor-icon-theme`. One revision line under Approval. Phase 4's completed tasks carry their commit markers, and the phase its completion commit, copied from the execution journal.
- `learning.md`: the Pattern Seed's memory block and revision lines move to revision 3. The patterns are unchanged, and so is the phase history.
- `dependency-context.json`: spec and plan revision 3.
- `state.json`: track revision 3.

## Affected work and provenance

- No completed task changes. Phases 1 to 4 keep their tasks, titles, dependencies, commit groups, and commits.
- T5.2 is pending, so no work is invalidated.
- The execution `2026-11-30T12-59-10-940Z` is superseded at a quiescent boundary: phases 1 to 4 are complete, and nothing is running.

## Review and verification impact

None. The track isn't in review, and the manual-verification barriers are unchanged.

## Cascading dependency impact

None. No track depends on `release-arch-linux`, and it declares no dependencies.

## Approval

Approved by the orchestrator on 2026-11-30 under the owner's standing rule 4, relayed in this thread.
