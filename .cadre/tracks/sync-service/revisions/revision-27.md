# Revision 27: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: ef3be9df10684562d4dcfd21e0ffbdd1c9367eb1
- Previous track revision: 26
- New track revision: 27
- Previous spec revision: 23
- New spec revision: 24
- Previous plan revision: 26
- New plan revision: 27
- Revision commit: pending

## Requested change

The owner asked whether shared workspaces, on `main` and in no release, were being patched rather than fixed: "Are you monkey patching a feature in??? Bro rebuild it if the implementation is flawed!" They then approved version 1 of [the rebuild plan](https://glasspage.ai/p/0qy0xd2m7n52zs1rfk2j) with "approve" and no comment ([decision](../../../../docs/product-decisions.md#rebuild-shared-workspaces-from-parts-each-written-by-one-machine), [ADR 0031](../../../../docs/adr/0031-shared-workspaces-from-parts.md)). A shared workspace becomes a group of parts, each written by one machine and joined when read.

The orchestrator asked for the track to drop what was left of the first build, to plan the rebuild as phases that each leave `main` releasable, and to stop requiring what step 0 switches off, so that step 0's Quick change can start once this merges.

## Proposed artifact changes

- `spec.md`: spec revision 24.
  - The first build's requirements are withdrawn or deferred, in one table that names what replaces each, or nothing: FR-019, FR-020, FR-023, FR-039 to FR-042, FR-044 to FR-051, and parts of FR-012, FR-014, FR-021, and FR-043. `--abandon-unsent` goes with FR-041.
  - "Step 0", a separate Quick change, with its outcome: sharing can't be reached; unlinked copies keep every machine's writes through a change of service and a return; a 0.6.0 machine that can't read something newer stops with the message to update, and catches up once updated. No snapshot is converted back to an older schema.
  - "Not settled": which release carries shared workspaces, which stays with the owner; workspace instructions, workspace friction policies, and the idle-after rule in a group; and what ADR 0031 leaves to the builders.
  - FR-052 to FR-063 and AC-046 to AC-057 are new. AC-017, AC-019, AC-034 to AC-037, and AC-039 to AC-045 go. AC-018, AC-020, AC-038, NFR-004, NFR-005, NFR-011, the design summary, the rules, the phases table, the risks, and the dependent-track notes follow.
  - FR-037, FR-038, FR-022, and what isn't sharing in FR-021 and FR-043 stay.
- `plan.md`: plan revision 27 against spec revision 24.
  - T6.19 is checked, with its commit from execution `2026-12-22T10-20-41-577Z`, `c3fe196bcf31e7a63c36903385f2b1086bb8624e`. Its text is unchanged.
  - The old T6.14 to T6.16, T7.1 to T7.8, and T8.1 are dropped, since the rebuild replaces what they build on.
  - T6.14 to T6.16 now move the tests that only happen to link a workspace, delete the first build, and drop its four tables. They start once step 0 and the fix for [#287](https://github.com/Hexsis-LLC/orc-notes/issues/287), both Quick changes in progress, have merged.
  - Phases 7 to 13 are new: groups; one list from every part; links, the name and thresholds, and adopting workflows; takeover; rename and delete from any member; a generated test of the whole feature; and the track-level check.
- `learning.md`: the Pattern Seed moves to spec revision 24 and plan revision 27, with a reassessment line. The patterns and their hashes are unchanged.
- `dependency-context.json`: spec revision 24, plan revision 27.
- `state.json`: track revision 27.
- `executions/execution-2026-12-22T10-20-41-577Z.json`: superseded by this revision.

## Affected work and provenance

- **Completed tasks:** T6.1 to T6.13 and T6.17 to T6.19 keep their text, dependencies, commit groups, and commits. Their code stays on `main`, switched off by step 0, until T6.15 deletes it. No revert is needed.
- **Pending tasks:** T6.14 to T6.16 are reused for new work, in new commit groups, since completed tasks after them can't be renumbered. T6.20 stays the phase's manual verification.
- **Unmerged work on the dropped tasks:** pull requests [#302](https://github.com/Hexsis-LLC/orc-notes/pull/302), [#308](https://github.com/Hexsis-LLC/orc-notes/pull/308), and [#310](https://github.com/Hexsis-LLC/orc-notes/pull/310) were closed unmerged. Their branches are left alone.
- **Execution:** `2026-12-22T10-20-41-577Z` is superseded at a quiescent boundary: T6.19 is complete and no task is running. The next execution keeps its modes, phase approval and sequential scheduling, and goes on with T6.14.

## Review and verification impact

None to readiness, since the track isn't in review. Each phase's manual verification checks its own criteria, and phase 13 checks the track.

## Cascading dependency impact

No track declares `sync-service` as a dependency. Three mention it in words, and none is changed here:

- `harness-agent-skills` (planned): starts once this track's phases 6 and 7 have merged, which now hold other work. The orchestrator settles which phases it waits for.
- `workspace-locations` (in progress): its impact note expects this track to fold copies into the main database. No fold happens. Text only.
- `workspace-rename` and `workspace-delete` (completed): phase 11 widens who may rename and delete a shared workspace.

## Approval

Pending. The orchestrator approves this revision's exact proposal under the owner's standing rules.
