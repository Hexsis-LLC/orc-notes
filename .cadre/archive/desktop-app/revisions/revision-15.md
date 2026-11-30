# Revision 15: desktop-app

- Source status: in_progress
- Target status: in_progress
- Base commit: 8a5f1799df8706b344a9f1367eea48a7550d2ac8
- Previous track revision: 14
- New track revision: 15
- Previous spec revision: 12
- New spec revision: 13
- Previous plan revision: 14
- New plan revision: 15
- Revision commit: pending

## Requested change

The orchestrator relayed the owner's sign-off of 2026-11-29 on the hands-on pass, and the owner's correction the same day: "I will use the app once the brew install version comes in. … After that, all testing will be done through a release in brew. I will not be testing the local dev versions." It asked to record Phase 9 (T9.1 to T9.4) and two fixes made since, `dbd5d45` and `77db502`, and to move the track-level check, T10.1, to the first Homebrew release.

## Proposed artifact changes

- **spec.md (revision 13):**
  - The scope note records the move.
  - AC-030 is given on the first Homebrew release, which the owner installs with Brew and track `release-homebrew`'s clean-install test covers, instead of a local `.app` in `/Applications`, and drops its `task app:dev` step, since the owner won't test local builds.
- **plan.md (revision 15):**
  - The six manual verifications T3.6, T4.8, T5.4, T6.12, T7.7, and T8.11 carry their verified commit, `e631b7d`, on the owner's sign-off, and Phases 3 to 8 their completion commit, `e631b7d`.
  - T8.10 and T9.1 to T9.4 carry their verified commits, `4b3755d`, `7b3db93`, `e3034bc`, `b9c207f`, and `6343547`.
  - Phase 9 gains T9.5 (structured human notes shown well, commit group `human-note-shape`) and T9.6 (the list's preview of a structured note, commit group `list-excerpt`), whose work is already on the branch in `dbd5d45` and `77db502`; its manual verification becomes T9.7.
  - Phase 10's outcome is the Homebrew release: the owner installs with Brew, `release-homebrew`'s clean-install test covers the install, and the steps run on the owner's real workspace.
- **learning.md, dependency-context.json:** spec revision 13 and plan revision 15; the pattern seed still applies unchanged.
- **state.json:** track revision 15; status stays `in_progress`.

## Affected work and provenance

- Execution `2026-11-29T14-40-13-698Z` is at a quiescent boundary: no worker runs, Phases 1 to 8 are complete, T9.1 to T9.4 are complete, and the open nodes are T9.5 (the manual verification) and T10.1. It's superseded, and a new execution starts with the inherited Autonomous mode and parallel scheduling.
- Every completed task and phase keeps its commit and evidence; nothing is invalidated or reverted.
- T9.5 and T9.6 record `dbd5d45` and `77db502` in the new execution. T9.7 records the automated checks, the axe-core runs, the screenshots, the owner's sign-off, and the 1,000-entry hand check. T10.1 waits for the first Homebrew release.

## Review and verification impact

No review cycle exists. Phase 9's verification barrier now also waits for T9.5 and T9.6. The track-level verification moves to the Homebrew release.

## Cascading dependency impact

No Cadre track depends on `desktop-app`, and it declares none. Track `release-homebrew`, outside this checkout, carries the clean-install test that T10.1 relies on.

## Approval

The orchestrator approves this revision under standing rule 2, carrying out the owner's sign-off and correction of 2026-11-29.
