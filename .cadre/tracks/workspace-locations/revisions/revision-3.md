# Revision 3: workspace-locations

- Source status: in_progress
- Target status: in_progress
- Base commit: d893ca26b9ed963b80308840ac3d2efc9637ff02
- Previous track revision: 2
- New track revision: 3
- Previous spec revision: 2
- New spec revision: 3
- Previous plan revision: 2
- New plan revision: 3
- Revision commit: pending

## Requested change

Merging `main` with the workspace rename (#138, schema 8) into PR #122 on 2026-12-04, as the orchestrator asked, failed the rename's test `rename_operation::given_another_machines_workspace_received_here::when_its_former_name_is_linked_in_a_checkout::then_its_advice_links_the_new_name`. It replays machine A's operations into machine B's own database, as sync phase 4 will. A's `workspace.locate` then set B's `repo_root` to A's checkout, so `workspace link` on B was refused as already linked. The fix (`d893ca2`) keeps a sender's location under its own `location:<gid>` row, read last, and never sets `repo_root` or the `folder:` key. FR-004's wording still named those.

## Proposed artifact changes

- `spec.md` revision 3: FR-004 says replay keeps the sender's location under `location:<gid>`, read after `repo_root` and the `folder:` key, and never sets either.
- `plan.md` revision 3: no task added or changed; T3.1 to T3.3 carry their commit markers; T3.4 and phase 4 stay pending.
- `learning.md`, `dependency-context.json`, `state.json`: revisions 3.

## Affected work and provenance

No completed work is invalidated. T3.1's commit (`77903fd`) wrote `repo_root` on replay; the merge commit `d893ca2` changes that additively. The execution `2026-12-04T13-49-51-750Z` is superseded with T3.1 to T3.3 completed and T3.4 pending; a new execution continues from T3.4.

## Review and verification impact

None beyond T3.4's check of CI on the pushed head, which now includes `d893ca2`.

## Cascading dependency impact

No track depends on this one. #115's phase 4 reads a received workspace's location from `location:<gid>`.

## Approval

Pending the orchestrator's approval of this digest.
