# Revision 9: workspace-delete

- Source status: in_progress
- Target status: in_progress
- Base commit: 55a7cd01a25efafd81213689060b447e3e280fde
- Previous track revision: 8
- New track revision: 9
- Previous spec revision: 8
- New spec revision: 9
- Previous plan revision: 8
- New plan revision: 9
- Revision commit: pending

## Requested change

On 2026-12-04 the orchestrator relayed review round 1 of PR #110 (T2.1) at `b1b2427`: 1 High, 4 Medium, and 5 Low, and CI red on Linux. The code fixes are on PR #110's branch. The orchestrator asked for the spec changes through this revision, with a proposal for one Low, and decided one Low for both this track and `workspace-rename`:

- **High:** a friction settlement whose global instruction made it large enough to send in parts carries the workspace in each part, so every part was erased and the instruction left the stream.
- **Medium:** a rewrite could need one more part than the original; a paused machine's later split moved a carried envelope's `machine_seq`; and `instruction_events.details` kept the deleted workspace's session names, locally and in a sent `machine.snapshot`.
- **Low:** a scrubbed envelope near 256 KiB makes a `workspace.delete` too large (propose a fix); parts left without the rest kept slices of what they carried; the output after a leave; and, the orchestrator's decision: "Record the current identity in the CLI's first write transaction on a live or paused connection, and before sending; never on a read." The app records only through its sends.

## Proposed artifact changes

- `spec.md` revision 9:
  - **FR-004:** after a leave, the output says the service it left and the machines still on it keep the workspace for good.
  - **FR-005:** the delete removes the workspace's session names from global instruction events' `details`; a same-named session of another workspace loses its name there too, since `details` names no workspace.
  - **FR-009:** the list of scrubbed envelopes is `scrubbed_operations` in the JSON. One scrubbed envelope near the limit goes in a share of its own, which the service accepts up to 256 KiB plus 16 KiB (the recommendation below).
  - **FR-010:** a rewrite fits the original count, each slice growing up to the limit less the part's envelope; the delete first splits the machine's unsent operations over the limit; a friction settlement sent in parts is rewritten in place as its scrubbed `instructions.add`, naming no workspace; parts left without the rest that name one of the workspace's sessions are erased and listed; a `machine.snapshot` naming those sessions in `details` is kept scrubbed without the names, whole or in parts.
  - **FR-015 and AC-010:** identities are recorded in the first write transaction (the CLI's, the delete's, and the one a send opens before sending), never on a read; the app records only through its sends.
- `plan.md` revision 9: T2.1 lists what the review added; T2.2 gains the larger limit for a `workspace.delete` holding one scrubbed envelope, if the orchestrator chooses it.
- `learning.md`: the memory block moves to revisions 9 and 9, and a note records the round.
- `dependency-context.json`: revisions 9 and 9, still no dependencies.
- `state.json`: track revision 9.

## The Low to decide: one scrubbed envelope near the limit

A scrubbed envelope is never larger than the operation the service stored, at most 256 KiB. The `workspace.delete` around it adds its own envelope, about 0.5 KiB, so one holding a scrubbed envelope within that of the limit can't be sent, and today the delete is refused for good with `STORAGE`.

1. **Recommended: a share of its own, accepted a little over the limit.** The envelope goes in a `workspace.delete` share by itself, and the service accepts a `workspace.delete` holding exactly one scrubbed envelope up to 256 KiB plus 16 KiB. The inner envelope is bounded by what the service already stored, so the exception is bounded too, and it needs no new kind. The service's check is on envelope fields: the kind, and the length of `scrubbed_operations`. Older services refuse it with `OP_TOO_LARGE`, but the service deploys with this track.
2. **Carry it in parts.** Not possible: the service stores the original whole, and can only replace it by its op ID with one envelope.
3. **Leave it unscrubbed on the service.** Rejected: the service would keep the deleted workspace's carry-out, holds, and session rows' IDs in that operation (NFR-006).
4. **A new kind for one scrubbed envelope.** Works, but adds a kind every receiver must learn for an edge case option 1 covers.

## Affected work and provenance

- **Plan phases 1 and 3** are complete and keep their commits.
- **Plan phase 2:** T2.1 is complete at `11c0347`, with its review fixes merged through PR #110 (`e70297e`); T2.2 is complete at `08078f4` and gains option 1's larger limit, which the orchestrator chose; T2.3 to T2.6 are unchanged in identity.
- **The execution** `2026-12-04T04-08-39-644Z` runs on; this revision supersedes it, and a new execution resumes from the completed nodes.

## Review and verification impact

PR #110's re-review covers the fixes. Plan phase 2's later tests cover the rest.

## Cascading dependency impact

No track depends on `workspace-delete`. `workspace-rename` shares `identity::record_current`, now called in write transactions and before sending, as the orchestrator decided for both tracks.

## Approval

The orchestrator approved digest `5d9bc1eb24c42944d2308ab66d2fbc4aa0be409bada99ff78652a48374a6aebb` with option 1, to apply on the canonical branch after #110 merged. Re-prepared there, it also marks T2.2 complete and builds on the learning as merged, which changes the digest; pending the orchestrator's approval of the new one.
