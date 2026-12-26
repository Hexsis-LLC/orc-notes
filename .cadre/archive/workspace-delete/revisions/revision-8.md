# Revision 8: workspace-delete

- Source status: in_progress
- Target status: in_progress
- Base commit: 5551c8f5333e9bc711827bb5e4d4d45ac7cb50f9
- Previous track revision: 7
- New track revision: 8
- Previous spec revision: 7
- New spec revision: 8
- Previous plan revision: 7
- New plan revision: 8
- Revision commit: pending

## Requested change

On 2026-12-04 the orchestrator relayed two inputs from the `workspace-rename` track's review, both about FR-015's earlier-identity refusal, to fold in before plan phase 2 starts:
1. **The earliest row on the current service.** The rule looked at the workspace's earliest outbox row overall. Take a workspace made on S2 as identity I2, sent first to S1 as I3 after a switch, and held by I4 after the admin removes and re-adds the machine. Its earliest row is I2's, on S2, so it passed the check, and S1, whose first sender is I3, then refuses the delete. The fix: refuse when the earliest row written by an identity of the current service isn't the current identity's, with an identity that has no record counting as the current service's, as `workspace-rename` does.
2. **Connections made before the `identity:` keys existed.** The owner's two machines connected on 0.4.0 and have no record, and an identity with no record counted as not on the current service. The fix: record the current identity on the first read of `sync.json`. This is required whichever of the two tracks reaches `main` first; `workspace-rename` adds the same requirement.

## Proposed artifact changes

- `spec.md` revision 8:
  - **FR-015:** the rule takes the earliest of the workspace's outbox rows written by this machine's identities on the current service, and refuses when its identity isn't the current one; the S2, I2, I3, I4 case is given as an example; a workspace with no row from any of the current service's identities doesn't trip it. The current identity is recorded on the first read of `sync.json` when it has no record, and an identity with no record counts as the current service's, matching `workspace-rename`'s FR-004. Whichever track reaches `main` first adds the keys, the recording, and the rule; the second reuses them.
  - **AC-010:** two more checks: the S2, I2, I3, I4 case is refused, and a connection from before the keys gets its identity recorded on first read.
  - **Test plan:** the record made on first read.
- `plan.md` revision 8: T2.1 covers the new rule, the recording on first read, the S2, I2, I3, I4 case, and a connection from before the keys, reusing `workspace-rename`'s keys if that track lands first; T2.4's AC-010 bullet includes a workspace first made on another service.
- `learning.md`: the memory block moves to revisions 8 and 8, and a note records the change.
- `dependency-context.json`: revisions 8 and 8, still no dependencies.
- `state.json`: track revision 8.

## Affected work and provenance

- **Plan phases 1 and 3** are complete and keep their commits; nothing in them changes.
- **Pending work:** plan phase 2, which waits on `sync-service` phase 3, and plan phases 4 to 6 are unchanged in identity. Only T2.1's and T2.4's text grows.
- **The execution:** none is running; a new one starts when plan phase 2 can.

## Review and verification impact

None to completed work. Plan phase 2's tests cover the rule and the recording when the phase starts.

## Cascading dependency impact

No track depends on `workspace-delete`. `workspace-rename` shares `WORKSPACE_ON_OTHER_MACHINE`, the `identity:` keys, and the first-sender lookup, and its FR-004 states the same rule and recording. Whichever reaches `main` second reuses the first's.

## Approval

Pending the orchestrator's approval of this revision's digest, under the owner's standing rules.
