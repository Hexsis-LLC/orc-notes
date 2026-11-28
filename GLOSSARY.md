# Glossary

OR Notes is a local desktop app and CLI where orchestrator agents keep track of everything they have committed to, so nothing slips.

## Language

### Agents

**Orchestrator**:
The agent that coordinates the work in a **Session** and the only one that writes to OR Notes. "OR" in OR Notes stands for orchestrator.
_Avoid_: Manager, lead agent

**Subagent**:
An agent the **Orchestrator** starts to do part of the work. It never writes to OR Notes; the orchestrator records what it did.
_Avoid_: Worker, child agent

**Harness**:
The agent tool an **Orchestrator** runs in, such as T3 Code, Claude Code, or Codex. Each **Session** records its harness.
_Avoid_: Client, host, agent app

### Where work lives

**Workspace**:
Everything OR Notes holds for one Git repository, shared by all of its worktrees, or for work outside any repository under a name the agent gives it: its **Workflows**, its workspace **Instructions**, and its **Sessions**.
_Avoid_: Board, project

**Session**:
One **Orchestrator**'s body of work within a **Workspace**, owning its **Entries**, **Fog items**, and **Session log** and recording its **Harness**. It is not an agent conversation: one session can span many.
_Avoid_: Thread, conversation, run

**Entry**:
One thing an **Orchestrator** has committed to or is keeping track of, such as work, a question for the user, something to check, test, research, or prototype. It has a title, a Markdown body, a **Workflow** and **Status**, and **Links**.
_Avoid_: Task, ticket, card, item

**Session log**:
A **Session**'s chronological, append-only journal: lines that each have their text, time, and session, and can name related **Entries**. It holds decisions, approvals, merges, and other events that aren't one entry's state.
_Avoid_: Checkpoint, activity feed, changelog

**Version**:
The state of an **Entry** after one change. Every change makes a new version, and past versions can be read and compared.
_Avoid_: Revision, snapshot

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
When one of the **Instructions** applies: when a **Session** starts or resumes, every N writes, or when it closes.
_Avoid_: Schedule, frequency, trigger

### Maps

**Link**:
A connection between two **Entries**: "part of" (a child of a parent), "blocked by" (can't finish until another does), or "related to" (connected, without blocking).
_Avoid_: Relation, dependency

**Map**:
A graph of **Entries**, their **Links**, and **Fog items**: either an entry with its children or fog, or a **Session**'s top-level entries and fog. A **Workspace**'s workspace map combines the maps of all its sessions.
_Avoid_: Plan, roadmap, tree

**Fog item**:
A known unknown on a **Map**, belonging to one **Session** and attached to any **Entry** or to its session's top level: just a title, until an agent turns it into an **Entry**, a child of the entry it was attached to.
_Avoid_: Placeholder, stub, todo

### Referencing

**Reference**:
An `ornotes://` link to a **Workspace**, **Session**, **Entry**, **Version**, comparison, or filtered view.
_Avoid_: Permalink, URL, ID
