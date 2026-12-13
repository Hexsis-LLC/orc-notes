# Revision 7: workspace-delete

- Source status: in_progress
- Target status: in_progress
- Base commit: 63b82cba0e2025483b74b3c2569bc4372ae36a1a
- Previous track revision: 6
- New track revision: 7
- Previous spec revision: 6
- New spec revision: 7
- Previous plan revision: 6
- New plan revision: 7
- Revision commit: pending

## Requested change

On 2026-12-04 the orchestrator's re-review of PR #105 at `490fa5b` found one Medium issue in revision 6's spec, to fix before plan phase 2 starts. Revision 6 erased every part of a machine-level operation sent in parts and carried its scrubbed whole, so the operation lost its place in the stream:
- **No whole to replace.** The service stores only the parts. The whole's ID (`of`) was never stored as an operation, so FR-012 can't replace the whole in place by op ID.
- **Order.** The scrubbed whole would then land after operations written since. A later small edit of the same instruction would replay before its add.
- **Size.** The scrubbed whole can still be over 256 KiB.

The orchestrator asked for a rewrite in place: re-split the scrubbed whole into parts that reuse the original part IDs (same `of`), erase any leftover parts, and have the service and receivers replace stored parts by ID, so `erased` covers only the leftovers. FR-010, FR-011, FR-012, and AC-005 say so, and AC-005 seeds a global instruction add of about 300 KiB made in a session, followed by a small edit.

## Proposed artifact changes

- `spec.md` revision 7:
  - **FR-009:** `scrubbed` carries a machine-level operation sent in parts as its rewritten parts, each its own envelope; `erased` lists only the parts left over from a rewrite.
  - **FR-010:** such an operation is rewritten in place. Its scrubbed whole is split again into parts reusing the original parts' op IDs, `machine_seq`s, and `of`, at a new body version of `operation.part` that marks them rewritten. It never needs more parts than the original, since scrubbing adds only the `scrubbed` marker; T2.1 checks that against `sync-service` phase 3's slice size. Leftover parts are erased and listed in `erased`. A sent operation's stored copy is its parts, each replaced by op ID.
  - **FR-011:** a receiver replaces stored parts by op ID, and a reassembled whole under its `of`. A receiver part-way through such an operation keeps each unfinished part's arrival `seq`. When a rewritten part arrives for an `of` whose held parts are at the earlier version, it drops them and pulls again from the lowest of their `seq`s, so old and new slices never join and the whole applies in its place.
  - **FR-012:** a rewritten part replaces the stored part with the same op ID, keeping its `seq`s; `erased` holds only leftovers.
  - **AC-005:** the machine-level seed is a global instruction add of about 300 KiB made with `--session`, sent in parts, followed by a small edit. Its parts keep their op IDs, `machine_seq`s, and `seq`s everywhere, rewritten to the scrubbed add, with leftovers erased. B's earlier parts and keys are gone, and the replay applies the add before the edit.
- `plan.md` revision 7: T2.1, T2.2, T2.3, and T2.4 gain the rewrite, the replacement of parts by op ID, the receiver's re-pull, and the seed; T2.1 checks phase 3's slice size first and amends ADRs 0015 and 0019 for the rewritten body version.
- `learning.md`: the memory block moves to revisions 7 and 7, and a note records the rewrite.
- `dependency-context.json`: revisions 7 and 7, still no dependencies.
- `state.json`: track revision 7.

## Affected work and provenance

- **Plan phases 1 and 3** are complete and keep their commits and completion commits; nothing in them changes.
- **Pending work:** plan phase 2, which waits on `sync-service` phase 3, and plan phases 4 to 6 are unchanged in identity. Only T2.1 to T2.4's text grows.
- **The execution:** revision 6 superseded execution `2026-12-04T00-14-50-680Z`, and no execution is running. A new one starts when plan phase 2 can.

## Review and verification impact

None to completed work. Plan phase 2's tests cover the rewrite, the re-pull, and AC-005's seed when the phase starts.

## Cascading dependency impact

No track depends on `workspace-delete`. The rewrite adds a body version of `operation.part`, which `sync-service` phase 3 (PR #101) defines, and has its receivers keep each unfinished part's arrival `seq`. Plan phase 2 makes those changes on this track's branch after reading phase 3's merged code at T2.1's gate. A difference that changes behaviour goes to `revise`.

## Approval

Pending the orchestrator's approval of this revision's digest, under the owner's standing rules.
