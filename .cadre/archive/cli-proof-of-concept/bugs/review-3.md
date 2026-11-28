# Review Bugs: cli-proof-of-concept @ 2026-11-29

- Review cycle: 3
- Status: approved
- Reviewed commit range: `3c93e7d6ab55bb42dd1e10a8a1a87a088926aa45..36e0f25f5b44727fa0c245837559dbd7ee7a0b8a`

Cadre's own cycle-3 pass found every earlier finding resolved and nothing new. Round 2 of the separate pull-request review of PR #4 (https://github.com/exaby73/or-notes/pull/4#pullrequestreview-6100131537) then found the Low finding below. The orchestrator approved remediating it under the owner's standing rule 2 (review remediation within spec), and it is recorded here as this cycle's finding.

## BUG-009: The closed-session refusal gives advice that can't work for a deleted session

- Finding ID: `closed-session-deleted-advice`
- Severity: Low
- Evidence: `crates/ornotes-core/src/workflow.rs` (`ensure_closed_sessions_stay_done`): the query counts entries of deleted sessions, which are closed, but the message always says "reopen the session or move those entries first".
- Impact: for a deleted session, `session reopen` returns `SESSION_NOT_FOUND` and `entry move` returns `ENTRY_NOT_FOUND`, because deleted sessions and their entries are hidden. The agent isn't told the way out, `ornotes session restore <session>`.
- Reproduction: `s1` closed holding `e2` in `work`/`done`; `session delete s1`; `--session s2 workflow status set work done --group todo` refuses with "reopen the session or move those entries first"; `session reopen s1` gives `SESSION_NOT_FOUND`.
- Approved remediation acceptance criteria: the check also selects whether each session is deleted; `details` marks deleted sessions (`deleted_sessions`); when any are deleted, the message tells the agent to run `ornotes session restore <session>` first; the refusal itself is unchanged; a core test covers the deleted-session case.
- Human approval: not claimed; orchestrator-approved under standing rule 2 and authorized by the persisted policy-v2 Autonomous mode.
