# Revision 3: prune-old-work

- Source status: in_progress
- Target status: in_progress
- Base commit: 8016200d57e881aab1e66d35dedc7447b7dba51d
- Previous track revision: 2
- New track revision: 3
- Previous spec revision: 2
- New spec revision: 3
- Previous plan revision: 2
- New plan revision: 3
- Revision commit: pending

## Requested change

Settle phase 6, two local backups, before it's built: it deletes a person's backups, and FR-018 as written could take the one that leads back to an older release. Mark phase 5 done, and take in the rare cases its review found.

## Proposed artifact changes

- **Spec, FR-018 and AC-010:** the two places (the newest `v<N>`, then another label or version), the daily look alone, what is recognised as a backup of ours, both times for the age, unfinished backups, the `quick_check` before the last whole backup goes, a delete that fails, and the old data folder that stays.
- **Spec, open question 1:** still open. It now says what option (a) costs: 30 days after the last update that changes the schema, or the last connect, a machine has no backup at all.
- **Spec, left out:** the three cases from the review of pull request 390, as issue 366 has them: a clock that was behind, work removed while on another service, and a reminder that comes twice. A clock far ahead can delete old backups early too.
- **Plan:** phase 5 is done, with its commits. Phase 6 leaves issue 28 open and phase 7 finishes it. Phase 6 gets the line for 0.10.0's release notes, and T6.1 the docs and the section on going back with a `v<N>` backup.
- **Learning and dependency context:** phase 5's lesson, and both reassessed for the new revisions. The three patterns still apply, unchanged.
- **Design:** unchanged. It says nothing about local backups, and FR-018 holds the rules.

**The backups of `replace` and `abandon`.** 0.7.0 and 0.8.0 hold code that names backups `backup-replace-` and `backup-abandon-`. No released build reaches it, because all of it hangs on `SHARING`, the cargo feature `sharing` (`crates/orcnotes-core/src/sync/mod.rs:16`), which is off by default (`crates/orcnotes-core/Cargo.toml:16`, `crates/orcnotes/Cargo.toml:19`, `apps/desktop/src-tauri/Cargo.toml:19`) and which no release script turns on (0.8.0: `scripts/release/build-macos.sh:115` and `:168`, `build-linux.sh:130` and `:142`, `build-windows.sh:101` and `:125`). Line numbers below are 0.7.0's, then 0.8.0's where they differ:

- `abandon`, `crates/orcnotes-core/src/sync/snapshot.rs:2110` / `:2122`: made only if `linking`, which is `SHARING && fresh` (`:2095` / `:2107`).
- `replace`, `crates/orcnotes/src/linked.rs:173`: `rejoin` returns before it (`:160`), since `left::any` is false without `SHARING` (`crates/orcnotes-core/src/sync/left.rs:307`).
- `replace`, `crates/orcnotes/src/linked.rs:753`: called only by `arrive` (`:598`), for a route that `route_of` never gives without `SHARING` (`crates/orcnotes/src/copies.rs:808`).

A build made by hand with the feature on could have made them, so they are recognised and treated like the others.

## Affected work and provenance

Phases 1 to 5 and their 19 tasks keep their IDs, titles, dependencies, commit groups, and commits. No work is in progress. T6.1 keeps its ID and commit group, and its text changes. No product commit is reverted.

## Review and verification impact

The track isn't ready for review yet, so nothing is lost there. Each remaining phase keeps its own verification, and the track's verification stays last. The current execution is superseded with its evidence, and phase 6 starts a new one.

## Cascading dependency impact

No track depends on this one.

## Approval

Pending the orchestrator's approval of the exact digest.
