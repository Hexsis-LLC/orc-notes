# Revision 3: workspace-delete

- Source status: planned
- Target status: planned
- Base commit: a2d4adbd391c857df2689c4968891af9a165d48a
- Previous track revision: 2
- New track revision: 3
- Previous spec revision: 2
- New spec revision: 3
- Previous plan revision: 2
- New plan revision: 3
- Revision commit: pending

## Requested change

On 2026-12-03 the orchestrator relayed review round 2 of PR #97 at `a2d4adb`: 0 High, 2 Medium, and 8 Low findings, all to be fixed. Round 1's H2, M2, M3, M4, L1, L3, L5, and L6 were found fixed.

- **N1:** machine-level operations written in the deleted workspace's sessions name the session in their body and effects: a global or harness instruction's change, a global friction policy's change, and `machine add`. The orchestrator decided they stay whole, as the machine's global history. NFR-006 and AC-005 carve them out, a test proves the carve-out is exactly that, and the owner can choose ID-only recording later.
- **N2:** AC-018 couldn't run as written, because the app is single-instance and plain HTTP works only on loopback. The orchestrator decided the setup: this Mac's app as machine A, a second CLI with its own data folder as machine B, and a service on loopback. AC-018 spells out the steps.
- **N3:** the table map leaves out `sqlite_%`, gives five mixed tables a kind per row group, and places `sync_outbox` and `sync_state` from plan phase 1. Plan phase 1 refuses a shared workspace with a temporary `WORKSPACE_SHARED` until T2.1.
- **N4:** a `Person` command logs its refusals with no locator; AC-001 is kept.
- **N5:** the term "Placeholder", on Fog item's Avoid list, becomes "Erased operation", matching `operation.erased`.
- **N6:** AC-015 says "the six Changed notes FR-022 names, plus any the agreement search finds". Revision 2's "seven" counted the search's notes as one; that record stays as written.
- **N7:** the wisp runs in a throwaway `git clone` in a temporary folder with a dummy track, deleted afterwards, keeping only the result.
- **N8:** the final review round of the pull request to `main` runs after T4.5 and phase 4's completion commit, and is a full round.
- **N9:** `--abandon-deletes` is person-only, with typed names, and says the workspace stays for good. A new task, T2.5, files a follow-up issue for an admin erase in the service's web UI.
- **N10:** the old data folder the rename kept joins what can still hold the data.

## Proposed artifact changes

- `spec.md` revision 3: the orchestrator's decisions, and these requirements:
  - FR-002: the locator;
  - FR-006: `sqlite_%` left out, row groups, and the outbox placed;
  - FR-010: the machine-level operations, and the temporary `WORKSPACE_SHARED`;
  - FR-014 and FR-015: `--abandon-deletes` person-only, and the follow-up;
  - FR-024: the rename's backup folder, and "Erased operation";
  - FR-025: the final round;
  - FR-026: the wisp's clone;
  - NFR-006, AC-005, AC-009, AC-010, AC-015, and AC-018 to match;
  - the term renamed throughout.
- `plan.md` revision 3:
  - the wisp's clone;
  - T1.2: the map's row groups and the temporary refusal;
  - T2.1 removes the refusal and covers the machine-level operations;
  - T2.4: `--abandon-deletes` person-only, and the carve-out test;
  - T2.5 (new): the follow-up issue, with the manual verification now T2.6;
  - T4.2: Settings › Sync's typed names;
  - phase 4's manual verification follows AC-018's steps;
  - T4.4: the final full round after T4.5 and the completion commit.
- `learning.md`: the memory block moves to revisions 3 and 3; the term is renamed; a note records round 2.
- `dependency-context.json`: revisions 3 and 3, still no dependencies.
- `state.json`: track revision 3.

## Affected work and provenance

None. The track is `planned`, with no execution and no completed task, so the new T2.5 renumbers phase 2's manual verification to T2.6 freely.

## Review and verification impact

PR #97 reviews the track files, and a third round follows this revision. AC-018's steps are now runnable on one Mac. The final review round of the integration branch's pull request moves after phase 4's manual verification and completion commit.

## Cascading dependency impact

No track depends on `workspace-delete`, and none changes. `sync-service`'s notes in Dependent-track impact are unchanged, apart from the renamed term.

## Approval

Pending the orchestrator's approval of this revision's digest, under the owner's standing rules.
