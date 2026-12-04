# Revision 4: workspace-delete

- Source status: planned
- Target status: planned
- Base commit: 016bf175fdbf4ea86d94f12c4d5e98bdb2138508
- Previous track revision: 3
- New track revision: 4
- Previous spec revision: 3
- New spec revision: 4
- Previous plan revision: 3
- New plan revision: 4
- Revision commit: pending

## Requested change

On 2026-12-03 the orchestrator relayed review round 3 of PR #97 at `016bf17`, a full round: 2 High, 1 Medium, and 9 Low findings. N2, N4, N5, N7, N8, N9, and N10 were found fixed, and round 1's H1, H2, M2, M3, and M4 hold. Asked, the owner chose "Fix, then one more review".

- **High 1:** machine-level operations keep workspace work in their `effects`. Run with `--session`, a global instruction or friction policy change is a session write, which can open a checkpoint whose items name entries, fog items, and log lines, with entry titles in a `blocker_finished` item.
  - The orchestrator decided to scrub, not erase. A scrubbed operation keeps its change and the carve-out (its `session` Ref and each kept effect's `session` Ref), and loses the checkpoints, the workspace-layer pending instructions and `carry_out`, and the workspace's friction.
  - `workspace.delete` lists the scrubbed op IDs, so the service and every receiver scrub the same ones.
  - The spec says how replay treats a scrubbed operation.
- **High 2:** a copy's `workspace.create` names its source by global ID. The orchestrator decided `delete` refuses a shared copy source with `WORKSPACE_COPY_SOURCE` until `sync-service` phase 4 settles it.
- **Medium 1:** the service erases only for the workspace's first sender, refusing others with `WORKSPACE_ON_OTHER_MACHINE`. A machine refuses a workspace it shared under an earlier identity.
- **The Lows:**
  - T1.1's notes and decisions wording;
  - T2.1 changes the outbox's map entry to erased;
  - row groups for `refusals`, `sync_outbox`, and `sync_state`;
  - `WORKSPACE_SHARED` after `STALE_SESSIONS` with no skill row, removed from the contract test in T2.1;
  - AC-018's bind, port, `localhost`, skill install and acknowledgement, and the dev server's port as the reason for one app;
  - `secure_delete` and the checkpoint in FR-011 and FR-012;
  - removing the `orcnotes.view.<workspace>` key;
  - `task app:dev` requiring `ORCNOTES_DATA_DIR`, with its doc;
  - the command marker matched only inside `enum WorkspaceCommand`.

## Can scrubbing be done safely under ADR 0019?

Yes, with a new body version.
- **Why a new version:** replay checks that a replayed write raises exactly the holds its operation recorded (`operations::reconcile`). An operation with its `effects` silently emptied would fail that check, or replay with a session that no longer exists anywhere.
- **What the new version does:** a scrubbed operation is written at a new body version of its kind with `scrubbed: {workspace: <gid>}`, and replay applies its machine-level change with no acting session, raising and comparing no holds.
- **Why that's safe:** body versions are per kind, and readers for earlier versions are kept. Builds that know the version read it, and older builds stop at it as at an unknown version; they can't read `workspace.delete` either.
- **The op ID and sequence:** the rewrite keeps `op` and `machine_seq`. A resend after a timed-out send matches the stored original by op ID, and the `workspace.delete`'s list scrubs that original on the service.

No alternative is needed.

## Proposed artifact changes

- `spec.md` revision 4:
  - the Goal records the orchestrator's round-3 decisions;
  - FR-006 adds the row groups;
  - FR-010 adds the scrubbed form, its body version, the replay rule, `machine.snapshot`, the copy-source refusal, and `WORKSPACE_SHARED`'s place;
  - FR-011 and FR-012 scrub the listed operations and use `secure_delete` and the checkpoint, and FR-012 adds the ownership check;
  - FR-015 adds the earlier identity;
  - FR-019 and FR-020 remove the view key;
  - FR-023, FR-024, and NFR-004 move to six codes, and FR-024 adds the `app:dev` doc and Taskfile;
  - FR-025 adds the enum-scoped marker;
  - NFR-006, AC-005, AC-007, AC-008, AC-010, AC-012, AC-015, and AC-018 follow;
  - Settled and Dependent-track impact follow.
- `plan.md` revision 4:
  - T1.1 and T1.4 wording;
  - T1.2: row groups, the six codes, and `WORKSPACE_SHARED`'s place;
  - T1.5: the enum-scoped marker;
  - T2.1: removes `WORKSPACE_SHARED` from the contract and changes the map entry, and adds scrubbing, the copy source, and the earlier identity;
  - T2.2: ownership, scrubbing, and `secure_delete`;
  - T2.3: scrubbing and `secure_delete`;
  - T2.4: the seeded checkpoint, the copy source, and ownership;
  - T4.1: `app:dev`;
  - T4.2 and T4.3: the view key;
  - phase 4's manual verification setup.
- `learning.md`: the memory block moves to revisions 4 and 4, and a note records round 3.
- `dependency-context.json`: revisions 4 and 4, still no dependencies.
- `state.json`: track revision 4.

## Affected work and provenance

None. The track is `planned`, with no execution and no completed task.

## Review and verification impact

PR #97 reviews the track files, and a 4th full round follows this revision, as the owner chose.

## Cascading dependency impact

No track depends on `workspace-delete`. `sync-service`'s notes in Dependent-track impact gain three items for its phase 4: copy sources, ownership after a re-add, and replaying scrubbed operations. These are notes for whichever track lands second, not changes to `sync-service`'s spec.

## Approval

Pending the orchestrator's approval of this revision's digest, under the owner's standing rules.
