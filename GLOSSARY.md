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

### Where work lives

**Workspace**:
Everything OR Notes holds for one Git repository, shared by all of its worktrees: its **Workflows**, its **Instructions**, and its **Sessions**.
_Avoid_: Board, project

**Session**:
One orchestration session within a **Workspace**, owning its **Entries**. Any agent can resume it, and it closes only when an agent closes it.
_Avoid_: Thread, conversation, run

**Entry**:
One thing an **Orchestrator** has committed to or is keeping track of, such as work, a question for the user, something to check, test, research, or prototype. It has a title, a Markdown body, a **Workflow** and **Status**, and **Links**.
_Avoid_: Task, ticket, card, item

**Version**:
The state of an **Entry** after one change. Every change makes a new version, and past versions can be read and compared.
_Avoid_: Revision, snapshot

### How work moves

**Workflow**:
An **Entry**'s type: its own **Statuses** and the **Transitions** between them, defined and reshaped by agents.
_Avoid_: Kind, entry type, category

**Status**:
Where an **Entry** stands within its **Workflow**. Every status belongs to one **Status group**, and a status can be marked as needing the human.
_Avoid_: State, column

**Status group**:
One of four groups every **Status** maps to: to do, in progress, waiting, or done. Views and queries use them across **Workflows**.
_Avoid_: Category, lane

**Transition**:
A move from one **Status** to another that its **Workflow** allows. OR Notes refuses moves that aren't transitions.
_Avoid_: Edge, move rule

**Baseline**:
The starting **Workflows** and **Instructions** the CLI can create in a new **Workspace**, described in the skill.
_Avoid_: Template, default workflows

**Instructions**:
How a **Workspace**'s workflows are meant to be used: notes the agent writes and keeps current, plus a reference generated from the live **Workflows**.
_Avoid_: Guide, playbook, rules

### Maps

**Link**:
A connection between two **Entries**: "part of" (a child of a parent), "blocked by" (can't finish until another does), or "related to" (connected, without blocking).
_Avoid_: Relation, dependency

**Map**:
An **Entry** with children, seen as a graph of its children and their **Links**. A **Workspace**'s top-level entries form its project map.
_Avoid_: Plan, roadmap, tree

**Fog item**:
A known unknown on a **Map**: just a title, until an agent turns it into an **Entry**.
_Avoid_: Placeholder, stub, todo

### Referencing

**Reference**:
An `ornotes://` link to a **Workspace**, **Session**, **Entry**, **Version**, comparison, or filtered view. The desktop app copies and opens references, and the CLI builds and opens them.
_Avoid_: Permalink, URL, ID
