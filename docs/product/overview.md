# OR Notes Product Overview

What OR Notes is and what v1 does. Read this before you design or build any part of it. The terms in **bold** are defined in [GLOSSARY.md](../../GLOSSARY.md), and the decisions behind each section are in [product-decisions.md](../product-decisions.md).

## Purpose

An **Orchestrator** coordinating several pieces of work at once loses track of some of them: a piece of work slips, a question for the user is never asked, a check is never run. OR Notes is where the orchestrator records everything it has committed to, so that it notices when something has slipped and picks it back up, including after compaction or in a new agent conversation.

OR Notes tracks commitments. It is not documentation, which stays with Cadre and docs-governance. Only the orchestrator writes to it; it records what its **Subagents** did.

OR Notes runs on the user's machine. Its only network traffic is checking for and downloading updates, which a setting turns off. It writes no files into repositories, isn't Git-based, and has no team sharing.

## Workspaces and Sessions

- A **Workspace** belongs to one Git repository and is shared by all of its worktrees. Work outside any repository names a workspace explicitly.
- All workspaces share one SQLite database in the user's app-data folder.
- A **Session** is one orchestrator's body of work in a workspace, and can span many agent conversations. An agent starts it by name, and any agent can resume it by name. Every write in a session names it with `--session`; nothing falls back to an environment variable, and the output of every write names the session it acted in.
- Each session keeps a **Session log**: a chronological, append-only journal of decisions, approvals, merges, and other events that aren't one entry's state. Each line has its text, time, and session, and can name related entries; lines are never edited or removed. With the log, OR Notes is the orchestrator's only log, and it keeps no checkpoint file beside it.
- Resuming a session prints where it stands, after compaction or in a new agent conversation: its unfinished entries, those waiting on the human, its fog items, its most recent log lines, and its most recent versions.
- A session records the **Harness** its orchestrator runs in, from a closed set the CLI grows on purpose: `claude-code`, `codex`, and `t3-code`. A change of harness on resume is recorded and printed.
- Every session change is kept as an event: start, resume, harness change, close, reopen, delete, restore, and keep. Reopening, deleting, and restoring a session each need a reason, and resuming a session shows its recent events.
- An entry is unfinished while its status is outside the done group. Abandoning an entry means moving it to a done-group status such as "dropped".
- A session closes only when an agent closes it. The CLI refuses while unfinished entries or fog items remain: each unfinished entry must first be moved to another session or abandoned, and each fog item turned into an entry, moved to another session, or dismissed with a reason.
- The CLI lists sessions with their last activity and unfinished-entry counts. An agent declares when a session goes stale with an idle-after **Staleness rule** for the workspace; there's no built-in threshold. While another session is stale, starting or resuming a session is refused until each stale one is closed, or kept with a reason. The skill tells an agent to ask the user whether to clean stale sessions up.
- Cleaning up closes a session. A closed session stays readable and can be reopened. Deleting a session is a separate command.

## Entries

- An **Entry** has a short ID unique to its workspace, a title, a **Workflow** and **Status**, a Markdown body, its session, and timestamps.
- Entries link as "part of" (a parent, nested to any depth), "blocked by", and "related to". The CLI refuses a "blocked by" link that would make a loop.
- Every change to an entry is kept as a **Version**. Agents can read any version, compare two, and ask what changed in a workspace or session since a time or version.
- `entry add` requires the starting status, which can't be in the done group: an entry finishes only by moving along a transition.
- Deleting an entry needs a reason and hides it; it stays in history and can be restored, which also needs a reason. Only a finished entry with no live children, no unfinished entry blocked by it, and no open fog can be deleted. Work that's no longer needed moves to a done-group status such as "dropped", which the baseline includes.
- Entries move between sessions with a reason, and the fog items attached to an entry move with it. An agent writes only to its own session's entries and fog; it takes another session's entry over by moving it to its own session.
- A status or a transition can require a reason, and every reason is kept on the version it writes. The baseline requires one for every move to "dropped" and for reopening "done".
- An entry can carry a **Human note**: a versioned field beside the body, written for a person who may know little about the project, in ASD-STE100 Simplified Technical English with enough context. It is Markdown with six headings, in order: what the entry is, what the agent needs from the person, why it needs them, the options, the agent's recommendation, and how to answer. The CLI refuses a new note without them. Moving an entry into a status that needs the human requires a new human note in the same command, and so does editing the body of an entry in such a status. Agents see human notes only when they ask for them; the desktop app shows them to people.
- An entry can't be finished while it holds open fog items, while an entry it's blocked by is unfinished, or while it has unfinished children. The CLI refuses any change that would put such an entry in a done-group status, including a workflow change that regroups, merges, or removes its status or moves it, and names what blocks it.
- A command that would change nothing is refused, and so is a filter or an input that names something that doesn't exist.
- v1 has no priority, labels, or due dates; agents express those through workflows or the body.

## Workflows

- Agents define each **Workflow**: its **Statuses**, each mapped to a **Status group** (to do, in progress, waiting, done), and the **Transitions** between them. A status can be marked as needing the human.
- The CLI refuses a status change that isn't a transition, and lists the transitions that are.
- Agents reshape workflows as they work. The CLI renames, merges, and removes statuses, changes transitions, and moves entries between workflows, mapping every affected entry to a status the agent names. Each change happens all at once or not at all, is versioned, lists every entry it affects, and needs a reason when it moves entries. A change that would leave an unfinished status with no path to a done-group status is refused.
- A new workspace starts from the **Baseline** the CLI creates (`ornotes init`), from nothing, or from another workspace's workflows and workspace instructions. CLI updates never change an existing workspace.
- There's no built-in threshold for stale work. An agent declares a check-within **Staleness rule** on a status, and an entry in that status that hasn't been changed itself or touched within it is overdue (a change to its workflow or a link from another entry doesn't count): `entry list --overdue` lists it, and the session's writes are refused until each overdue entry is moved or touched with a note. The CLI lists unfinished entries with when each last changed, and the open fog.

## Instructions

- **Instructions** come in three layers, all in the same SQLite database: **global instructions**, for every session on the user's machine; **harness instructions**, for every session in one **Harness**; and a workspace's instructions.
- A workspace's instructions are the agent's own notes, which it writes and keeps current, plus a reference generated from the live workflows. One command prints them with the global and harness instructions that apply. The skill tells agents to read them at the start of each agent conversation and after compaction, because the skill's examples and a workspace's real workflows drift apart by design.
- Global and harness instructions hold chores that don't belong in a repository rule, such as unlinking merged pull requests from the thread in T3 Code.
- Each instruction has a **Cadence**: on session start, resume, or reopen, every N writes, or on session close.
- An instruction that comes due is pending until the agent gives an **Acknowledgement** with `ornotes instructions ack`. While a start or every-N instruction is pending, the session's writes are refused; reads still work. A session closes only after every close instruction is acknowledged. A close refused over its close instructions leaves them pending, and only then can they be acknowledged; they hold only the next close and any edit or removal of that instruction, so the agent can still do what they ask.
- Removing an instruction needs a reason, and the instruction stays in history.

## Maps and fog

- Any entry with children or fog is a **Map**: the graph of those children, their links, and the fog. A session's top-level entries and fog form that session's map, and the workspace map combines every session's map.
- A map can hold **Fog items**: known unknowns, just a title, until an agent promotes it into an entry with a workflow and status, or dismisses it with a reason. A dismissed fog item stays in history and the CLI always shows it, but it no longer blocks finishing an entry or closing a session. Like every entry, every fog item belongs to one session, and it attaches either to any entry or to its session's top level. An entry with fog shows as a small map of its own, with the fog beside it until an agent promotes the fog into a child entry of that entry. A fog item moves with the entry it's attached to; moved to another session on its own, it goes to that session's top level or to an entry there that the agent names. A session can't close while it holds any open fog item, and an entry can't be finished while it holds one or have one attached once it is finished. Every fog change is kept as an event, and moving a fog item needs a reason.
- The routine check that lists unfinished entries also lists the open fog, so a fog item can't slip unseen.
- This borrows the idea of wayfinder's map and fog of war, and nothing else: no ticket types, steps, or process.

## The CLI

- `ornotes` is the only way agents use OR Notes. v1 has no MCP server.
- It prints short, readable text by default and JSON with `--json` on every command.
- It is as strict as possible: wherever it could refuse, require, or record explicitly, it doesn't warn, fall back to a default, or silently forgive.
- It adds the instructions that are due, by their cadence, to its normal output, so the agent can't miss them, and holds the session's writes until each is acknowledged.
- `ornotes log add` writes a line in the acting session's log, naming any related entries, and `ornotes log` lists the log, of the workspace or one session, since a point in time, newest last.
- It keeps no state between calls and never needs the desktop app running. Its settings, including the update-check switch it shares with the desktop app, and the time of its last update check live in the app-data folder.
- `ornotes link` builds **References** (`ornotes://` links) to a workspace, session, entry, version, comparison, or filtered view, and `ornotes show` opens them.
- It writes the OR Notes skill into the global skill folders of Claude Code and Codex and refreshes it on the first run after the CLI is upgraded. It refuses writes while the skill is missing, failed to refresh, would be downgraded, or is older in a copy installed inside the project, and after a refresh until the agent rereads the skill and runs `ornotes skills ack`. A build that isn't the installed CLI runs only against other folders.
- At most once a day it checks for a newer release, and the agent acknowledges each newer version once and passes it on. `ornotes update` installs it. No refusal ever depends on the network.

## The desktop app

- It opens on the workspace list: one card per workspace, most recently active first, each showing its name, repository path, last activity, open sessions, and entries waiting on the human.
- Inside a workspace, the default view is a list grouped by status group. The workspace map (entries placed by the depth of their "blocked by" links, those links drawn as arrows, fog at the edges, highlighting an entry's whole chain on hover, and opening an entry's own map on click) is one click away, and a Kanban view is optional. The app remembers the last view used in each workspace.
- It also shows an activity feed, entry detail (rendered Markdown, versions, and comparisons), and a Waiting on you section listing entries whose status needs the human. Where an agent has written a human note on an entry, a note written for a person, entry detail and Waiting on you show that note first and keep the agent's own notes in a collapsed "Agent notes" section.
- On the map and in entry detail it shows open fog; fog an agent has dismissed stays hidden unless the person turns on "Show dismissed fog". The CLI always shows agents every fog item.
- Each session has a Log tab showing its session log, newest first, with the entries each line names linked.
- An Instructions screen shows the machine's global and harness instructions, grouped by harness, and each workspace has an Instructions tab with its own instructions and the reference generated from its live workflows. Each instruction shows its text, cadence, and ID, with copy-link.
- It filters by session, workflow, status group, status, needing the human, and text. Every filter can be part of a reference.
- It updates live as agents write: every new entry and every change shows with no refresh. A refresh button in the toolbar and `⌘R` re-read the current view as a fallback. Copy-link is everywhere, and opening a reference takes the app straight to it.
- Its design is functional, clean, and uncluttered, minimal but not stark, with strict alignment: one spacing scale, shared edges and baselines, columns that line up across rows, and tabular numerals.
- In v1 it changes no session, entry, or instruction and sends no notifications. It does manage OR Notes itself: the skill, the CLI and app versions, and updates. It updates itself, and closing its window leaves it running, as macOS apps do.

## Distribution

- One bundle, at one version: the desktop app, the CLI it puts on the user's PATH, and the skill. v1 has no install without the app.
- Releases come from GitHub Releases, so the repository must be public before the first one.
- macOS first; Linux and Windows later.
- MIT licence.

## Out of scope for v1

- Any network feature beyond updates: accounts, sync, sharing, telemetry.
- Editing work, or notifications, in the desktop app.
- An MCP server.
- Built-in wayfinder ticket types or processes.
- Running agents. OR Notes records work; the orchestrator does it.
