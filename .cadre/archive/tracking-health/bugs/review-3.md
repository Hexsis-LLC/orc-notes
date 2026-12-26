# Review Bugs: tracking-health @ 2026-11-29

- Review cycle: 3
- Status: approved
- Reviewed commit range: `fec87d03e1650acbba10352982db5c767f317762..f8527f39f4da03686a98376dfd1cbdb8aa98c3a1`

Main's Autonomous review of the cumulative track after spec revision 2 and PR #38 review round 1's remediation (Phase 20), with an independent read-only pass over its fix commits. All seven Phase 20 groups meet their criteria. The four review-2 findings are resolved by `8296beb` (verified in that cycle). One new Low.

## BUG-020: The write that adds a combined-cadence instruction with `--session` counts toward its N writes

- Finding ID: `adding-write-counts-toward-cadence`
- Severity: Low
- Evidence: `crates/ornotes-core/src/instruction.rs` (`cadence_start` reads each open session's `write_count` inside the command's work, before `session_work::session_write` counts that same write).
- Impact: an `every:3/10m` instruction added or edited with `--session s1` after 5 writes records s1's count as 5, and the adding write brings it to 6, so the instruction comes due at write 8, two writes after the add; added without `--session`, it needs three. AC-056 says three more writes.
- Reproduction: s1 has 5 writes; `instructions add "Take stock." --layer workspace --cadence every:3/10m --session s1`; age the addition 11 minutes; the instruction is pending at write 8.
- Approved remediation acceptance criteria: the acting session's count is recorded as the count after the adding write, so the instruction comes due only after N further writes; a CLI test with `--session` asserts it isn't pending at write 8 and is pending at write 9.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.
