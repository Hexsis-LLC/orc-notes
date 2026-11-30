# Revision 16: desktop-app

- Source status: in_progress
- Target status: in_progress
- Base commit: c5d8b0665fbcae0c530b79a48266869e5cd96de8
- Previous track revision: 15
- New track revision: 16
- Previous spec revision: 13
- New spec revision: 14
- Previous plan revision: 15
- New plan revision: 16
- Revision commit: pending

## Requested change

Review round 1 of PR #22 (review 6103959251, M1 and L10) found that the NFR-005 hand check doesn't support "completed", and that the spec's header still reads "Revision: 4 / Status: proposed". The orchestrator approved the fix under standing rules 2 and 5:

- Correct the record so it holds only what was measured: in a debug build at launch, the 1,000-entry list was drawn 0.6 to 0.7 s after the window appeared, on warm runs. The method was timed window captures of a second `tauri dev` on the seeded reference workspace.
- Say where the figure of 1.0 to 1.3 s came from. It was a misstatement in my report: the first, cold run showed rows between +1 and +2 s after the window appeared, and the warm runs 0.6 to 0.7 s. No record holds 1.0 to 1.3 s.
- Move what wasn't timed to the first Homebrew release, beside T10.1: a filter keystroke within 200 ms, the chain highlight, and opening the workspace on a release build. Issue #46 tracks them with AC-030.
- Don't call those parts passed.

## Proposed artifact changes

- **spec.md (revision 14):**
  - The header reads revision 14 and approved.
  - A scope note records the correction and the move.
  - NFR-005 adds that its three targets a person sees are checked by hand on the first Homebrew release's build, with AC-030 (#46), recording each start and end point and every run.
- **plan.md (revision 16):**
  - The header reads spec revision 14 and plan revision 16.
  - T9.5, T9.6, and T9.7 carry their verified commits, `dbd5d45`, `77db502`, and `8a5f179`, and Phase 9 its completion commit, `8a5f179`. These are copied from execution `2026-11-29T17-09-11-032Z`.
  - Phase 9's outcome states what T9.3 and T9.7 timed and what they didn't. It records that the launch-time filter was compared with the wrong target, explains the 1.0 to 1.3 s misstatement, and moves the rest to T10.1.
  - Phase 10 adds step 9, timing NFR-005's targets on the release build with their start and end points, and names issue #46.
- **learning.md, dependency-context.json:** spec revision 14 and plan revision 16. The pattern seed still applies unchanged.
- **state.json:** track revision 16, and the status stays `in_progress`.

## Affected work and provenance

- Execution `2026-11-29T17-09-11-032Z` is at a quiescent boundary: no worker runs, Phases 1 to 9 are complete, and the only open node is T10.1, blocked on the first Homebrew release. It's superseded, and a new execution starts with the inherited Autonomous mode and parallel scheduling.
- Every completed task and phase keeps its commit and evidence, and nothing is reverted. T9.7's journal record stays as written, because journals are history. This revision, the corrected plan, and issue #46 are the authority:
  - its "1,000-entry hand check" counts only for the debug-build launch timing;
  - its comparison with NFR-005's 1 s target doesn't count as meeting it.
- The review fixes since revision 15 are product commits on the branch, not plan tasks. They answer review round 1 and need no plan change.

## Review and verification impact

No Cadre review cycle exists. T10.1 now also times NFR-005's targets on the release build. Phase 9's verification stays complete, but the NFR-005 targets it didn't time are no longer counted as checked.

## Cascading dependency impact

No Cadre track depends on `desktop-app`, and it declares none. Track `release-homebrew`, in PR #44 and outside this checkout, carries the clean-install test that T10.1 relies on.

## Approval

The orchestrator approves this revision under standing rules 2 and 5, as the fix for review 6103959251's M1 and L10.
