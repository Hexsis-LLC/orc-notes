# Product

## Project context

- Classification: `greenfield`
- Evidence: The repository was an empty folder with no Git history until the setup commit `0d69015` (`chore: Set up the agent workflow`). That commit added only agent-workflow docs and configuration: `AGENTS.md`, `docs/`, `GLOSSARY.md`, `Taskfile.yml`, `scripts/install-skills.sh`, and `skills-lock.json`. There is no source code, build manifest, data contract, or delivery history. `detect.sh` reports `kind=greenfield`, `source_files=0`, `stacks=none`.

## Name and summary

**OR Notes** is a local, offline desktop app and CLI where orchestrator agents keep track of their work. It works like a Kanban board, except that agents, not people, have full control: they define each entry's status, the transitions between statuses, and the notes on each entry. OR Notes is open source.

## Users and problems

- **Orchestrator agents (primary users).** A long-running agent that coordinates subagents and follows a person's instructions loses track of work: instructions get forgotten across turns and context compaction, subagents finish or stall unnoticed, and things it meant to watch slip. OR Notes gives it one durable place to record every piece of work and every user instruction, and to read them back, so it doesn't miss anything.
- **The people who run those agents (secondary users).** They need to see, at a glance, what the orchestrator is tracking: which instructions it has recorded, which subagents are in flight, and what state each entry is in. The desktop app shows them the board.
- **Repository owners.** A repository adopts OR Notes by adding a strict rule to its agent instructions: the orchestrator always keeps OR Notes in sync with its work.

## Outcomes and success measures

- Every user instruction an orchestrator receives is recorded as an entry, and none is dropped: an orchestrator can list what's still open at any time.
- An orchestrator that loses its context (compaction, a restart, a new session) can rebuild its working picture from OR Notes alone.
- Agents drive OR Notes entirely through the CLI, with machine-readable output, and never need the desktop app.
- People can watch the board in the desktop app and see changes agents make without a manual refresh.
- OR Notes works with no network connection at all.

Numeric targets, such as CLI response time, are open questions below until the owner sets them.

## Scope boundaries

In scope:

- A CLI that agents call to create, read, update, and move entries, define statuses and transitions, and add notes.
- A desktop app that shows the board and its entries.
- Local storage on the user's machine.

Out of scope:

- Any network feature: accounts, cloud sync, sharing, telemetry, crash reporting, or update checks ([decision](../docs/product-decisions.md#keep-or-notes-offline-only-and-open-source)).
- Running or orchestrating agents itself. OR Notes records work; the orchestrator does it.
- A general-purpose project-management tool for people. The board is shaped around what agents need.

## Domain language

Working terms, to settle into `GLOSSARY.md` through `grill-with-docs` or `domain-modeling`:

- **Orchestrator:** the long-running agent that coordinates work and keeps OR Notes in sync.
- **Subagent:** an agent the orchestrator starts to do part of the work, tracked as an entry.
- **Entry:** one thing on the board. It can be a task, something being watched, a scratchpad, a subagent, or a user instruction. "Entry" is used rather than "task" because not every entry is a task.
- **Board:** the set of entries an orchestrator tracks, arranged by status.
- **Status:** the state an entry is in. Agents define the statuses.
- **Transition:** an allowed move from one status to another. Agents define the transitions.
- **Note:** text an agent attaches to an entry.
- **User instruction:** something the person asked the orchestrator to do or keep to, recorded as an entry so it isn't missed.

## Open questions

1. **What "OR" stands for:** assumed to be "orchestrator"; confirm.
2. **Board scope and storage location:** one board per repository (found from the CLI's working directory) in a single database in the OS app-data folder is the recommendation. Alternatives: a database file inside each repository, or one global board.
3. **Entry kinds:** a fixed set (task, watch, scratchpad, subagent, user instruction) or kinds agents define, like statuses.
4. **What people can do in the desktop app:** view only, or also edit entries, statuses, and notes.
5. **Several agents on one board:** whether several orchestrators or subagents write to the same board at once, and how conflicting edits resolve.
6. **The repository rule:** whether OR Notes ships the rule text, or a command that adds it to a repository's `AGENTS.md`.
7. **An MCP server** alongside the CLI, for agents that prefer tools to shell commands.
8. **Platforms:** which of macOS, Windows, and Linux the first release supports.
9. **Licence:** recommended MIT, before the first public release.
10. **Numeric targets:** such as CLI response time and the largest board the app must handle smoothly.
