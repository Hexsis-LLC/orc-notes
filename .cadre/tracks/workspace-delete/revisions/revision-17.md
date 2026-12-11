# Revision 17: workspace-delete

- Source status: in_progress
- Target status: in_progress
- Base commit: 0f08bd4f66fca3a019ba6af31bdd8d3778b384aa
- Previous track revision: 16
- New track revision: 17
- Previous spec revision: 16
- New spec revision: 17
- Previous plan revision: 16
- New plan revision: 17
- Revision commit: pending

## Requested change

On 2026-12-08 the orchestrator asked for T2.8, phase 2's manual verification, recorded through Cadre's implement checkpoint with the commit markers for T2.4 to T2.7 and phase 2's completion commit. The plan's markers have so far been written only through `revise`, so this revision writes them.

## Choices made

- **Each task's marker is the commit its pull request merged at** on `track/workspace-delete`: T2.4 #148 at `574331a`, T2.5 #149 at `7cd2439`, T2.6 #158 at `83a2071`, T2.7 #162 at `0f08bd4`.
- **T2.8 and phase 2's completion commit are `0f08bd4`,** the head at which the checks ran.
- **The full release dry run wasn't run.** The orchestrator left it out: it builds and installs the app through the owner's Homebrew and touches the release setup, and phase 2's check names only the release gate, which passed.

## Proposed artifact changes

- `plan.md` revision 17: T2.4 to T2.8 checked, each with its commit marker; phase 2's completion commit; the history line.
- `spec.md` revision 17: no change but the revision and its history line.
- `learning.md`: the memory block moves to revisions 17 and 17; phase 2's learning records T2.8's checks and the end state of every table on the service, A, and B.
- `dependency-context.json`: revisions 17 and 17, still no dependencies.
- `state.json`: track revision 17.

## Affected work and provenance

- Execution `2026-12-08T03-50-23-929Z`, started at plan revision 16, records T2.4 to T2.8 and phase 2 complete. This revision supersedes it; phase 4 starts a new execution at revision 17.
- No product file changes.

## Review and verification impact

None to the product. T2.8's checks ran at `0f08bd4`: the two-machine tests and their end state, the release gate, and `task check`.

## Cascading dependency impact

No track depends on `workspace-delete`.

## Approval

Pending the orchestrator's approval of this revision's digest, under the owner's standing rules.
