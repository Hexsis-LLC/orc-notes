# Revision 22: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: 41c1d2448ee58303355fcddd6df39225371c5af7
- Previous track revision: 21
- New track revision: 22
- Previous spec revision: 18
- New spec revision: 19
- Previous plan revision: 21
- New plan revision: 22
- Revision commit: pending

## Requested change

FR-021's notices clause, from the twenty decisions' decision 20, gives a session's next write a `notice:` when another machine edits or removes an instruction pending in it. T6.10 ([PR #240](https://github.com/Hexsis-LLC/orc-notes/pull/240)) gives it for global, harness, and machine instructions, through FR-034's notices of kept instructions. For a workspace instruction in a linked workspace, nothing reaches this machine to give the notice about: replay runs `instructions edit` and `instructions remove` with ADR 0006's `INSTRUCTIONS_PENDING` check, so another machine's edit of one pending here becomes the writer's sync conflict. That goes against decision 18 ("Editing or removing an instruction pending in another machine's session is allowed; that acknowledgement becomes moot") and ADR 0028, which never refuses a write on replay because of a pending instruction. The refusal is on `main` at 17ae00b9 and is filed as [#242](https://github.com/Hexsis-LLC/orc-notes/issues/242). The orchestrator chose on 2026-12-15 to keep decisions 18 and 20 as they stand, and to fix the replay in phase 7, which replays workspace-instruction operations with `expect`, rather than narrow FR-021.

## Proposed artifact changes

- `spec.md`: spec revision 19.
  - FR-021's **Notices** bullet keeps its text, and adds that T6.10 gives the instruction notice for global, harness, and machine instructions, and phase 7 for workspace instructions in a linked workspace, whose replay applies the edit or removal with the acknowledgement moot (#242).
  - AC-018's last clause says the instruction notice is tested in phase 6 for global, harness, and machine instructions and in phase 7 for workspace instructions.
  - A revision line for revision 19.
- `plan.md`: plan revision 22 against spec revision 19.
  - T6.9 and T6.10 are checked, with their commits from execution `2026-12-14T13-08-27-929Z`: T6.9 `d4f4d711d7eb185b6a4b1ee75dbd843d11b3fe00` and T6.10 `41723021f1f4e22894d3fbf907187c5ada33b109`.
  - T7.2 gains replay applying another machine's edit or removal of a workspace instruction pending here (#242), the acknowledgement becoming moot and the session's next write getting FR-021's notice, once, and cites FR-021 and AC-018.
  - A revision line for revision 22.
- `learning.md`: the Pattern Seed moves to spec revision 19 and plan revision 22, with a reassessment line. The patterns and their hashes are unchanged.
- `dependency-context.json`: spec revision 19, plan revision 22.
- `state.json`: track revision 22.
- Outside Cadre, committed before this revision at its base commit: ADR 0004's 2026-12-15 note and the skill's catch-up bullet name the instruction notices for global, harness, and machine instructions and leave workspace instructions to phase 7 (#242); neither says the edit is refused.

## Affected work and provenance

- **Completed tasks:** T6.1 to T6.10 keep their text, dependencies, commit groups and commits. T6.9's commit is on `main`; T6.10's is PR #240's head, not yet merged.
- **Pending tasks:** T7.2 gains one clause; no task is added, removed or renumbered, and the graph is unchanged.
- **Execution:** `2026-12-14T13-08-27-929Z` is superseded at a quiescent boundary: T6.10 is completed and no task is running. The next execution keeps its modes, phase approval and sequential scheduling, and goes on with T6.11, T6.13 and T6.14.

## Review and verification impact

None to readiness, since the track isn't in review. Phase 6's manual verification, T6.17, and phase 7's, T7.8, verify FR-021 and AC-018 as revised.

## Cascading dependency impact

None in Cadre: no track depends on `sync-service`, and it declares no dependencies.

## Approval

Pending. The orchestrator approves this revision's exact proposal under the owner's standing rules.
