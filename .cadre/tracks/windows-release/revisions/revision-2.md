# Revision 2: windows-release

- Source status: in_progress
- Target status: in_progress
- Base commit: 9e6c95bf45e74a0338d0d4d93dd60fef8a8da05e
- Previous track revision: 1
- New track revision: 2
- Previous spec revision: 1
- New spec revision: 2
- Previous plan revision: 1
- New plan revision: 2
- Revision commit: pending

## Requested change

The owner decided two things on 2026-12-25, relayed by the orchestrator:

1. Releases will be built on GitHub Actions: "move all our builds into GitHub CI; make it protected; use GitHub Secrets; approval by me only, or repository owners rather." Another builder does that on the branch `ci-release`, calling this track's scripts.
2. The release is 0.8.0, not 0.7.1, because project linking ships in it too.

## Proposed artifact changes

- `spec.md` revision 2:
  - The goal quotes the owner and names `ci-release`.
  - FR-012: `build-windows.sh` also works on a clean GitHub Windows runner, with nothing placed by hand. Its interface is unchanged.
  - FR-016: `release.md` covers only this track's scripts, their files, and their refusals. The order for a machine shared by Windows and Arch is dropped, since `ci-release` rewrites how a release is cut.
  - FR-018, the goal, and the scope: version 0.8.0.
  - Out of scope: the release workflow is `ci-release`'s, and "a Windows CI job" now reads "a CI job that runs the tests on Windows".
- `plan.md` revision 2: T1.4 follows T1.1, the branch is pushed once T1.4 is committed, and T1.5 sets 0.8.0. No task, dependency, or commit group changes.
- `learning.md`, `dependency-context.json`, and `state.json`: counters.

## Affected work and provenance

No task has a commit. Execution `2026-12-25T02-29-25-320Z` had only started phase 1 and is superseded. T1.1's change is uncommitted in the working tree, isn't affected by this revision, and is kept: it is staged for approval beside this revision and committed under the new execution.

## Review and verification impact

None. AC-007 still has the owner's PC build the pull request's head. No verification is added or removed.

## Cascading dependency impact

No track depends on `windows-release`. `ci-release` uses its scripts and takes them from the pushed branch.

## Approval

Pending. The orchestrator approves it in the delegating thread under the owner's standing rules.
