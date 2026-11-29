# Pattern: Scope each guard to what the change did

## Use when

A core guard (see [core-invariant-guards](core-invariant-guards.md)) checks a rule over many rows or a derived property: a whole workflow's graph, every entry a bulk change touched, or every overdue entry in a session. Use it when the rule could already be broken by older data, or when the command being guarded is the one that repairs it. Without it, an older violation blocks an unrelated change, or a guard blocks the only command that would clear it.

## Guidance

- For a rule over a derived property, such as "every unfinished status has a path to a done-group status", compute the property before and after the change and refuse only what the change broke. `workflow::ensure_path_to_done(conn, before)` compares `Workflow::stranded()` before and after, so a workflow that was already stranded can still be repaired.
- For a bulk change, snapshot the rows that matter before the change and check only those the change moved. `entry::ensure_reopened_not_under_finished` checks only the entries the change reopened, using the "finished before" rows read before a bulk workflow move, so entries that were already unfinished don't block it.
- When a command can resolve the blocker itself, pass its target to the guard and skip the check for that target. `session_work::session_write(.., resolving, ..)` passes the entry that `entry status`, `entry workflow`, `entry move`, or `entry touch` acts on to `staleness::ensure_none_overdue`, so the command that clears an overdue entry is never refused as overdue.
- When a refusal must persist some rows, scope what those rows hold to what the refusal asked for. A `session close` refused over its close instructions stores them as pending (`session_work::CloseAttempt::Refused`, committed before `into_result`), and those rows hold only the next close and any edit or removal of that instruction, not the session's other writes, because a close instruction often asks for a write.
- Test the boundary both ways with Given/When/Then: the change that breaks the rule is refused and changes nothing, and a change over data that already broke it, or the command that resolves it, succeeds.

## Tradeoffs and limits

- A before-and-after comparison reads the state twice in one transaction. It stays cheap because each guard reads only one workflow or the touched rows.
- Scoping lets older violations stand until something touches them; the guard doesn't repair data that broke the rule before it existed.
- A refusal that persists rows is the one exception to "a refused command changes nothing". Use it only when the stored rows are what the refusal asks the agent to act on, and return the refusal as a value so the caller commits before reporting it.

## Provenance

- Track: `strict-cli`
- Phase/task: `P9/T9.2`, `P10/T10.2`, `P14/T14.2`, `P15/T15.1`, `P16/T16.1`, `P12/T12.3`
- Commits: `e008df9`, `ced82f2`, `79e504b`, `4485deb`, `d93c2ca`, `fe6d2ed`
- Archived at: 2026-11-29
