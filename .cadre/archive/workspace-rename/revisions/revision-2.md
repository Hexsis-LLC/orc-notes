# Revision 2: workspace-rename

- Source status: planned
- Target status: planned
- Base commit: 23f0f43e535f221b93b6c48a6a3665fd75d59e9a
- Previous track revision: 1
- New track revision: 2
- Previous spec revision: 1
- New spec revision: 2
- Previous plan revision: 1
- New plan revision: 2
- Revision commit: pending

## Requested change

`task check` failed before the first push of the track: `scripts/check-names.sh` refused two lines of `spec.md` that name the reference scheme from before the rename to Orc Notes, which it allows only on lines listed in `scripts/check-names.allow`. The orchestrator asked that only the track's files be committed, so the lines change rather than the allowlist.

## Proposed artifact changes

- `spec.md` revision 2:
  - the goal's "The app follows a former name" bullet describes the old scheme as "a reference with the scheme from before the rename to Orc Notes (`REFERENCE_SCHEME_RENAMED`)";
  - FR-017 describes it as "references with the scheme from before the rename";
  - the Approval section notes revision 2.
- `plan.md`, `learning.md`, and `dependency-context.json` record spec revision 2 and plan revision 2, since the plan's header names the spec revision. Nothing else in them changes, and the plan's graph is unchanged.
- `state.json`: track revision 2.

The meaning of both lines is unchanged.

## Affected work and provenance

None. The track is `planned`, and no execution has started.

## Review and verification impact

None. No requirement, acceptance criterion, task, or manual verification changes.

## Cascading dependency impact

None. No track declares a dependency on `workspace-rename`, and the wording affects no other track.

## Approval

Pending. The change is wording only, to pass the repository's names check, with no change in meaning. The orchestrator approves it under the owner's standing rules.
