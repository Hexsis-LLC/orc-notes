# Revision 3: release-deb-rpm

- Source status: in_progress
- Target status: in_progress
- Base commit: db076ce7ae6b31d432f8f822a04f1f938a68a8c4
- Previous track revision: 2
- New track revision: 3
- Previous spec revision: 2
- New spec revision: 3
- Previous plan revision: 2
- New plan revision: 3
- Revision commit: pending

## Requested change

The owner answered review round 1's M1 on 2026-12-02, relayed by the orchestrator: "Always require Linux". `publish-release.sh --publish` must refuse unless the Mac's files and all four Linux files are on the draft with matching digests, with no flag and no Mac-only path, naming `publish-linux.sh` and the Linux build steps. The decision goes in the register with a Changed note on the earlier text that allowed a Mac-only publish, and `release.md` stops describing publishing without the Linux files.

## Proposed artifact changes

- `spec.md` revision 3: FR-001 gains the third register entry; FR-009 requires all four Linux files for `--publish` and limits `publish-linux.sh`'s attach to a published release to releases from before the rule; AC-001 counts three entries; AC-009 pins the refusals, the acceptance, and the mutation check; Additional Information records the answer.
- `plan.md` revision 3: Phase 6 gains T6.5 (the code, tests, decision, and `release.md`), and the pull-request task becomes T6.6 and its verification T6.7. T6.2 to T6.4 carry their commit markers.
- `learning.md`: the memory block moves to revision 3; a short section records the answer.
- `dependency-context.json`: revisions 3 and 3; sources and constraints unchanged.
- `state.json`: track revision 3.

## Affected work and provenance

Phases 1 to 5 and T6.1 to T6.4 keep their commits. T4.2's "all four or none" (`e684eaf`) is narrowed by T6.5's new commit, not reverted. The pending pull-request task, blocked on review, is renumbered T6.6. The superseded execution `2026-12-02T04-24-25-412Z` keeps its evidence, and a new execution runs the revised graph.

## Review and verification impact

The track wasn't ready for review. The change touches only `publish-release.sh`, its tests, and docs, so the container check needn't run again. Round 2 review follows, and the orchestrator runs `task check` on the Mac before merging.

## Cascading dependency impact

None. `release-arch-linux` is completed; the Mac release flow from `release-homebrew` (archived) now waits for the Linux build before publishing, as the owner decided, and this track's `release.md` says so.

## Approval

The orchestrator approved this revision on 2026-12-02 under the owner's standing approval ("my approval of the digest is given here under the owner's standing approval").
