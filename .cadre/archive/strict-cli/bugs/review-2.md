# Review Bugs: strict-cli @ 2026-11-29

- Review cycle: 2
- Status: approved
- Reviewed commit range: `f586fbdc85c995f8c7cdb802b98a5750791f1aba..ab4f22806f01bfcead54b0ce617276fc8efc7f9a`

Review 6101788789 of PR #27 reviewed the round 4 fix range (`07305d4..0960a87`) against spec revision 4 and found 0 High, 0 Medium, and 2 Low. The four findings of cycle 1 were fixed in Phase 14 and confirmed by the round 4 full review and this one, so they are resolved. The orchestrator asked, under standing rule 2, for both Lows to be fixed in one push.

## BUG-005: The deleted-session advice can't say which session to restore

- Finding ID: `deleted-session-advice-ambiguous-name`
- Severity: Low
- Evidence: `crates/ornotes-core/src/entry.rs:1127`, the deleted-session branches of `ensure_reopened_not_under_finished` and `ensure_deletable`, which select only the session's name; PR #27 inline comment 4730368186.
- Impact: when a database migrated from 0.1.x holds several deleted sessions of one name (ADR 0002), `details.deleted_sessions` and the advised `session restore <name>` can't pick one, the restore is refused with `INVALID_INPUT`, and the agent can't tell which deleted session holds the hidden entry. A wrong guess restores an unrelated session.
- Reproduction: `e1` in `s1` blocks finished `e2` in deleted `a`, and a second deleted session is renamed to `a` in SQLite; `entry status e1 doing --session s1` is refused with `ENTRY_BLOCKED` and `deleted_sessions: ["a"]`; the advised `session restore a --reason x` is refused with `INVALID_INPUT`, listing two deletion times.
- Approved remediation acceptance criteria: each item of `details.deleted_sessions` carries the session's name and `deleted_at` (`{session, deleted_at}`); when another deleted session shares the name, the advised `session restore` includes `--deleted-at <time>`; a test with two deleted sessions of one name, built as a database that already holds a duplicate, follows the advice to the end and the blocked command then succeeds; the test fails before the fix.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.

## BUG-006: Following the advice leaves the deleted session restored

- Finding ID: `deleted-session-left-restored`
- Severity: Low
- Evidence: `crates/ornotes-core/src/entry.rs:1101`, `take_over_advice` and `deleted_sessions_advice`; PR #27 inline comment 4730368190.
- Impact: an agent that follows the advice to reopen or delete its own entry undoes another session's `session delete`: the restored session and all its entries reappear in `session list`, `map`, `entry list`, and the app.
- Reproduction: follow AC-066's `ENTRY_BLOCKED` advice to the letter; afterwards session `a` is listed again as closed, with its other entries visible.
- Approved remediation acceptance criteria: the advice ends with "then hide it again with `ornotes session delete <session> --reason <text>`"; the AC-066 sequence tests run that step and assert that the session is hidden again and that the taken-over entry stays in the acting session; the test fails before the fix.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.
