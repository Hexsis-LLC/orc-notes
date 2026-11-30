# Revision 9: desktop-app

- Source status: in_progress
- Target status: in_progress
- Base commit: 9d8e632c46f93cdcd29d87e7da6e878453f2486d
- Previous track revision: 8
- New track revision: 9
- Previous spec revision: 6
- New spec revision: 7
- Previous plan revision: 8
- New plan revision: 9
- Revision commit: pending

## Requested change

The owner decided three more things on 2026-11-29, using the live app, in the owner's words:

> "There is no back button. I think that's very important, right? If I'm clicking into an item on the map or on the list, or whatever it is, how do I go back? And this is especially important when these items have nested maps within them. If I click into the nested map and I want to go one map back, I can't find that. Also, if there are nested maps, don't we have a proper way to show that you are inside a nested folder? I like the way that T3 Code does lineages. … I don't want to copy T3 Code, but the concept of a lineage where you can click into it and then click back, and also the breadcrumbs updating based on where you are, I like that idea."
> "The key should be hideable, collapsible, and shouldn't show by default."
> "When I press Shift-Tab … the entire map view has a border, and then it never goes away. If I click inside the canvas map, then it doesn't go away. If I click on the sidebar, it does go away until I click back onto the map, and then it comes back again. The focus never is removed."
> "For the background of the map, can you add a dotted kind of view so that there's a bit of texture there, and we kind of understand where we are in space?"

The orchestrator also asked for Settings… (Cmd+,) in the app menu, with About OR Notes opening Settings at its About section.

## Proposed artifact changes

- **spec.md (revision 7):** the scope note records the decisions. FR-038 (back, forward, the restored page, the lineage breadcrumb, nested maps, and the app menu) with AC-053 and AC-054; FR-039 (the map's key, keyboard-only focus ring, and dot grid) with AC-055.
- **plan.md (revision 9):**
  - T6.6 and T8.5 carry their verified commits, `affb02f` and `2117542`.
  - Phase 6 gains T6.7, the map's key, focus ring, and dot grid, in a new commit group, `map-key-focus-dots`, depending on T6.6, and T6.8, the lineage, in a new commit group, `lineage`, depending on T6.7; its manual verification becomes T6.9, adding the swipe, the lineage, the key, the ring, and the dots.
  - Phase 8 gains T8.6, Settings… and About in the app menu and the trackpad's swipe, in a new commit group, `settings-menu`, depending on T8.5; its manual verification becomes T8.7, adding the menu items.
- **learning.md, dependency-context.json:** spec revision 7 and plan revision 9. The pattern seed is reassessed: `core-invariant-guards` still applies unchanged; these changes are front end and window chrome only.
- **state.json:** track revision 9; status stays `in_progress`.

## Affected work and provenance

- Execution `2026-11-29T08-47-09-237Z` is at a quiescent boundary: no worker runs, T6.6 and T8.5 are complete, and the only open nodes are six blocked manual verifications (T3.6, T4.8, T5.4, T6.7, T7.7, T8.6) waiting on the owner's hands-on pass. It's superseded, and a new execution starts with the inherited Autonomous mode and parallel scheduling.
- Every completed task keeps its commit and evidence; nothing is invalidated or reverted.
- The new tasks' work is already on the branch: T6.7 in `ebc76bb`, T8.6 in `869e2f1`, and T6.8 in `9d8e632`, which the new execution records once it starts.
- Phase 6's manual verification moves from T6.7 to T6.9 and Phase 8's from T8.6 to T8.7, each with the added checks, and both are blocked again on the owner's hands-on pass, as are the other four.

## Review and verification impact

No review cycle exists. Phase 6's verification barrier now also waits for T6.7 and T6.8, and Phase 8's for T8.6. The other barriers are unchanged.

## Cascading dependency impact

No Cadre track depends on `desktop-app`, and it declares none.

## Approval

The orchestrator approves this revision under standing rule 4, because it carries out the owner's decisions of 2026-11-29.
