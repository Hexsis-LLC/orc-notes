# Revision 10: desktop-app

- Source status: in_progress
- Target status: in_progress
- Base commit: 72ec40a2905aa9b55e88b5127f2ffc2a8d83f9b7
- Previous track revision: 9
- New track revision: 10
- Previous spec revision: 7
- New spec revision: 8
- Previous plan revision: 9
- New plan revision: 10
- Revision commit: pending

## Requested change

The owner decided one more thing on 2026-11-29, using the live app, in the owner's words:

> "In the desktop track on the map, it shows 'In Progress.' When I click into there, I see a 'Waiting on Me' task. Now, if I did not click into that, how would I know that that task was waiting on me without going to the 'Waiting on Me' panel? I think it's quite important that we surface this information from nested maps."

So what's inside an entry, at any depth, is rolled up onto its card, row, and crumb beside its own status: above all, what waits on the owner, listed with links straight to each; then, quietly, done of total, open fog, and blocked. The core computes it for the reads the app already makes.

## Proposed artifact changes

- **spec.md (revision 8):** the scope note records the decision. FR-040 (the roll-up), with AC-056 (the core's counts, exclusions, and the commands' field) and AC-057 (the card, the list, Kanban, and the crumbs).
- **plan.md (revision 10):**
  - T6.7, T6.8, and T8.6 carry their verified commits, `ebc76bb`, `9d8e632`, and `869e2f1`.
  - Phase 6 gains T6.9, the roll-up, in a new commit group, `rollup`, depending on T6.8; its manual verification becomes T6.10, adding the roll-up checks.
- **learning.md, dependency-context.json:** spec revision 8 and plan revision 10. The pattern seed is reassessed: `core-invariant-guards` still applies; the roll-up is a read in the core, which both the app and, later, the CLI can use.
- **state.json:** track revision 10; status stays `in_progress`.

## Affected work and provenance

- Execution `2026-11-29T09-09-13-477Z` is at a quiescent boundary: no worker runs, T6.7, T6.8, and T8.6 are complete, and the only open nodes are six blocked manual verifications (T3.6, T4.8, T5.4, T6.9, T7.7, T8.7) waiting on the owner's hands-on pass. It's superseded, and a new execution starts with the inherited Autonomous mode and parallel scheduling.
- Every completed task keeps its commit and evidence; nothing is invalidated or reverted.
- The new task's work is already on the branch in `72ec40a`, which the new execution records once it starts. `origin/main` was merged in `c5322f8` before it.
- Phase 6's manual verification moves from T6.9 to T6.10 with the added checks, and is blocked again on the owner's hands-on pass, as are the other five.

## Review and verification impact

No review cycle exists. Phase 6's verification barrier now also waits for T6.9. The other barriers are unchanged.

## Cascading dependency impact

No Cadre track depends on `desktop-app`, and it declares none.

## Approval

The orchestrator approves this revision under standing rule 4, because it carries out the owner's decision of 2026-11-29.
