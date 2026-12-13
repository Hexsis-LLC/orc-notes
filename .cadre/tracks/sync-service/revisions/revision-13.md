# Revision 13: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: 919f5bb4dc34ed7539d23c74a1f54f66e5aed0dd
- Previous track revision: 12
- New track revision: 13
- Previous spec revision: 10
- New spec revision: 11
- Previous plan revision: 12
- New plan revision: 13
- Revision commit: pending

## Requested change

The round-2 review of PR #206 at `2b1872c6` found two gaps in the spec, around an owning machine that the sync service no longer lists. The orchestrator asked for them in one revision on 2026-12-13.

1. **FR-050 (#206 round 2, M2):** `MACHINE_UPDATE_REQUIRED` counted the owning machine even when the service no longer listed it. Suppose A first shares W, B links it, and A is removed and added back as A2. W's owning machine is still the old A. A third machine's `workspace link W` would then be refused for good, with advice to update a machine that no longer exists. Now only the owning and linking machines the service still lists are counted. A removed identity writes nothing more, so it can't diverge. AC-020 checks that a link goes ahead once the service no longer lists the 0.6.0 owning machine.
2. **FR-041 and AC-036 (#206 round 2, M3):** take the same W, with its owning identity removed or retired, and move A2 and B to another service. Neither sends a snapshot, because each links a workspace another machine first shared, so both would refuse writes to W with `WORKSPACE_NOT_LINKED` for good. Now the linking machine whose `workspace.link` comes first in the old service's order shares it, among the machines that service still listed, as this machine last read them. It keeps the workspace's global ID and becomes its owning machine. The other linking machines wait for that snapshot as for an owning machine's, and their refusal names it. Of the two ways out the review offered, this one was chosen over refusing the move, because a refusal would have no advice an agent could run: no other command makes a new owner.

The review's other findings change no spec text. L1 adds to ADR 0028 that a budget ending after the service answered starts no 30-second skip; FR-038 already says so. L2 adds `MACHINE_UPDATE_REQUIRED` to ADR 0004's list of phase 6's codes. Both land in PR #206's docs, along with M2's and M3's register and ADR 0027 text, which follows this revision.

## Proposed artifact changes

- `spec.md`: spec revision 11. FR-050's `MACHINE_UPDATE_REQUIRED` rule; FR-041's "Another service" paragraph; AC-036; AC-020; and one Approval line.
- `plan.md`: plan revision 13 against spec revision 11. T6.7's text names both rules, and there is one Approval line. The graph, dependencies and commit groups are unchanged.
- `learning.md`: the Pattern Seed moves to spec revision 11 and plan revision 13, with a reassessment line. The patterns and their hashes are unchanged.
- `dependency-context.json`: spec revision 11 and plan revision 13.
- `state.json`: track revision 13.

## Affected work and provenance

- **Completed tasks:** T6.1 to T6.6 keep their text, dependencies, commit groups and commits.
- **Pending tasks:** both rules are T6.7's, which hasn't started.
  - `MACHINE_UPDATE_REQUIRED` isn't built in any PR yet.
  - The snapshot rule on another service isn't built either.
  - So no code in PRs #208 to #212 changes.
- **Execution:** no execution has run since revision 11 superseded execution `2026-12-12T12-29-34-186Z`. The next one keeps the modes: phase approval and sequential scheduling.

## Review and verification impact

None to readiness: the track isn't in review. T6.7 tests both rules test-first. AC-020's headless run in T6.11 and phase 8 checks the link that goes ahead once the owning machine is no longer listed.

## Cascading dependency impact

None in Cadre: no track depends on `sync-service`, and it declares no dependencies.

## Approval

Pending. The orchestrator approves this revision's exact proposal under the owner's standing rules.
