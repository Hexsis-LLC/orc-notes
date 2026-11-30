# Revision 11: desktop-app

- Source status: in_progress
- Target status: in_progress
- Base commit: f9f737e52cebfec8dd6e363f59545da9e2681457
- Previous track revision: 10
- New track revision: 11
- Previous spec revision: 8
- New spec revision: 9
- Previous plan revision: 10
- New plan revision: 11
- Revision commit: pending

## Requested change

The owner decided two more things on 2026-11-29, in the owner's words:

> "Anything that I'm talking about maps right now should be applied to the list view as well. I just prefer the map, which is why I'm testing that first. At least the things that do apply to the list view should apply there. Don't force something in there that doesn't really make sense."
> "When doing an action like copying a link, either using the keyboard shortcut or clicking the button, there should be a small toast message in the corner (bottom corner, probably), saying 'Link copied' or something like that, so that the user has feedback that something has happened. This applies to any action where there's no feedback. We should have feedback, and if there's no natural feedback, then it should have a small toast message."

So the list, and Kanban where it fits, gets the map's getting around, and the canvas's own controls stay on the map; and one toast system confirms every action that shows nothing.

## Proposed artifact changes

- **spec.md (revision 9):** the scope note records the decisions. FR-041 (the list and Kanban, with what stays on the map) with AC-058; FR-042 (toasts) with AC-059.
- **plan.md (revision 11):**
  - T6.9 carries its verified commit, `72ec40a`.
  - Phase 6 gains T6.10, the list rule, in a new commit group, `list-rule`, depending on T6.9; its manual verification becomes T6.11, adding the list checks.
  - Phase 8 gains T8.7, toasts, in a new commit group, `toasts`, depending on T8.6; its manual verification becomes T8.8, adding the toast checks.
- **learning.md, dependency-context.json:** spec revision 9 and plan revision 11. The pattern seed is reassessed: `core-invariant-guards` still applies unchanged; these changes are front end only.
- **state.json:** track revision 11; status stays `in_progress`.

## Affected work and provenance

- Execution `2026-11-29T09-29-32-862Z` is at a quiescent boundary: no worker runs, T6.9 is complete, and the only open nodes are six blocked manual verifications (T3.6, T4.8, T5.4, T6.10, T7.7, T8.7) waiting on the owner's hands-on pass. It's superseded, and a new execution starts with the inherited Autonomous mode and parallel scheduling.
- Every completed task keeps its commit and evidence; nothing is invalidated or reverted.
- The new tasks' work is already on the branch: T6.10 in `4455c25` and T8.7 in `f9f737e`, which the new execution records once it starts.
- Phase 6's manual verification moves from T6.10 to T6.11 and Phase 8's from T8.7 to T8.8, each with the added checks, and both are blocked again on the owner's hands-on pass, as are the other four.

## Review and verification impact

No review cycle exists. Phase 6's verification barrier now also waits for T6.10, and Phase 8's for T8.7. The other barriers are unchanged.

## Cascading dependency impact

No Cadre track depends on `desktop-app`, and it declares none.

## Approval

The orchestrator approves this revision under standing rule 4, because it carries out the owner's decisions of 2026-11-29.
