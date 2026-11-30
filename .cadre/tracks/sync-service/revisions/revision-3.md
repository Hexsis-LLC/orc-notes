# Revision 3: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: cf6e572cf5ff0a795d9f4be2ce29897f07c32560
- Previous track revision: 2
- New track revision: 3
- Previous spec revision: 2
- New spec revision: 3
- Previous plan revision: 2
- New plan revision: 3
- Revision commit: pending

## Requested change

Review round 3 of PR #68 (Medium, `crates/orcnotes-sync-server/src/web.rs:179`) found that the sign-in rate limit was checked before the secret, so it refused the right secret too: anyone sharing the owner's rate key, through NAT, CGNAT, a VPN, a proxy that hides addresses, or Docker's userland proxy, could keep the owner out. The owner chose "Fix first, I diff, then merge". The fix, `7dfff5a`, compares the secret first and charges the limit only for wrong tries. The orchestrator asked for FR-009 and AC-004 to match, and for the remaining lockout mentions in the spec's FR-002 and in plan task T1.5 to go, where Cadre allows (round 3, Low).

## Proposed artifact changes

- `spec.md`: Revision 3, and these texts only, plus one revision line under Approval:
  - FR-002: the ADR on the admin secret covers "sign-in that never locks" in place of "sign-in lockouts".
  - FR-009: the sign-in rate limit counts wrong tries only; the service compares the secret first, so the right secret always signs in, whoever shares its address.
  - AC-004: with an address's sign-in limit spent by wrong tries, the right secret still signs in from it at once.
- `plan.md`: spec and plan revision 3, and one revision line under Approval. The phases, tasks, and graph are unchanged. T1.5's completed text still names the lockouts it first built: Cadre refuses to change a completed task's text ("Revision must preserve completed task T1.5 and its commit"), so the revision line says spec revision 3 governs.
- `learning.md`: the Pattern Seed's memory block and revision lines move to spec and plan revision 3. The patterns, their hashes, and the phase history are unchanged.
- `dependency-context.json`: spec and plan revision 3; no dependencies.
- `state.json`: track revision 3.

## Affected work and provenance

- No completed task changes. T1.1 to T1.7 keep their text and commit markers; T1.5's text describes the lockouts round 2 removed (`07cba87`), and the spec governs.
- Round 3's remediation commits on #68, `7dfff5a`, `8f82ca5`, `391ec98`, and `cf6e572`, stay outside the plan as remediation.
- T1.8, phase 1's manual verification, is still pending, for the owner's checks on Coolify or Dokploy. No execution is active: revision 2 superseded the last one, and the next starts at T1.8.

## Review and verification impact

None. The track isn't in review. T1.8 reads AC-004 as revised. The phase barriers and the track-level barrier are unchanged.

## Cascading dependency impact

None. No track depends on `sync-service`, and it declares no dependencies.

## Approval

The orchestrator approved this revision on 2026-12-01 under the owner's standing rule 2 and the owner's answers "No lock" and "Fix first, I diff, then merge", provided it changes only these texts plus bookkeeping.
