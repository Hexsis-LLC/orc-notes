# Revision 5: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: 7bb84c1b85190fb83057db25ef0dcea0bad51377
- Previous track revision: 4
- New track revision: 5
- Previous spec revision: 3
- New spec revision: 4
- Previous plan revision: 4
- New plan revision: 5
- Revision commit: pending

## Requested change

On 2026-12-03 the owner asked for a "Sync now", so it's approved scope:

- Settings › Sync on a connected machine gets a Sync now button. It sends the queued operations and fetches new ones right away, skipping the 30-second wait after a failure.
- It shows what happened: sent N and received M, or why it couldn't, such as the service not answering.
- The CLI gets the same as `orcnotes sync now`, following the strict-CLI rules: refusals with codes, and the skill updated.

The plan's design doesn't argue against the CLI command. A CLI that keeps no state between calls can still send and fetch on request, and the cursor moves in the transaction that applies the fetched operations, so a CLI run beside the app's sync worker applies nothing twice. Decision 10's automatic catch-up before every command stays in phase 4 (FR-021); `sync now` is the explicit form that phase 3 needs for the person and for agents.

## Proposed artifact changes

- `spec.md`: spec revision 4. FR-024 says what Sync now does in the app and the CLI: send everything queued, fetch and apply the rest after the cursor, ignore the 30-second skip after a failed send, report the counts or the reason, and record no operation. It names the refusals `SYNC_NOT_CONNECTED` (new), `SYNC_SERVICE_UNREACHABLE`, and `SYNC_MACHINE_REMOVED`. It adds `sync_now` to ADR 0007's pinned lists beside FR-013's three, and amends the skill and ADR 0004. AC-021 is its acceptance criterion. One revision line under Approval. No other requirement changes; FR-013 keeps its text, and FR-024 says what it adds.
- `plan.md`: plan revision 5, against spec revision 4. Phase 3 gains T3.9, Sync now, test first, depending on T3.5 (the CLI's send and its 30-second skip) and T3.6 (the app's sync worker and the apply), in a new commit group, `sync-now`. Phase 3's manual verification moves from T3.9 to T3.10, and phase 3's outcome names Sync now and has the owner use it on each machine. T2.6 and phase 2's completion carry `b14956e05bf6c0abfd1756e67447ae3c7006acab`, as the execution journal records them. One revision line under Approval.
- `learning.md`: the Pattern Seed's memory block and revision lines move to spec revision 4 and plan revision 5. The actionable-refusals row lists `SYNC_NOT_CONNECTED`. The patterns and their hashes are unchanged.
- `dependency-context.json`: spec revision 4, plan revision 5; no dependencies.
- `state.json`: track revision 5.
- `executions/execution-2026-12-03T10-25-48-619Z.json`: superseded at this quiescent boundary, with its node evidence unchanged.

## Affected work and provenance

- No completed task changes. T1.1 to T1.8 and T2.1 to T2.6 keep their IDs, titles, dependencies, commit groups, and journal commits. T2.6 was recorded passed on 2026-12-03, with two parts not checked, and phase 2 completed at `b14956e`.
- No phase 3 task has started. T3.1 to T3.8 keep their IDs, text, dependencies, and commit groups. The only renumbering is the pending manual verification, from T3.9 to T3.10.
- Execution `2026-12-03T10-25-48-619Z` is superseded at a quiescent boundary: P2 is complete, P3 is pending, and no worker runs. The next execution starts phase 3 at T3.1 with the same modes: phase approval and sequential scheduling.

## Review and verification impact

None. The track isn't in review. Phase 3's manual verification, now T3.10, covers Sync now with the rest of the phase, and still needs the owner and a release on both machines. The other phase barriers and the track-level barrier are unchanged.

## Cascading dependency impact

None. No track depends on `sync-service`, and it declares no dependencies.

## Approval

Pending. The owner asked for Sync now on 2026-12-03; the orchestrator approves this revision's exact proposal under the owner's standing rules.
