# Revision 2: workspace-locations

- Source status: in_progress
- Target status: in_progress
- Base commit: 55d6d0e01b7f192d3e22cdc560dbd54989ccf162
- Previous track revision: 1
- New track revision: 2
- Previous spec revision: 1
- New spec revision: 2
- Previous plan revision: 1
- New plan revision: 2
- Revision commit: pending

## Requested change

On 2026-12-04 the orchestrator relayed review round 1 of PR #122 at `55d6d0e0`: CI green, 0 High, 3 Medium, 8 Low, all to be fixed in one push. Two findings change the spec:

- **M3:** #113's point 3 said the app should show which machine an entry was written on. The orchestrator decided that showing which machine and session own an entry is #115's job, whose phase 4 adds `Owner: <session> (<harness>) on <machine>`; this track records it as out of scope. The owner's point 3 asked to verify the tie, which FR-007's tests do.
- **L11:** FR-006 said a row stacks below 480 px; the build stacks below a 640 px cards column, as the 1200 px window's cards column is about 480 px.

The review's other findings change requirements' wording to match its fixes: M2 (count each machine once), L5 (locate only this machine's own workspaces, so `workspace link` records none; ignore a location for a workspace a copy lacks), L6 (machine names fall back to the service's list; unnamed last), L7 (the list after Copy link in the DOM), L8 (a tooltip on a machine's name, and a 640 px screenshot), and L9 (when a stopped 0.5.0 copy restarts). M1, L4, and L10 change the README, the register, and tests only.

## Proposed artifact changes

- `spec.md` revision 2: Out of scope gains the entry owner's display (#115 phase 4) and a received workspace's location (#115). FR-003 drops `workspace link` and leaves received workspaces out. FR-004 ignores a location for a workspace a copy lacks. FR-006 counts each machine once by ID, puts the list after Copy link in the DOM, stacks rows in a cards column narrower than 640 px, adds the name's tooltip and its fallback to the service's list. FR-009 says when a stopped copy restarts. AC-003, AC-005, and AC-006 follow. The #115 impact names its phase 4.
- `plan.md` revision 2: phases 1 and 2 kept, with their commit markers; a new phase 3, review remediation, with three commit groups (`review-sync`, `review-app`, `review-docs`) and its verification; the track-level verification becomes phase 4.
- `learning.md`: the memory block at revisions 2 and 2, and a phase 3 section.
- `dependency-context.json`: revisions 2 and 2, no dependencies.
- `state.json`: track revision 2.

## Affected work and provenance

Phases 1 and 2 stay completed with their commits (`3acca0b`, `5a30cba`, `1f505ec`, `29e227c`, `dda4565`; `981015d`, `21a9588`, `1d92152`). T1.3's recording by `workspace link` (`1f505ec`) is superseded by phase 3's T3.1, an additive change in a new commit; nothing is reverted. The execution `2026-12-04T06-06-58-686Z` is superseded with P1 and P2 completed and P3 (the old track-level verification) pending; a new execution runs phases 3 and 4.

## Review and verification impact

The track was never ready for review. Phase 3 ends with the orchestrator's check of CI on the pushed head, and phase 4 keeps the track-level verification and the owner's look at the screenshots before release.

## Cascading dependency impact

No track depends on this one. #115's planned track gains the entry owner's display and a received workspace's location, which its phase 4 already plans (none here). `sync-service`: none beyond revision 1's note. `workspace-rename` and `workspace-delete`: none.

## Approval

The orchestrator instructed this revision with review round 1 of PR #122 on 2026-12-04, under the owner's standing rule 2 (review remediation within spec), and approves its digest.
