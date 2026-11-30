# Product

## Project context

- Classification: `greenfield`
- Evidence: Cadre was set up before any source code existed: the agent-workflow setup (`0d69015`), the Cadre harness (`3eb43e0`), the recorded product definition (`2b796ad`), and the 2026-11-29 decisions on the front end, issue tracker, licence, instructions, and the first build (`ce5b6b2`). The first source code is the CLI proof of concept, merged in PR #4 (`b566bba`): the Cargo workspace with the core and CLI crates, and the skill. The strict CLI (version 0.2.0) followed in PR #27 (`b8e2837`), the desktop app in PR #22, tracking health (0.3.0) in PR #38, and the rename to Orc Notes in PR #44 (`298084d`) with its follow-up, PR #52 (`0aa66cd`). Today the crates are `crates/orcnotes-core`, `crates/orcnotes`, `apps/desktop/src-tauri`, and `crates/release-tools` (the release's version, manifest, cask, and signature tools, and the tests of the repository's scripts), and the skill is in `skills/orcnotes/`.

## Name and summary

**Orc Notes** ("ORC" abbreviates orchestrator, as in the orc from The Lord of the Rings; the owner renamed the product on 2026-11-29, [decision](../docs/product-decisions.md#rename-or-notes-to-orc-notes)) is a local desktop app and CLI where orchestrator agents keep track of everything they have committed to, so nothing slips. Agents record entries in sessions and move them through workflows whose statuses and transitions they define and evolve themselves. The desktop app is a live, read-only view for people. Orc Notes is open source under MIT, copyright Hexsis Limited.

The full v1 definition is in [docs/product/overview.md](../docs/product/overview.md), its terms in [GLOSSARY.md](../GLOSSARY.md), and the decisions behind it in [docs/product-decisions.md](../docs/product-decisions.md). This file summarises them for Cadre; where they differ, those docs win.

## Users and problems

- **Orchestrator agents (primary users).** An orchestrator running 7 or 8 pieces of work at once lets some slip and forgets them: the work itself, a question it owes the user, a check, a test, research, or a prototype. With every commitment recorded in Orc Notes it sees that something has slipped and picks it back up, including after compaction or in a new agent conversation. Only the orchestrator writes; it records what its subagents did.
- **The people who run orchestrators (secondary users).** They want to see what their orchestrators are tracking, what changed recently, and what is waiting on them, without asking the orchestrator, and to copy a link to any of it into the agent chat.

## Outcomes and success measures

- An orchestrator can list everything it has left unfinished at any time, and notices slipped work by checking often.
- An orchestrator that loses its context, or a new agent resuming a session, rebuilds its working picture from Orc Notes alone, including the current instructions that apply to it.
- Agents shape workflows to how they and the user work, without the tool imposing a process.
- People see agents' changes in the desktop app as they happen, and any entry, version, session, or filtered view can be shared as an `orcnotes://` link both ways.
- Orc Notes works with no network connection; its only network traffic is checking for and downloading updates.

## Scope boundaries

In scope for v1:

- **Workspaces** (one per Git repository, shared by its worktrees, or named for work outside any repository), all in one SQLite database in the user's app-data folder.
- **Sessions** that any agent can resume, each with a **Session log** and a record of its events, closed only deliberately. An idle-after **Staleness rule** the agent declares marks a session stale, and starting or resuming another waits until each stale one is closed or kept with a reason; the agent proposes the cleanup to the user.
- **Entries** with a Markdown body, a **Human note** for people, a workflow and status, "part of", "blocked by", and "related to" links, and a full version history that keeps the reason for each consequential change; restorable deletion of finished entries only. An entry can't finish while it holds open fog, is blocked by an unfinished entry, or has unfinished children.
- Agent-defined **Workflows** with enforced transitions, four status groups, a "needs the human" flag, statuses and transitions that can require a reason, check-within **Staleness rules** on statuses, safe workflow migrations, a CLI-created baseline (or none, or a copy), and instructions stored in the database.
- **Instructions** in three layers: global, for every session on the machine; harness, for every session in one **Harness**, which each session records; and workspace. Each has a cadence (session start, resume, or reopen, every N writes, or session close). The CLI adds the instructions that come due to its normal output, and each stays pending until the agent acknowledges it; a pending start or every-N instruction holds the session's writes.
- **Maps** (an entry's children and fog, or a session's top-level entries and fog, combined into the workspace map) and **Fog items**, each belonging to one session and attached to any entry or to the session's top level, and each ending by promotion into an entry or by dismissal with a reason, borrowed from wayfinder's idea without its process.
- The `orcnotes` CLI, strict for agents: every write names its session, and the CLI refuses ambiguous, silent, or unchecked changes and waits for a current, acknowledged skill. Readable text by default, `--json` everywhere, references, skill install and refresh for Claude Code and Codex, daily update check.
- The desktop app: workspace cards, a grouped list (default), map and optional Kanban views, activity feed, entry detail with versions and comparisons, a Waiting on you section, filters, live updates, and management of skills, versions, and updates.
- One bundle (app, CLI, skill) from GitHub Releases, macOS first, installed through the Homebrew cask `orc-notes` from the Hexsis tap ([decision](../docs/product-decisions.md#release-orc-notes-unsigned-through-our-own-homebrew-tap)); the app updates itself and the CLI inside it.

The first build was a proof of concept: the CLI and its skill for Claude Code, completed in the `cli-proof-of-concept` track. The `strict-cli` track then made the CLI as strict as possible for agents (version 0.2.0, database schema version 4). The `desktop-app` track built the read-only app, `tracking-health` brought 0.3.0, and `rename-orc-notes` renamed everything to Orc Notes, with a one-time move of the data folder from before the rename ([ADR 0012](../docs/adr/0012-rename-to-orc-notes.md)). The orchestrator dogfoods it, tracking its own work on Orc Notes in Orc Notes and filing each finding as a GitHub issue labelled `dogfood`. Nothing has been released yet: the first release, 0.3.0 through Homebrew, is the `release-homebrew` track's.

Out of scope for v1:

- Network features beyond updates: accounts, sync, team sharing, telemetry.
- Editing work, or notifications, in the desktop app.
- An MCP server.
- Files written into repositories, or a per-repository rule.
- Wayfinder ticket types or processes.
- Running agents: Orc Notes records work; the orchestrator does it.

## Domain language

[GLOSSARY.md](../GLOSSARY.md) is authoritative: Orchestrator, Subagent, Harness, Workspace, Session, Entry, Version, Workflow, Status, Status group, Transition, Baseline, Instructions, Cadence, Acknowledgement, Staleness rule, Human note, Session log, Link, Map, Fog item, and Reference. Avoid "board", "task", "ticket", and "kind" for these concepts.

## Settled targets

- **CLI response time:** with a release build and a workspace of 1,000 entries, a read (`entry list`, `entry show`) averages under 50 ms and a write (`entry add`, `entry status`) under 100 ms. The `cli-proof-of-concept` track set them, and `task bench` checks them; it measured 5.7 ms per read and 5.3 ms per write on 2026-11-29, and 7.7 ms per read and 6.7 ms per write with the strict checks of 0.2.0 the same day.

## Open questions

- **App rendering size:** the largest workspace the desktop app must render smoothly isn't set yet; propose it in the track that builds the app.
- **When the repository goes public:** it must be public before the first release, which the updater needs; the timing isn't set. Until then the repository at github.com/Hexsis-LLC/orc-notes is private.
