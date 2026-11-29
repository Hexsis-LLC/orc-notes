# Pattern: Give refusals advice an agent can follow exactly

## Use when

A CLI refusal tells the agent what to do next, especially when the way out passes through something reads hide (a deleted session or entry), something with a name that can repeat, or a second refusal. Agents follow advice literally, so advice that is ambiguous, leaves side effects, or leads into another refusal makes the agent loop. Use it for every new refusal, and for every change to one.

## Guidance

- Say what to do from where the agent stands, with the exact `ornotes …` commands in backticks. When one refusal covers several items, list each in `error.details`.
- Name an exact handle the agent can pass back. When the advice restores something hidden, give the handle that picks it out even when names repeat: `details.deleted_sessions` items are `{session, deleted_at}`, and the advised `ornotes session restore` adds `--deleted-at` when another deleted session shares the name.
- When the advice brings back hidden data to reach something, end it by hiding that data again (`ornotes session delete` after the restore, take over, and reopen or unlink), so following it leaves nothing the agent didn't ask for.
- Never let a refusal block the only command that clears it. List the exemptions with the rule, as ADR 0006 does: `skills ack` skips the acknowledgement check, `instructions ack` skips pending instructions and overdue entries, and the command that resolves an overdue entry skips the overdue check.
- When the agent must act before it can acknowledge, the order the advice gives must work: a close refused over close instructions says to do what each asks, acknowledge each, then close again, and acknowledging a close instruction before a close stored it is refused with a pointer to `ornotes session close`.
- Prove the advice works without copying its wording: a test extracts the backticked commands from the refusal and runs them in order, then checks the original command now succeeds (`crates/ornotes/tests/deleted_session_guards.rs`).

## Tradeoffs and limits

- Exact advice ties the refusal text to the CLI's commands. The skill text test and the advice-running tests catch a rename that leaves advice stale.
- Hiding restored data again is a separate step the agent can skip; the advice can only ask for it.
- This pattern covers the wording and the way out. Where and when to run the guard is in [core-invariant-guards](core-invariant-guards.md) and [scope-guards-to-the-change](scope-guards-to-the-change.md).

## Provenance

- Track: `strict-cli`
- Phase/task: `P17/T17.2`, `P18/T18.1`, `P18/T18.2`, `P20/T20.1`, `P20/T20.2` (review findings `deleted-session-advice-ambiguous-name` and `deleted-session-left-restored` in cycle 2, and PR #27 rounds 3 and 4)
- Commits: `c79b8cf`, `9278a1a`, `acfe8fb`, `ec6dfe3`, `6085b13`
- Archived at: 2026-11-29
