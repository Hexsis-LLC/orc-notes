# Revision 5: workspace-rename

- Source status: planned
- Target status: planned
- Base commit: a6f85ddd7539ab17fbeaa65bfeee4c80589eda3a
- Previous track revision: 4
- New track revision: 5
- Previous spec revision: 4
- New spec revision: 5
- Previous plan revision: 4
- New plan revision: 5
- Revision commit: pending

## Requested change

On 2026-12-04 the orchestrator relayed review round 3 of PR #107 at `a6f85ddd`, a full round. Every round 2 finding was fixed except the High, which was partly fixed. It found 1 Medium and 8 Low issues. The owner chose "Fix, light check, merge": this revision fixes all nine, the orchestrator checks its diff, and no fourth full round follows.

- **Medium:** replay runs the CLI's own command code (`operations::replay` builds the CLI's `Command` and runs `commands::run` with a replaying `Context`), so "replay never calls the ownership function" pointed at the wrong design. Add `Context::is_replaying()`, skip the check in the handler when replaying, and test both ways.
- **L1:** a rename must never count as a delete in the app.
- **L2:** the current identity is the connection's, recorded in the CLI's first write or before sending, not on a read of `sync.json`.
- **L3:** one shared identity check with the per-service rule, replacing an older one.
- **L4:** cap `--reason`, or carry `to` in a rename's parts.
- **L5:** spell out AC-010's and AC-003's test setups.
- **L6:** amend ADRs 0009 and 0021.
- **L7:** `init`'s codes and comparison.
- **L8:** stale text in the plan and the learning.

## Proposed artifact changes

- `spec.md` revision 5:
  - **Medium:** FR-004's "Only when not replaying" replaces "Only on the write path". FR-002, FR-012, AC-006, and the Settled note follow. AC-006 tests a replayed rename applying and the same CLI rename being refused.
  - **L1:**
    - FR-017 gains "A rename is never a delete": only `WORKSPACE_DELETED` or `WORKSPACE_NOT_FOUND` count;
    - FR-018 gains "Not a delete";
    - AC-011 checks no "was deleted" toast, and that the key moves rather than being removed;
    - workspace-delete's impact follows.
  - **L2:** FR-004 records the current identity, the live or paused connection's, in the CLI's first write transaction and before sending, and never on a read of `sync.json`. AC-002 and the impact follow.
  - **L3:** FR-004 gains "One shared function", citing workspace-delete's revision 8 (PR #108), and replaces a check with the older rule. Workspace-delete's impact follows.
  - **L4:** FR-001 caps `--reason` at 2,000 characters (`INVALID_INPUT`), so a rename is never sent in parts and the service can always read `to` and check the sender. This is recommended over carrying `to` in parts, which the service couldn't check without reading a part's text.
  - **L5:** AC-003 places the received workspace by replaying a `workspace.create` and `workspace.rename`. AC-010 writes the stopped copy as a schema 7 build would, with an older version string.
  - **L6:** FR-022 amends ADR 0009 (routes keyed on names) and ADR 0021 (the refusal log's workspace).
  - **L7:** FR-007 says a live name keeps `WORKSPACE_EXISTS` (`--name`, `--workspace`) or `WORKSPACE_NAME_TAKEN` (default name), and a former name gets `WORKSPACE_NAME_TAKEN`. `init` compares both ignoring case, which refuses no input that works today, since slugs are lowercase.
- `plan.md` revision 5:
  - **L8:** the rules say phases 1 to 3's pull requests target the branch, and T4.1 opens the one to `main`. Phase 2's outcome drops "the release gate is gone".
  - **T1.2:** the shared identity check, the record in the first write, and `init`'s names. The ownership function is called by the handler unless replaying.
  - **T1.3:** the `--reason` cap, `Context::is_replaying()`, the replayed setup for `workspace link`, and ADR 0021.
  - **T1.4:** both-ways replay tests.
  - **T2.2:** the schema 7 stopped-copy setup.
  - **T3.1:** ADR 0009.
  - **T3.2:** no delete toast on a rename.
- `learning.md`:
  - counters;
  - the core-invariant-guards row (Medium);
  - workspace-delete repinned to revision 7 on `track/workspace-delete` at `286108b4`, plus revision 8 in PR #108 (L8);
  - a review round 3 section.
- `dependency-context.json` and `state.json`: counters.

## Affected work and provenance

None. The track is `planned`, and no execution has started.

## Review and verification impact

No phase or manual verification is added or removed. The owner chose "Fix, light check, merge", so the orchestrator checks this revision's diff instead of a fourth full round.

## Cascading dependency impact

No track declares a dependency on `workspace-rename`. The Dependent-track impact on `workspace-delete` gains two rules: the app counts a workspace as deleted only on `WORKSPACE_DELETED` or `WORKSPACE_NOT_FOUND`, and there is one shared identity check with the per-service rule. The orchestrator is sending the identity rule to that track (PR #108). No other track's artifacts change in this revision.

## Approval

Pending. The orchestrator approves review remediation within the spec under the owner's standing rules, and checks this diff under the owner's "Fix, light check, merge".
