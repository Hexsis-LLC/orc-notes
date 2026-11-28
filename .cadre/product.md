# Product

## Project context

- Classification: `greenfield`
- Evidence: The repository holds no source code yet. Its commits are the agent-workflow setup (`0d69015`), the Cadre harness (`3eb43e0`), a skills-lock update (`bfdbb86`), the recorded product definition (`2b796ad`), and its review fixes (`1a233dd`): docs, configuration, and Cadre context only.

## Name and summary

**OR Notes** ("OR" stands for orchestrator) is a local desktop app and CLI where orchestrator agents keep track of everything they have committed to, so nothing slips. Agents record entries in sessions and move them through workflows whose statuses and transitions they define and evolve themselves. The desktop app is a live, read-only view for people. OR Notes is open source under MIT.

The full v1 definition is in [docs/product/overview.md](../docs/product/overview.md), its terms in [GLOSSARY.md](../GLOSSARY.md), and the decisions behind it in [docs/product-decisions.md](../docs/product-decisions.md). This file summarises them for Cadre; where they differ, those docs win.

## Users and problems

- **Orchestrator agents (primary users).** An orchestrator running 7 or 8 pieces of work at once lets some slip and forgets them: the work itself, a question it owes the user, a check, a test, research, or a prototype. With every commitment recorded in OR Notes it sees that something has slipped and picks it back up, including after compaction or in a new agent conversation. Only the orchestrator writes; it records what its subagents did.
- **The people who run orchestrators (secondary users).** They want to see what their orchestrators are tracking, what changed recently, and what is waiting on them, without asking the orchestrator, and to copy a link to any of it into the agent chat.

## Outcomes and success measures

- An orchestrator can list everything it has left unfinished at any time, and notices slipped work by checking often.
- An orchestrator that loses its context, or a new agent resuming a session, rebuilds its working picture from OR Notes alone, including the current instructions for the workspace's workflows.
- Agents shape workflows to how they and the user work, without the tool imposing a process.
- People see agents' changes in the desktop app as they happen, and any entry, version, session, or filtered view can be shared as an `ornotes://` link both ways.
- OR Notes works with no network connection; its only network traffic is checking for and downloading updates.

## Scope boundaries

In scope for v1:

- **Workspaces** (one per Git repository, shared by its worktrees, or named for work outside any repository), all in one SQLite database in the user's app-data folder.
- **Sessions** that any agent can resume, closed only deliberately; stale-session cleanup the agent proposes to the user.
- **Entries** with a Markdown body, a workflow and status, "part of", "blocked by", and "related to" links, and a full version history; restorable deletion.
- Agent-defined **Workflows** with enforced transitions, four status groups, a "needs the human" flag, safe workflow migrations, a CLI-created baseline (or none, or a copy), and instructions stored in the database.
- **Maps** (an entry's children, or a session's top-level entries, combined into the workspace map) and **Fog items**, each belonging to one session, borrowed from wayfinder's idea without its process.
- The `ornotes` CLI: readable text by default, `--json` everywhere, references, skill install and refresh for Claude Code and Codex, daily update check.
- The desktop app: workspace cards, a grouped list (default), map and optional Kanban views, activity feed, entry detail with versions and comparisons, a Waiting on you section, filters, live updates, and management of skills, versions, and updates.
- One bundle (app, CLI, skill) from GitHub Releases, macOS first.

Out of scope for v1:

- Network features beyond updates: accounts, sync, team sharing, telemetry.
- Editing work, or notifications, in the desktop app.
- An MCP server.
- Files written into repositories, or a per-repository rule.
- Wayfinder ticket types or processes.
- Running agents: OR Notes records work; the orchestrator does it.

## Domain language

[GLOSSARY.md](../GLOSSARY.md) is authoritative: Orchestrator, Subagent, Workspace, Session, Entry, Version, Workflow, Status, Status group, Transition, Baseline, Instructions, Link, Map, Fog item, and Reference. Avoid "board", "task", "ticket", and "kind" for these concepts.

## Open questions

- **Numeric targets**, such as CLI response time and the largest workspace the app must render smoothly: not yet set; propose them in the first track that builds the CLI.
- **Moving the issue tracker to GitHub Issues:** not decided; issues stay in local markdown under `.scratch/` until the owner decides.
- **When the repository goes public:** it must be public before the first release, which the updater needs; the timing isn't set. Until then the repository at github.com/exaby73/or-notes is private.
