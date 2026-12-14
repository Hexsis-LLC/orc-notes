# Revision 21: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: 36cc99129f3307fce32b2bcdfb6296b7ae60a56f
- Previous track revision: 20
- New track revision: 21
- Previous spec revision: 18
- New spec revision: 18
- Previous plan revision: 20
- New plan revision: 21
- Revision commit: pending

## Requested change

T6.9 holds five features that don't depend on each other: sessions across machines, the CLI's catch-up and `SYNC_UPDATE_REQUIRED`, a fresh connect to the same service, the move to another service, and `MACHINE_UPDATE_REQUIRED` for `workspace link`. Almost none of it is built on `main`. As one commit group it would be one pull request too large to review well. The orchestrator asked on 2026-12-14 for one pull request per task, and for `SYNC_UPDATE_REQUIRED` to cover an operation whose body version is newer than this build reads, as well as an unknown kind, in linked workspaces and copies, a gap the round 1 review of [#228](https://github.com/Hexsis-LLC/orc-notes/pull/228) found. This revision splits T6.9 into five tasks, each its own commit group, and names the body version in the catch-up task.

## Proposed artifact changes

- `plan.md`: plan revision 21 against spec revision 18, with one Approval line.
  - T6.8 is checked, with its commit `71ca78bcacef402108ed18ad05db5e5326bf3272` from execution `2026-12-14T11-09-37-505Z`.
  - T6.9's text is divided among five tasks, each keeping its words:
    - T6.9, `sessions`: session moves, `WORKSPACE_ON_OTHER_MACHINE`, `SESSION_ON_OTHER_MACHINE`, stale sessions, and `--next-by subagent` requiring `--runs-on`. It depends on T6.6 and amends ADRs 0004 and 0005.
    - T6.10, `catch-up`: the CLI's catch-up with no app live inside T6.2's budget, a budget that runs out, `SYNC_UPDATE_REQUIRED` for an unknown kind or a body version newer than this build reads, in linked workspaces and copies, with #228's pinned test moved to the stop once it is on `main`, and the sync notices. It depends on T6.2 and T6.6 and amends ADR 0004.
    - T6.11, `fresh-connect`: a fresh connect to the same service re-recording links, a snapshot of a workspace linked here applying as nothing, and `SYNC_LINKED_UNSENT` with `--abandon-unsent` and `HUMAN_ONLY`. It depends on T6.3 and T6.6 and amends ADR 0004.
    - T6.12, `another-service`: everything T6.9 said about another service, with the replacement backups and their three counts. It depends on T6.11 and amends ADRs 0002 and 0004.
    - T6.13, `link-versions`: `workspace link` refused with `MACHINE_UPDATE_REQUIRED`. It depends on T6.3 and amends ADR 0004.
    - Each updates the skill for its commands and codes.
  - The app task, the interleavings and the rebuild become T6.14 to T6.16. T6.15 depends on T6.5, T6.9 and T6.10, since its streams are session work and include 0.6.0 operations; T6.16 depends on T6.4 and T6.10, whose catch-up its rebuild carries over commands. The manual verification becomes T6.17.
- `learning.md`: the Pattern Seed moves to plan revision 21, with a reassessment line. The patterns and their hashes are unchanged.
- `dependency-context.json`: plan revision 21.
- `state.json`: track revision 21.

## Affected work and provenance

- **Completed tasks:** T6.1 to T6.8 keep their text, dependencies, commit groups and commits. T6.8's commit comes from the execution journal, and #232 delivers it, merged to `main` as `36cc9912`.
- **Pending tasks:** T6.9 to T6.13 replace the old T6.9, which had no work started. The old T6.10 to T6.13 become T6.14 to T6.17 with no other change to their text.
- **Execution:** `2026-12-14T11-09-37-505Z` is superseded at a quiescent boundary: T6.8 is completed and no task is running. The next execution keeps its modes, phase approval and sequential scheduling, and starts with T6.9.

## Review and verification impact

None to readiness, since the track isn't in review. Phase 6's manual verification, now T6.17, also waits for T6.9 to T6.13.

## Cascading dependency impact

None in Cadre: no track depends on `sync-service`, and it declares no dependencies.

## Approval

Pending. The orchestrator approves this revision's exact proposal under the owner's standing rules.
