# Revision 26: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: 178e9198b4a61b4ff02413bb5659e5d512385c47
- Previous track revision: 25
- New track revision: 26
- Previous spec revision: 22
- New spec revision: 23
- Previous plan revision: 25
- New plan revision: 26
- Revision commit: pending

## Requested change

The orchestrator relayed the owner's decision of 2026-12-22. Asked which of 13 open sync issues to fix before 0.7.0, the owner chose "Fix the four (Recommended)", which read: "Two pull requests, at most two review rounds each. The other nine wait until after 0.7.0, and the release notes list the known gaps. #285's lost writes would show up as a conflict, the rule you already chose for moves between services." The four are [#271](https://github.com/Hexsis-LLC/orc-notes/issues/271), [#275](https://github.com/Hexsis-LLC/orc-notes/issues/275), [#277](https://github.com/Hexsis-LLC/orc-notes/issues/277) and [#285](https://github.com/Hexsis-LLC/orc-notes/issues/285). This revision covers #275 and #285, which one pull request fixes; the other two are another builder's.

Both happen when the admin removes a machine from a sync service and adds it to the same service again. What the machine wrote in a linked workspace between leaving and joining stays on it alone, with no conflict (#285), and the machine that first shared the workspace names its new identity as the owning machine while the others name the old one (#275). FR-041 already said each workspace keeps the identity that first shared it as its owning machine; it said nothing of the writes.

The same revision corrects FR-041's **Another service** bullet, which still said the first snapshot of a workspace the new service numbers decides and every later one applies as nothing. Since the owner's decisions of 2026-12-17 and 2026-12-21, as built in [PR #268](https://github.com/Hexsis-LLC/orc-notes/pull/268), the first snapshot of the current switch decides, and what a later one adds is a conflict.

## Proposed artifact changes

- `spec.md`: spec revision 23.
  - FR-012: disconnecting a removed machine leaves sync, and what it wrote in a linked workspace meanwhile is a conflict once it joins the same service again.
  - FR-041's **The same service** bullet: every database names the identity that first shared the workspace, the first sharer's own database included.
  - FR-041, a new bullet, **What a machine wrote after it left sync**: the decision, quoted; what leaving keeps; what joining does; the share that never replaces; no writes, repeated leaving, pausing, another service, and a machine that left with nothing kept.
  - FR-041's **Another service** bullet: the correction above. The rest of the bullet is unchanged but for "of the current switch" where it says which snapshot a sharing machine reaches first.
  - AC-036: checks for the owning machine's name, the conflict, `--redo`, `--drop`, no writes, a pause, and a second return.
  - A revision line for revision 23, which names the known gap [#288](https://github.com/Hexsis-LLC/orc-notes/issues/288).
- `plan.md`: plan revision 26 against spec revision 23.
  - T6.18 is checked, with its commit from execution `2026-12-22T02-32-37-826Z`, `acd1fb94222275edf38b3e304d7a6720318a790e` (PR #268). Its text is unchanged.
  - T6.19 is new: the fix of #275 and #285, test first, in a new commit group, `rejoin-same-service`, depending on T6.11 (the same service under a new identity) and T6.18 (switches and later shares).
  - The manual verification becomes T6.20.
  - A revision line for revision 26.
- `learning.md`: the Pattern Seed moves to spec revision 23 and plan revision 26, with a reassessment line. The patterns and their hashes are unchanged.
- `dependency-context.json`: spec revision 23, plan revision 26.
- `state.json`: track revision 26.
- `executions/execution-2026-12-22T02-32-37-826Z.json`: superseded by this revision.

## Affected work and provenance

- **Completed tasks:** T6.1 to T6.13, T6.17 and T6.18 keep their text, dependencies, commit groups and commits.
- **Pending tasks:** T6.14 to T6.16 keep their numbers, text, dependencies and commit groups. Only the manual verification is renumbered, to T6.20, which also waits for T6.19.
- **Owner decisions:** none is reversed. "Treat disconnecting as a pause" stays whole: rejoining is still a fresh first connect under a new identity. The service still holds the first identity as the owner, on which the delete decision of 2026-12-03 rests.
- **Not covered:** #288, a machine that leaves before it receives the first link of a workspace it shared. It stays open as a known gap.
- **Execution:** `2026-12-22T02-32-37-826Z` is superseded at a quiescent boundary: T6.18 is complete and no task is running. The next execution keeps its modes, phase approval and sequential scheduling, and goes on with T6.19.

## Review and verification impact

None to readiness, since the track isn't in review. Phase 6's manual verification, now T6.20, and phase 8's track check verify FR-012, FR-041 and AC-036 as revised.

## Cascading dependency impact

None in Cadre: no track depends on `sync-service`, and it declares no dependencies.

## Approval

Pending. The orchestrator approves this revision's exact proposal under the owner's standing rules.
