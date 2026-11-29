# Revision 12: desktop-app

- Source status: in_progress
- Target status: in_progress
- Base commit: 9a0c26755016a23189637ed985a48129a882d9ff
- Previous track revision: 11
- New track revision: 12
- Previous spec revision: 9
- New spec revision: 10
- Previous plan revision: 11
- New plan revision: 12
- Revision commit: pending

## Requested change

The orchestrator relayed the owner's report on 2026-11-29 of a thick grey scroll bar under the map's filter row: the row must fit without a horizontal scroll bar at normal widths, wrap or collapse when it really overflows, as a native Mac toolbar does, and use only thin overlay scroll bars styled to the theme; the list's and Kanban's filter rows and the toolbar are checked at narrow widths.

## Proposed artifact changes

- **spec.md (revision 10):** the scope note records it. FR-043 (the filter row and scroll bars) with AC-060.
- **plan.md (revision 12):**
  - T6.10 and T8.7 carry their verified commits, `4455c25` and `f9f737e`.
  - Phase 6 gains T6.11, the filter row, in a new commit group, `filter-row`, depending on T6.10; its manual verification becomes T6.12, adding a narrow-window check.
- **learning.md, dependency-context.json:** spec revision 10 and plan revision 12. The pattern seed is reassessed: `core-invariant-guards` still applies unchanged; this change is style only.
- **state.json:** track revision 12; status stays `in_progress`.

## Affected work and provenance

- Execution `2026-11-29T09-42-05-966Z` is at a quiescent boundary: no worker runs, T6.10 and T8.7 are complete, and the only open nodes are six blocked manual verifications (T3.6, T4.8, T5.4, T6.11, T7.7, T8.8) waiting on the owner's hands-on pass. It's superseded, and a new execution starts with the inherited Autonomous mode and parallel scheduling.
- Every completed task keeps its commit and evidence; nothing is invalidated or reverted.
- The new task's work is already on the branch in `9a0c267`, which the new execution records once it starts.
- Phase 6's manual verification moves from T6.11 to T6.12 with the added check, and is blocked again on the owner's hands-on pass, as are the other five.

## Review and verification impact

No review cycle exists. Phase 6's verification barrier now also waits for T6.11. The other barriers are unchanged.

## Cascading dependency impact

No Cadre track depends on `desktop-app`, and it declares none.

## Approval

The orchestrator approves this revision under standing rule 4, because it carries out the owner's request of 2026-11-29.
