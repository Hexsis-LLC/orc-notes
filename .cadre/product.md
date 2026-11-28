# Product

## Project context

- Classification: `greenfield`
- Evidence: Cadre was set up before any source code existed: the agent-workflow setup (`0d69015`), the Cadre harness (`3eb43e0`), the recorded product definition (`2b796ad`), and the 2026-11-29 decisions on the front end, issue tracker, licence, instructions, and the first build (`ce5b6b2`). The first source code is the CLI proof of concept, merged in PR #4 (`b566bba`): the Cargo workspace with `crates/ornotes-core` and `crates/ornotes`, and the skill in `skills/ornotes/`. The desktop app doesn't exist yet.

## Name and summary

**OR Notes** ("OR" stands for orchestrator) is a local desktop app and CLI where orchestrator agents keep track of everything they have committed to, so nothing slips. Agents record entries in sessions and move them through workflows whose statuses and transitions they define and evolve themselves. The desktop app is a live, read-only view for people. OR Notes is open source under MIT.

The full v1 definition is in [docs/product/overview.md](../docs/product/overview.md), its terms in [GLOSSARY.md](../GLOSSARY.md), and the decisions behind it in [docs/product-decisions.md](../docs/product-decisions.md). This file summarises them for Cadre; where they differ, those docs win.

## Users and problems

- **Orchestrator agents (primary users).** An orchestrator running 7 or 8 pieces of work at once lets some slip and forgets them: the work itself, a question it owes the user, a check, a test, research, or a prototype. With every commitment recorded in OR Notes it sees that something has slipped and picks it back up, including after compaction or in a new agent conversation. Only the orchestrator writes; it records what its subagents did.
- **The people who run orchestrators (secondary users).** They want to see what their orchestrators are tracking, what changed recently, and what is waiting on them, without asking the orchestrator, and to copy a link to any of it into the agent chat.

## Outcomes and success measures

- An orchestrator can list everything it has left unfinished at any time, and notices slipped work by checking often.
- An orchestrator that loses its context, or a new agent resuming a session, rebuilds its working picture from OR Notes alone, including the current instructions that apply to it.
- Agents shape workflows to how they and the user work, without the tool imposing a process.
- People see agents' changes in the desktop app as they happen, and any entry, version, session, or filtered view can be shared as an `ornotes://` link both ways.
- OR Notes works with no network connection; its only network traffic is checking for and downloading updates.

## Scope boundaries

In scope for v1:

- **Workspaces** (one per Git repository, shared by its worktrees, or named for work outside any repository), all in one SQLite database in the user's app-data folder.
- **Sessions** that any agent can resume, closed only deliberately; stale-session cleanup the agent proposes to the user.
- **Entries** with a Markdown body, a workflow and status, "part of", "blocked by", and "related to" links, and a full version history; restorable deletion.
- Agent-defined **Workflows** with enforced transitions, four status groups, a "needs the human" flag, safe workflow migrations, a CLI-created baseline (or none, or a copy), and instructions stored in the database.
- **Instructions** in three layers: global, for every session on the machine; harness, for every session in one **Harness**, which each session records; and workspace. Each has a cadence (session start or resume, every N writes, or session close), and the CLI adds the instructions that are due to its normal output.
- **Maps** (an entry's children and fog, or a session's top-level entries and fog, combined into the workspace map) and **Fog items**, each belonging to one session and attached to any entry or to the session's top level, borrowed from wayfinder's idea without its process.
- The `ornotes` CLI: readable text by default, `--json` everywhere, references, skill install and refresh for Claude Code and Codex, daily update check.
- The desktop app: workspace cards, a grouped list (default), map and optional Kanban views, activity feed, entry detail with versions and comparisons, a Waiting on you section, filters, live updates, and management of skills, versions, and updates.
- One bundle (app, CLI, skill) from GitHub Releases, macOS first.

The first build was a proof of concept: the `ornotes` CLI and its skill for Claude Code, completed in the `cli-proof-of-concept` track. The orchestrator now dogfoods it, tracking its own work on OR Notes in OR Notes and filing each finding as a GitHub issue labelled `dogfood`. The desktop app follows in the next track. The proof of concept isn't a release.

Out of scope for v1:

- Network features beyond updates: accounts, sync, team sharing, telemetry.
- Editing work, or notifications, in the desktop app.
- An MCP server.
- Files written into repositories, or a per-repository rule.
- Wayfinder ticket types or processes.
- Running agents: OR Notes records work; the orchestrator does it.

## Domain language

[GLOSSARY.md](../GLOSSARY.md) is authoritative: Orchestrator, Subagent, Harness, Workspace, Session, Entry, Version, Workflow, Status, Status group, Transition, Baseline, Instructions, Cadence, Link, Map, Fog item, and Reference. Avoid "board", "task", "ticket", and "kind" for these concepts.

## Settled targets

- **CLI response time:** with a release build and a workspace of 1,000 entries, a read (`entry list`, `entry show`) averages under 50 ms and a write (`entry add`, `entry status`) under 100 ms. The `cli-proof-of-concept` track set them, and `task bench` checks them; it measured 5.7 ms per read and 5.3 ms per write on 2026-11-29.

## Open questions

- **App rendering size:** the largest workspace the desktop app must render smoothly isn't set yet; propose it in the track that builds the app.
- **When the repository goes public:** it must be public before the first release, which the updater needs; the timing isn't set. Until then the repository at github.com/exaby73/or-notes is private.
