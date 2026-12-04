# Plan: Show where each workspace lives, on every machine

- Track: `workspace-locations`
- Spec revision: 1
- Plan revision: 1
- Status: proposed

The track ships in 0.5.1 in one pull request from `track/workspace-locations` to `main`, which phase 3's check follows. Phase 2 starts once phase 1's commits are on that branch.

Rules for every phase:

- Never run the CLI or the app against the owner's real data folder, `~/.claude`, or `~/.codex`. Every try-out uses temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`, and on Linux the XDG folders too. Sync tests start the service in process with a temporary database and never reach a real deployment.
- Never open anything on the owner's desktop, and never take a screenshot or screen capture of it. Screenshots come only from the headless browser over the dev fixtures.
- Every test is Given/When/Then with `gwt-tester`, following `docs/development/writing-tests.md`, and asserts only what its name says.
- Every Svelte change goes through the `svelte` MCP server's docs, and `svelte-autofixer` runs on each changed component until it reports nothing.
- Before a push, run the affected tests and lint and format for the touched files (owner, 2026-12-04). Push, read CI's full `task check` result yourself, and merge nothing until it's green.
- Before building on `sync-service` phase 3 or #114's fix, read the code as merged on `main`. A difference that changes behaviour goes to `revise`.

## Phase 1: Locations in the core, the CLI, and sync

- Phase dependencies: none

### Outcome

The register, glossary, and ADRs 0015 and 0019 record the decision, the kind, and the rule for rows from before a machine connected. Every workspace has a location: named workspaces record their folder at `init`, and existing ones at their next session start or resume outside any repository. A connected machine sends each location in `workspace.locate`, and replay sets it in the other machines' copies. Tests pin how entries, human notes, and sessions name their machine.

Manual verification, by the orchestrator, with temporary folders and the service in process: two machines, a repository workspace and a named one on each; after `sync now`, each copy holds the other's locations; the affected tests, lint, and format pass.

- [ ] T1.1 Load the `docs-governance` and `domain-modeling` skills. Then:
  - **The register.** Add "Show where each workspace lives, on every machine", quoting the owner's words of 2026-12-04 from the spec, and recording FR-010's narrowing of "what belongs to a machine stays on it" for workspace locations, with the orchestrator's relay of the owner's answer to Q1. Add a dated Changed note to [Build sync to the approved plan](../../../docs/product-decisions.md#build-sync-to-the-approved-plan) and to [Scope workspaces to repositories and keep data out of them](../../../docs/product-decisions.md#scope-workspaces-to-repositories-and-keep-data-out-of-them), and any others the agreement search finds.
  - **The glossary.** Workspace gains its location: the repository's root, or the folder a workspace outside any repository was made in.
  - **The ADRs.** Amend ADR 0019 with the kind `workspace.locate` and where it's recorded, and ADR 0015 with FR-007's rule for rows from before a machine connected (FR-008, FR-010).
  - Task dependencies: none
  - Commit group: decisions
- [ ] T1.2 Test first, in `orcnotes-core` and `crates/orcnotes`:
  - `workspace::location(conn, &Workspace) -> Option<Location>`, reading `repo_root`, then `sync_state`'s `folder:<gid>`, from this machine's database and from a copy (FR-001);
  - `init --workspace` outside any repository recording its canonical folder in its transaction;
  - `session start` and `session resume` with `--workspace` outside any repository recording the folder of a named workspace that has none, never changing one already recorded, and never recording while replaying (`Context::replaying`);
  - nothing printed or refused differently, on a connected or an unconnected machine (FR-002, NFR-003, AC-001, AC-002).
  - Task dependencies: none
  - Commit group: core-location
- [ ] T1.3 Test first: the `workspace.locate` operation (FR-003, FR-004).
  - Its kind in `Operation`, at body version 1, with `args` `{workspace, path, kind}` and the envelope's `workspace` the global ID.
  - Recorded, on a connected or paused machine, after the write's own operation in the same transaction, by `init`, `workspace link`, and T1.2's recording, and after each workspace's snapshot when connecting; nothing on an unconnected machine.
  - On a machine connected before 0.5.1, one per workspace at its first CLI write or `sync now`, tracked by `located:<gid>` keys, which a fresh first connect clears with the `shared:` keys.
  - Replay into a copy setting the location, by kind, through no command, and a location for a workspace the copy lacks stopping the copy.
  - The sync service accepting the kind (`crates/orcnotes-sync-server`), and its web UI showing no path.
  - Two machines in process: each copy holds the other's repository and folder locations after `sync now`, and a newer snapshot followed by its location keeps it (AC-003, AC-004).
  - Task dependencies: T1.2
  - Commit group: locate-operation
- [ ] T1.4 Test first, FR-007's tie of work to its machine, adding only what isn't pinned yet:
  - on a connected machine, a session names it, and a version that writes a human note names it in `written_on`;
  - `session resume` and `session reopen` leave `machine_id` unchanged;
  - in another machine's copy, the same session and version name the sending machine (extend `tests/replay.rs`'s copy comparison only if it leaves them out);
  - a session and its versions from before connecting carry no machine, in the database and in its snapshot.

  Record what holds and the one gap in the phase learning (FR-007, AC-007).
  - Task dependencies: none
  - Commit group: machine-tie
- [ ] T1.5 User Manual Verification

- Phase completion commit: pending

## Phase 2: The Workspaces card

- Phase dependencies: P1

### Outcome

Each card shows its workspace's location, and, on a connected machine, the machines it's on, collapsed by default, as FR-006 describes. The `workspaces` command carries `location` and `machines`, built by one function #115 can reuse. The docs describe the card and the contract. Screenshots of the card are on the pull request.

Manual verification, by the orchestrator, on the screenshots and over the dev fixtures: the card collapsed and expanded, light and dark, at 360 and 1200 px; the columns of the machine list line up; "Folder not recorded yet" and "Not received yet" read right; the affected front-end tests, lint, and format pass.

- [ ] T2.1 Test first, in `apps/desktop/src-tauri`: the `workspaces` command's `location` and `machines` (FR-005), from this machine's database, each copy in `sync/machines/`, and the sync worker's machines:
  - one function that builds a card's `MachinePlace` list from the card's workspace and the databases it compares against, used for every card;
  - the home machine first, then each other machine with a workspace for the same non-null Git remote, by name; an unconnected machine's one row with no machine;
  - a copy that can't be opened left out, as `other_machines` does;
  - the command list and capabilities unchanged;
  - the time on `task bench`'s reference workspace with two copies, recorded in the learning (NFR-001, AC-005).
  - Task dependencies: none
  - Commit group: app-command
- [ ] T2.2 Test first, in the front end: the types in `src/lib/api`, the fixtures (a repository workspace, a named one with a folder, a named one with none, and a connected machine with two others, one of which hasn't sent its path), and `WorkspaceCard.svelte` as FR-006 describes, with component tests for each state and the view and layout tests passing at every width on macOS and Linux (FR-006, NFR-004, AC-008).
  - Task dependencies: T2.1
  - Commit group: app-card
- [ ] T2.3 Update `docs/design/desktop-app.md` (the card, `Workspace`'s and `workspaces`' new fields, and `MachinePlace`) and `docs/development/desktop-app.md`'s fixture notes. Take the card's screenshots headless with Playwright over the fixtures, collapsed and expanded, light and dark, at 360 and 1200 px, and attach them to the pull request (FR-008, AC-006).
  - Task dependencies: T2.2
  - Commit group: app-docs
- [ ] T2.4 User Manual Verification

- Phase completion commit: pending

## Phase 3: Track-level User Manual Verification

### Outcome

The human verifies the complete track against the approved specification and acceptance criteria: CI's `task check` is green on the merged head (AC-009), and the owner sees the screenshots before the 0.5.1 release.

- [ ] T3.1 User Manual Verification

- Phase completion commit: pending

## Approval

Pending.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
