# Pattern: Guard core invariants on every write path

## Use when

A rule in `orcnotes-core` constrains state that more than one command can change. For example, "a closed session holds only done entries and no fog items" is affected by entry status and workflow changes, entry restores, and new fog items, and also by workflow-level changes (regroup, merge, remove a status) that rewrite many entries at once. Use it when you add a rule like this, or a command that changes fields an existing rule guards.

## Guidance

- Put the check in the core, not in the CLI or the app, so every adapter refuses the change the same way.
- Inside the command's transaction, make the change, then run the check, then write versions. A refusal returns an error, so the transaction rolls back, and no version records a change that never happened. When the refusal depends only on state the change doesn't touch, as in `fog::add`, which reads the entry's session before it inserts the fog item, refuse before the change instead.
- Find every code path that can change the guarded fields, including bulk and workflow-level operations, and call the check on each one. In the proof of concept, `entry::ensure_closed_session_stays_done` covers entry status and workflow changes and restores, `fog::add` refuses an entry in a closed session, and `workflow::ensure_closed_sessions_stay_done` covers regroup, merge, remove, and moving rows between statuses.
- Check only the operations that can break the rule, so an older violation can't block an unrelated change such as a rename.
- Make the refusal say what to do from where the agent stands. When one refusal covers several entries or sessions, as `workflow::ensure_closed_sessions_stay_done` does, also list what blocked it in the error's details; a refusal about the one entry the agent named, such as `entry::ensure_closed_session_stays_done`, needs none. A deleted session is hidden, so the advice to reopen it or move its entries must first say to run `orcnotes session restore <session>`.
- Test each path with a Given/When/Then test that the change is refused and that nothing changed, including that no version was written.

## Tradeoffs and limits

- A check after the change runs a query on every guarded write. It stays cheap because each check reads only the touched entry or one workflow's entries.
- The guard enforces the rule from now on; it doesn't repair data that broke it before the guard existed.
- The rule's definition still lives in the spec and glossary; this pattern covers only how to enforce it.

## Provenance

- Track: `cli-proof-of-concept`
- Phase/task: `P10/T10.1`, `P12/T12.1`, `P14/T14.1` (review findings `closed-session-stays-done` in cycles 1 and 2, and `closed-session-deleted-advice` in cycle 3)
- Commits: `b515187`, `099302e`, `2e72859`
- Archived at: 2026-11-29
- Refresh `20261130d`: the `orcnotes` names follow the rename to Orc Notes.
