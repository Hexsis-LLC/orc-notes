# Revision 14: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: 933aab57f983d237d783139ad0b8cc6f049bd61f
- Previous track revision: 13
- New track revision: 14
- Previous spec revision: 11
- New spec revision: 12
- Previous plan revision: 13
- New plan revision: 14
- Revision commit: pending

## Requested change

The round-3 review of PR #206 at `ea072710` found two gaps in revision 13's rule for a new owning machine on another service. The owner chose on 2026-12-13 to fix them in #213 before #206 goes to main. The orchestrator picked both fixes.

1. **Machines can disagree about the new owning machine (M1).** Each machine picks the new owner from its own last read of the old service's machines, and those reads can differ. Suppose owning machine A is removed while it's offline. A still reads itself as listed and shares W on the new service, and B, the first linking machine, shares W too, under the same global ID: two owners. And C, which read the list before A was removed, waits for A's snapshot. Now the new service's order decides. The first snapshot of W it numbers makes its machine W's owning machine there. Every later snapshot of W, from any machine, applies as nothing, logged, and never replaces it. A machine waiting for W's snapshot takes the first one the new service numbered, whichever machine sent it.
2. **References that name the old owning machine stop resolving (M2).** ADR 0025 qualifies references by machine name, and a machine removed and added again keeps its name. After the move another machine owns W, so `orcnotes://mac@W/…` would find nothing. Now a machine that holds W resolves a reference qualified with W's former owning machine by W's global ID.

The review's two Lows change no spec text. "Or retired" and "every machine is on 0.7.0" are ADR 0027's wording, not FR-041's. #213's docs drop the first and use FR-050's "every listed machine" for the second. They land with M1's and M2's ADR 0027, register and glossary text, which follows this revision.

## Proposed artifact changes

- `spec.md`: spec revision 12. FR-041's "Another service" bullet, AC-036, and one Approval line.
- `plan.md`: plan revision 14 against spec revision 12. T6.7's text names both rules, and there is one Approval line. The graph, dependencies and commit groups are unchanged.
- `learning.md`: the Pattern Seed moves to spec revision 12 and plan revision 14, with a reassessment line. The patterns and their hashes are unchanged.
- `dependency-context.json`: spec revision 12 and plan revision 14.
- `state.json`: track revision 14.

## Affected work and provenance

- **Completed tasks:** T6.1 to T6.6 keep their text, dependencies, commit groups and commits.
- **Pending tasks:** both rules are T6.7's, which hasn't started. Neither is built in any PR yet, so no code in the stack changes.
- **Execution:** no execution has run since revision 11 superseded execution `2026-12-12T12-29-34-186Z`. The next one keeps the modes: phase approval and sequential scheduling.

## Review and verification impact

None to readiness: the track isn't in review. T6.7 tests both rules test-first: two machines sharing W on the new service, the first one numbered winning and the later one applying as nothing; a machine waiting for one machine's snapshot taking the other's; and a reference qualified with the former owning machine resolving after the move.

## Cascading dependency impact

None in Cadre: no track depends on `sync-service`, and it declares no dependencies.

## Approval

Pending. The orchestrator approves this revision's exact proposal under the owner's standing rules.
