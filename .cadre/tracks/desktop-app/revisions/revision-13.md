# Revision 13: desktop-app

- Source status: in_progress
- Target status: in_progress
- Base commit: a24377a925fac643034f6788bd247e2896f5f040
- Previous track revision: 12
- New track revision: 13
- Previous spec revision: 10
- New spec revision: 11
- Previous plan revision: 12
- New plan revision: 13
- Revision commit: pending

## Requested change

The orchestrator relayed the owner's request of 2026-11-29: "can you configure the metadata of the application bundle, so the icon, the label, etc.?" The bundle's metadata is configured now, with the name and the copyright each in one place, since a rename and a new copyright holder are being settled separately. The icon is visible identity, so the owner picks it among three branding concepts before it's built.

## Proposed artifact changes

- **spec.md (revision 11):**
  - The scope note records it.
  - FR-044 (bundle metadata) with AC-061.
  - FR-045 (the app icon from the owner's pick) with AC-062.
  - FR-037 now cites ADR 0011, the updater's ADR, renumbered when tracking-health's ADR took 0010 in the merge `b2a04b5`.
- **plan.md (revision 13):**
  - T6.11 carries its verified commit, `9a0c267`.
  - Phase 8 gains T8.8 (bundle metadata, commit group `bundle-metadata`, depending on T8.7) and T8.9 (the icon, commit group `app-icon`, depending on T8.8).
  - Phase 8's manual verification becomes T8.10, adding a check of the bundle's `Info.plist` and the icon.
- **learning.md, dependency-context.json:** spec revision 11 and plan revision 13; the pattern seed still applies unchanged.
- **state.json:** track revision 13; status stays `in_progress`.

## Affected work and provenance

- Execution `2026-11-29T09-48-35-758Z` is at a quiescent boundary: no worker runs, and T6.11 is complete. The open nodes are the six blocked manual verifications (T3.6, T4.8, T5.4, T6.12, T7.7, T8.8) and Phase 9, which can't start until Phases 3 to 8 complete. It's superseded, and a new execution starts with the inherited Autonomous mode and parallel scheduling.
- Every completed task keeps its commit and evidence; nothing is invalidated or reverted.
- T8.8's work is already on the branch in `f349772` and `a24377a`, which the new execution records once it starts. T8.9 waits for the owner's pick; the concepts are prototypes in `.scratch/`, outside Git.
- Phase 8's manual verification moves from T8.8 to T8.10 and is blocked again on the owner's hands-on pass, as are the other five.
- Phase 9's built work, the human-note fix `dbd5d45`, and the list-excerpt fix `77db502` are recorded in the revise after the owner's pass, as the orchestrator directed.

## Review and verification impact

No review cycle exists. Phase 8's verification barrier now also waits for T8.8 and T8.9. The other barriers are unchanged.

## Cascading dependency impact

No Cadre track depends on `desktop-app`, and it declares none.

## Approval

The orchestrator approves this revision under standing rule 4, because it carries out the owner's request of 2026-11-29.
