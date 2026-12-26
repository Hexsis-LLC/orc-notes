# Revision 2: workspace-delete

- Source status: planned
- Target status: planned
- Base commit: 03aef89f468f92d6a13ae49e0b14261e27ac667b
- Previous track revision: 1
- New track revision: 2
- Previous spec revision: 1
- New spec revision: 2
- Previous plan revision: 1
- New plan revision: 2
- Revision commit: pending

## Requested change

On 2026-12-03 the orchestrator relayed review round 1 of PR #97 at `03aef89`: 2 High, 4 Medium, and 8 Low findings, all to be fixed in the spec, plan, and learning.

- **H1:** global rows keep the ID of the session that wrote them, and foreign keys are on. These are `instruction_events.session_id`, `instructions.removed_session_id`, and the global rows' `friction_policies.session_id` and `friction_policy_events.session_id`. FR-005 sets them to NULL, and FR-006 and AC-003 treat them as nulled references.
- **H2:** sent outbox rows keep the whole workspace, a sent snapshot included. FR-010 turns every outbox row of the workspace into a placeholder, and FR-011 does the same for received operations.
- **M1:** the coverage test can't find tables with no foreign key or keyed by global ID. It becomes an explicit map of every table, in four kinds, seeded with two workspaces.
- **M2:** a delete queued on a machine the admin then removes would be dropped. The orchestrator decided that `sync disconnect` of a removed connection, and a fresh connect under a new identity, refuse with `SYNC_DELETE_UNSENT`, with `--abandon-deletes`.
- **M3:** the release check is vague and permanent. It now reads four exact markers, the receiver among them, and a new phase removes it after the merge.
- **M4:** Cadre on the integration branch is unspecified. FR-026 states how `implement` bases on and integrates into the branch, where its state lives, how `main` merges in, and what happens at the merge. A wisp before plan phase 1 confirms it.
- **L1 to L8:**
  - five codes and one flag everywhere, where `WORKSPACE_DELETED` takes over, and NFR-004 corrected;
  - FR-002's refusal-log wording, dropping the `retro` claim;
  - "`sync-service` phase N" against "plan phase N";
  - four glossary terms and a sharper Outbox;
  - stale "open question" wording;
  - the spec and plan agreeing on one pull request to `main`;
  - "Orc Notes makes no backup", the docs naming what still holds the data, `secure_delete`, and a checkpoint;
  - Changed notes on "Require a reason for every consequential change" and "Treat disconnecting as a pause".

## Proposed artifact changes

- `spec.md` revision 2:
  - the goal records the orchestrator's three decisions and the "plan phase" and "`sync-service` phase" naming;
  - FR-001 to FR-004: the refusal log's row, the `retro` claim dropped, and no backup;
  - FR-005: the nulled references, `secure_delete`, and the checkpoint;
  - FR-006: the table map;
  - FR-008: where `WORKSPACE_DELETED` takes over;
  - FR-009 to FR-012: every outbox row and received operation become placeholders, and the receiver and erase functions are named;
  - FR-015: the refusals for a removed machine;
  - FR-017: the `abandon_deletes` argument;
  - FR-022: seven Changed notes;
  - FR-023 and FR-024: the codes, the flag, the glossary terms, and the backup docs;
  - FR-025: the exact markers and the check's removal;
  - FR-026 (new): Cadre on the integration branch;
  - NFR-002, NFR-004, NFR-006: corrected;
  - acceptance criteria renumbered AC-001 to AC-019, with new ones for the removed machine (AC-010), the release check and its removal (AC-014), the wisp (AC-016), and the owner's check before the merge (AC-018);
  - the merge order explained under Settled here.
- `plan.md` revision 2:
  - the preamble gains the wisp and the integration branch before phase 1;
  - phase 1: T1.1 records the wisp's result and the decisions, T1.2 builds the nulled references, `secure_delete`, and the table map, and the release check becomes T1.5 with exact markers;
  - phase 2: T2.1 turns every outbox row into a placeholder; T2.3 adds received operations and the table map; T2.4 adds the removed-machine refusals;
  - phase 4 is "Delete in the app, and the pull request to main", with Settings › Sync's refusal;
  - phase 5 (new) removes the release check after the merge;
  - the track-level check becomes phase 6, after a release.
- `learning.md`: the memory block moves to revisions 2 and 2. The seed's three pattern rows and its reference constraints are updated to the settled answers and the review's findings, and a note records the round and the read of Cadre's runtime.
- `dependency-context.json`: revisions 2 and 2, still no dependencies.
- `state.json`: track revision 2.

## Affected work and provenance

None. The track is `planned`, with no execution and no completed task, so tasks are renumbered freely and no commit or journal is affected.

## Review and verification impact

The track wasn't ready for review; PR #97 reviews the track files. The manual checks now come at three points:
- the owner's check before the merge (AC-018, phase 4);
- a check that the release check is gone after the merge (phase 5);
- the owner's real-data check after a release (AC-019, phase 6).

## Cascading dependency impact

No track depends on `workspace-delete`. `sync-service` (in progress) gains notes in Dependent-track impact: its T3.2 and T3.3 meet FR-014's and FR-015's refusals, and its phase 3 must keep received operations so that FR-011 can turn them into placeholders. These are notes for whichever track lands second, not changes to `sync-service`'s spec. `desktop-layout-linux` and `retro-findings` are unchanged from revision 1.

## Approval

Pending the orchestrator's approval of this revision's digest, under the owner's standing rules.
