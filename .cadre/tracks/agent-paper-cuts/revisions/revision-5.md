# Revision 5: agent-paper-cuts

- Source status: in_progress
- Target status: in_progress
- Base commit: c66bad709da2e963d28c471bbcc13190b55b27f5
- Previous track revision: 4
- New track revision: 5
- Previous spec revision: 4
- New spec revision: 5
- Previous plan revision: 4
- New plan revision: 5
- Revision commit: pending

## Requested change

The final check (T7.1) found that all 19 acceptance criteria hold, and that FR-020's first clause doesn't: outside a repository no printed command carries `--workspace`, and a refused read of another machine's copy advises commands that read this machine. The orchestrator asked for one last pull request that puts this right, with one more fault, four unclear texts, and a look for a test that the check didn't confirm (there is one, in the walk of AC-020; it gains one of its own). FR-003 also lacked two points from round 1 of the review of [pull request #417](https://github.com/Hexsis-LLC/orc-notes/pull/417).

## Proposed artifact changes

- **FR-020 and FR-021**: a printed command keeps the `--workspace` and `--machine` the running command was given, where it takes them. Nothing stored or synced holds them.
- **FR-010**, and its list of refusals that commit: a refusal of a skills, sync, or update command makes the claim where it knows that nothing changed, in its message and its last line alike.
- **FR-005**: the refusal of an outcome gives the commands first, and speaks of several items only when several were named.
- **FR-003**: a question that a finished blocker displaced comes at the next checkpoint, and a line already asked about doesn't come back. The code does both since phase 1.
- **New:** FR-060 (`instructions list` with both flags inside a repository), FR-061 (a write says what it settled, with a new `settled` field in JSON), FR-062 (`HUMAN_NOTE_INVALID` names each comment once), and AC-060 to AC-067.
- **NFR-003** names the new field. The spec's own header said revision 3, and now says 5.
- `design.md`: how the place is added, what a write settled, the last line's mark, and three rejected alternatives.
- `plan.md`: the commits of the completed work of phases 2 to 7, then phase 8 with the delivery and phase 9 with a new final check. Phases 1 to 7 keep their titles, tasks, dependencies, and commit groups.
- `learning.md`, `dependency-context.json`, `state.json`: revision counters, and the patterns reassessed.

## Affected work and provenance

Nothing is redone or reverted. Every node of the open execution is complete, so there is no partial work. The execution is superseded with its records unchanged, and phase 8 starts in a new one with the same modes.

## Review and verification impact

T7.1 stands as evidence for the code at `5aad25ee`. Phase 9 checks what phase 8 changes. The track's review follows it.

## Cascading dependency impact

None. No track depends on `agent-paper-cuts`, and it declares no Cadre dependency.

## Approval

Pending.
