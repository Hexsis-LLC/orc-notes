# Revision 24: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: 2318d1147bcf483e377a2cd6646dc6a02af38e7c
- Previous track revision: 23
- New track revision: 24
- Previous spec revision: 20
- New spec revision: 21
- Previous plan revision: 23
- New plan revision: 24
- Revision commit: pending

## Requested change

The orchestrator asked, after [PR #265](https://github.com/Hexsis-LLC/orc-notes/pull/265) (T6.17) merged as `2318d114`, for a test-first task for [#266](https://github.com/Hexsis-LLC/orc-notes/issues/266) in phase 6, before T6.14 to T6.16, since it loses a machine's own session in a 0.7.0 feature.

#266, found by round 1 of #265's review and reproduced on `main` at `41258e25`: after all three machines move from s1 to s2 and back to s1, each connecting to s1 again as a new machine while s1 still lists the old identities, the pc, which links the mac's workspace, loses its own session p1. `session list --all` shows only the mac's s1, a write in p1 fails with `SESSION_NOT_FOUND`, and the pc's `workspace list` still names the mac's original s1 identity as the owning machine. The extra round of #265's review found the pc's database resolving the mac's first s1 identity through its s2 identity to its new s1 identity, though s1 still lists the first one.

The task's acceptance: after s1 to s2 to s1 by all three machines, every machine keeps its own sessions and writes in them, and every database names the same owning machine. It keeps the owner's "Treat disconnecting as a pause" and ADR 0028's rule that an identity the service still lists stays itself whole.

The spec didn't cover the case: FR-041's **Another service** bullet and AC-036 describe a switch to a new service, and neither says what a return to a service the machines were on before keeps. No requirement is dropped, deferred, or narrowed.

## Proposed artifact changes

- `spec.md`: spec revision 21.
  - FR-041's **Another service** bullet keeps its text and gains a last sentence: coming back to a service this machine was on before, after another one, is another service too, a fresh first connect, even while that service still lists the earlier identities of this machine and the others; every machine keeps its own sessions and writes in them, every database names the same owning machine of each workspace, and an identity that service still lists stays itself on every database there (#266).
  - AC-036 keeps its text and gains a last sentence: after every machine moves to another service and back, connecting to the first again as new machines while it still lists their earlier identities, every machine keeps its own sessions and writes in them, and every database names the same owning machine (#266).
  - A revision line for revision 21.
- `plan.md`: plan revision 24 against spec revision 21.
  - T6.13 and T6.17 are checked, with their commits from execution `2026-12-16T16-44-35-976Z`: T6.13 `e5615a9e75e8dc923250065898908a846af2f919` (PR #264) and T6.17 `0b1bc0e1c69a8ba5af912c54f913429f106e11e5` (PR #265). Their text is unchanged.
  - T6.18 is new: #266's fix, test first, in a new commit group, `round-trip-switch`, depending on T6.12 (another service) and T6.17 (identities named across services). It states the outcome and the test, keeps "Treat disconnecting as a pause" and ADR 0028's listed-identity rule whole, and records the choice in ADR 0028.
  - The manual verification becomes T6.19.
  - A revision line for revision 24.
- `learning.md`: the Pattern Seed moves to spec revision 21 and plan revision 24, with a reassessment line. The patterns and their hashes are unchanged.
- `dependency-context.json`: spec revision 21, plan revision 24.
- `state.json`: track revision 24.
- `executions/execution-2026-12-16T16-44-35-976Z.json`: superseded by this revision.

## Affected work and provenance

- **Completed tasks:** T6.1 to T6.13 and T6.17 keep their text, dependencies, commit groups and commits; T6.13's and T6.17's commits are on `main`, through PRs #264 and #265.
- **Pending tasks:** T6.14 to T6.16 keep their numbers, text, dependencies and commit groups. T6.18 is added after T6.17, so no pending task is renumbered but the manual verification, which becomes T6.19 and depends on every sibling task, T6.18 included.
- **"Treat disconnecting as a pause" stays whole.** Its "Another service" bullet makes connecting to another service a fresh first connect, and its Changed notes add forgetting what the machine shared with every service, the new identity counting from 1, and the refusals. A return to a service the machine was on before is still another service and a fresh first connect; T6.18 changes none of that, only which identity each database takes a session's machine and a workspace's owning machine to be afterwards.
- **ADR 0028's listed-identity rule stays whole.** T6.18 says so: once back, every database takes an identity the service lists as itself. The design is the builder's, who records it in ADR 0028 and stops to ask if the rule can't be kept.
- **Execution:** `2026-12-16T16-44-35-976Z` is superseded at a quiescent boundary: T6.13 and T6.17 are completed and no task is running. The next execution keeps its modes, phase approval and sequential scheduling, and goes on with T6.18.

## Review and verification impact

None to readiness, since the track isn't in review. Phase 6's manual verification, now T6.19, also waits for T6.18, and with phase 8's track check verifies FR-041 and AC-036 as revised.

## Cascading dependency impact

None in Cadre: no track depends on `sync-service`, and it declares no dependencies.

## Approval

Pending. The orchestrator approves this revision's exact proposal under the owner's standing rules.
