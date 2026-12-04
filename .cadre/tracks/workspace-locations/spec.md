# Specification: Show where each workspace lives, on every machine

- Track: `workspace-locations`
- Type: `feature`
- Revision: 3
- Status: proposed

## Goal and scope

GitHub issue [#113](https://github.com/Hexsis-LLC/orc-notes/issues/113), for 0.5.1. The owner said on 2026-12-04, about the Workspaces page in 0.5.0:

> "The no repository does not make sense. If it has a repository, then it's a path, so I would expect that you would have a path for the QuantiFire Security Pack thing as well. … I would also want to know where the workspace lives, on which machines, if it's on one machine or multiple machines. Maybe it's collapsible so that you're not listing down a hundred machines, theoretically. Finally, make sure that the actual notes, human-needed notes, the entries are tied to a specific machine, since that's how it should work. I believe that's already in, but just verify it."

On 2026-12-04 the owner also said "Finish all of it and launch a 5.1 as soon as possible", relayed by the orchestrator, so this ships in 0.5.1 with #114 (copy replay) and #115 (other machines' workspaces on the Workspaces page).

**What's true in 0.5.0** (read from the code on `main` at `84f17f59`):

- A workspace made with `orcnotes init` in a repository stores the main worktree's root in `workspaces.repo_root`. One made with `orcnotes init --workspace <name>` outside any repository (`detect::Locator::Named`) stores no folder at all. The card shows "No repository".
- `repo_root` is machine-local. A workspace's snapshot leaves it out (`sync::snapshot::LOCAL_COLUMNS`), and no operation carries it, so no machine knows where another machine keeps its workspaces.
- In sync phase 3, every workspace lives in exactly one machine's database, the one that made it. Other connected machines replay its operations into a read-only copy (`sync/machines/<machine>/`), never into their own database. `orcnotes workspace link` exists, but it can succeed only once phase 4 folds received workspaces into the main database. The same repository on two machines is two workspaces, with the same Git remote (`workspaces.remote_url`) and different global IDs.
- `repo_root` drives `workspace::find_by_root`, `init`'s "already has a workspace" refusal, `link`, and `unlinked_for`, and it's `UNIQUE`. So putting a named workspace's folder in it would change which workspace a later repository there resolves to, and would refuse a second named workspace made from the same folder.

**In scope:**

- Every workspace has a **location** on the machine that holds it: the repository's root, or, for a workspace outside any repository, the **folder** it was made in. An existing named workspace's folder is recorded the next time an agent starts or resumes a session in it from a folder outside any repository.
- Each connected machine sends the locations of its own workspaces to the owner's sync service in a new operation, `workspace.locate`, and every other machine keeps them in its read-only copy of that machine. No schema change.
- Each workspace card on the Workspaces page shows its location, and, on a connected machine, the machines it's on, collapsed by default: the machine that holds it, and every other machine that holds a workspace for the same Git remote, each with its location.
- A check of how entries, human notes, and sessions are tied to the machine that wrote them, recorded in the phase learning, with tests that pin it.
- The shape of a card's machines, which #115's cards for other machines' workspaces reuse.

**Out of scope:**

- Showing other machines' workspaces as cards, opening them, and copying their references: #115.
- Moving a session to another machine, `SESSION_ON_OTHER_MACHINE`, and folding copies into the main database: `sync-service` phase 4.
- Showing in the app which machine and session own an entry: #115, whose phase 4 adds `Owner: <session> (<harness>) on <machine>`, as the orchestrator decided on review of PR #122. The owner's point asked to verify the tie, which FR-007's tests do.
- Sending the location of a workspace received from another machine, such as a checkout `workspace link` links to one: sync phase 4 (#115).
- Changing a workspace's location after it's recorded (a moved checkout), a CLI command to set a folder, and showing the location in the CLI's `workspace show` or `workspace list`.
- A schema change. The next schema change, workspace-rename's schema 8, may move named folders into a column; that's for that track to decide.

## Functional Requirements

- FR-001: **A workspace's location.** The core reads a workspace's location as `Location { path, kind }`, `kind` being `repository` or `folder`: `repo_root` when it's set, else the folder recorded for the workspace, else none. It reads it the same way from this machine's database and from a read-only copy of another machine. A named workspace's folder lives in `sync_state` under the key `folder:<workspace global ID>`, which is machine-local, is never sent as rows, and no sync code deletes (it deletes only `shared:`, `machine_seq:`, `part:`, its send-failure key, and the copy keys).
- FR-002: **Recording a named workspace's folder.** `orcnotes init --workspace <name>` run outside any repository records the canonical folder it runs in, in the transaction that creates the workspace. `orcnotes session start` and `orcnotes session resume` with `--workspace` outside any repository record the canonical folder they run in for a named workspace that has none, in their own transaction. A folder once recorded never changes. Replaying another machine's operation never records a folder from this machine's working folder. No command is refused over a folder, and none prints anything new.
- FR-003: **The `workspace.locate` operation.** A new kind at body version 1, whose `args` are `{workspace: Ref, path, kind}`, and whose envelope's `workspace` is the workspace's global ID. A connected or paused machine records it in its outbox, after the write's own operation and in the same transaction, when:
  - `init` creates a workspace, of either kind;
  - FR-002 records an existing named workspace's folder;
  - connecting records a workspace's snapshot: one `workspace.locate` follows each snapshot, so a newer snapshot, which replaces a copy's workspace, is always followed by its location.

  Only the machine's own workspaces are located: a workspace received from another machine (`received_at` set) is left out, linked or not, for sync phase 4 (#115). A machine already connected before 0.5.1 records one for each of its workspaces whose location it hasn't recorded under this connection, at its first CLI write or `orcnotes sync now` on 0.5.1, keeping what it recorded under `sync_state` keys `located:<workspace global ID>`, cleared with the `shared:` keys on a fresh first connect. The app records none.
- FR-004: **Replaying `workspace.locate`.** Replay keeps the sender's location of that workspace under its own `location:<gid>` row in `sync_state`, read after `repo_root` and the `folder:` key; it never sets either, which say where the workspace lives on the machine whose database it is, so a checkout linked there later isn't refused as already linked. It runs no command, judges no hold, and checks no `expect`. A location for a workspace the copy doesn't hold changes nothing and doesn't stop the copy, since it only says where a workspace lives; #115's phase 4 takes up received workspaces. The sync service accepts the kind, since it parses every operation with the core's types, and reads nothing from its body.
- FR-005: **What the app reads.** The `workspaces` command gives each card `location` (FR-001, null when none is recorded) and `machines`, a list of `MachinePlace`:

  ```ts
  type Location = { path: string; kind: 'repository' | 'folder' };
  type MachinePlace = {
  	machine: { id: string | null; name: string | null; slot: number | null };
  	this: boolean; // this machine
  	home: boolean; // the machine whose database holds the card's workspace
  	relation: 'home' | 'same_repository';
  	status: 'live' | 'seen' | 'never_connected' | null; // null for this machine
  	last_seen: string | null;
  	workspace: string; // that machine's workspace name
  	location: Location | null; // null: not received yet
  };
  ```

  The home machine comes first. Then each other machine whose read-only copy holds a workspace with the card's non-null Git remote, by machine name, one row per such workspace. A machine that isn't connected has one row, this machine, with `machine` all null. Statuses come from the sync worker's machines, as `sync_status`'s do. The list is built by one function that takes a card's workspace and the databases it may compare against (this machine's and each copy), so #115 builds its cards for other machines' workspaces with the same function and gets the mirror image. `repo_root` stays on the card.
- FR-006: **The card.** On the Workspaces page:
  - The line under the name shows the location's path in the mono face, for both kinds. Its accessible name says "Repository at <path>" or "Folder at <path>". A named workspace with no folder yet shows "Folder not recorded yet" in the meta style, with a tooltip saying it's recorded the next time an agent starts or resumes a session in it. "No repository" goes.
  - On a connected machine, a third line names the machines. With one row: "On <machine> only", quiet text. With more: a disclosure button, "On N machines" and the names after it, truncated with an ellipsis, collapsed by default and not remembered. N and the names count each machine once, by its ID, though a machine may hold several workspaces for the repository; the expanded list keeps one row per workspace.
  - Expanded, the list sits under the card's metrics across the card's full width, after a hairline rule, its left edge on the name's. Each row has three columns that line up down the list: the machine's name, with "This machine" after it in the meta style for this machine; its status (Live, Seen and when, or Never connected, blank for this machine); and the location's path in the mono face, or "Not received yet" when that machine hasn't sent it. A row whose workspace name differs from the card's adds "as <name>" after the path, and a machine's name carries its full text as a tooltip. In a cards column narrower than 640 px a row stacks: the name and status on one line, the path under them.
  - The disclosure button, like Copy link, sits above the layer that makes the whole card open the workspace. It's a native button with `aria-expanded` and `aria-controls`, and Tab reaches it after the card's link and before Copy link. The list comes after the metrics and Copy link in the DOM, as it reads (WCAG 1.3.2).
  - A machine's name comes from the sync worker, else from the machines the service listed when it last answered; a machine no name is known for sorts last.
  - The card follows treatment A, the spacing scale, and the type sizes in `docs/design/desktop-app.md`, in light and dark, from 360 px up.
- FR-007: **Entries and notes tied to their machine.** Tests pin what holds today, the phase learning records it, and ADR 0015 records the rule for rows from before a machine connected:
  - every entry belongs to a session (`entries.session_id` is `NOT NULL`), and every version of it, a human note's change included (`entry_versions.human_note`), names its session and, on a connected or paused machine, the machine that wrote it (`entry_versions.written_on`);
  - a session started on a connected or paused machine names that machine (`sessions.machine_id`), and nothing changes it afterwards;
  - replay into a copy writes the sending machine (`envelope.machine`) as `written_on` and `machine_id`, and a snapshot carries both as written;
  - a session or version from before its machine connected has none, in its own database and in other machines' copies; it belongs to the machine whose database or copy holds it. Sync phase 4's fold of the copies stamps them; this track writes no row over.
- FR-008: **Docs.** The register gains the owner's decision (FR-010), the glossary's Workspace gains its location, ADR 0015 and ADR 0019 gain dated notes for the kind and FR-007's rule, `docs/design/desktop-app.md` describes the card and the contract's new fields, and `docs/development/desktop-app.md`'s fixture notes cover the new fixtures. The skill changes only if a command's output changes, which none does.
- FR-009: **Order of upgrade.** The release notes of 0.5.1 say to upgrade the sync service before the machines. A 0.5.0 machine stops its copy at the first `workspace.locate`. The copy starts again only under another version: at that machine's next Sync now once it runs 0.5.1, or when the app's stream opens once #129 is in, and only after the release bumps the version.
- FR-010: **What syncs.** A workspace's location leaves its machine, to the owner's own sync service and the owner's other machines, only on a machine the owner connected. It narrows the rule "what belongs to a machine stays on it" of [Build sync to the approved plan](../../../docs/product-decisions.md#build-sync-to-the-approved-plan) for workspace locations alone. The sync service's web UI still shows no work and no path. T1.1 records it in the register as the owner's decision, with their words of 2026-12-04 and the orchestrator's relay of the owner's answer to Q1.

## Non-Functional Requirements

- NFR-001: The `workspaces` command stays under 50 ms on `task bench`'s reference workspace with two copies present (AC-027 of the desktop-app track), measured once and recorded in the learning.
- NFR-002: No schema change: `schema::SCHEMA_VERSION` stays 7, and every database and snapshot from 0.5.0 reads and applies as before.
- NFR-003: Offline use doesn't change: on a machine that isn't connected, nothing is recorded in the outbox, and every command's output is as before.
- NFR-004: Accessibility: axe-core reports no violation on the Workspaces page in either state, every control is reachable by keyboard, and text meets 4.5:1 in both themes.

## Acceptance Criteria

- AC-001: `orcnotes init --workspace q` outside any repository, then the app's `workspaces` command, gives `q` a `folder` location at the canonical folder (FR-001, FR-002, FR-005).
- AC-002: An existing named workspace with no folder gets one at the next `session start` or `session resume --workspace` from a folder outside any repository, and keeps it after a later one from another folder (FR-002).
- AC-003: On a connected machine, `init`, FR-002's recording, and connecting each record one `workspace.locate` after their own operation, `workspace link` records none, and a machine connected before 0.5.1 records one per workspace at its first write; nothing is recorded on a machine that isn't connected (FR-003, NFR-003).
- AC-004: Two machines started in process against the service: each machine's copy of the other shows the other's locations, repository and folder, after `sync now`, and a newer snapshot keeps its location (FR-003, FR-004).
- AC-005: With the Mac's `orc-notes` and Omarchy's `orc-notes` for the same Git remote, the Mac's card lists the Mac first, with "This machine", then Omarchy, with its status and path; with two such workspaces on Omarchy, the card says "On 2 machines" and lists three rows (FR-005, FR-006).
- AC-006: The card's screenshots, collapsed and expanded, in light and dark, at 360 and 1200 px, and one in a cards column at least 640 px wide showing three columns, are attached to the pull request, taken headless over the fixtures (FR-006).
- AC-007: The tests of FR-007 pass, and the learning states what holds and the one gap (FR-007).
- AC-008: The front end's view tests (axe-core, keyboard reach, no work action) and the layout tests pass with the new card at every width, on macOS and Linux (FR-006, NFR-004).
- AC-009: CI's `task check` on the pull request's head is green (all FRs).

## Dependencies

None declared. `sync-service` is in progress; this track builds on its phase 3 as merged on `main` and adds one operation kind to its catalogue, which `sync-service`'s later phases inherit. #114's fix to copy replay ships in the same release; this track doesn't depend on it.

## Additional Information

- **Why no schema change:** a schema bump changes every operation's and snapshot's `schema`, and replay refuses a snapshot from another schema (`operations::replay`). A copy that restarts on 0.5.1 rebuilds from the service's first operation, would meet the 0.5.0 snapshots at schema 7, and stop for good until workspace-rename's migrate-on-arrival exists. A machine-local key in `sync_state` avoids all of that.
- **Why paths sync:** "where the workspace lives, on which machines" and #115's cards of other machines' workspaces both need each machine's location, which only that machine knows.
- **Risks:** a 0.5.0 machine's copy stops at the first `workspace.locate` until it updates (FR-009); paths name the owner's home folders, which reach only the owner's own service (FR-010).
- **Rules for every phase:** never run the CLI or the app against the owner's real data folder, `~/.claude`, or `~/.codex`, only temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`; sync tests start the service in process; never open anything on the owner's desktop or capture it; every test is Given/When/Then with `gwt-tester`, asserting only what its name says; every Svelte change goes through the `svelte` MCP server and `svelte-autofixer`. Before a push, run the affected tests and lint and format for the touched files, as the owner decided on 2026-12-04; push, read CI's full `task check` result, and merge nothing until it's green.

## Dependent-track impact

- **#115 (cross-machine workspaces):** reuses FR-005's `MachinePlace` and the function that builds it for its cards of other machines' workspaces; keys cards by machine and workspace rather than by name, since `orc-notes` can be on both machines; and points each machine row at that machine's card once it has one. Until then, a row of another machine links to the Other machines page. Its phase 4 shows each entry's owner, `Owner: <session> (<harness>) on <machine>`, and sends the location of a received workspace a checkout is linked to, which this track leaves out.
- **`sync-service`:** phase 4's fold of the copies stamps `machine_id` and `written_on` on rows from before a machine connected (FR-007), and keeps `workspace.locate`'s locations; its catalogue gains the kind.
- **`workspace-rename`:** its schema 8 may move `folder:` keys into a column; its migrate-on-arrival needs no step for `workspace.locate`, a typed operation.
- **`workspace-delete`:** deleting a workspace deletes its `folder:` and `located:` keys, and its erasure covers `workspace.locate` operations as workspace-scoped ones.

## Approval

Pending.
