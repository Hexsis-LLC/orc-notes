# The Desktop App

How the OR Notes desktop app is built: its structure, its routes, and the contract between its Rust backend and its Svelte front end. Read this before you change `apps/desktop`. The product side is in [overview.md](../product/overview.md#the-desktop-app); the boundary, live updates, and routing are in ADRs [0007](../adr/0007-desktop-app-read-only-boundary.md), [0008](../adr/0008-desktop-app-live-updates.md), and [0009](../adr/0009-desktop-app-deep-links-and-routes.md).

The app is a read-only view for people ([decision](../product-decisions.md#keep-the-desktop-app-read-only-for-work)). It reads everything through `ornotes-core` over a read-only connection, and writes only the skill copy, its log, and its view preferences.

## Structure

```text
apps/desktop/
  src/                  SvelteKit front end (Svelte 5, TypeScript), a single-page app
    lib/api/            the typed client: one function per command, the events, the error type
    lib/nav/            routes and the filter model shared with references
    lib/components/     shared components
    routes/             one folder per route below
  src-tauri/            the Rust shell, the `ornotes-desktop` crate in the Cargo workspace
    src/commands/       plain functions over the app state, and their Tauri wrappers
    src/state.rs        the read-only store, reopened when the database appears or changes schema
    src/watcher.rs      the `data_version` poller (ADR 0008)
    src/deep_link.rs    the `ornotes` scheme (ADR 0009)
    src/window.rs       hide on close, reopen from the Dock, the app menu
    capabilities/       the granted commands and plugin permissions (ADR 0007)
```

- SvelteKit runs with `@sveltejs/adapter-static` in SPA mode: `fallback: 'index.html'`, `ssr = false`, and no prerendering. Tauri serves the built front end from `apps/desktop/build`, so the Rust crate builds after the front end.
- The app's identifier is `com.exaby73.ornotes`, its product name is "OR Notes", and its version is the Cargo workspace's.
- The front end never touches the database or the file system. It calls the commands below through `@tauri-apps/api`'s `invoke`, and listens for the events below.

## Routes

Every route is a SvelteKit path. Filtered views carry [ADR 0003](../adr/0003-references-and-ids.md)'s filters as search parameters, with the same names and order, so a view's URL and its reference convert one to one.

| Path | Shows |
| --- | --- |
| `/` | The workspace list, or the screen for a missing, older, or newer database. |
| `/waiting` | Waiting on you, across every workspace. |
| `/instructions` | The machine's instructions; `?focus=<instruction>` brings one into view. |
| `/about` | About and settings: versions and the skill. |
| `/w/<workspace>` | Redirects to the workspace's remembered view. |
| `/w/<workspace>/list` | The grouped list, with filters as search parameters. |
| `/w/<workspace>/kanban` | The Kanban view, with filters as search parameters. |
| `/w/<workspace>/map` | The workspace map, with filters as search parameters. |
| `/w/<workspace>/map/session/<session>` | A session's map. |
| `/w/<workspace>/map/entry/<entry>` | An entry's own map, with a breadcrumb back. |
| `/w/<workspace>/activity` | The activity feed; `?session=<session>` filters it. |
| `/w/<workspace>/instructions` | The workspace's Instructions tab; `?focus=<instruction>` brings one into view. |
| `/w/<workspace>/entry/<entry>` | Entry detail. |
| `/w/<workspace>/entry/<entry>/human-note` | Entry detail with its human note in view and focused. |
| `/w/<workspace>/entry/<entry>/version/<n>` | The entry as it was at version `n`. |
| `/w/<workspace>/entry/<entry>/compare/<from>..<to>` | A comparison of two versions. |

The remembered view (list, map, or Kanban) and the "Show dismissed fog" toggle are view preferences in the webview's storage. Neither is part of any reference, and a storage failure falls back to the list and to dismissed fog hidden.

## The command contract

The backend and the front end build to this contract, so they can be built in parallel. A Rust test and a TypeScript test pin the same list of command names. Each command takes one object of named arguments and returns one object; field names are snake_case, times are RFC 3339 in UTC, and IDs are strings such as `"e12"`, `"f3"`, and `"i4"`, as in the CLI's JSON ([ADR 0004](../adr/0004-cli-output-contract.md)).

This contract follows track `strict-cli`'s approved specification ([#26](https://github.com/exaby73/or-notes/issues/26)) for human notes, fog resolutions, and removed instructions. Phase 2 of the desktop-app track reconciles it with the merged code before any command depends on it.

### Shared shapes

```ts
type Group = 'todo' | 'in_progress' | 'waiting' | 'done';

type Workspace = { name: string; repo_root: string | null; created_at: string; last_activity_at: string | null };
type Session = {
	name: string; harness: string; state: 'open' | 'closed';
	created_at: string; last_activity_at: string | null; closed_at: string | null;
	unfinished_count: number; fog_count: number; // open fog only
};
type Workflow = {
	name: string;
	statuses: { name: string; group: Group; needs_human: boolean }[];
	transitions: { from: string; to: string }[];
};

// One row in a list, a card, or a Waiting on you item. Never carries a body or a human note's text.
type EntrySummary = {
	id: string; title: string; workflow: string; status: string; status_group: Group;
	needs_human: boolean; session: string; parent: string | null;
	version: number; updated_at: string; deleted: boolean;
	has_human_note: boolean;
};

type FogItem = {
	id: string; title: string; session: string; entry: string | null;
	created_at: string; updated_at: string;
	resolution: null | 'promoted' | 'dismissed'; // null while open
	resolved_at: string | null; reason: string | null; // reason: a dismissal's
	promoted_entry: string | null;
};

type Instruction = {
	id: string; layer: 'global' | 'harness' | 'workspace'; harness: string | null;
	cadence: string; // as the CLI prints it, such as "start" or "every 10 writes"
	text: string;
	reference: string; // the ADR 0009 instruction reference
};
```

### Commands

| Command | Arguments | Returns |
| --- | --- | --- |
| `database_status` | none | `{ state: 'ready' \| 'missing' \| 'older' \| 'newer', path: string, schema_version: number \| null, app_schema_version: number }` |
| `workspaces` | none | `{ workspaces: (Workspace & { open_sessions: number; waiting_on_human: number; reference: string })[] }`, most recently active first, then by creation |
| `waiting_on_you` | none | `{ total: number, workspaces: { workspace: string; entries: EntrySummary[] }[] }`, each group most recently changed first |
| `workspace` | `{ workspace }` | `{ workspace: Workspace, sessions: Session[], workflows: Workflow[], reference: string }`, sessions including closed ones |
| `entries` | `{ workspace, filter }` | `{ entries: EntrySummary[], fog: FogItem[] }`; `filter` holds ADR 0003's filters: `session`, `workflow`, `status`, `group`, `needs_human`, `parent`, `text`, `all`, `deleted` |
| `map` | `{ workspace, scope: { session?: string; entry?: string } }` | The CLI's `map` shape: `{ scope, entry, sessions }`, each node `{ id, title, session, status, status_group, needs_human, has_human_note, blocked_by, children, fog: FogItem[] }`, with blockers outside the map named by ID; every fog item is included with its `resolution`, and the front end hides dismissed ones unless asked |
| `entry` | `{ workspace, entry }` | `{ entry: EntrySummary & { body: string; blocked_by: string[]; related_to: string[]; created_at: string }, children: EntrySummary[], blocks: EntrySummary[], fog: FogItem[], deleted_links: string[] }` |
| `human_note` | `{ workspace, entry, version?: number }` | `{ entry: string, version: number, human_note: string \| null }`: the note now, or as of a version |
| `history` | `{ workspace, entry }` | `{ entry: string, versions: { version: number; written_at: string; session: string; changed: string[]; reason: string \| null }[] }` |
| `version` | `{ workspace, entry, version }` | `{ version: { entry, version, written_at, session, changed, snapshot } }`, the snapshot as `entry show --version` returns it, with `has_human_note` |
| `compare` | `{ workspace, entry, from, to }` | `{ diff: { entry, from, to, fields: { field: string; before: unknown; after: unknown }[], body_diff: string, human_note_diff: string \| null } }`, both line diffs computed by the core |
| `activity` | `{ workspace, session?: string, before?: number }` | `{ items: { version_id: number; entry: string; title: string; version: number; session: string; written_at: string; changed: string[] }[], next_before: number \| null }`, newest first, 100 per page, `before` a version ID |
| `machine_instructions` | none | `{ global: Instruction[], harness: { harness: string; instructions: Instruction[] }[] }`, removed instructions left out |
| `workspace_instructions` | `{ workspace }` | `{ instructions: Instruction[], workflows: Workflow[] }`, the workflows as the generated reference shows them |
| `build_reference` | `{ target }` | `{ reference: string }`; `target` names a workspace, session, entry, human note, version, comparison, filtered view, or instruction |
| `resolve_reference` | `{ reference }` | `{ route: string }`, the app path from the table above, after checking that what it names exists |
| `app_versions` | none | `{ app: { version }, cli: { found: boolean; version: string \| null; path: string \| null }, skills: { harness: string; path: string; installed: boolean; version: string \| null }[], mismatch: boolean }` |
| `skill_install` | `{ harness }` | The `skills` entry for that harness after the install. |
| `skill_update` | `{ harness }` | The `skills` entry after the update. |
| `skill_remove` | `{ harness }` | The `skills` entry after the removal. |

Only the three skill commands write anything (ADR 0007). The human note's text appears only in `human_note` and in `compare`'s `human_note_diff`; every other command carries `has_human_note` alone, as the CLI's reads do.

### Errors

A failed command rejects with `{ code: string, message: string, details: object | null }`, the core's error code, message, and details, as in the CLI's JSON envelope. Besides the core's codes, a command on a database that isn't ready rejects with `DATABASE_MISSING`, `DATABASE_TOO_OLD`, or `DATABASE_TOO_NEW`, and the front end shows the matching screen.

### Events

| Event | Payload | Meaning |
| --- | --- | --- |
| `data-changed` | none | Another process committed to the database, or it appeared or changed schema (ADR 0008). The visible view fetches its data again, keeping filters, scroll, and focus. |
| `refresh` | none | The person asked for a manual refresh from the app menu (`Cmd+R`). The front end treats the toolbar button the same way. |
| `open-reference` | `{ reference: string }` | macOS opened an `ornotes://` reference (ADR 0009). The front end routes it as the Open reference field does. |

## Visual design

The design follows the owner's pick among three prototype treatments, with the owner's comments, and the `impeccable` skill's design rules and craft floor ([decision](../product-decisions.md#design-the-desktop-app-functionally-with-strict-alignment)). Phase 4 of the desktop-app track records the pick, the tokens, and the alignment rules here, once the owner has chosen.
