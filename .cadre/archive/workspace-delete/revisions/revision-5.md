# Revision 5: workspace-delete

- Source status: planned
- Target status: planned
- Base commit: 951bbe11930bc2f0a55e350867408697e39ce0a2
- Previous track revision: 4
- New track revision: 5
- Previous spec revision: 4
- New spec revision: 5
- Previous plan revision: 4
- New plan revision: 5
- Revision commit: pending

## Requested change

On 2026-12-04 the orchestrator relayed review round 4 of PR #97 at `951bbe1`, a full round: 0 High, 4 Medium, and 10 Low findings. Round 3's H2 and M1 and Lows 1 to 9 were found fixed, and earlier rounds hold. Asked, the owner chose "Fix, light check, merge": this revision fixes all 14, the orchestrator checks the fixes, and no fifth full round follows.

- **Medium 1:** a scrubbed operation written with `--for` couldn't replay: it kept global `carry_out`, and `new` held the acknowledgement rows' IDs, which `scope::replay` requires the replay to make. The scrubbed form now drops all of `carry_out`, all of `effects`, and the IDs of rows made in the session. AC-005 gains a `--for` seed.
- **Medium 2:** the service couldn't scrub without reading bodies. Chosen: `workspace.delete` carries the scrubbed envelopes, computed once by the deleting machine. The service replaces stored copies by op ID, checking only envelope fields, and ADR 0017's amendment says so.

  This was chosen on the merits: only the deleting machine knows which of an operation's `new` IDs were rows made in the session, so the scrubbed form can't be computed from the body alone. Carrying the envelopes also keeps the service body-blind, as ADR 0017 requires. Envelopes that would pass the 256 KiB operation limit are split into numbered parts, and the service erases on the last.
- **Medium 3:** a `friction settle --add-instruction … --layer global` in one of the workspace's sessions creates a global instruction from a workspace-scoped operation. It is kept in scrubbed form as a machine-level `instructions.add` with the instruction's ID and number, and the service keeps it because it is listed. AC-005 gains the seed.
- **Medium 4:** the earlier-identity check would fire after a switch of service. Identities are now recorded per service in `identity:<machine id>` keys that a switch keeps, and only identities on the current service count. The `shared:` key clause is dropped, since that value is a timestamp.
- **The Lows:**
  1. `workspace.delete` and the tombstone carry the global ID and the scrubbed envelopes, consistently.
  2. The checkpoint after a delete is retried and recorded as owed until it succeeds, on machines and on the service. The false claim about the write-ahead log is gone.
  3. Ordinary writes stay at the current body version, with `scrubbed` omitted.
  4. "Replays in stream order into a fresh database".
  5. AC-008's ignored-by-receivers case is tested by direct apply.
  6. The confirmation and `cli.md` say a service this machine left keeps the workspace.
  7. The copy race: `was` is blanked on apply, `WORKSPACE_COPY_SOURCE` names each copy's machine, and `find_by_name` admits read-only copies as sources.
  8. The record of deletions is listed among what holds the data, and carved out in NFR-006.
  9. T1.4 lists the old data folder from the rename.
  10. The learning says six new refusals.

## Proposed artifact changes

- `spec.md` revision 5:
  - FR-003: the left-service bullet;
  - FR-005: the write-ahead log;
  - FR-007: the checkpoint flag, and keeping the name and path;
  - FR-009: `workspace.delete` carrying scrubbed envelopes in parts;
  - FR-010: operations kept in scrubbed form, among them the friction settlement, what they keep and drop, the body version, replay in stream order, and the copy race;
  - FR-011: replacement by op ID, `was` blanking, and the checkpoint;
  - FR-012: the tombstone, body-blind replacement, and the checkpoint flag;
  - FR-015: identities per service;
  - FR-023 and FR-024: ADR 0017 and the docs;
  - NFR-006, AC-005, AC-007, AC-008, and AC-010 follow, and so does the Settled section.
- `plan.md` revision 5:
  - T1.2: the checkpoint;
  - T1.4: the rename's folder and the record of deletions;
  - T2.1: the scrubbed form, the friction settlement, the envelopes and parts, the round trip, the copy source with machines, and identities;
  - T2.2: replacement by op ID, parts, and the checkpoint;
  - T2.3: replacement, blanking, the checkpoint, and direct apply;
  - T2.4: AC-005's five checks, and the switch case.
- `learning.md`: the memory block moves to revisions 5 and 5. Row 19 says six refusals, and a note records round 4.
- `dependency-context.json`: revisions 5 and 5, still no dependencies.
- `state.json`: track revision 5.

## Affected work and provenance

None. The track is `planned`, with no execution and no completed task.

## Review and verification impact

PR #97 reviews the track files. As the owner chose, the orchestrator checks this revision's fixes, and the plan merges with no fifth full round.

## Cascading dependency impact

No track depends on `workspace-delete`. `sync-service`'s notes are unchanged in substance: its phase 4 replays scrubbed operations as FR-010 says, and settles copy sources and ownership after a re-add.

## Approval

Pending the orchestrator's approval of this revision's digest, under the owner's standing rules.
