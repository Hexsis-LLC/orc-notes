# Revision 4: workspace-rename

- Source status: planned
- Target status: planned
- Base commit: 766c92b6f7096c374d551139d205103fe99b71aa
- Previous track revision: 3
- New track revision: 4
- Previous spec revision: 3
- New spec revision: 4
- Previous plan revision: 3
- New plan revision: 4
- Revision commit: pending

## Requested change

On 2026-12-04 the orchestrator relayed review round 2 of PR #107 at `766c92b6`. It found round 1's High and every round 1 Medium and Low fixed, and raised 1 High, 3 Medium, and 7 Low findings, all to be fixed in this revision. The orchestrator decided M3 itself: use an integration branch.

- **H1:** replay sets `received_at` on every workspace it creates or applies (`operations/mod.rs`; `snapshot.rs` on PR #101). With FR-004's ownership refusals in the core's rename, every replayed rename would be refused, and a copy would stop for good.
- **M1:** the earlier-identity rule looked at the workspace's earliest outbox row overall. A machine on S2 as I2, then S1 as I3, then re-added to S1 as I4, would pass the check, and S1 would refuse the rename.
- **M2:** recording the current identity for connections made before the `identity:` keys must be required, whichever track lands first.
- **M3:** a release gate in `release.md` would freeze releases from `main`. Use an integration branch, `track/workspace-rename`, as workspace-delete does.
- **L1 to L7:**
  - the service's documented upgrade rule (build from a tag, upgrade first), against the owner's own setup;
  - stale learning lines on `expect` and on `WORKSPACE_NAME_TAKEN` naming a machine;
  - FR-009 should take the workspace from `details.now`;
  - FR-019 should also move the stored view when `workspaces` returns `former_names`;
  - repin workspace-delete to revision 7, noting that its `operation.part` rewrites don't affect renames;
  - FR-013 against PR #101's store, which takes a name from any machine's create, snapshot, or part;
  - a committed schema 7 snapshot fixture.

## Proposed artifact changes

- `spec.md` revision 4:
  - **H1:**
    - FR-002: refusals 1 and 2 belong to the CLI's write path only.
    - FR-004: gains "Only on the write path". The CLI calls a core function for both ownership checks before the rename, and replay never calls it.
    - FR-012: replay checks the name's validity and that it's free, and makes no ownership check.
    - AC-003 renames the received workspace by replay. AC-006 adds a rename replayed into a workspace with `received_at` set.
  - **M1:** FR-004 defines the current service's identities (current, recorded with this service, or unrecorded). It counts the earliest outbox row among them only, and gives the S2, S1, re-added example. AC-002 covers the example.
  - **M2:** FR-004 makes the record for older connections required, whichever track lands first. The Dependent-track impact for workspace-delete says so.
  - **M3:**
    - new FR-024, "The integration branch": the branch, what merges into it, the one pull request after AC-010 and phase 3, releases from `main` meanwhile (a hotfix included), Cadre on the branch per workspace-delete's wisp, and why no build-script check is needed;
    - FR-016's release gate becomes "Kept off `main` until proven";
    - FR-023 replaces the `release.md` line with what the pull request says about the release notes;
    - the goal, scope, Dependencies, Settled, risks, and AC-010 follow.
  - **L1:** FR-016 says the deploy guide's rule is to build from a tag and upgrade the service first. The owner's service redeploying from `main` is their setup, and the release notes say to upgrade the service first.
  - **L3:** FR-009 takes the workspace from `details.now`, wherever the former name came from. AC-005 covers a reference outside any repository.
  - **L4:** FR-019 also moves the key on a `workspaces` card's `former_names`.
  - **L6:** FR-013 applies the first-sender rule to every source of a name (create, snapshot, part, rename), as recommended over limiting the claim. A create, snapshot, or part from another machine is stored and sets no name. AC-008 and the `sync-service` impact follow.
  - **L7:** FR-016, AC-007, and AC-010 read a committed schema 7 snapshot fixture.
- `plan.md` revision 4:
  - Before phase 1: create `track/workspace-rename`. Phases 1 to 4 run in its checkout, with merges from `main` and Cadre conflict rules.
  - T1.2 captures the schema 7 fixture first, puts the ownership checks in their own function, and uses the per-service earlier-identity rule with the required record. The refusal log's lookup moves to T1.3.
  - T1.3 calls the ownership check before the core rename, and logs `WORKSPACE_RENAMED` refusals from `details.now`.
  - T1.4 tests a replay into a workspace with `received_at` set. T1.5 uses the fixture.
  - T1.6 drops the `release.md` gate. T2.1 applies the first-sender rule to every source of a name. T2.2 uses the fixture, and no longer removes a gate.
  - **A new phase 4, "The pull request to main"** (depends on P2 and P3), opens the one pull request (T4.1) and has its manual verification (T4.2). The track-level verification becomes phase 5 (T5.1), after the merge.
- `learning.md`:
  - counters;
  - the actionable-refusals and core-invariant-guards rows (L2, H1);
  - workspace-delete repinned to revision 7 on `wd/p1-core-cli`, with its `operation.part` rewrites not touching renames (L5);
  - the `sync-envelope-strict` and `sync-replay-checks-again` constraints (L1, L2);
  - the snapshot, ownership, and table-map constraints;
  - a review round 2 section.
- `dependency-context.json` and `state.json`: counters.

## Affected work and provenance

None. The track is `planned`, and no execution has started.

## Review and verification impact

Phase 1's manual verification no longer checks a release gate. Phase 2's checks AC-010's copy tests. A new phase 4 adds the orchestrator's last check before the merge. The owner's track-level check moves to phase 5, after the merge. No completed work is affected.

## Cascading dependency impact

No track declares a dependency on `workspace-rename`. The Dependent-track impact on `workspace-delete` gains the per-service identity rule and the required record for older connections, which the orchestrator is sending to that track too. The impact on `sync-service` gains the first-sender rule for every source of a name in phase 3's store. No other track's artifacts change in this revision.

## Approval

Pending. The orchestrator approves review remediation within the spec under the owner's standing rules, and decided M1 and M3 itself.
