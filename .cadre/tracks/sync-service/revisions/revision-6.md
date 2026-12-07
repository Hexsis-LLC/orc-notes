# Revision 6: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: 84f17f593e1cbeff7441a024a8cd4eee71ace698
- Previous track revision: 5
- New track revision: 6
- Previous spec revision: 4
- New spec revision: 5
- Previous plan revision: 5
- New plan revision: 6
- Revision commit: pending

## Requested change

The owner asked for two things on 2026-12-04, relayed by the orchestrator. Both are quoted in full in the spec.

- **[#115](https://github.com/Hexsis-LLC/orc-notes/issues/115):** every machine's workspaces in the Workspaces tab and the main views, read-only and labelled with their machine and the agent's session. References copied on one machine open on the machine that owns the workspace. Agents read synced workspaces and see which machine and session own an entry. Writes stay on the owning machine.
- **[#116](https://github.com/Hexsis-LLC/orc-notes/issues/116) and its clarification:** global and harness instructions apply on all the owner's machines. An instruction may also be scoped to one machine, or to one harness on one machine. This reverses part of decision 4.

The owner wants 0.5.1 soon. Phase 4 changes no schema, so it can ship then. Phase 5 needs a schema change, and a schema change strands 0.5.0's snapshots until a snapshot from an older schema is migrated on arrival. `workspace-rename` builds that migration (its FR-016), so phase 5 waits for it, or builds it.

## Proposed artifact changes

- `spec.md`: spec revision 5.
  - **Phases:** the table gains phases 4 and 5, and the old phases 4 and 5 become 6 and 7. Their requirement and criterion numbers don't change.
  - **Rule 5 and decision 4:** each gets a dated Changed note.
  - **Phase 4:** FR-025 to FR-031 cover the decisions and the ADR, where work is held and its owning machine, machine-qualified references and the one resolver, the CLI's reads with `--machine`, `WORKSPACE_ON_OTHER_MACHINE` and `held_on`, an entry's owner, the app's main views over the copies, and reading other machines' instructions.
  - **Phase 5:** FR-032 to FR-036 cover the four scopes and their flags, storage, ownership and sync, applying, numbering by slot, and the upgrade.
  - **Other requirements:** NFR-010 says there's no schema change in 0.5.1, and AC-022 to AC-031 are new.
  - **Also:** FR-019 notes that phase 6 reads one database. Out of scope, Dependencies, and Dependent-track impact name `workspace-locations`, `workspace-rename`, `workspace-delete`, and #114. One Approval line.
- `plan.md`: plan revision 6.
  - **New phases:** phase 4 is T4.1 to T4.6, and depends on P2. Phase 5 is T5.1 to T5.5, and depends on P4.
  - **Renumbered phases:** old phases 4, 5, and 6 become 6, 7, and 8. Their tasks renumber (T4.x to T6.x, T5.x to T7.x, T6.1 to T8.1) with their text, dependencies, and commit groups unchanged, except T6.1, which notes phase 4's reads. Phase 6 depends on P3 and P5.
  - **Commit groups:** each new commit group is fresh, and each is its own pull request to `main`.
  - **Completed tasks:** T3.1 to T3.9 carry their commits from the execution journal.
  - One Approval line.
- `learning.md`: the Pattern Seed moves to spec revision 5 and plan revision 6, with a reassessment line. The patterns and their hashes are unchanged.
- `dependency-context.json`: spec revision 5 and plan revision 6, with no dependencies.
- `state.json`: track revision 6.
- **The execution:** execution `2026-12-03T11-50-39-999Z` is superseded at this boundary, and its node evidence is unchanged.

## Affected work and provenance

- **Completed tasks:** none changes. T1.1 to T1.8, T2.1 to T2.6, and T3.1 to T3.9 keep their IDs, text, dependencies, commit groups, and journal commits.
- **T3.10, phase 3's manual check:** still pending, unchanged. It waits for a release with #114's fix on both machines, which is 0.5.1. That's why phase 4 depends on P2 rather than P3: phase 4 ships in 0.5.1, and the owner checks T3.10 and T4.6 together.
- **Renumbered tasks:** no task of the old phases 4 to 6 has started, so renumbering them loses no provenance.
- **The execution:** no worker runs, and no worktree is assigned. The next execution keeps the modes, phase approval and sequential scheduling, and carries the completed nodes.
- **Issue #114:** the fix is delivered outside this revision. If it lands as a revise of this track before this one is applied, this candidate is staged again on it and gets a new digest.

## Review and verification impact

None to review readiness: the track isn't in review.

- **Phase 4's barrier (T4.6):** the owner's AC-028 on 0.5.1, together with T3.10.
- **Phase 5's barrier (T5.5):** AC-031.
- **The track-level check:** it moves from T6.1 to T8.1, with the same content.

## Cascading dependency impact

No Cadre track depends on `sync-service`, and it declares no dependencies. Impacts on the tracks beside it are gates in the plan and touch points, not dependencies:

- **`workspace-locations` (#113):** none to its plan. Phase 4 builds on its card and its machine-list function after it lands on `main`.
- **`workspace-rename`:** none to its plan now. Its `WORKSPACE_ON_OTHER_MACHINE` and its owning machine are shared. Its former-name rule applies per holder. If phase 5 builds the migration on arrival first, `workspace-rename` takes the next schema number, a plan change for it then.
- **`workspace-delete`:** none to its plan. It shares `WORKSPACE_ON_OTHER_MACHINE`, and a delete removes the workspace from phase 4's cards.

## Approval

Pending. The owner asked for both changes on 2026-12-04. The orchestrator approves this revision's exact proposal under the owner's standing rules.
