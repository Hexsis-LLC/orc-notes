# Revision 6: agent-paper-cuts

- Source status: in_progress
- Target status: in_progress
- Base commit: 288f47ddec90f8582827feca878d57d6b9027f52
- Previous track revision: 5
- New track revision: 6
- Previous spec revision: 5
- New spec revision: 6
- Previous plan revision: 5
- New plan revision: 6
- Revision commit: pending

## Requested change

Review round 1 of [pull request #433](https://github.com/Hexsis-LLC/orc-notes/pull/433) found two places where the track's text and the code differ, and the orchestrator asked for one revision that puts the text right. FR-010 and AC-065 said that every refusal of a skills, sync, or update command makes its claim in the message and the last line alike, but a usage error's message is the argument parser's, so it can't. The design's row for `settled` left out each item's `session`, which AC-064 and the code have.

The same round found that a failed move of the data folder could say in its last line that nothing was changed while its message said that the data was already copied. The code now takes both from what the move knows, and FR-010 says so.

## Proposed artifact changes

- **FR-010**: a usage error of a skills, sync, or update command makes the claim in its last line only. When the data folder can't be moved, or its move can't finish, the message and the last line both make the claim where the move knows that it changed nothing, and neither does otherwise, for every command.
- **AC-065**: the same two points, as something to check.
- `design.md`: `session` in the items of `settled`.
- `plan.md`: the commits of phase 8's completed work, and the revision counters. No task, dependency, or commit group changes.
- `learning.md`: what the fixes of review round 1 taught, and the patterns reassessed. `dependency-context.json` and `state.json`: revision counters.

## Affected work and provenance

Nothing is redone or reverted. Phase 8 is complete at `e5e807ea`, and its review's fixes are in `ebf10107` and `8878fbb2`. Every node of the open execution but P9 and T9.1, which haven't started, is complete, so there is no partial work. The execution is superseded with its records unchanged. Phase 9 runs in a new one with the same modes.

## Review and verification impact

T8.8's evidence stands for the code at `e5e807ea`; the fixes have tests of their own. Phase 9 checks AC-065 as it now reads.

## Cascading dependency impact

None. No track depends on `agent-paper-cuts`, and it declares no Cadre dependency.

## Approval

Pending.
