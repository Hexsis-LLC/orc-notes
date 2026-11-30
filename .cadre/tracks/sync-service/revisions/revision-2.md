# Revision 2: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: 4c2def001ad9a532884dab5ef9c71e87cf79fc49
- Previous track revision: 1
- New track revision: 2
- Previous spec revision: 1
- New spec revision: 2
- Previous plan revision: 1
- New plan revision: 2
- Revision commit: pending

## Requested change

After review rounds 1 and 2 of PR #68, the orchestrator put the sign-in lockout's trade-off to the owner: the approved lock on everyone after twenty wrong tries in an hour lets anyone keep the owner out of the web UI, the only place a leaked machine can be removed, and a lock per address can be dodged by spoofing `X-Forwarded-For` or rotating IPv6 addresses. The owner chose "No lock": no sign-in lockout at all, with the admin secret's entropy as the defence. The orchestrator asked for the spec to match: no lockout, a secret of at least 64 characters, and bounded records of failed tries. The code is in `07cba87`, `3fcb630`, `33b8616`, and `fae6aca` on #68.

## Proposed artifact changes

- `spec.md`: Revision 2, and these requirement texts only, plus one revision line under Approval:
  - FR-003: the admin secret is at least 64 characters, with no spaces at its ends, and the refusal gives `openssl rand -hex 32`; `ORCNOTES_SYNC_TRUST_PROXY` reads `X-Forwarded-For` for rate limits only, and only from a private or loopback peer.
  - FR-004: the tables hold a count of wrong sign-ins per day, kept for 30 days, in place of sign-in failures and lockouts; a wrong sign-in writes no event row.
  - FR-005: sign-in never locks; the owner chose "No lock", so the secret's 256 bits are the defence; wrong tries are counted per day and rate limited per address.
  - FR-008: the overview shows the last 7 days' count of wrong tries in place of a notice of lockouts.
  - FR-009: a sign-in rate limit of 30 a minute per address, in bursts of 10; IPv6 clients counted by their /64; at most 10,000 addresses remembered per limiter.
  - AC-003: a 63-character secret, or one with spaces at its ends, is refused with the command.
  - AC-004: no number of wrong tries locks anyone; wrong tries add no event rows and keep at most 30 days of counts.
  - AC-008: an eleventh sign-in try at once from one address is rate limited; `X-Forwarded-For` counts only from a private peer; one /64 shares a limit.
- `plan.md`: spec and plan revision 2; completed tasks T1.1 to T1.7 carry their commit markers from the execution journal; one revision line under Approval. The phases, tasks, dependencies, and commit groups are unchanged.
- `learning.md`: the Pattern Seed's memory block and revision lines move to spec and plan revision 2. Cadre requires the seed reassessed for the pattern text refresh `20261130d` changed on `main`: `actionable-refusals.md` and `core-invariant-guards.md` take their new hashes, `actionable-refusals`' constraints add its rule for scripts' refusals, and a line records the reassessment. The same three patterns apply; the phase history is unchanged.
- `dependency-context.json`: spec and plan revision 2; no dependencies.
- `state.json`: track revision 2.

## Affected work and provenance

- No completed task changes. Phase 1's tasks T1.1 to T1.7 keep their titles, dependencies, commit groups, and commits: `1c2e481` (T1.1, T1.2), `b742024` (T1.3), `775fb2e` (T1.4), `7659230` (T1.5), `2f1b319` (T1.6), `7ee5456` (T1.7). The review remediation commits on #68, rounds 1 and 2, stay outside the plan as remediation. T1.5's task text still names the lockouts it first built; completed task text stays as approved, and this revision's spec governs.
- T1.8, phase 1's manual verification, is still pending, for the owner's checks on Coolify or Dokploy.
- Execution `2026-11-30T15-29-12-893Z` is superseded at a quiescent boundary: no task is running, and T1.8 waits on the owner. A new execution for the revised graph starts from the plan's completion markers and continues at T1.8.

## Review and verification impact

None. The track isn't in review. Phase 1's manual check, T1.8, reads AC-003, AC-004, and AC-008 as revised: the owner can't be locked out, and the deployed service refuses a secret under 64 characters. The phase barriers and the track-level barrier are unchanged.

## Cascading dependency impact

None. No track depends on `sync-service`, and it declares no dependencies.

## Approval

The owner approved the substance on 2026-11-30, answering "No lock", relayed by the orchestrator. The orchestrator approves applying the revision under the owner's standing rule 2 when it changes only the requirements the answer touches, listed above, plus bookkeeping.
