# Revision 29: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: 7ea62586118ed97766c13c1378ecf3c8345540ca
- Previous track revision: 28
- New track revision: 29
- Previous spec revision: 25
- New spec revision: 26
- Previous plan revision: 28
- New plan revision: 29
- Revision commit: pending

## Requested change

The round-2 review of [PR #312](https://github.com/Hexsis-LLC/orc-notes/pull/312#pullrequestreview-6471308519) found two Medium and three Low faults in revision 28 and the register. The orchestrator decided each one.

## Proposed artifact changes

- `spec.md`: spec revision 26.
  - **M1**, FR-053 and AC-047: two members' workspace instructions with the same number both apply, each named with its machine wherever it's listed, held, or acknowledged. ADR 0031 already says short IDs are per machine.
  - **M2**, FR-056 and AC-050: the app shows another member's workspace instructions in a session's Overview and in the Instructions tab.
  - **L2**, FR-058: every name and threshold change records its counter and the values its writer had seen from T7.2 on. A value set before that counts as the first. Thresholds that drifted apart in phases 7 and 8 then follow the same rule.
- `plan.md`: plan revision 29 against spec revision 26.
  - T7.5 (M1), T8.2 (M2), and T7.2 and T9.2 (L2) follow.
  - **L3**: T9.2 builds and tests the app's Waiting on you item for a clash, not only the CLI's.
- `learning.md`: the Pattern Seed moves to spec revision 26 and plan revision 29, with a reassessment line. The patterns and their hashes are unchanged.
- `dependency-context.json`: spec revision 26, plan revision 29.
- `state.json`: track revision 29.

**L1** is in `docs/product-decisions.md`, in the commit before this revision: a dated note that a member renames by writing its own part, so only a delete needs the service. The owner's decision stands.

## Affected work and provenance

- **Completed tasks:** T6.1 to T6.13 and T6.17 to T6.19 keep their text, dependencies, commit groups, and commits.
- **Pending tasks:** none has started. No task is added, dropped, or renumbered, and the graph is unchanged.
- **Execution:** none is running.

## Review and verification impact

None to readiness, since the track isn't in review. The changed criteria are checked by the manual verification of phases 7, 8, and 9.

## Cascading dependency impact

None: no track declares `sync-service` as a dependency.

## Approval

Pending. The orchestrator approves this revision's exact proposal under the owner's standing rules.
