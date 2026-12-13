# Revision 12: workspace-delete

- Source status: in_progress
- Target status: in_progress
- Base commit: 6a282e9742d2cc287c0668cfea65d31da77cb1d7
- Previous track revision: 11
- New track revision: 12
- Previous spec revision: 11
- New spec revision: 12
- Previous plan revision: 11
- New plan revision: 12
- Revision commit: pending

## Requested change

On 2026-12-04 the orchestrator chose the preferred fix for M2 of the review of #135: move the service's migration backups into the nightly rotation in `/data/backups`, so they age out under `ORCNOTES_SYNC_BACKUP_KEEP` like the nightly ones, matching the owner's "Let them age out", and keep the docs line about off-site volume copies.

## Proposed artifact changes

- `spec.md` revision 12, **NFR-006:** the backup the service takes before an upgrade sits among the nightly backups and ages out with them; only off-site copies of the volume keep a deleted workspace until the admin removes them.
- `plan.md` revision 12: T2.2 notes the change.
- `learning.md`: the memory block moves to revisions 12 and 12, and a note records the choice.
- `dependency-context.json`: revisions 12 and 12, still no dependencies.
- `state.json`: track revision 12.

## Affected work and provenance

- T2.2's service change is on PR #135 at `9f2a3f9`, merged into #136 at `6a282e9`. Nothing else changes.

## Review and verification impact

The re-review of #135 covers it; tests check the backup's place and name, the rotation listing it, and a later nightly backup pruning it.

## Cascading dependency impact

No track depends on `workspace-delete`.

## Approval

Pending the orchestrator's approval of this revision's digest, under the owner's standing rules.
