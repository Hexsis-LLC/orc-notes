# Revision 15: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: 2f20be1bfd1a7f925c8697e74b015a3b7f06e3ab
- Previous track revision: 14
- New track revision: 15
- Previous spec revision: 12
- New spec revision: 13
- Previous plan revision: 14
- New plan revision: 15
- Revision commit: pending

## Requested change

The round-1 review of PR #215 at `2f20be1b` (M1) found that revision 14 says what a waiting machine and a third machine do with two snapshots of a linked workspace W on another service, but not what the two machines that sent them do. Take owning machine A, removed while it was offline: A still reads itself as listed and shares W, and linking machine B shares W too. Suppose the new service numbers B's first. On A, W is A's own workspace, and A waits for nothing. So A keeps its W, records no link, and goes on writing to it as a second owner, while every other machine holds B's. The orchestrator asked for the reviewer's fix on 2026-12-13, and asked that writes only the losing machine had never vanish silently.

1. **A machine that shares waits for its own snapshot.** A machine that shares a linked workspace on another service refuses writes to it with `WORKSPACE_NOT_LINKED` until its catch-up reaches its own snapshot. Only then does it know whether its snapshot was the first. When another machine's was numbered first, it takes that one as a waiting machine does: the snapshot replaces its workspace, keeping the checkout, and it records its `workspace.link` there.
2. **Nothing a replacement drops vanishes silently.** Every snapshot that replaces a workspace here on another service, this machine's own or one it waited for, makes this machine back up its database first, as a schema step does. It then logs the replacement with the backup and with how many of the workspace's rows here, counted by global ID, the snapshot lacks. The rows aren't kept as conflicts. A fresh connect is refused while anything waits unsent (`SYNC_LINKED_UNSENT`), so each row is a write the old service numbered that the snapshot's machine hadn't received, and no session here holds it. A conflict would hold a session here over a write that is neither this machine's to settle nor pending anywhere. The backup keeps it, as the owner's "Backups are enough." does for merging.

## Proposed artifact changes

- `spec.md`: spec revision 13. FR-041's "Another service" bullet, AC-036, and one Approval line.
- `plan.md`: plan revision 15 against spec revision 13. T6.7's text names both rules, and there is one Approval line. The graph, dependencies and commit groups are unchanged.
- `learning.md`: the Pattern Seed moves to spec revision 13 and plan revision 15, with a reassessment line. The patterns and their hashes are unchanged.
- `dependency-context.json`: spec revision 13 and plan revision 15.
- `state.json`: track revision 15.

## Affected work and provenance

- **Completed tasks:** T6.1 to T6.6 keep their text, dependencies, commit groups and commits.
- **Pending tasks:** both rules are T6.7's, which hasn't started. Neither is built in any PR yet, so no code in the stack changes.
- **Execution:** no execution has run since revision 11 superseded execution `2026-12-12T12-29-34-186Z`. The next one keeps the modes: phase approval and sequential scheduling.

## Review and verification impact

None to readiness: the track isn't in review. T6.7 tests both rules test-first:
- two machines share W on another service, and the one numbered second refuses writes until its catch-up reaches its own snapshot, then holds the first one's W with its checkout and records its link;
- a replacement leaves a backup and a log line counting the rows the snapshot lacked.

## Cascading dependency impact

None in Cadre: no track depends on `sync-service`, and it declares no dependencies.

## Approval

Pending. The orchestrator approves this revision's exact proposal under the owner's standing rules.
