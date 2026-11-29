# Revision 4: strict-cli

- Source status: in_progress
- Target status: in_progress
- Base commit: 57dfe494e7ab3e8548f20be2bba9684bb785da25
- Previous track revision: 3
- New track revision: 4
- Previous spec revision: 3
- New spec revision: 4
- Previous plan revision: 4
- New plan revision: 5
- Revision commit: pending

## Requested change

The final full review round of PR #27 at `07305d4` found 0 High, 3 Medium, and 8 Low (reviews 6101547851, 6101549984, 6101552819). The owner decided to fix all of them now. The orchestrator set the fixes under standing rules 2 and 5, and required that every refusal's advice lead to a sequence that works, proven for each Medium by a test that follows the advice to the end:

- **Medium 1 (6101547851):** `entry restore` and `entry unlink` pointed at each other for a deleted entry under a reopened blocker. `entry unlink` now acts on a deleted entry of the acting session.
- **Medium 2 (6101547851 and 6101552819, the same bug):** guards counted entries of deleted sessions and gave advice that named entries no read can reach. When the entry in question belongs to a deleted session, the refusal names the session and gives a sequence that works from the acting session; the children branch behaves the same way.
- **Medium 3 (6101552819, already on `main`):** `session restore` picked the most recent of several deleted sessions of one name. `session start` is refused while a deleted session holds the name; a database that already holds several gets a clear refusal and `--deleted-at` to pick one.
- **Lows:** dismissed fog of a deleted or moved entry in `map`; a reason on `entry restore`; a merge keeping the source status's reason mark; `--human-notes` refused when unused or empty; a close instruction acknowledged only after a refused close stored it; the closed-standard-output note; the refusal printed when a notice write fails; a dangling `.git` symlink refused.

## Proposed artifact changes

- `spec.md` (revision 4): FR-010 (a refusal still reaches standard error when the notice write fails; a closed standard output can't be detected), FR-014 (`SESSION_EXISTS` on `session start` while a deleted session holds the name; `session restore --deleted-at` for several deleted sessions of one name), FR-015 (a `.git` symlink too), FR-016 and FR-017 (a close instruction can be acknowledged only once a refused close stored it), FR-020 and FR-023 (refusals over an entry of a deleted session name the session and give a working sequence; `entry restore` requires `--reason`), FR-026, FR-027 (`entry unlink` on a deleted entry), FR-028 (dismissed fog of a deleted or moved entry in `map`), FR-037 (a merge keeps the source status's reason mark), FR-047 (`--human-notes` refused when unused or empty); AC-013, AC-019, and AC-056 amended; AC-065 to AC-069 added.
- `plan.md` (revision 5): Phase 16 marked complete with its commits. New Phase 17 (review remediation 4: entries, links, and workflows; T17.1 to T17.7) and Phase 18 (review remediation 4: sessions, instructions, and output; T18.1 to T18.6), both depending on P16 and runnable in parallel. The pending track-level verification (old Phase 17, T17.1) becomes Phase 19 (T19.1). Completed phases 1 to 16 are unchanged.
- `learning.md`, `dependency-context.json`: revision counters only. `state.json`: track revision 4.

## Affected work and provenance

No completed task changes; phases 1 to 16 keep their commits. Each new task has its own commit group, so each finding lands in its own commit; T17.2 covers the one bug two reviews reported. No schema change. JSON changes: `details.deleted_sessions` on the refusals of T17.2, `details.deleted` on the ambiguous restore refusal of T18.1, the new `--deleted-at` and required `--reason` flags, and dismissed fog of a deleted or moved entry appearing among a map's top-level fog.

## Review and verification impact

The active execution `2026-11-29T04-25-03-547Z` (Phase 16 complete, the track-level verification not started) is superseded at this quiescent boundary; a new execution runs the revised graph. One review of only the fix commits follows, then track-level verification and the owner's completion approval.

## Cascading dependency impact

None: no track depends on `strict-cli`. The desktop-app branch merges this branch; it reads the map's fog and may show the new refusal details. Nothing it stores changes.

## Approval

Orchestrator approval under standing rule 2 requested for the exact proposal digest.
