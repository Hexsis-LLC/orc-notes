# Revision 6: workspace-delete

- Source status: in_progress
- Target status: in_progress
- Base commit: 38128449095c4a74c7c937c6538c0460b58a8129
- Previous track revision: 5
- New track revision: 6
- Previous spec revision: 5
- New spec revision: 6
- Previous plan revision: 5
- New plan revision: 6
- Revision commit: pending

## Requested change

On 2026-12-04 the orchestrator relayed a finding from `sync-service` phase 3's re-review (PR #101). It isn't urgent, and was to be folded in when it fit. Phase 3 adds `operation.part`, which sends an operation over 256 KiB as parts, each carrying the whole's ID (`of`), its number, the count, and a slice of the whole envelope's text. Two places would then hold a deleted workspace's text that the spec didn't cover:
- **On receivers:** unfinished parts sit in each copy's `sync_state` under `part:<of>:<n>` keys, which name no workspace.
- **On the deleting machine:** the outbox holds `operation.part` rows. They carry `workspace`, so they can be found, but FR-010's scrub and erase must include them.

Reading PR #101's branch also showed that a machine-level operation is split the same way, and its parts carry no workspace. A body-blind service can't find those by workspace.

The same day, the data-safety review of PR #103 found that `AGENTS.md` and `CLAUDE.md` line 3, "The app is a read-only view for people", agree only until plan phase 4 adds the app's Delete, which FR-022's agreement search had missed.

## Proposed artifact changes

- `spec.md` revision 6:
  - **FR-009:** `workspace.delete` carries three lists. `scrubbed` as before; `erased`, the op IDs of the sender's own parts of a machine-level operation it scrubs; and `parted`, the `of` of every split operation it erased or scrubbed. A large delete still splits into numbered `workspace.delete` operations rather than `operation.part`, which the service couldn't read.
  - **FR-010:** the workspace's parts become erased operations like its other rows. A machine-level operation sent in parts is reassembled from the outbox, and when it names one of the workspace's sessions its parts are erased, their IDs listed in `erased`, and its scrubbed whole carried.
  - **FR-011:** a receiver removes the `part:<of>:<n>` keys for each `of` in `parted`, and erases stored parts listed in `erased`.
  - **FR-012:** the service erases the workspace's parts, which carry its `workspace`, and the parts listed in `erased`, after checking on envelope fields that each is the sender's own part.
  - **NFR-006:** its check covers every copy's `sync_state`.
  - **AC-005:** two operations over 256 KiB are seeded, one of the workspace and one machine-level, each partly sent and partly unfinished on B.
  - **FR-024:** `AGENTS.md` and `CLAUDE.md` line 3 gain the app's one exception, in plan phase 4.
- `plan.md` revision 6:
  - T2.1 to T2.4 gain the parts cases;
  - T4.1 amends line 3 of `AGENTS.md` and `CLAUDE.md` with ADR 0007;
  - plan phases 1 and 3 are complete: T1.1 to T1.6, T3.1, and T3.2 carry their commit markers, and both phases their completion commits.
- `learning.md`: the memory block moves to revisions 6 and 6, and a note records `operation.part`. It builds on the learning committed after the data-safety review round (`3812844`), which records that review and corrects the agreement search's row for `AGENTS.md` and `CLAUDE.md`.
- `dependency-context.json`: revisions 6 and 6, still no dependencies.
- `state.json`: track revision 6.

## Affected work and provenance

- **Plan phases 1 and 3** are complete and keep their commits, all on `track/workspace-delete`'s pull requests #103, #104, and #105:
  - T1.1 `a9fe401`, T1.2 `5babf48`, T1.3 `7801e16`, T1.4 `ffe2a8e`, T1.5 and T1.6 `a207319`;
  - T3.1 and T3.2 `4103030`.
- **Pending work:** plan phase 2, which waits on `sync-service` phase 3, and plan phases 4 to 6 are unchanged in identity. Only T2.1 to T2.4's and T4.1's text grows.
- **The execution:** execution `2026-12-04T00-14-50-680Z` is quiescent, with no active node and P2 still pending at its gate. It is superseded, keeping its evidence, and a new execution runs the revised graph.

## Review and verification impact

None to completed work. Plan phase 2's tests cover the parts cases when the phase starts.

## Cascading dependency impact

No track depends on `workspace-delete`. `sync-service` phase 3 (PR #101) defines `operation.part` and its `part:` keys. This track reads them at T2.1's gate and changes nothing in that track.

## Approval

Pending the orchestrator's approval of this revision's digest, under the owner's standing rules.
