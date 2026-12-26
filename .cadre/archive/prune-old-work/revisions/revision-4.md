# Revision 4: prune-old-work

- Source status: in_progress
- Target status: in_progress
- Base commit: afe03ef5d00bccd820e684e512282a5cde4ef42b
- Previous track revision: 3
- New track revision: 4
- Previous spec revision: 3
- New spec revision: 4
- Previous plan revision: 3
- New plan revision: 4
- Revision commit: pending

## Requested change

Take in the owner's two answers of 2026-12-26, and settle phase 7, old log lines and settled checkpoints, before it's built. Mark phase 6 done, with the rule for a replaced database that its review found.

The orchestrator settled three points the design left open, from the decision's own words: only an open session loses log lines and checkpoints, a quiet one's log may end up empty, and the reads that reach back that far say the rule.

## Proposed artifact changes

- **Spec, open questions:** both closed, in the owner's words. FR-018's 30 days are decided. FR-005 and FR-015 let a removal alone start a round once a week at most, for entries, sessions, log lines, and checkpoints alike, so "Deleted work goes daily either way" is gone.
- **Spec, FR-018:** what a database that was replaced does with the backups from before it.
- **Spec, FR-014:** which sessions, what each age counts from, and everything that stays. New there: a line no checkpoint has covered yet, and what a restore still needs.
- **Spec, FR-019 and AC-012:** new. What the app and the commands say of an old log.
- **Spec, AC-003, 004, 006, 009, and 011, and what is left out:** what log lines and checkpoints add.
- **Plan:** phase 6 is done, with its commits. Phase 7 has three tasks and its verification, and the list of orderings to test. It leaves issue 28 open, because entries that stay still store every version whole.
- **Design, revision 3:** how old log lines and checkpoints are chosen, how a reader knows, three rejected alternatives, and the two answers beside the other decisions. Nothing already built changes.
- **Learning and dependency context:** phase 6's lesson, and both reassessed for the new revisions. The three patterns still apply, unchanged.

## Affected work and provenance

Phases 1 to 6 and their 21 tasks keep their IDs, titles, dependencies, commit groups, and commits. No work is in progress. T7.1 keeps its ID and commit group, and its text changes. T7.2, the phase's verification, becomes T7.4, after the new T7.2 and T7.3. No product commit is reverted.

## Review and verification impact

The track isn't ready for review yet, so nothing is lost there. Phase 7 keeps its own verification, and the track's verification stays last. The current execution is superseded with its evidence, and phase 7 starts a new one.

## Cascading dependency impact

No track depends on this one.

## Approval

Pending the orchestrator's approval of the exact digest.
