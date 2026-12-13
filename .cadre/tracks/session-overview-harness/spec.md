# Specification: Session overview and registered harnesses

- Track: `session-overview-harness`
- Type: `feature`
- Revision: 2
- Status: proposed

## Goal and scope

The owner said on 2026-12-12, relayed by the orchestrator: "I want the Orc Notes app to give the ability to look at different sessions and see the configuration of different sessions. Specifically, I want to see the session harness that's being used, etc. If we don't have the ability for a session to change its harness, then we should be able to do that as well, because sometimes you might use a meta harness like T3 code, for example. Because these meta harnesses sync with the harness underneath, which would be Claude code, if someone moves from Claude code to T3 code, they can continue the same session. But the harness information in this session that was started is no longer accurate, so the agent needs to be able to update that."

Later the same day they added: "Don't we have custom harnesses able to be added? I thought I already told you that we should not assume we know all the harnesses. Seems like we only know about Claude Code, Codex, and T3 Code, but an agent should be able to be adding its own entries."

A session can already change its harness: `orcnotes session resume <name> --harness <harness>` records a `harness_changed` event. But the flag is optional, so an agent that moved harnesses can resume without saying so, and the app shows a session's harness only in the Sessions menu and on workspace cards. Harness names come from a closed set of three, so an agent in any other harness can't record where it runs at all.

So this track builds three things:

- **A session's Overview page in the desktop app**, an Overview tab that comes first in the workspace's tab row whenever a session is chosen, showing four groups the owner chose: the harness and its history; basics and timing; the instructions that apply, which are pending, and the context check; and its work, with links. It shows and changes nothing (ADR 0007).
- **`session resume` requires `--harness`**, so the harness a session records is the one it runs in after every resume.
- **Registered harnesses.** An agent registers a harness once with `orcnotes harness add`; from then on every command that takes a harness accepts it, on every machine the owner connects, and the app shows it by its display name. An unregistered harness is still refused, so a typo never makes a new one.

### The owner's decisions (2026-12-12)

1. The page shows all four groups: the harness and its history (the harness now, and every move between harnesses with when it happened); basics and timing (its machine, open or closed, started, last activity, closed); instructions (those that apply, global, harness, machine, and workspace, which are pending for this session, and its context-check state); and its work (counts with links for unfinished entries, waiting on you, and fog, and links to its map and log).
2. It's an Overview tab, opened from the workspace's Sessions menu and from session names wherever they appear. Whenever a session is chosen, Overview comes first in the workspace's tab row, before List, as the owner chose on 2026-12-13 in approving the prototype's Pane v3; it first said beside the session's Log tab. Other machines' sessions work too, read-only from their copies, like every other view.
3. `orcnotes session resume <name>` requires `--harness`. A resume without it is refused with a clear error naming the flag and the harness set. `session show` stays as it is. The skill and the docs are updated so agents always pass it.

### The orchestrator's decisions under the owner's standing rules (2026-12-12)

4. An agent registers a harness once, and the CLI stays strict: `orcnotes harness add <id> --name <display name>`, the ID lowercase kebab-case. `claude-code`, `codex`, and `t3-code` stay built in. `orcnotes harness list` lists them. Removing one is out of scope unless it is trivial and safe, never while a session or an instruction uses it.
5. Everything that takes a harness accepts any registered ID. An unregistered one is refused with `HARNESS_UNKNOWN`, whose advice says how to register it.
6. Registered harnesses sync to the owner's other machines, like global and harness instructions, so a session or a harness instruction that names one works everywhere.
7. The app shows a registered harness by its display name everywhere it shows a harness: the Sessions menu, workspace cards, the Overview tab, and the Instructions screens' harness groups. The Add a project page can put a custom harness's ID and name into the copied prompt.
8. The skill and the docs tell agents to register their harness when it isn't listed.

This reverses part of [Make every write explicit](../../../docs/product-decisions.md#make-every-write-explicit) (2026-11-29), which kept harness names in a closed set that grows only on purpose: the set now grows when an agent registers a harness. The register records it with a dated "Changed on" note there, and `GLOSSARY.md`'s **Harness** changes with it.

### In scope

- The session Overview tab, its command, its route, its links from the Sessions menu and from session names, and its layout at every width, in light and dark, on macOS and Linux.
- `session resume` requiring `--harness`, with its refusal.
- The harness registry: schema step, `harness add`, `harness list`, validation everywhere a harness is taken, the `harness.add` operation, its replay, keeping other machines' registrations, and the machine snapshot.
- Display names in the app, and the Add a project page's custom harness.
- The register entry and its "Changed on" notes, the glossary, a new ADR, the skill, and the docs.

### Out of scope

- Changing anything from the app: it stays read-only for work (ADR 0007).
- Renaming a registered harness, or removing one, unless removal turns out trivial and safe (decision 4); if it isn't built, `harness add` refuses a second name for an ID that has one.
- Changing what `session show` prints (decision 3), or what a session's `orcnotes://` reference opens: it keeps opening the session's filtered list ([ADR 0009](../../../docs/adr/0009-desktop-app-deep-links-and-routes.md)); the Overview's Copy link copies that same reference.
- Skill install for a registered harness: `orcnotes skills install` keeps installing for the harnesses whose skill folders it knows.

## Functional Requirements

### The CLI: resume requires a harness

- FR-001: `orcnotes session resume <name>` without `--harness` is refused with `HARNESS_REQUIRED` before anything is written. Its message names `--harness`, the session's recorded harness, and every registered harness ID, and its details carry `{ session, recorded, harnesses }`. Its advice is the exact command with the recorded harness filled in, `orcnotes session resume <name> --harness <recorded>`, saying to pass the harness it now runs in if that changed. The refusal is logged like every refusal.
- FR-002: Replaying a recorded `session.resume` operation without a harness, written by a machine on an older build, still applies, keeping the session's harness. The refusal of FR-001 applies only to a command an agent runs, never to a replay.
- FR-003: `session resume --harness <h>` with `h` the session's recorded harness records no `harness_changed` event, as today; with another registered harness it records one with `{ from, to }`, as today. `session show` is unchanged.
- FR-004: Every message, advice, and setup prompt in the CLI and the core that tells an agent to run `orcnotes session resume <name>` names `--harness <harness>` too, so following any advice literally succeeds. This covers the context check's text and refusal, the idle and stale refusals, the setup prompt, the compaction advice, and `retro`.

### The CLI: registered harnesses

- FR-005: `orcnotes harness add <id> --name <display name>` registers a harness on this machine. `<id>` is lowercase kebab-case, at most 64 characters (`INVALID_NAME` otherwise); `--name` is 1 to 64 characters of one line (`INVALID_INPUT` otherwise). It needs no session, as `machine add` needs none, so an agent in a new harness can register it before its first `session start`. It is a write: it waits for a current, acknowledged skill and is logged in the refusal log when refused.
- FR-006: `harness add` for a built-in ID, or for an ID already registered on any of the owner's machines with the same name, succeeds as a no-op and says so (as an exact repeat write does today). For an ID registered with another name it is refused with `HARNESS_EXISTS`, naming the ID's display name and its machine.
- FR-007: `orcnotes harness list` lists every harness this machine accepts: the built-in ones first, then the registered ones by ID, each with its ID, display name, whether it is built in, and the machine that registered it ("this machine" or the other machine's name). `--json` returns `{ harnesses: { id, name, built_in, machine: { id, name } | null }[] }`.
- FR-008: Every command that takes a harness accepts a built-in or registered ID: `session start --harness`, `session resume --harness`, `instructions --harness`, `instructions list --harness`, and `instructions add --layer harness --harness`. Any other ID is refused with `HARNESS_UNKNOWN`, whose details list the accepted IDs, and whose advice is the exact `orcnotes harness add <id> --name <display name>` to register it, saying to check for a typo first. A harness instruction's edit keeps its harness, as today.
- FR-009: The setup prompt (`orcnotes_core::setup_prompt`, the app's Add a project page) accepts a built-in harness, or any well-formed ID with a display name. For a harness that isn't built in, the prompt's first step is `orcnotes harness add <id> --name "<name>"`, before `session start`.

### Sync: registered harnesses everywhere

- FR-010: A registration on a connected machine records a `harness.add` operation, `{ id, name }`, which is sent as every machine-level write is. A machine that isn't connected records it as today's machine-level writes are recorded, and sends it once it connects.
- FR-011: A new schema step adds the `harnesses` table: each registration's ID, name, created time, and owning machine (null for this machine's own), and its global ID. The migration backs the database up first, as every migration does, and registers nothing. The schema number is the next free one when phase 1 starts: 10 if `wake-triggers-deadlines` hasn't merged schema 10 by then, otherwise 11. T1.1 checks and records it.
- FR-012: Replaying `harness.add` in another machine's read-only copy adds the registration there. Replaying any operation that names a harness (`session.start`, `session.resume`, `instructions.add`) checks only that the harness is a well-formed ID, never that it is registered in the copy, since the machine that wrote it already checked.
- FR-013: Before it validates a harness, the CLI keeps every other machine's registrations from its copy, as it keeps their instructions ([`kept.rs`](../../../crates/orcnotes/src/kept.rs)), so a harness registered on one machine is accepted on every connected machine once that machine has received the operation. A machine the sync service no longer lists keeps its registrations, as its instructions are kept.
- FR-014: The machine snapshot a machine sends when it connects carries its own registrations, so a machine connected before registering harnesses, or one rebuilding its copy, receives them. A snapshot from a machine on the schema before this step arrives without any, which is no error.
- FR-015: A build that doesn't know `harness.add` stops at it as it stops at any operation it can't apply, until it is updated (ADR 0019).

### The app: the session's Overview tab

- FR-016: The route `/w/<workspace>/session/<session>/overview`, and `/m/<machine-id>/w/<workspace>/session/<session>/overview` for another machine's session through the `reroute` hook, shows the session's Overview tab. Whenever a session is chosen, the workspace header's tabs run Overview, List, Map, Kanban, Activity, Instructions, then Log: Overview first, before List (owner, 2026-12-13). The row drops its icons below an 800 px bar and folds into the View menu below 600 px, and the View menu lists the tabs in the same order. The breadcrumb is the workspace, then "<session> overview".
- FR-017: A new read command, `session_overview { workspace, session, machine? }`, returns everything the page shows from one read, through the read-only store, with `held_on` beside it for another machine's copy (sync-service FR-030). It refuses a missing session with `SESSION_NOT_FOUND`, and reads a deleted session as the other reads do: as not found.
- FR-018: **Harness and its history.** The page shows the session's harness by its display name, with its ID in the mono face beside it, and the harness it started in. Below, every move between harnesses from its `harness_changed` events, newest first: from, to, and when, each time relative with the exact time in its tooltip. With no move it says "Always ran in <harness>".
- FR-019: **Basics and timing.** Its machine (this machine's name, or "This machine" when not connected; another machine's name, labelled Read-only, for a copy's session); open or closed; started; last activity; and closed, or "Not closed" while open.
- FR-020: **Instructions.** The instructions that apply to the session, grouped by layer in the order global, harness, machine, and workspace, each row with its ID, cadence, and first line, linking to it on the Instructions screen (`/instructions?focus=` for global, harness, and machine ones; `/w/<workspace>/instructions?focus=` for workspace ones). The ones pending in the session carry a Pending mark with when they came due and at which moment (start, write, or close). A group with none says so. For another machine's session, what applies is worked out for that machine: the global, harness, and machine instructions this machine holds that apply on that machine, and the workspace's from the copy.
- FR-021: **The context check.** Whether the session's context check is due, and otherwise how many writes and how much active writing are left before it comes due, against the workspace's thresholds (`writes_since` of `every`, active time of `after`). For a closed session it says the check doesn't run. Where another machine's copy doesn't hold what this needs, the page says "Known only on <machine>" rather than guessing.
- FR-022: **Its work.** Counts that link: unfinished entries (to the list with `?session=<session>`), waiting on you (to the list with `?session=<session>&needs_human=true`), and open fog (to the session's map); and links to its map (`/w/<workspace>/map/session/<session>`) and its Log tab. A zero count is shown dimmed and still links.
- FR-023: **Opening it.** Each session row in the Sessions menu offers Overview beside Log. A session name that stands in its own text links to its Overview: entry detail's Session field, each version in the version list and on a version's page, the session map's header and each lane's heading on the workspace map, the Log tab's heading, the human note's "Written in <session>", and each session on a workspace card. A session name inside a row or card that is itself one link (a list row, an activity item, a Waiting on you item, a Kanban card) stays plain text, so no link sits inside another. A card's session link sits above the layer that makes the card open its workspace, as the card's machine list does.
- FR-024: Copy link (the toolbar and ⌘⇧C, Ctrl+Shift+C on Linux) copies the session's reference on the Overview, as it does on the Log. Back and forward restore the page's scroll. It reloads on `data-changed` and `refresh`, keeping its scroll.
- FR-025: The page has no control that acts on anything; its only interactive elements are links and Copy link.

### The app: harness display names

- FR-026: A new read command, `harnesses`, returns `{ harnesses: { id, name, built_in, machine: { id, name } | null }[] }`: the built-in ones, this machine's registrations and those it keeps, and those in each other machine's copy, one row per ID (this machine's own first, then by earliest registration). The front end reads it once, and again on `data-changed`, `refresh`, and `sync-changed`.
- FR-027: Everywhere the app shows a harness, it shows its display name from that list, or the ID itself when the list doesn't hold it: the Sessions menu, workspace cards (which today show the raw ID), the Overview tab, the human note's "Answer in the agent's chat", the Instructions screen's harness groups, and Other machines' harness groups. Settings' skill rows keep the three built-in names.
- FR-028: The Add a project page's harness choice adds "Other harness", which shows an ID field and a display name field. The copied prompt then registers it first (FR-009). An ID that isn't lowercase kebab-case shows the setup prompt's refusal inline and leaves the copy button off, as an invalid session name does today.

### Docs and the skill

- FR-029: The register gets one dated entry for the owner's request and decisions 1 to 3 and the orchestrator's 4 to 8, quoting both of the owner's messages, and a "Changed on 2026-12-12" note on [Make every write explicit](../../../docs/product-decisions.md#make-every-write-explicit) and on [Give each session harness-aware instructions](../../../docs/product-decisions.md#give-each-session-harness-aware-instructions). `GLOSSARY.md` redefines **Harness** (built-in or registered) and adds **Registered harness** if it reads better as its own term.
- FR-030: A new ADR records the harness registry: the table and schema step, `harness.add`, replay's well-formed check, keeping, and the snapshot. ADR 0004's error codes gain `HARNESS_REQUIRED` and `HARNESS_EXISTS`.
- FR-031: The skill in `skills/orcnotes/` says to pass `--harness` on every resume, after every compaction too, and to register the harness with `orcnotes harness add` when `orcnotes harness list` doesn't hold it; its error-code list gains the new codes, and its version follows the repository's rule for a skill change. `docs/product/overview.md`, `docs/development/cli.md`, `docs/design/desktop-app.md` (the route, the commands, the Overview, the session links), and the README's first steps follow.

## Non-Functional Requirements

- NFR-001: Read-only boundary. The new app commands read only, through the read-only store and the copies' read-only stores; the app gains no write and no capability (ADR 0007). The ESLint ban on network APIs and the content security policy are unchanged.
- NFR-002: Speed. `session_overview` and `harnesses` each answer in under 50 ms on the benchmark database `task bench` builds; the bench gains both.
- NFR-003: Layout. The Overview passes the layout tests at every width they cover, from 320 px phone width to the widest, in light and dark, with no horizontal scroll, on the 24 px gutter, with the type and spacing tokens of the quiet-neutral treatment.
- NFR-004: Accessibility. Each group is a section with a heading; the history is an ordered list; each count's accessible name says what it counts ("3 unfinished entries"); times have their exact value in a tooltip and the accessible name; Pending is text, not colour alone.
- NFR-005: Compatibility. An older machine's operations, `session.resume` without a harness among them, still replay. A database from before the schema step migrates with a backup and every session, instruction, and harness name as it was.
- NFR-006: Strictness. Nothing resolves an unregistered harness silently, and no refusal blocks the command that clears it: `harness add` never needs a session or a registered harness, and `HARNESS_REQUIRED`'s advice runs as written.
- NFR-007: Privacy. Test data, screenshots, and fixtures use neutral names (such as the workspace `acme-shop`), never the owner's paths or machine names.

## Acceptance Criteria

- AC-001: `orcnotes session resume s1` is refused with `HARNESS_REQUIRED`, its message naming `--harness` and the harness set, and nothing is recorded; running its advice succeeds (FR-001, NFR-006).
- AC-002: Replaying a schema 9 `session.resume` without a harness on a copy keeps the session's harness (FR-002).
- AC-003: `orcnotes harness add pi --name "Pi"` with no session succeeds; `session start s2 --harness pi` and `instructions add … --layer harness --harness pi` then succeed; `harness list` shows it; adding it again succeeds as a no-op; adding it with another name is refused with `HARNESS_EXISTS` (FR-005 to FR-008).
- AC-004: `session start s3 --harness pie` is refused with `HARNESS_UNKNOWN` whose advice, run as written, registers `pie` (FR-008).
- AC-005: On two machines connected to an in-process sync service, a harness registered on one is accepted by the other's CLI once it has synced, and the other's copy replays a session started in it; a machine connected after the registration receives it in the snapshot (FR-010 to FR-015).
- AC-006: Upgrading a schema 9 database backs it up, registers nothing, and leaves every session's and instruction's harness as it was (FR-011, NFR-005).
- AC-007: The Overview shows, for a session that moved from Claude Code to T3 Code, its harness, its starting harness, and the move with its time; its machine, state, and times; its applicable instructions by layer with the pending ones marked; its context check; and its counts, each linking where FR-022 says (FR-016 to FR-022).
- AC-008: Another machine's session opens its Overview from its copy, read-only, with the machine bar, and its instructions are those that apply on that machine (FR-016, FR-020).
- AC-009: The Sessions menu's Overview and every session-name link of FR-023 open the Overview; no link sits inside another (FR-023).
- AC-010: A registered harness shows by its display name in the Sessions menu, on a workspace card, on the Overview, and in the Instructions screen's harness group (FR-027).
- AC-011: The Add a project page's Other harness puts `orcnotes harness add <id> --name "<name>"` first in the copied prompt (FR-028).
- AC-012: The layout tests cover the Overview at every width, and headless screenshots of it, in light and dark, on macOS and Linux chrome and at phone width, are in the pull request (NFR-003).
- AC-013: The register, the glossary, the new ADR, ADR 0004, the skill, and the docs say what FR-029 to FR-031 say.

## Dependencies

None declared. `sync-service` is still in progress and a Cadre dependency would wait for all of it; this track builds on what of it is merged on `main` (phase 5's kept instructions and schema 9). The parallel track `wake-triggers-deadlines` also plans a schema step; FR-011 takes whichever number is free.

## Approach

**Phase 1, the CLI and sync.** The register, glossary, and ADR first. Then the schema step and a core `harness` module: `validate_harness(conn, id)` against built-ins and the `harnesses` table, `validate_harness_id(id)` for shape only, `add`, `list`, and `display_name`. Every core caller of today's `types::validate_harness` takes the connection, and replay uses the shape check (FR-012) through `Context::is_replaying()`. `session resume`'s clap field stays `Option<String>` so the command refuses with `HARNESS_REQUIRED` itself, letting replay pass none (FR-002). `harness add` follows `machine add`: a write that takes no session, recording `harness.add`, with `command_of` mapping it back. Keeping follows `kept.rs`, and the snapshot adds the table to `MACHINE_TABLES`.

**Phase 2, the prototype.** A static prototype of the Overview in the quiet-neutral treatment with neutral demo data, rendered headless in light and dark, macOS and Linux chrome, and at phone width, sent to the orchestrator; building waits for the go-ahead.

**Phase 3, the app.** `session_overview` and `harnesses` in the Tauri crate over core reads (`instruction::applicable` and `Instruction::applies_on` for another machine, `instruction::pending`, `context_check::state`, the session's events), the fixture backend, the route and tab, the links, display names, and Add a project's Other harness.

**Phase 4, docs and the skill**, then the pull request.

## Additional Information

- Precedents: `machine add` for a sessionless machine-level write; `kept.rs` for keeping other machines' rows; `workspace.rename` for a new operation and its replay; `INSTRUCTION_RENUMBERED` and the patterns below for refusals with exact advice.
- Risk: the schema step can clash with `wake-triggers-deadlines`; whichever merges second renumbers its migration, and a `.cadre/tracks.md` conflict is resolved with `tracks_render`.
- Risk: pending instructions and context-check counts may not replay into a copy exactly; FR-021 says so on the page rather than guess, and T3.1 records what a copy holds.
- Every check is the agents' to run, headless and with test data ([decision](../../../docs/product-decisions.md#let-agents-run-every-check-headless-never-the-owner)). Every run of the CLI or app uses temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`, never the owner's data, `~/.claude`, `~/.codex`, or `https://orc.ex3.dev`.

## Dependent-track impact

- `wake-triggers-deadlines`: shares the next schema number (FR-011); whichever lands second renumbers.
- `sync-service`: adds a machine-level operation kind and a machine snapshot table, which its later phases carry.
- Agents on an older skill: `session resume` without `--harness` now refuses with advice; the skill version bump makes the CLI ask for the new skill before writes.

## Approval

Pending: the orchestrator approves on the owner's behalf under the owner's standing rules.
