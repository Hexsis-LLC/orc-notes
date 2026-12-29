# Glossary

Orc Notes is a local desktop app and CLI where orchestrator agents keep track of everything they have committed to, so nothing slips.

## Language

### Agents

**Orchestrator**:
The agent that coordinates the work in a **Session** and the only one that writes work to Orc Notes; the one change a person makes is deleting a whole **Workspace**. "Orc" in Orc Notes abbreviates orchestrator, and the orc is its mascot.
_Avoid_: Manager, lead agent

**Subagent**:
An agent the **Orchestrator** starts to do part of the work. It never writes to Orc Notes; the orchestrator records what it did.
_Avoid_: Worker, child agent

**Harness**:
The agent tool an **Orchestrator** runs in, named by an ID: a built-in one, `claude-code` (Claude Code), `codex` (Codex), `antigravity` (Antigravity), `grok-build` (Grok Build), or `t3-code` (T3 Code), or a **Registered harness**. Each **Session** records its harness, which `orcnotes session resume --harness` updates when the agent moves to another.
_Avoid_: Client, host, agent app

**Registered harness**:
A **Harness** an agent added with `orcnotes harness add <id> --name <display name>`, so sessions and harness **Instructions** can name it. It syncs to the owner's other **Machines**, and the desktop app shows it by its display name. A harness that is neither built in nor registered is refused.
_Avoid_: Custom harness, unknown harness

**Managed harness**:
A built-in **Harness** that Orc Notes keeps its skill for: Claude Code, Codex, Antigravity, or Grok Build. T3 Code isn't one, since it runs Claude Code or Codex, and neither is a **Registered harness**.
_Avoid_: Supported harness

**Skill folder**:
One of the two folders of a person's own that Orc Notes keeps a copy of its skill in: Claude Code's, or the shared `~/.agents/skills/`, which serves Codex, Antigravity, and Grok Build. **Managed harnesses** read other folders too, which Orc Notes only reads.
_Avoid_: Skills directory, install location

### Where work lives

**Workspace**:
Everything Orc Notes holds for one Git repository, shared by all of its worktrees, or for work outside any repository under a name the agent gives it: its **Workflows**, its workspace **Instructions**, and its **Sessions**. An agent can rename one, giving a reason, and its **Former names** then answer with a pointer to the new name. Its location on the **Machine** that holds it is the repository's root, or the folder a workspace outside any repository was made in. Agents create one; only a person deletes one, from the CLI at a terminal by typing its name, or from the desktop app. Deleting a shared one deletes it on the **Sync service** and every other **Machine** too, and the **Record of deletions** remembers it.
_Avoid_: Board, project

**Former name**:
A name a **Workspace** had before a rename. The CLI refuses it, naming the current name; the desktop app follows it to the workspace; and no other workspace on the **Machine** can take it while its workspace lives. Deleting the workspace removes its former names, so a new workspace can take them.
_Avoid_: Alias, old name

**Record of deletions**:
`deleted-workspaces.json` in the data folder: each **Workspace** deleted on this **Machine**, or by another machine's delete, with its name, repository path, and **Global ID**, so a checkout of it is told the user deleted it. It belongs to the machine and never syncs.
_Avoid_: Trash, tombstone (on a machine), deletion log

**Session**:
One **Orchestrator**'s body of work within a **Workspace**, owning its **Entries**, **Fog items**, and **Session log** and recording its **Harness**. It is not an agent conversation: one session can span many. Its **Context check** holds its writes after a while of writing until the agent confirms its **Instructions** are still in its context.
_Avoid_: Thread, conversation, run

**Entry**:
One thing an **Orchestrator** has committed to or is keeping track of, such as work, a question for the user, something to check, test, research, or prototype. It has a title, a Markdown body, a **Workflow** and **Status**, and **Links**, and can carry a **Human note**, a **Checklist**, a **Revisit time**, a **Wake trigger**, and a **Deadline**.
_Avoid_: Task, ticket, card, item

**Removed entry**:
What is left of an **Entry** once it has been deleted for 14 days: its ID, **Status**, and dates, and nothing it said. Until then a deleted entry is hidden and can be restored; after that it can't be read or restored, and a command that names it says when it was deleted. A **Session** deleted for 14 days goes with all it holds, and reads as one that never existed.
_Avoid_: Stub, tombstone, purged entry

**Human note**:
A versioned note on an **Entry**, beside the agent's body, written for a person who may know little about the project, in ASD-STE100 Simplified Technical English: Markdown sections that say what the entry is, what the agent needs from the person, why it needs them, the options, the agent's recommendation, and how to answer. Agents see it only when they ask for it.
_Avoid_: Summary, comment, description

**Next step**:
The one short action that comes next on an unfinished **Entry**, and who takes it: the **Orchestrator**, a **Subagent**, or the human. A next step the human takes sits on a **Status** that needs the human.
_Avoid_: Next action, to-do, plan

**Session log**:
A **Session**'s chronological journal: lines that each have their text, time, and session, are never edited, and can name related **Entries** and create **Follow-ups**. It holds decisions, approvals, merges, and other events that aren't one entry's state. While the session is open, a line goes after 30 days, once a **Retro** has followed it.
_Avoid_: Checkpoint (a **Checkpoint** is the check Orc Notes runs over a session, not its log), activity feed, changelog

**Follow-up**:
An **Entry** that a **Session log** line creates for something the line defers, promises, or hands off, related to the entries the line names.
_Avoid_: Reminder, promise, action item

**Checklist**:
The items an **Entry** must get through before it finishes, such as the checks in a plan, each ticked with evidence of what was run or seen, or waived with a reason. An entry can't finish while an item is open.
_Avoid_: Todo list, subtasks, acceptance criteria

**Revisit time**:
The time until which an agent parks an unfinished **Entry**: when the agent looks at it again. It may be the only end of the park, or the fallback for a **Wake trigger**. It is not when the work is needed, which is the **Deadline**.
_Avoid_: Snooze, reminder, due date

**Parked**:
Said of an unfinished **Entry** the agent has set aside to wait on something, until its **Revisit time** passes or its **Wake trigger** finishes or is deleted, whichever comes first. While parked, the entry isn't overdue and its **Next step** isn't questioned; when the park ends, a **Checkpoint** brings it back.
_Avoid_: Snoozed, deferred, on hold

**Wake trigger**:
The other **Entry** a **Parked** entry waits on: the park ends when that entry finishes or is deleted, and stays ended if it is reopened. It is always one of the parked entry's blockers.
_Avoid_: Dependency, wake condition, watch

**Park reason**:
Why an **Entry** is **Parked**, given by the agent when it parks it and kept until the park is cleared, even after the park ends.
_Avoid_: Snooze note, excuse

**Deadline**:
The time the real world needs an **Entry** by, separate from its **Revisit time**. **Checkpoints** warn before it, from the workspace's deadline warning, and when it has passed.
_Avoid_: Due date, revisit time, target date

**Version**:
The state of an **Entry** after one change. Every change makes a new version, which can carry the reason for the change, and past versions can be read and compared.
_Avoid_: Revision, snapshot (which means a **Workspace snapshot**, never an entry's state)

### How work moves

**Workflow**:
The **Statuses** an **Entry** can be in and the **Transitions** between them, defined and reshaped by agents. Every entry follows one workflow.
_Avoid_: Kind, entry type, category

**Status**:
Where an **Entry** stands within its **Workflow**. Every status belongs to one **Status group**, and a status can be marked as needing the human.
_Avoid_: State, column

**Status group**:
One of four groups every **Status** maps to: to do, in progress, waiting, or done. Views and queries use them across **Workflows**.
_Avoid_: Category, lane

**Transition**:
A move from one **Status** to another that its **Workflow** allows.
_Avoid_: Edge, move rule

**Baseline**:
The starting **Workflows** and workspace **Instructions** the CLI can create in a new **Workspace**, described in the skill.
_Avoid_: Template, default workflows

**Instructions**:
What agents should know and do as they work, in three layers: global, per **Harness**, and per **Workspace**. A workspace's instructions also include a reference generated from its live **Workflows**.
_Avoid_: Guide, playbook, rules

**Cadence**:
When one of the **Instructions** applies: when a **Session** starts, resumes, or reopens, every N writes, every N writes once a set time has also passed, or when it closes. An instruction that comes due is pending until it gets an **Acknowledgement**.
_Avoid_: Schedule, frequency, trigger

**Acknowledgement**:
An agent's record that it has read and acted on something the CLI held its writes for: a due instruction (`orcnotes instructions ack`) or a refreshed skill (`orcnotes skills ack`).
_Avoid_: Confirmation, receipt

**Staleness rule**:
A rule an agent declares for when its work goes stale: a check-within rule on a **Status**, after which an **Entry** in it is overdue, or an idle-after rule on a **Workspace**, after which a **Session**, open or closed, is stale. The CLI enforces it. A session is stale after 14 idle days where the agent sets no rule; a status has no default.
_Avoid_: Timeout, deadline, threshold

### Catching what slips

**Drift**:
The state of an unfinished **Entry** that the **Session log** has named a set number of times since its **Next step** last changed or was confirmed, so the next step may no longer say what happens next.
_Avoid_: Stale, overdue

**Checkpoint**:
A check Orc Notes runs for a **Session**, listing what may have slipped since the last one as items the **Orchestrator** settles one by one. It is neither the **Session log** nor a file kept beside it. A **Retro** looks further back, over the time since the last one. A settled one goes as an old **Session log** line does, except the session's latest.
_Avoid_: Review, sweep, audit

**Finished-entries hold**:
What stops a **Session**'s writes when a **Checkpoint** opens while the session holds 200 or more **Entries** that finished more than 7 days ago, until the **Orchestrator** deletes some or keeps them with a reason.
_Avoid_: Cleanup, limit, quota

**Friction**:
Something that slowed down or tripped up the **Orchestrator**, such as a command it had to retry or a shell-quoting error, recorded under a key that names its cause so repeats count together.
_Avoid_: Pain point, incident, annoyance

**Friction policy**:
The user's choice of how the **Orchestrator** settles **Friction** that keeps coming back: bring it to the user, fix or file it, or add to its own **Instructions**. It is set for every **Workspace** or for one, and for one kind of friction or every kind.
_Avoid_: Friction rule, friction setting

**Retro**:
An **Orchestrator**'s look back over a **Session** since its last retro, at its **Friction**, the CLI's refusals in the **Refusal log**, reopened and corrected **Entries**, **Checkpoint** outcomes, and time spent overdue or waiting on the human, to turn what slipped into **Instructions**, issues, or fixes. A recorded retro links what it produced.
_Avoid_: Review, post-mortem, audit

**Refusal log**:
A **Machine**'s record of each refusal the CLI made: its code, the command's name without its arguments, the **Session** it named, and when. It never syncs and keeps only its newest rows.
_Avoid_: Error log, audit log

**Context check**:
A forced acknowledgement that holds a **Session**'s writes after a set number of writes or a set **Active time** since its last start, resume, reopen, or check, until the agent proves that its standing **Instructions** are still in its context, by giving the last words of up to two that Orc Notes names, or reloads the ones that aren't, so an agent whose context a **Harness** compacted gets its rules back before it writes again.
_Avoid_: Heartbeat, timeout, session expiry, forced resume

**Active time**:
A **Session**'s writing time: the time between its writes, with each wait longer than five minutes counted as five minutes, so idling never counts as work.
_Avoid_: Session age, elapsed time

### Maps

**Link**:
A connection between two **Entries**: "part of" (a child of a parent), "blocked by" (can't finish until another does), or "related to" (connected, without blocking).
_Avoid_: Relation, dependency

**Map**:
A graph of **Entries**, their **Links**, and **Fog items**: either an entry with its children or fog, or a **Session**'s top-level entries and fog. A **Workspace**'s workspace map combines the maps of all its sessions.
_Avoid_: Plan, roadmap, tree

**Fog item**:
A known unknown on a **Map**, belonging to one **Session** and attached to any **Entry** or to its session's top level: just a title. It ends in one of two ways: promoted into an **Entry**, a child of the entry it was attached to, or dismissed with a reason, which keeps it in history.
_Avoid_: Placeholder, stub, todo

### Sync

**Machine**:
One computer with Orc Notes installed, such as the owner's laptop. A machine connected to the **Sync service** has its own name, ID, slot, and token; a name-only machine is just a name that `--runs-on` can use.
_Avoid_: Device, host, node, client

**Sync service**:
The program the owner hosts, `orcnotes-sync`, that numbers, stores, and passes on each **Machine**'s **Operations**, with a small web UI for the owner. It never runs the rules; the machines do.
_Avoid_: Server (alone), cloud, backend, relay

**Operation**:
One CLI write, recorded by what it means, such as "add entry e71 titled …", which a **Machine** sends to the **Sync service** and every other machine replays through the same rules; or a **Full copy**.
_Avoid_: Event, change set, patch, message

**Slot**:
The number from 1 to 9 the **Sync service** gives a connected **Machine**, and frees when the machine is removed. New short IDs a connected machine makes in a workspace end in its slot, so no two machines make the same one. The global, harness, and machine instructions made on it end in its slot followed by 0, such as 10 in slot 1, so no two machines' share a number; other machines apply them as each one's scope says, labelled with it, and can't change them.
_Avoid_: Machine number, index

**Global ID**:
The ID every synced row has beside its short ID or name, the same on every **Machine**, which **Operations** name rows by. It's a UUID version 7.
_Avoid_: UUID (alone), remote ID, sync ID

**Full copy**:
A **Workspace snapshot** or a **Machine share**: a **Machine**'s work as it stands, in one **Operation**. Connecting records them, and a machine records new ones once a workspace has 2,000 of its changes since the last. The **Sync service** then drops the machine's earlier operations they replace, and a machine that joins reads the full copies in their place.
_Avoid_: Backup, compaction

**Workspace snapshot**:
The **Operation** connecting records for each workspace a **Machine** already has, carrying its rows and their history, so the operations that follow have a starting point on the owner's other machines: once per **Sync service**, and again after a fresh connect, as when the machine left sync or went to another service and back. A machine records a new one as a **Full copy** after many changes. A newer one replaces the workspace in each **Read-only copy**.
_Avoid_: Snapshot (alone), dump, export

**Machine share**:
The **Operation** connecting records, once per **Sync service** and again after a fresh connect, and a machine records with each round of **Full copies**, carrying a **Machine**'s own global, harness, and machine instructions and global friction policies. The other machines keep its instructions and apply them as each one's scope says; its friction policies apply only on the machine that shared them.
_Avoid_: Machine snapshot (outside code), global sync

**Outbox**:
The **Operations** a **Machine** has recorded, kept in its database: those not yet sent to the **Sync service**, and those sent. It keeps those too, until the service has dropped them for a newer **Full copy**: then it empties them, keeping their IDs and sequence numbers for 30 days. A paused machine keeps adding to it, to send when it connects again to the same service; a machine that left sync, after the admin removed it, adds nothing, and a fresh connect drops what's unsent, since its snapshots carry it. Deleting a shared **Workspace** turns its rows there into **Erased operations**.
_Avoid_: Queue (alone), pending changes

**Read-only copy**:
A **Machine**'s copy of another machine's work, in its data folder, which it applies that machine's **Operations** into and never changes otherwise; the app shows it in its main views and the CLI reads it with `--machine`, labelled with its machine. Another machine's **Part** of a shared **Workspace** is read from it.
_Avoid_: Mirror, replica, cache

**Part**:
One **Machine**'s share of a **Workspace** that several machines share: an ordinary workspace in that machine's own database, with its own **Sessions**, **Entries**, **Session logs**, and **Workflows**, which no other machine ever writes. It has nothing to do with an **Operation** sent in parts, or with a "part of" **Link**.
_Avoid_: Share, slice, shard, fork

**Group**:
The **Parts** that make up one shared **Workspace**, which people and agents read as one list. A **Machine** joins it with `orcnotes workspace link` and leaves it with `orcnotes workspace unlink`, keeping its own part. It is not a **Status group**.
_Avoid_: Linked workspace, merged workspace, team, cluster

**Merge**:
A mark an agent puts on an **Entry** of a **Group**, saying that it's the same work as another one, the kept entry. Lists then show only the kept entry, until the merged one changes, the mark is undone, or a **Part** unlinks. Both entries stay in their own parts.
_Avoid_: Deduplicate, combine

**Adopt**:
To carry on another **Machine**'s **Entries** as new ones in a **Session** here, each original marked as merged into its new entry. A **Takeover** does it for a whole session.
_Avoid_: Import, copy, move

**Takeover**:
Going on with another **Machine**'s **Session** in a new session on this machine. Each unfinished **Entry** becomes a new entry here that continues the old one, and the old session and its entries stay as they are in their own **Part**.
_Avoid_: Move, handover, resume (which picks up a session on its own machine)

**Owning machine**:
The one **Machine** that writes a **Workspace**, or one **Part** of a shared one, for as long as it lives; **Machine-qualified references** name it, and other machines read its work from their **Read-only copies**. An **Entry**'s owner is its **Session**, that session's harness, and the session's machine. A global, harness, or machine instruction's owner is the machine that made it, the only one where it changes.
_Avoid_: Home machine, source machine, origin

**Cursor**:
The last **Operation**'s number in the **Sync service**'s order that a **Machine** has seen, which it catches up from and reports to the service; each **Read-only copy** keeps its own too.
_Avoid_: Offset, position, watermark

**Sync now**:
Sending everything a **Machine** queued and fetching the other machines' **Operations** at once, from Settings › Sync or `orcnotes sync now`, without the wait after a failed send that writes keep.
_Avoid_: Force sync, refresh (for sync)

**Erased operation**:
An **Operation** kept as its IDs and sequence numbers, with its content erased, when its **Workspace** is deleted, so every **Machine**'s and the **Sync service**'s sequence still has no gap, or when a newer full copy replaces it while its place is still needed, as where another machine's reading stopped. Every machine applies one as nothing. An operation that changed the machine's global rows is kept scrubbed instead: it keeps that change, and of the acting **Session** only its ID and name.
_Avoid_: Placeholder, stub, redacted operation

**Tombstone**:
The `workspace.delete` **Operation** the **Sync service** keeps for good once it has erased a **Workspace**, holding its **Global ID** and the scrubbed operations, so a **Machine** that missed the delete still learns of it.
_Avoid_: Deletion marker, grave

### Referencing

**Reference**:
An `orcnotes://` link to a **Workspace**, **Session**, **Entry**, **Version**, comparison, or filtered view.
_Avoid_: Permalink, URL, ID

**Machine-qualified reference**:
A **Reference** that names its **Owning machine** before the workspace, `orcnotes://<machine>@<workspace>/…`, so it opens the same thing on every **Machine**.
_Avoid_: Remote reference, global link
