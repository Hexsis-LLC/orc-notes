---
status: accepted
---

# Recover an agent's context after compaction with a forced context check

When a harness compacts an agent's conversation, the agent loses the rules Orc Notes holds it to unless something puts them back. Before this, only the skill asked the agent to run `orcnotes session resume`, and on 2026-12-01 the orchestrator forgot to after a compaction and broke three start rules. The owner wants it fixed in every harness ([decision](../product-decisions.md#recover-an-agents-context-after-compaction-in-any-harness)), and on 2026-12-02 chose to do it through the CLI alone, with no harness hooks and nothing written into a harness's instruction files. The Cadre track `retro-findings` builds it ([spec](../../.cadre/tracks/retro-findings/spec.md), FR-118 to FR-126).

## The context check

- A session's context check comes due at its first session write once, since its latest start, resume, reopen, or context check, it has made at least 25 session writes or written for at least 60 minutes of active time. That write and every session write after it is refused with `CONTEXT_CHECK`, in one line on first and later refusals alike, naming `orcnotes session check --session <name>`.
- **Active time** is the session's writing time, not the clock's. Each counted session write adds the time since the session's previous counted write, or since its latest start, resume, reopen, or check for the first write after one, capped at 5 minutes. A session writing steadily accrues its working time, and a longer wait between two writes, on a delegate, the user, or CI, adds only 5 minutes, so waking after idling never forces a check by itself. The session keeps the sum (`sessions.context_active_secs`) and its last counted write's time (`sessions.context_last_write_at`), set from the write's own time so replay reproduces them; a start, resume, reopen, or check resets both.
- **The defaults** come from the owner's database on 2026-12-01: the main session made 1,059 entry versions and log lines over 46 active hours, a median of 16 an hour. At that pace there are about four minutes between writes, so the 5-minute cap counts all of steady work, 60 minutes of it is about 16 writes, and 25 writes caps a burst. They are workspace thresholds, `context_check_every` and `context_check_after_secs`, which change only on the user's word (`--user-said`), like the others.
- **Order:** after the skill gate and before `INSTRUCTIONS_PENDING`, so an agent that may have lost its context confirms it first and then reads what else holds it. `instructions ack`, the settle commands, and `checkpoint run` aren't writes and aren't held.

## Answering it

- `orcnotes session check --session <name>` prints the session's name, one state line (its unfinished entries, how many need the human, and its open checkpoint), "You should have N standing instructions in your context:", then each instruction that applies to the session, of every layer and cadence, by its ID and its first five words, followed by an ellipsis when there are more. It ends by naming `--missing <ids>`, `--reload`, `--have-all`, and `orcnotes session resume <name>` for an agent that doesn't recognise the state. Plain `session check` prints and records nothing.
- **Clearing:** `--have-all`; `--missing <id>,<id>...`, which prints those instructions in full first; or `--reload`, which prints every one in full first. Each records a `context_checked` session event with the session's write count and the answer, and resets the active time. It is the typed operation `session.check` ([ADR 0015](0015-sync-operations-and-ids.md)). `session resume` still clears the check too.
- **No new pending instructions.** Answering counts as no session write and makes no instruction pending, so the agent never acknowledges anything again because it confirmed its context. `session check` is held by no hold, the context check included, but meets the skill gate like any write.
- **Refusals:** a `--missing` ID no instruction has is refused with `INSTRUCTION_NOT_FOUND`, and one that doesn't apply to the session with `INVALID_INPUT`, each listing the IDs that apply and changing nothing.
- **Cadences:** an `every:<N>` count never restarts at a check or a resume. Before an instruction's first acknowledgement in a session, it counts from the session's start or reopen, or the instruction's addition (review of 2026-12-02): the check comes due every 25 writes, which would otherwise keep a long cadence from ever coming due.
- **The retro** counts the holds and the checks or resumes that followed them.

## Considered Options

- **Harness hooks** (Claude Code's `SessionStart` and `PreCompact`, Codex's `SessionStart`) running an `orcnotes session context` command that re-injected the session after compaction, with a binding from the harness conversation to the session. Built, then removed by the owner on 2026-12-02 before any release: "Let's simplify. Let's remove hooks... it works for any harness, and we don't rely on a hooks API that might change."
- **A marked block in the harnesses' user-level instruction files** (`~/.claude/CLAUDE.md`, `~/.codex/AGENTS.md`) listing the open sessions and start instructions. Built, then removed by the owner on the same day: "Remove it too". The CLI alone works the same in every harness and writes nothing outside its data folder.
- **A forced `session resume`,** the first design of the check. Replaced by the owner: "instead of calling it session resume... maybe it's acknowledge." A resume makes the start instructions pending again and prints the whole session; the check asks only whether the instructions are still in the agent's context, and points to a resume when the state isn't recognised.
- **A wall-clock threshold** since the latest start, resume, or check. Rejected: an agent waiting on a delegate for an hour would be held on its first write after, though its context is as fresh as before.
- **The context check as a pending instruction.** Rejected: acknowledging it would say nothing about which instructions the agent still holds.
- **Counting from the last checkpoint or acknowledgement.** Rejected: neither shows that the agent checked its context.

Accepted on 2026-12-02, by the implementation agent under the owner's approval of the `retro-findings` track, relayed by the orchestrator. Numbered 0022 for now: renumber it to the next free number when it merges.
