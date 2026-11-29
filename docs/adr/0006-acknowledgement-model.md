---
status: accepted
---

# Hold writes until instructions and the skill are acknowledged

> Amended on 2026-11-29: an instruction of any layer that is pending in an open session can't be removed or edited instead of acknowledged: `instructions remove` and `instructions edit` are refused with `INSTRUCTIONS_PENDING`, naming each session, until it is acknowledged there. So "Removed instructions stop blocking" now applies only to pending rows left in closed or deleted sessions by data from before this rule, and the removal event's `sessions` (ADR 0005) lists only those, usually none. A global or harness change given `--session` is a session write in that session, meeting its pending and overdue checks, counted, and recorded as the change's actor; without `--session` it stays a change by no session ([decision](../product-decisions.md#have-agents-acknowledge-due-instructions)).

> Amended on 2026-11-29: close instructions are now stored as pending once a close is refused over them, which reverses "Close instructions are never stored as pending" and its rejected option below. A `session close` refused with `INSTRUCTIONS_PENDING` because close instructions that apply have no acknowledgement since the session's latest start stores each of them in `pending_instructions` with the moment `close` (schema version 4, [ADR 0005](0005-schema-version-3-reasons-events-and-rules.md)). From then on they hold the session's writes and its next close like any pending instruction, and the rule above refuses to remove or edit them, so an agent can't dodge the close by removing a close instruction or changing its cadence. `instructions ack` clears each through the pending path, recording an acknowledgement with the moment `close`, which the next close's check finds, so once all are acknowledged the close succeeds and prints none. A close instruction can still be acknowledged before any close stored it, such as after a close refused with `SESSION_NOT_EMPTY` printed it. With no close refused over them, close instructions aren't pending and stay editable; only that refusal stores them, and the other refusals of `session close` (`SESSION_CLOSED`, a stored pending instruction, `SESSION_NOT_EMPTY`) still change nothing. This refusal is the one exception to "a refused command changes nothing", and it commits only the pending rows: the core's close returns it as a value from inside the transaction, after inserting those rows and before it writes anything else, so the caller commits and then reports it, while every other refusal returns an error and rolls back. The finding was that removing or re-scheduling the instruction after the refusal let the next close go through; refusing changes to a close instruction while any open session hadn't acknowledged it was rejected, since it would freeze close instructions for as long as any long-lived session stays open ([decision](../product-decisions.md#have-agents-acknowledge-due-instructions)).

> Amended on 2026-11-29: close instructions a refused close stored as pending hold only that session's `session close` and edits or removals of each instruction, not the session's other writes, which narrows "From then on they hold the session's writes and its next close like any pending instruction" in the note above. A close instruction often asks for a write, such as a hand-off line with `ornotes log add`, and holding writes left the agent only one way on: acknowledge first, then do the work, the opposite of what the refusal said. Now the agent does what each says, acknowledges each, then closes again, and the refusal of the close says so; `session close` is still refused while any instruction is pending, and start and write instructions still hold every session write. Check 3 below therefore reads: `INSTRUCTIONS_PENDING`, for every session write while a start or write instruction is pending, and for `session close` while any instruction is pending (PR #27 round 3 review, [decision](../product-decisions.md#have-agents-acknowledge-due-instructions)).

> Amended on 2026-11-29: parsing and validating a command's arguments can come before check 3 below, not only among the command's own rules in check 5. A usage error (a missing or malformed flag, exit 2) comes before check 1; `--session` given to a command that doesn't use it (`INVALID_INPUT`) comes after check 1 and before check 2; and validating argument values, such as blank text, zero durations, unreadable files, and IDs that name nothing, can come after check 2 and before checks 3 and 4. None of these refusals changes anything, but an agent branching on `error.code` can meet one first. Moving every validation into the transaction after checks 3 and 4 was rejected as costlier for no gain in safety. Also, `skills ack` doesn't skip the whole skill gate, as the exemptions below say: it acknowledges a current copy, so it meets the copy checks (`SKILL_MISSING`, `SKILL_REFRESH_FAILED`, `SKILL_NEWER_THAN_CLI`, `SKILL_PROJECT_COPY_OUTDATED`) and skips only `SKILL_ACK_REQUIRED`. Reads, `skills install`, and `skills status` always pass the skill gate, and a build that isn't the installed CLI refuses every command unless both folder variables are set (PR #27 round 1 review).

> Amended on 2026-11-29: a close instruction can be acknowledged only while it is pending, that is, after a `session close` refused over it stored it. This reverses "A close instruction can still be acknowledged before any close stored it, such as after a close refused with `SESSION_NOT_EMPTY` printed it" in the second note above, and "`instructions ack` accepts a `close` instruction that applies to the session" below. Acknowledging one earlier, such as right after the session started, let an agent get past it without the close ever showing it. Now `instructions ack` refuses a close instruction that isn't pending with `INSTRUCTION_NOT_PENDING`, and when it applies to the session and has no acknowledgement since the latest start, the refusal says to run `ornotes session close <session>` first. A close refused for another reason (a pending instruction, or `SESSION_NOT_EMPTY`) still prints the close instructions but stores none, so its text says to settle that refusal and close again rather than how to acknowledge them; once the session is empty, the close is refused over them, and they can be acknowledged (PR #27 round 4 review, [decision](../product-decisions.md#have-agents-acknowledge-due-instructions)).

The owner decided that due instructions and a refreshed skill must be acknowledged before an agent writes again ([instructions](../product-decisions.md#have-agents-acknowledge-due-instructions), [skill](../product-decisions.md#gate-writes-on-a-current-acknowledged-skill)). This records how the CLI tracks what is pending, what clears it, the order in which writes are refused, and how an agent can always get unstuck. The tables are in [ADR 0005](0005-schema-version-3-reasons-events-and-rules.md).

## Instructions

- **Pending.** `start` instructions become pending for a session when it starts, resumes, or is reopened; `every:<N>` instructions when a session write brings its write count to a multiple of N. The write that makes them due succeeds and prints them under `Instructions due:` with how to acknowledge each. An instruction already pending in a session stays one row.
- **Acknowledged.** `ornotes instructions ack <id> [--note <text>] --session <name>` moves one instruction from `pending_instructions` to `instruction_acks`. It doesn't count as a write, so it can never make another instruction due, and it is refused with `INSTRUCTION_NOT_PENDING` for an instruction that isn't pending.
- **Close instructions are never stored as pending.** `session close` computes the `close` instructions that apply and refuses with `INSTRUCTIONS_PENDING` while any has no acknowledgement since the session's latest start, resume, or reopen event, printing them with the refusal. The refusal rolls back fully, like every refusal. `instructions ack` accepts a `close` instruction that applies to the session. Once all are acknowledged the close succeeds and prints none, so no instruction appears after a session has closed.
- **Removed instructions stop blocking.** Removing an instruction deletes its pending rows and lists those sessions in the removal's event.

## The skill

- After the CLI refreshes Claude Code's global copy of the skill, or `skills install` writes it, writes are refused with `SKILL_ACK_REQUIRED` until `ornotes skills ack` records the CLI's version and the skill's content hash in `skill_acks`. One acknowledgement covers one version and content hash, so a newer CLI, or a rebuild with different skill text, needs another.
- A copy is current when its marker names the CLI's version and content hash. Writes are refused with `SKILL_MISSING` when there's no global copy and no current per-project copy, `SKILL_REFRESH_FAILED` when rewriting an out-of-date copy failed, `SKILL_NEWER_THAN_CLI` when a copy's marker names a newer version than the CLI (the CLI never downgrades it), and `SKILL_PROJECT_COPY_OUTDATED` when a per-project copy (`<repository root>/.claude/skills/ornotes/SKILL.md`) is older.
- A newer release found by the future update check needs one acknowledgement per version. The track that builds the update check records it on `skill_acks` by version.
- No check reads the network, so none of this blocks offline use.

## The order of refusals

A command meets these checks in order, and the first that fails refuses it:

1. `NOT_INSTALLED_CLI`, for every command, reads included: a build that isn't the first `ornotes` on `PATH` runs only when `ORNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR` are both set.
2. The skill gate, for every write: `SKILL_MISSING`, `SKILL_REFRESH_FAILED`, `SKILL_NEWER_THAN_CLI`, `SKILL_PROJECT_COPY_OUTDATED`, then `SKILL_ACK_REQUIRED`.
3. `INSTRUCTIONS_PENDING`, for every session write and `session close`.
4. `ENTRIES_OVERDUE`, for every session write while the acting session holds an overdue entry.
5. The command's own rules.

Checks 3 and 4 run inside the command's transaction, so a refused command changes nothing.

## Exemptions that prevent a deadlock

A refusal must never block the only command that clears it:

- `skills install`, `skills status`, and `skills ack` skip the skill gate.
- `instructions ack` skips `INSTRUCTIONS_PENDING` and `ENTRIES_OVERDUE`, and isn't counted as a write.
- `entry status`, `entry workflow`, `entry move`, and `entry touch` on an overdue entry skip `ENTRIES_OVERDUE`.
- `session keep` and `session close` clear `STALE_SESSIONS`, which only `session start` and `session resume` meet, and the session being resumed doesn't count as stale.
- Reads are never held by acknowledgements.

## Considered Options

- **Print due instructions only, as before.** Rejected by the owner's decision: an agent could scroll past them.
- **Store close instructions as pending on the refused close.** Rejected: it would make one refusal commit state, breaking the rule that a refused command changes nothing, and agents see the same steps either way.
- **Acknowledge the skill per version only.** Rejected: a rebuilt CLI with changed skill text at the same version would then skip the reread.
- **Keep skill acknowledgements in a settings file.** Rejected: the database already holds machine-wide state in one transactional place, and the CLI opens it for every write.

Accepted on 2026-11-29 ([issue #26](https://github.com/exaby73/or-notes/issues/26)).
