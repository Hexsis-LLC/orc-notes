# Orc Notes Product Overview

What Orc Notes is and what v1 does. Read this before you design or build any part of it. The terms in **bold** are defined in [GLOSSARY.md](../../GLOSSARY.md), and the decisions behind each section are in [product-decisions.md](../product-decisions.md).

## Purpose

An **Orchestrator** coordinating several pieces of work at once loses track of some of them: a piece of work slips, a question for the user is never asked, a check is never run. Orc Notes is where the orchestrator records everything it has committed to, so that it notices when something has slipped and picks it back up, including after compaction or in a new agent conversation.

Orc Notes tracks commitments. It is not documentation, which stays with Cadre and docs-governance. Only the orchestrator writes to it; it records what its **Subagents** did.

Orc Notes runs on the user's machine. Its network traffic is checking for and downloading updates, which a setting turns off, and, only on a machine the owner connects, syncing with a sync service the owner hosts ([Sync](#sync)). It writes no files into repositories, isn't Git-based, and has no team sharing.

## Workspaces and Sessions

- A **Workspace** belongs to one Git repository and is shared by all of its worktrees. Work outside any repository names a workspace explicitly.
- All workspaces share one SQLite database in the user's app-data folder.
- A **Session** is one orchestrator's body of work in a workspace, and can span many agent conversations. An agent starts it by name, and any agent can resume it by name. Every write in a session names it with `--session`; nothing falls back to an environment variable, and the output of every write names the session it acted in.
- Each session keeps a **Session log**: a chronological, append-only journal of decisions, approvals, merges, and other events that aren't one entry's state. Each line has its text, time, and session, and can name related entries; lines are never edited or removed. With the log, Orc Notes is the orchestrator's only log, and it keeps no notes file beside it to survive compaction.
- A log line that defers, promises, or hands off something creates each thing it promises as a **Follow-up** in the same command: an entry with its own next step, related to the entries the line names. The line and its follow-ups are written together or not at all.
- Resuming a session prints where it stands, after compaction or in a new agent conversation: its unfinished entries with their next steps, those waiting on the human, its fog items, its most recent log lines with their follow-ups, its most recent versions, its open checkpoint's pending items, and its pending friction keys. `orcnotes session show` prints the same summary for re-reading, without counting as a resume or making any instruction pending again.
- A session's **Context check** holds its writes once it has made 25 session writes or written for 60 minutes of **Active time**, by default, since its latest start, resume, reopen, or check, so an agent whose context its harness compacted gets its rules back before it writes again. It works the same in every harness, through the CLI alone. `orcnotes session check` prints the session's state and each standing instruction's ID and first five words; the agent answers that it has them all, names the ones it's missing to print them in full, or reloads them all, and `session resume` also clears it. Answering counts as no write and makes no instruction pending again.
- A session records the **Harness** its orchestrator runs in, from a closed set the CLI grows on purpose: `claude-code`, `codex`, and `t3-code`. A change of harness on resume is recorded and printed.
- Every session change is kept as an event: start, resume, harness change, close, reopen, delete, restore, and keep. Reopening, deleting, and restoring a session each need a reason, and resuming a session shows its recent events.
- An entry is unfinished while its status is outside the done group. Abandoning an entry means moving it to a done-group status such as "dropped".
- A session closes only when an agent closes it. The CLI refuses while a checkpoint item or a friction key is pending in it, and while unfinished entries or fog items remain: each unfinished entry must first be moved to another session or abandoned, and each fog item turned into an entry, moved to another session, or dismissed with a reason.
- The CLI lists sessions with their last activity and unfinished-entry counts. An agent declares when a session goes stale with an idle-after **Staleness rule** for the workspace; there's no default rule. While another session is stale, starting or resuming a session is refused until each stale one is closed, or kept with a reason. The skill tells an agent to ask the user whether to clean stale sessions up.
- Cleaning up closes a session. A closed session stays readable and can be reopened. Deleting a session is a separate command.

## Entries

- An **Entry** has a short ID unique to its workspace, a title, a **Workflow** and **Status**, a Markdown body, its session, and timestamps.
- Every unfinished entry has a **Next step**: one line of at most 200 characters saying what happens next, and who takes it: the agent, a subagent, or the human. `entry add` requires it, and so does every change into an unfinished status; finishing an entry clears it. `entry next` changes it, each change is versioned, and `entry list`, `session resume`, and the desktop app show it. Reshaping a workflow keeps each moved entry's next step and needs none. Writes to an unfinished entry with no next step, such as one from before next steps, are refused until it gets one.
- An unfinished entry is drifting once the **Session log** has named it a set number of times, 3 by default, since its next step last changed (**Drift**). Every write to a drifting entry, a log line naming it included, is refused until the same command changes its next step or finishes it, and the refusal names the lines that counted.
- Entries link as "part of" (a parent, nested to any depth), "blocked by", and "related to". The CLI refuses a link that would make a loop, over "part of" and "blocked by" together, such as a child blocked by its own parent.
- An entry can carry a **Checklist**: items such as the checks in a plan, added one by one or from a file, each ticked with evidence of what was run or seen, or waived with a reason.
- A next step the human takes must sit on a status that needs the human, so every view of what waits on the person shows it. An agent can park an unfinished entry that waits on something outside Orc Notes until a **Revisit time**; until then it isn't overdue and its next step isn't questioned.
- Every change to an entry is kept as a **Version**. Agents can read any version, compare two, and ask what changed in a workspace or session since a time or version.
- `entry add` requires the starting status, which can't be in the done group: an entry finishes only by moving along a transition.
- Deleting an entry needs a reason and hides it; it stays in history and can be restored, which also needs a reason. Only a finished entry with no live children, no unfinished entry blocked by it, and no open fog can be deleted. Work that's no longer needed moves to a done-group status such as "dropped", which the baseline includes.
- Entries move between sessions with a reason, and the fog items attached to an entry move with it. An agent writes only to its own session's entries and fog; it takes another session's entry over by moving it to its own session.
- A status or a transition can require a reason, and every reason is kept on the version it writes. The baseline requires one for every move to "dropped" and for every reopen. `orcnotes entry reopen` moves a finished entry back to its workflow's first unfinished status along a transition, with a reason; the baseline workflows have one from each done-group status, and a workflow without one is refused with the command that adds it.
- An entry can carry a **Human note**: a versioned field beside the body, written for a person who may know little about the project, in ASD-STE100 Simplified Technical English with enough context. It is Markdown with six headings, in order: what the entry is, what the agent needs from the person, why it needs them, the options, the agent's recommendation, and how to answer. The CLI refuses a new note without them. Moving an entry into a status that needs the human requires a new human note in the same command, and so does editing the body of an entry in such a status. Agents see human notes only when they ask for them; the desktop app shows them to people.
- An entry can't be finished while it holds open fog items or open checklist items, while an entry it's blocked by is unfinished, or while it has unfinished children. The CLI refuses any change that would put such an entry in a done-group status, including a workflow change that regroups, merges, or removes its status or moves it, and names what blocks it.
- A command that would change nothing is refused, and so is a filter or an input that names something that doesn't exist.
- v1 has no priority, labels, or due dates; agents express those through workflows or the body.

## Workflows

- Agents define each **Workflow**: its **Statuses**, each mapped to a **Status group** (to do, in progress, waiting, done), and the **Transitions** between them. A status can be marked as needing the human.
- The CLI refuses a status change that isn't a transition, and lists the transitions that are.
- Agents reshape workflows as they work. The CLI renames, merges, and removes statuses, changes transitions, and moves entries between workflows, mapping every affected entry to a status the agent names. Each change happens all at once or not at all, is versioned, lists every entry it affects, and needs a reason when it moves entries. A change that would leave an unfinished status with no path to a done-group status is refused.
- A new workspace starts from the **Baseline** the CLI creates (`orcnotes init`), from nothing, or from another workspace's workflows and workspace instructions. CLI updates never change an existing workspace's workflows or instructions, but the CLI's own rules and defaults, such as the drift threshold and the checkpoint, apply to it once the CLI is updated. The one exception: the migration to schema 7 adds the baseline's reopen transitions to `work`, `question`, and `check` workflows that still match the baseline, and leaves customised ones alone.
- Staleness rules have no built-in default. An agent declares a check-within **Staleness rule** on a status, and an entry in that status that hasn't been changed itself or touched within it is overdue (a change to its workflow or a link from another entry doesn't count): `entry list --overdue` lists it, and the session's writes are refused until each overdue entry is moved, touched with a note, or given a new next step. The CLI lists unfinished entries with when each last changed, and the open fog.

## Instructions

- **Instructions** come in three layers, all in the same SQLite database: **global instructions**, for every session on the user's machine; **harness instructions**, for every session in one **Harness**; and a workspace's instructions.
- A workspace's instructions are the agent's own notes, which it writes and keeps current, plus a reference generated from the live workflows. One command prints them with the global and harness instructions that apply. The skill tells agents to read them at the start of each agent conversation and after compaction, because the skill's examples and a workspace's real workflows drift apart by design.
- Global and harness instructions hold chores that don't belong in a repository rule, such as unlinking merged pull requests from the thread in T3 Code.
- Each instruction has a **Cadence**: on session start, resume, or reopen, every N writes, every N writes once a set time has also passed (such as `every:10/30m`), or on session close. An every-N instruction counts its writes, and its time, from its latest acknowledgement in the session, so it never comes due on the write that acknowledges it.
- An instruction that comes due is pending until the agent gives an **Acknowledgement** with `orcnotes instructions ack`. While a start or every-N instruction is pending, the session's writes are refused; reads still work. A session closes only after every close instruction is acknowledged. A close refused over its close instructions leaves them pending, and only then can they be acknowledged; they hold only the next close and any edit or removal of that instruction, so the agent can still do what they ask.
- `orcnotes instructions ack` takes several instruction IDs, each named, with one shared note, and acknowledges none if any isn't pending. A session write that carries out pending instructions can name them with `--for` and acknowledges them in the same command, with what it wrote as the evidence, once it names every pending start and every-N instruction.
- The baseline adds two workspace instructions: record every commitment first, at session start, and empty the session before closing it, at close. A workspace created before 0.3.0 may also hold a third, to list unfinished entries and open fog every 10 writes, which the **Checkpoint** replaces; the agent removes it, since CLI updates don't.
- Removing an instruction needs a reason, and the instruction stays in history.

## Maps and fog

- Any entry with children or fog is a **Map**: the graph of those children, their links, and the fog. A session's top-level entries and fog form that session's map, and the workspace map combines every session's map.
- A map can hold **Fog items**: known unknowns, just a title, until an agent promotes it into an entry with a workflow and status, or dismisses it with a reason. A dismissed fog item stays in history and the CLI always shows it, but it no longer blocks finishing an entry or closing a session. Like every entry, every fog item belongs to one session, and it attaches either to any entry or to its session's top level. An entry with fog shows as a small map of its own, with the fog beside it until an agent promotes the fog into a child entry of that entry. A fog item moves with the entry it's attached to; moved to another session on its own, it goes to that session's top level or to an entry there that the agent names. A session can't close while it holds any open fog item, and an entry can't be finished while it holds one or have one attached once it is finished. Every fog change is kept as an event, and moving a fog item needs a reason.
- Each **Checkpoint** raises every open fog item of its session as an item to settle, so a fog item can't slip unseen.
- In `orcnotes map`, each entry with children shows a roll-up over its live descendants: how many wait on the human, the open fog on it and them, and how many are finished out of the total (`2 waiting on you · 1 fog · 3/7 done`). Deleted entries and dismissed fog don't count.
- This borrows the idea of wayfinder's map and fog of war, and nothing else: no ticket types, steps, or process.

## Checkpoints and friction

- A **Checkpoint** is Orc Notes checking, for the agent, what may have slipped in a session since the last checkpoint. It raises at most one item per entry, the most urgent first: overdue, drifting, with no next step, named by a new log line and not updated since, or with a next step that may be out of date. It also raises each open fog item, each new log line that created no follow-up, and one question: any friction since the last check? It also raises an entry whose human-owned next step sits on a status that doesn't need the human, one whose blocker has finished, one whose revisit time has passed, and each entry with open checklist items. An entry parked until a revisit time isn't questioned about its next step before then.
- A session's first write opens its first checkpoint. After that, a checkpoint comes due at the first session write once the session has made 10 writes since the last one opened and 20 minutes have passed since the last one was settled. `orcnotes checkpoint run` opens one at once: it is what "check that nothing slipped" means, never a bare answer.
- While an item is pending, the session's writes are refused, except entry and fog commands about that item's entry or fog item, a write that resolves an overdue entry, recording friction, and the commands that settle items. The agent settles items by naming each one, several per command if it likes, never a whole checkpoint at once. Some items settle only by the write that clears them, such as a new next step; others also take a stated outcome, such as "no update needed" with a note.
- The agent records each piece of **Friction**, such as a retried command or a shell-quoting error, with `orcnotes friction add`, under a key that names its cause so repeats count together. When a key reaches 3 occurrences in a workspace, by default, it holds the session's writes until the agent settles it as the user's **Friction policy** allows: surface it to the user with a proposal (the default), fix or file it, or add an instruction for the agent itself. Dismissing it with a reason is always allowed.
- The thresholds for drift, friction, checkpoints, and the context check, and every friction policy, change only on the user's word, which the CLI records with `--user-said`.
- The orchestrator runs a **Retro** on its session as it works. `orcnotes retro` reports what happened since the session's last recorded retro: friction, the CLI's refusals by code from the machine's **Refusal log**, context checks, reopened and corrected entries, checkpoint outcomes, instructions added, and time spent overdue and waiting on the human. `orcnotes retro record` records one, with links to the instructions, issues, and entries it produced.

## The CLI

- `orcnotes` is the only way agents use Orc Notes. v1 has no MCP server.
- It prints short, readable text by default and JSON with `--json` on every command.
- It is as strict as possible: wherever it could refuse, require, or record explicitly, it doesn't warn, fall back to a default, or silently forgive.
- It adds the instructions that are due, by their cadence, to its normal output, so the agent can't miss them, and holds the session's writes until each is acknowledged. It prints a checkpoint that comes due and a friction key that reaches its threshold the same way, each with the commands that settle it.
- When several holds stack, it refuses in a fixed order, and each refusal gives the exact commands that clear it; no refusal blocks the only command that clears it ([ADR 0006](../adr/0006-acknowledgement-model.md)). A refusal repeated under the same hold prints one line naming the hold and the command that lists it.
- A refused command changes no work, but it records one row in the machine's refusal log: its code, the command's name without its arguments, the session it named, and when. The log never syncs, keeps its newest 10,000 rows, and never refuses.
- `orcnotes log add` writes a line in the acting session's log, naming any related entries and, with `--follow-up`, creating its follow-ups, and `orcnotes log` lists the log, of the workspace or one session, since a point in time, newest last, with each line's follow-ups.
- It keeps no state between calls and never needs the desktop app running. Its settings, including the update-check switch it shares with the desktop app, and the desktop app's last update check, which the CLI reads, live in the app-data folder.
- `orcnotes link` builds **References** (`orcnotes://` links) to a workspace, session, entry, version, comparison, or filtered view, and `orcnotes show` opens them.
- It writes the Orc Notes skill into the global skill folders of Claude Code and Codex and refreshes it on the first run after the CLI is upgraded. It refuses writes while the skill is missing, failed to refresh, would be downgraded, or is older in a copy installed inside the project, and after a refresh until the agent rereads the skill and runs `orcnotes skills ack`. A build that isn't the installed CLI runs only against other folders.
- It makes no network request of its own, except to the owner's sync service on a machine the owner connects to it ([Sync](#sync)): from 0.4.0 it connects and asks for the service's status there, and from 0.5.0 it sends its writes there and receives the other machines' work. At most once a day the desktop app checks for a newer release, and the CLI reads what the app found. `orcnotes update` hands the update to the desktop app's updater, which installs the new bundle, CLI included. No refusal ever depends on the network. In 0.3.0 the CLI doesn't yet tell agents about a newer release; the agent acknowledging each newer version once ([decision](../product-decisions.md#ship-one-bundle-from-github-releases-macos-first)) comes with the agent-skills track ([pull request #41](https://github.com/Hexsis-LLC/orc-notes/pull/41)).

## The desktop app

- It opens on the workspace list: one card per workspace, most recently active first, each showing its name, repository path, last activity, open sessions, and entries waiting on the human.
- Inside a workspace, the default view is a list grouped by status group. The workspace map (entries placed by the depth of their "blocked by" links, those links drawn as arrows, fog at the edges, highlighting an entry's whole chain on hover, and opening an entry's own map on click) is one click away, and a Kanban view is optional. The app remembers the last view used in each workspace.
- It also shows an activity feed, entry detail (rendered Markdown, versions, and comparisons), and a Waiting on you section listing entries whose status needs the human. Where an agent has written a human note on an entry, a note written for a person, entry detail and Waiting on you show that note first and keep the agent's own notes in a collapsed "Agent notes" section.
- On the map and in entry detail it shows open fog; fog an agent has dismissed stays hidden unless the person turns on "Show dismissed fog". The CLI always shows agents every fog item.
- Each session has a Log tab showing its session log, newest first, with the entries each line names linked.
- An Instructions screen shows the machine's global and harness instructions, grouped by harness, and each workspace has an Instructions tab with its own instructions and the reference generated from its live workflows. Each instruction shows its text, cadence, and ID, with copy-link.
- An Add a project page gives a prompt to copy to any agent, tailored by harness, repository, and session, that walks the agent through setting Orc Notes up in a repository on this machine; the app itself writes nothing ([decision](../product-decisions.md#add-a-project-by-copying-a-setup-prompt-to-an-agent)).
- It shows each entry's next step and whether it is drifting, a session's open checkpoint, and friction keys, policies, and settlements, with the user's words behind each policy and threshold.
- It filters by session, workflow, status group, status, needing the human, and text. Every filter can be part of a reference.
- It updates live as agents write: every new entry and every change shows with no refresh. A refresh button in the toolbar and `⌘R` re-read the current view as a fallback. Copy-link is everywhere, and opening a reference takes the app straight to it.
- Its design is functional, clean, and uncluttered, minimal but not stark, with strict alignment: one spacing scale, shared edges and baselines, columns that line up across rows, and tabular numerals.
- In v1 it changes no session, entry, or instruction and sends no notifications. It does manage Orc Notes itself: the skill, the CLI and app versions, and updates. On macOS it updates itself, and closing its window leaves it running, as macOS apps do. On Linux the system package manager updates it, and closing its window hides it to a tray icon in the bar, or quits it where no bar hosts one.

## Sync

Sync is being built in phases by the Cadre track `sync-service` ([decision](../product-decisions.md#build-sync-to-the-approved-plan)); this section describes where it leads.

- The owner's own machines sync through one small service the owner hosts with Docker Compose, such as on Coolify or Dokploy ([operations/sync-service.md](../operations/sync-service.md)). There is no hosted Orc Notes service and no account.
- Sync is opt-in: a machine sends nothing until the owner adds it in the service's web UI and connects it with its one-time token. A machine that isn't connected works offline exactly as before.
- Each write commits on its own machine first, then sends its change at once, and queues it when the service doesn't answer. The app keeps a live connection, so another machine's change shows within about a second.
- Every machine replays every change in the service's order through the same rules the CLI enforces. A change that no longer fits holds the session that wrote it until its agent settles it.
- Every machine can read the others' work, read-only and labelled with its machine: the CLI with `--machine`, and the app on its Other machines page. A reference that names a machine opens the same thing on every machine. Agents change work only on the machine that owns it.
- What belongs to a machine stays on it: its global friction policies, its settings, and its skill copy. Global and harness instructions apply on all the owner's machines, and an instruction may be scoped to one machine, from 0.5.1 ([decision](../product-decisions.md#apply-global-and-harness-instructions-on-all-the-owners-machines)).

## Distribution

- One bundle, at one version: the desktop app, the CLI inside it, and the skill. v1 has no install without the app.
- On macOS it installs only through Homebrew, from the Hexsis tap: `brew install --cask hexsis-llc/tap/orc-notes`. The cask puts the app in `/Applications` and links the CLI onto the user's PATH from inside the app, and the app updates itself ([operations/install.md](../operations/install.md)).
- On Arch Linux (x86_64) it installs as the package `orc-notes-bin`, from the repository's PKGBUILD with `makepkg -si` until the package is on the AUR, then with `yay -S orc-notes-bin`. The package puts the app and the CLI in `/usr/bin`, and the system package manager updates both ([decision](../product-decisions.md#release-orc-notes-for-arch-linux-through-the-aur)).
- On Debian 12, Ubuntu 22.04, Fedora 41, RHEL 10 with EPEL and CRB, and their newer releases (x86_64), it installs as the package `orc-notes`, a `.deb` or an `.rpm` downloaded from the GitHub Release and installed with `apt` or `dnf`. Each puts the app and the CLI in `/usr/bin`, and installing the newest release's package updates both ([decision](../product-decisions.md#release-deb-and-rpm-packages-as-downloads-from-each-github-release)).
- Releases are unsigned for now: macOS asks the person to allow the app the first time they open it.
- The macOS build is made on the owner's Mac and the Linux build on the owner's Arch machine, and both are published to the same GitHub Release, so the repository must be public before the first one ([operations/release.md](../operations/release.md)).
- macOS, Arch Linux, Debian and Ubuntu, and Fedora and RHEL; Windows, other Linux distributions, and package repositories later.
- MIT licence.

## Out of scope for v1

- Any network feature beyond updates and opt-in sync between the owner's own machines: accounts, a hosted service, team sharing, telemetry.
- Editing work, or notifications, in the desktop app.
- An MCP server.
- Built-in wayfinder ticket types or processes.
- Reading promises or friction from text. The CLI enforces the structure (follow-ups, checkpoint items, and friction thresholds), and the agent supplies the judgement.
- Running agents. Orc Notes records work; the orchestrator does it.
