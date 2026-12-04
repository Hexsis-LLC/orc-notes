# Incremental Learning: Show where each workspace lives, on every machine

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":3,"planRevision":3,"patterns":[{"path":"patterns/core-invariant-guards.md","sha256":"1ed7607a0d9b093d6b28f9b8899a113d56acf9bb17548465ae78d7b61505468d"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 3
- Plan revision: 3

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/core-invariant-guards.md` | "Every location this machine knows reaches the other machines" is a rule that several paths can break: `init` of either kind, `workspace link`, recording an existing named workspace's folder at `session start` or `resume`, connecting (after each snapshot), and the first write on 0.5.1 of a machine connected before it. | Put the recording in the core and the CLI's shared write path, not in one command, and call it on every path that sets a location. Record in the write's own transaction, after its own operation, so a refused or failed write records nothing. Test each path with Given/When/Then, including that an unconnected machine records nothing. |

The catalogue's actionable-refusals and scope-guards-to-the-change patterns were read and don't apply: the track adds no refusal and no guard over many rows; FR-002 refuses nothing.

### Reference: constraints from `sync-service`

The track declares no Cadre dependency, since `sync-service` is in progress and a dependency would hold this track until it completes. These constraints, read on 2026-12-04, are reference material; reread a source before building on it, and if its hash differs, reassess the constraint and record the change.

| Source | SHA-256 when read |
| --- | --- |
| `.cadre/tracks/sync-service/spec.md` | `fb0d0b75fc25525a9cd161d9e3c16cd54e0814e9fb1848040807c52bcd29f850` |
| `.cadre/tracks/sync-service/learning.md` | `c113e5c2cb2cd1e120141792e4de52bb7b424200a3a884f4c68feaf194c429ae` |

| ID | Constraint |
| --- | --- |
| `relays-without-rules` | The service stores and relays operations and never runs the rules (ADR 0017); it parses every operation with the core's types and refuses an unknown kind, so it must be deployed with `workspace.locate` before any machine sends one. It reads names only from `workspace.create`, `workspace.snapshot`, and a part's `workspace_name`; `workspace.locate` adds nothing it reads. |
| `copies-only-in-phase-3` | Replay writes other machines' operations only into their read-only copies in `sync/machines/<machine>/`, never into the main database (ADR 0019's note of 2026-12-03). A copy stops at an operation it can't apply and starts again only under another version. |
| `snapshot-local-columns` | A snapshot leaves out `repo_root` and `received_at` (`sync::snapshot::LOCAL_COLUMNS`) and replaces a copy's workspace whole, so the location must follow every snapshot in its own operation. |
| `rule-five` | "What belongs to a machine stays on it" (decision of 2026-11-30): FR-010 narrows it for workspace locations alone, recorded in the register. |
<!-- cadre:pattern-seed:end -->

## Phase 1: Locations in the core, the CLI, and sync

### Inputs read

The Pattern Seed (`patterns/core-invariant-guards.md`), the spec and plan at revision 1, `.cadre/workflow.md`, `product.md`, `guidelines.md`, `tech-stack.md`, the styleguides, `docs/product-decisions.md`, `GLOSSARY.md`, ADRs 0002, 0015, 0019, and the code of `workspace.rs`, `detect.rs`, `sync/{operation,outbox,snapshot,scope,settings}.rs`, the CLI's `context.rs`, `operations/{mod,map}.rs`, `copies.rs`, and `commands/{workspace,session,sync}.rs`.

### Task observations

- T1.1 (`3acca0b`): the register entry quotes the owner's #113 words and records the orchestrator's answer to Q1; Changed notes on "Build sync to the approved plan" and "Scope workspaces to repositories…"; `docs/product/overview.md` and the glossary amended; ADR notes on 0002 (the folder key), 0015 (rows from before a machine connected), and 0019 (the kind).
- T1.2 (`5a30cba`): `workspace::location`, `record_folder`, and `set_location`; `Context::named_folder` gives the canonical working folder only for `Locator::Named` and never while replaying.
- T1.3 (`1f505ec`): `sync::locate::record_unlocated` compares each workspace's location with `located:<gid>` and records `workspace.locate` for every difference, with its own operation ID. It runs in `Context::store_write` after the command's own operation, in `share_all` after the snapshots (each shared workspace's key cleared first), and in the CLI's `sync now` handler; the app records none. `workspace link` now writes through `store_write`. Replay sets the location in a copy through `workspace::set_location`; a missing workspace stops the copy.
- T1.4 (`29e227c`): `tests/machine_tie.rs`. What holds: every entry has a session; every version names its session and, once connected, its machine (`written_on`), a human note's version included; a session names its machine from its start on a connected or paused machine, and nothing changes it; replay writes the sending machine; snapshots carry both. The one gap: work from before a machine connected names no machine, in its database, its snapshot, and other machines' copies. `tests/replay.rs` already compares copies with their writer on every column but `repo_root`, `applied_at`, and `received_at`, so it wasn't extended.
- `dda4565`: eight existing tests counted a share as one operation, or pinned that no operation holds the checkout's path; they now count the location after each snapshot, and `sync_local` pins that only a location holds the path (FR-010).

### Decisions and corrections

- Correction: T1.2's checkpoint handoff recorded a wrong SHA-256 for `crates/orcnotes-core/src/workspace.rs`. At `5a30cba` it is `662f2a89d914d0c96bd9e23eb6b0783a80d1c218666c58cac069efd941217de5`, as T1.3's handoff also records.
- `cargo test` stops at the first failing test binary; run the affected crates with `--no-fail-fast`, or a later binary's failures stay hidden. The first full run here hid seven failing files behind `operations.rs`.
- A test that wants a machine "connected before 0.5.1" deletes only the `located:` keys. Deleting outbox rows leaves a `machine_seq` gap the service refuses with `SEQ_GAP`.

### Reusable pattern candidates

- A per-write "send what changed since the last send" step, keyed in `sync_state`, covers every path that changes a machine-local fact (create, link, backfill, upgrade, connect) with one call site, instead of one per command.

### Phase completion

- Commit: dda4565085f52a3542c17cbd7f4a9cc137a6778a
- Human verification: phase check run by the implementing agent under Track mode (see the execution journal).

## Phase 2: The Workspaces card

### Inputs read

Phase 1's learning, `docs/design/desktop-app.md`, `docs/development/desktop-app.md`, the app's `commands.rs` (`workspaces`, `other_machines`), `sync.rs`'s `Live`, `WorkspaceCard.svelte`, `RenumberedList.svelte`, the fixtures, and the layout tests' support.

### Task observations

- T2.1 (`981015d`): `src-tauri/src/places.rs` builds a card's `MachinePlace` list as a pure function over an index of each database (this machine's and each copy), matched by global ID or non-null Git remote. `workspaces` adds `location` and `machines`, reading copies only while `sync.json` has a connection. NFR-001: 2.2 ms on the reference workspace with two copies, in a release build of a scratch copy of `bench_reads`, which was deleted.
- T2.2 (`21a9588`): the card, the types, and the fixtures (a connected MacBook Pro; `orc-notes` on two other machines, one without a path; `reading-list` with a folder; `security-pack` without one). `home.spec.ts` checks the expanded card at 360, 480, 720, and 1200 px on both platforms.
- T2.3 (`1d92152`): the design doc's contract and card section; screenshots on branch `screens/workspace-locations` (`8951d09`), for the PR only.

### Decisions and corrections

- At a 1200 px window the cards column beside Waiting on you is about 480 px, so the machines list keeps three columns only from a 640 px cards column; below, each row stacks.
- The chevron follows the names rather than hanging in the card's padding, so every line starts on the name's edge.
- Another machine's row links to Other machines until #115 gives it a card. #115's touch points: call `places::places` with that machine's index as the home, key cards by machine and workspace, and point each row at its card.

### Reusable pattern candidates

- None beyond phase 1's.

### Phase completion

- Commit: 1d92152672c4c28f8e0663ea85b76dec3e0dbe1a
- Human verification: phase check run by the implementing agent under Track mode; the owner sees the screenshots before the release, through the orchestrator.

## Phase 3: Review remediation of PR #122

### Inputs read

Review round 1 of PR #122 at `55d6d0e0` (0 High, 3 Medium, 8 Low), as the orchestrator relayed it; revision 2's spec and plan (`72c0b6e`); phases 1 and 2's learning.

### Task observations

- T3.1 (`77903fd`): `record_unlocated` skips received workspaces, so `workspace link` records none; `workspace.locate` replay ignores a workspace the copy lacks; the tests the review asked for (AC-004's newer snapshot, no folder from a repository's session or from replay, a version's session, close and reopen keep the machine, the canonical root in `sync_local`).
- T3.2 (`98fd4f0`): the card counts and names each machine once by ID with one row per workspace, puts the list after Copy link in the DOM, titles a machine's name; names fall back to the connection's list, unnamed last.
- T3.3 (`6bd496c`): README's privacy text and the register's wording; screenshots with a 700 px window on `screens/workspace-locations` at `f97b181`. Merging `main` met a conflict in the register with main's new entry, kept both (`9b95da2`).

### Decisions and corrections

- Correction: T3.3's checkpoint handoff recorded an all-zero placeholder SHA-256 for `docs/product-decisions.md`, which the guidelines forbid. At `6bd496c` it is `54154fe53c05cd4f273be1c397a760c430f2efc4a8d307b4da27758b436480e1`. Copy every handoff hash from `shasum` output in the same step, never type one.
- The orchestrator decided that showing each entry's owner in the app is #115's phase 4; revision 2 records it as out of scope.

### Reusable pattern candidates

- None.

### Phase completion

- Commit: pending
- Human verification: pending
