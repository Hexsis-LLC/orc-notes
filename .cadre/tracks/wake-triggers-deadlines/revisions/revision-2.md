# Revision 2: wake-triggers-deadlines

- Source status: planned
- Target status: planned
- Base commit: d3789b401a7d7611fb86f87df00a5806bca620e3
- Previous track revision: 1
- New track revision: 2
- Previous spec revision: 1
- New spec revision: 2
- Previous plan revision: 1
- New plan revision: 2
- Revision commit: pending

## Requested change

The owner paused the track on 2026-12-10 and resumed it on 2026-12-13. On resuming, the orchestrator asked, in its thread, to bring the spec and plan into line with `main` as it is now, after sync phases 1 to 5, registered harnesses and required `--harness` (#205, schema 10), and with sync phase 6 (#206, schemas 11 and 12, ADRs 0027 and 0028) about to land. Each phase is to ship as its own pull request against `main`, and the phase that adds a migration takes the next free schema number when it starts.

## Proposed artifact changes

- `spec.md`: revision 2.
  - FR-030 takes the next free schema number when its phase starts, expected 13, rather than 10 on top of #142's 9, and adds the outcomes `on-track` and `still-needed` to the step.
  - FR-031 is new: the step only adds columns to tables that already sync; the wake trigger is a foreign key to `entries`, so snapshots, copies, and the undo log carry it by global ID; tables rebuilt to widen a CHECK keep every trigger and index, sync phase 6's received-time triggers included; any new table is classified as global-ID or local.
  - FR-032 (was FR-031) takes each kind's next body version, noting sync phase 7 may move `workspace.set` first.
  - FR-033 (was FR-032) brings a snapshot from the schema before, and an unreadable body stops that workspace's sync, as ADR 0028 now says.
  - FR-034 is new: replay under ADR 0028. Holds stay facts; replay rechecks only that the trigger resolves, the link's rules, and that a deadline change finds the entry unfinished. A failure is a sync conflict. `WAKE_ON_FINISHED`, `REASON_REQUIRED`, `NO_CHANGE`, and the future-time checks are the writer's alone.
  - FR-020 and FR-029 cover linked workspaces. FR-022 computes waited-since from times written, so every machine agrees. FR-027 shows times in the local time zone.
  - NFR-008 is new: agents run every check headless, under "Let agents run every check headless, never the owner".
  - AC-011, AC-012, and AC-014 follow these changes, and AC-016 is new.
  - The dependency gate moves from #142 to #206 and applies only from the schema phase. The dependent-track impact names sync phases 6 and 7 (schema number, `workspace.set`'s version, `--redo` flags) and `session-overview-harness`.
  - A Revisions section is added.
- `plan.md`: spec and plan revision 2. The phases are reordered so phase 1 needs no schema step: phase 1 is the decisions, the glossary, and `orcnotes waiting`'s Waiting on you section with the skill's rule. Phase 2 is the gate on #206, the ADR, the schema step, and wake triggers. Phase 3 is deadlines. Phase 4 adds the view's Parked and Deadlines sections and the docs. Phase 5 is the app. Phase 6 is the track check. There is one pull request per phase. Agents run every User Manual Verification headless. The sync tasks test a linked workspace and conflicts.
- `learning.md`: the memory block and Pattern Seed name revision 2. Pattern hashes are unchanged.
- `dependency-context.json`: spec and plan revision 2. There are no dependencies.
- `state.json`: track revision 2.

## Affected work and provenance

Nothing has been built. The track is `planned`, with no execution and no completed task, so no work is invalidated or reverted. Every task ID is pending and may be renumbered.

## Review and verification impact

No review cycle has run. Every User Manual Verification task, each phase's and the track's, is now run by agents headless, per the owner's decision of 2026-12-11.

## Cascading dependency impact

No track depends on this one. Related tracks without Cadre dependencies:

- `sync-service`: plan change for neither. Phase 6 (#206) must merge before this track's phase 2. Phase 7 and this track race for a schema number and for `workspace.set`'s body version, and whichever starts later takes the next. Phase 7's `--redo` flags must cover the new flags, and whichever lands later adds them.
- `retro-findings`: none. It is extended, not changed.
- `workspace-delete`, `session-overview-harness`: none.

## Approval

Pending: the orchestrator approves the exact digest under the owner's standing rules.
