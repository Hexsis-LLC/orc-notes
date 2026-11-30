# Revision 14: desktop-app

- Source status: in_progress
- Target status: in_progress
- Base commit: 4b3755dbff66e735d92fe257e73adaf620a61bce
- Previous track revision: 13
- New track revision: 14
- Previous spec revision: 11
- New spec revision: 12
- Previous plan revision: 13
- New plan revision: 14
- Revision commit: pending

## Requested change

The orchestrator relayed the owner's request of 2026-11-29: "I want the app to have a section where I can add a new project. Essentially, what that is is literally just a prompt I can copy-paste to any agent. That prompt will have all the information that the agent needs in order to set up Orc Notes in that repository for that machine."

## Proposed artifact changes

- **spec.md (revision 12):**
  - The scope note records it.
  - FR-046 (the Add a project page and the core's setup prompt) with AC-063.
  - AC-006's list of a view's actions gains choosing the prompt's options and copying the prompt, on Add a project only.
- **plan.md (revision 14):**
  - T8.8 and T8.9 carry their verified commits, `a24377a` and `0d3e4bd`.
  - Phase 8 gains T8.10 (Add a project, commit group `add-project`, depending on T8.9).
  - Phase 8's manual verification moves from T8.10 to T8.11, adding a check of the page and a pasted prompt run in a fresh repository with temporary data folders.
- **learning.md, dependency-context.json:** spec revision 12 and plan revision 14; the pattern seed still applies unchanged.
- **state.json:** track revision 14; status stays `in_progress`.

## Affected work and provenance

- Execution `2026-11-29T13-55-18-184Z` is at a quiescent boundary: no worker runs, T8.8 and T8.9 are complete, and the open nodes are the six blocked manual verifications (T3.6, T4.8, T5.4, T6.12, T7.7, T8.10) and Phase 9, which can't start until Phases 3 to 8 complete. It's superseded, and a new execution starts with the inherited Autonomous mode and parallel scheduling.
- Every completed task keeps its commit and evidence; nothing is invalidated or reverted.
- T8.10's work is already on the branch in `4b3755d`, which the new execution records once it starts.
- Phase 8's manual verification moves from T8.10 to T8.11 and is blocked again on the owner's hands-on pass, as are the other five.
- Phase 9's built work, `dbd5d45`, and `77db502` are still recorded in the revise after the owner's pass, as the orchestrator directed.

## Review and verification impact

No review cycle exists. Phase 8's verification barrier now also waits for T8.10. The other barriers are unchanged.

## Cascading dependency impact

No Cadre track depends on `desktop-app`, and it declares none.

## Approval

The orchestrator approves this revision under standing rule 4, because it carries out the owner's request of 2026-11-29.
