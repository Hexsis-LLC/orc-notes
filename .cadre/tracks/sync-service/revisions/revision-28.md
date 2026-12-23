# Revision 28: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: 22838af2b3ba1a4f7e67d6290f986ed93366f971
- Previous track revision: 27
- New track revision: 28
- Previous spec revision: 24
- New spec revision: 25
- Previous plan revision: 27
- New plan revision: 28
- Revision commit: pending

## Requested change

The round-1 review of [PR #312](https://github.com/Hexsis-LLC/orc-notes/pull/312#pullrequestreview-6471189920), which records revision 27, found four Medium and three Low faults in the spec and plan. The orchestrator decided each one. How workspace instructions, the idle-after rule, and workspace friction policies behave in a group is the orchestrator's engineering choice, not the owner's decision: the plan the owner approved doesn't cover them, and still only the name and thresholds can clash.

## Proposed artifact changes

- `spec.md`: spec revision 25.
  - **M1**, FR-054: `workspace rename`, and `workspace delete` from the CLI or Settings, are refused on a workspace in a group and say to unlink first, until phase 9 and phase 11 build each for a group.
  - **M2**, FR-053: a workspace instruction applies to every member's sessions, is read from its writer's copy, and changes only on the machine that made it. FR-054 and FR-059: the idle-after rule and workspace friction policies are copied at linking and are each part's own, with a notice and a command to adopt another machine's change; an adopted policy carries the owner's words. They leave "Not settled".
  - **M3**, FR-055: a removed machine's writes are refused with `SYNC_MACHINE_REMOVED` until it disconnects or connects again.
  - **M4**, FR-056: every entry of every part shows, one in a workflow or status this machine's part lacks included.
  - **L1**: rename moves from FR-061 to FR-058, a write to the member's own part. The service changes only for a delete.
  - **L2**, FR-058: a clash over the owner's words stays in Waiting on you, with the command that answers it, until someone sets the value again having seen both. A clash over the name is told to sessions only.
  - AC-047, AC-049, AC-050, AC-052, AC-053, and AC-055 follow.
- `plan.md`: plan revision 28 against spec revision 25.
  - T7.2 builds the two refusals and copies all the settings. T7.3 tests that their advice works, and the two merge together. T9.2 delivers rename and its former names. T11.1 to T11.3 cover only delete, and T11.2's commit group is `shared-delete`.
  - T7.5 is new: workspace instructions across a group, in a new commit group, `group-instructions`, depending on T7.3. Phase 7's manual verification becomes T7.6.
  - T7.4, T8.1, T8.2, and T9.3 follow M3, M4, and M2.
  - **L3**, phase 6's outcome: a Cadre refresh right after T6.15 merges takes Sync conflict out of `.cadre/product.md`.
- `learning.md`: the Pattern Seed moves to spec revision 25 and plan revision 28, with a reassessment line. The patterns and their hashes are unchanged.
- `dependency-context.json`: spec revision 25, plan revision 28.
- `state.json`: track revision 28.

## Affected work and provenance

- **Completed tasks:** T6.1 to T6.13 and T6.17 to T6.19 keep their text, dependencies, commit groups, and commits.
- **Pending tasks:** none has started. Only phase 7's manual verification is renumbered.
- **Execution:** none is running. `2026-12-22T10-20-41-577Z` was superseded by revision 27 and stays so. The next execution goes on with T6.14, once step 0 and the fix for [#287](https://github.com/Hexsis-LLC/orc-notes/issues/287) have merged.

## Review and verification impact

None to readiness, since the track isn't in review. The changed criteria are checked by the manual verification of phases 7, 8, 9, and 11.

## Cascading dependency impact

None in Cadre: no track declares `sync-service` as a dependency. The orchestrator settled that `harness-agent-skills` waits for step 0 and this track's phase 6, which is recorded separately.

## Approval

Pending. The orchestrator approves this revision's exact proposal under the owner's standing rules.
