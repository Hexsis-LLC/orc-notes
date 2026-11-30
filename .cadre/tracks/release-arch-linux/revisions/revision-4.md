# Revision 4: release-arch-linux

- Source status: in_progress
- Target status: in_progress
- Base commit: 5d4644fef1eb6bde3ab08b6c4b3fd06aa2c5de41
- Previous track revision: 3
- New track revision: 4
- Previous spec revision: 3
- New spec revision: 3
- Previous plan revision: 3
- New plan revision: 4
- Revision commit: pending

## Requested change

The orchestrator's direction of 2026-11-30, after review round 1 of #67 (Medium, `README.md`): drop the root README's Arch Linux text from phase 7's pull request, and keep it, with the reviewer's three changes, as a step in phase 8. If phase 7 merged first, the README would say Orc Notes runs on Arch while its commands fail, since `packaging/aur/orc-notes-bin/` doesn't exist until phase 8. The owner's rule is also that README changes go straight to `main`, not through a pull request. The step runs after the first Linux release and its PKGBUILD are on `main`, with `task check` run on the exact commit first.

## Proposed artifact changes

- `plan.md`: plan revision 4; the spec stays at revision 3.
  - Phase 8 gains T8.3: once T8.2's PKGBUILD and `.SRCINFO` are on `main`, prepare the README's Arch Linux text as a commit on top of `main` and run `task check` on that exact commit; once the first Linux release is published, push it straight to `main`, as the owner's rule for README changes allows, and give the orchestrator its SHA. It depends on T8.2 and has its own commit group, `readme-linux`.
  - Phase 8's User Manual Verification becomes T8.4.
  - One revision line under Approval.
  - Phases 5 to 7's completed tasks carry their commit markers, and each phase its completion commit, copied from the execution journal.
- `learning.md`: the Pattern Seed's memory block and revision lines move to plan revision 4. Phase 7 gains "The README's Arch Linux text for T8.3": the README text from `d74f10a`, with the reviewer's three changes (the release's real version as `<version>`, the tray icon only "if the bar shows tray icons", and "On macOS," before the two macOS update paragraphs). The patterns and their hashes are unchanged from refresh `20261130d`, and so is the rest of the phase history.
- `dependency-context.json`: plan revision 4.
- `state.json`: track revision 4.

## Affected work and provenance

- No completed task changes. Phases 1 to 7 keep their tasks, titles, dependencies, commit groups, and commits.
- Phase 8 is pending, so inserting T8.3 renumbers only its pending User Manual Verification, from T8.3 to T8.4.
- Phase 7's README change (`d74f10a`) was undone by `4ad831f`, which restored `main`'s README; the text moves to phase 7's learning for T8.3.
- The execution `2026-11-30T14-04-40-996Z` is superseded at a quiescent boundary: phases 1 to 7 are complete, and nothing is running.

## Review and verification impact

None. The track isn't in review. Phase 8's manual-verification barrier moves to T8.4 and still follows every phase 8 task, and the track-level verification is unchanged.

## Cascading dependency impact

None. No track depends on `release-arch-linux`, and it declares no dependencies.

## Approval

Approved by the orchestrator on 2026-11-30 under the owner's standing rule 2 (review remediation within spec), relayed in this thread, after review round 1 of #67. The orchestrator corrected T8.3: the owner's rule lets README changes go straight to `main`, so the builder pushes the commit after the first Linux release is published, and gives the orchestrator its SHA.
