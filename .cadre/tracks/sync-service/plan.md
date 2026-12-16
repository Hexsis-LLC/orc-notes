# Plan: Sync the owner's machines through a self-hosted service

- Track: `sync-service`
- Spec revision: 20
- Plan revision: 23
- Status: proposed

The phases run in order, each on the last, except phase 4, which builds on phase 3's merged code and depends on phase 2 in the graph (below):

1. Phase 1 records the owner's decisions and the ADRs, then builds the sync service, its web UI, per-machine tokens, and its Docker deployment. It adds no client code. One pull request.
2. Phase 2 connects the CLI and the app to the service, then adds identity, the schema 6 data model, and the operation catalogue. No work moves.
3. Phase 3 sends operations and shows other machines' work live and read-only. Its manual gate holds the measurements the plan asks for before two-way sync.
4. Phase 4 shows every machine's work in the app's main views and the CLI, read-only, with machine-qualified references (issue #115), and lets the CLI read other machines' instructions (issue #116's reading part). No schema change; it ships in 0.5.1.
5. Phase 5 applies global, harness, and machine instructions across the owner's machines (issue #116), in 0.5.1. It takes schema 9 on top of `workspace-rename`'s schema 8 and its migration on arrival, so it starts once that is on `main`.
6. Phase 6 is the plan's phase 4a, under the owner's decisions of 2026-12-12: shared workspaces, linked per checkout with `workspace link` (#193), two-way sync for session work in the main database, sync conflicts, and one network budget per command (#202).
7. Phase 7 is the plan's phase 4b: shared workspace configuration, rename and delete from any linked machine, conflicts over the owner's words in Waiting on you, merging two workspaces, and unlinking a checkout into a fork.
8. Phase 8 is the track-level check, run headless by the agents.

Phases 6 and 7 ship together as 0.7.0 (spec FR-050). Each commit group is its own pull request to `main`, stacked where one needs another; none adds a behaviour a release can reach on its own before 0.7.0, and every service change stays compatible with 0.6.0 machines, since the service deploys from `main` (NFR-011).

Phase 4 depends on phase 2, not phase 3, in the graph. Phase 3's product commits are merged and released in 0.5.0, and only its manual check (T3.10) waits. That check needs a release with issue #114's fix on both machines, which is 0.5.1, the release phase 4 ships in. So the owner checks T3.10 and T4.6 together on 0.5.1.

The plan's optional phase 5, end-to-end encryption, isn't scheduled; it waits for the owner. Before phase 2 starts, the orchestrator runs a Cadre refresh that brings `.cadre/product.md`, `tech-stack.md`, and `guidelines.md` into line with the decisions phase 1 records.

Phase 1 works on `feat/sync-service` from `main` (`6c7306b`). Later phases branch from `main` once the one before merges, merging `main` in when needed, never rebasing.

Guardrails for every phase:

- No test, build, or check touches `~/Library/Application Support/com.hexsis.orcnotes`, `~/.local/share/com.hexsis.orcnotes`, `~/.claude`, or `~/.local/bin`. Tests use temporary folders; service tests start the service in process on a random port with a temporary database (NFR-001).
- No secret, token, or password in code, tests, commits, or pull requests: tests generate them at runtime.
- No Homebrew commands, nothing opened on screen, no screenshots. Docker is used only if it's already installed, never installed.
- Every new crate's licence is checked as MIT-compatible and recorded in the phase learning. The service stays out of the CLI's and the app's dependency graphs. Root `Cargo.toml` and `Cargo.lock` changes stay minimal.
- Every refusal follows `.cadre/patterns/actionable-refusals.md`. Every test follows `docs/development/writing-tests.md` and the `gwt-tester` skill. Every Svelte change uses the `svelte` MCP server and `svelte-autofixer`. Every doc change follows the `docs-governance` skill.
- `task check` passes before every commit and at the end of every phase.

## Phase 1: The decisions and the sync service

- Phase dependencies: none

### Outcome

The register records the owner's six decisions with dated Changed notes on every decision they change, and four ADRs record the hard-to-reverse choices. A new crate, `crates/orcnotes-sync-server`, builds `orcnotes-sync`: an axum service over SQLite with a server-rendered web UI behind the admin secret, per-machine tokens stored hashed and shown once, machine status and last seen, connect instructions, the machine API's connect, hello, and stream, health, rate and size limits, and nightly backups. `deploy/sync/` holds a multi-stage `Dockerfile` and a `docker-compose.yml` for Coolify and Dokploy, and a doc in `docs/operations/` says how to deploy it. No client code. Manual verification: read the register entries and notes against the owner's words in the spec and the agreement search's outcomes, and the ADRs; then the owner deploys the service from the compose file on Coolify or Dokploy and runs AC-011's checks.

- [x] T1.1 Load the `docs-governance` skill. Add the register entries for the owner's six decisions of 2026-11-30, quoting each exactly as the spec gives it, the last listing the plan's twenty decisions. Add dated Changed notes, each linking the new entries, to "Keep OR Notes offline-only and open source", "Give agents a CLI and nothing else", "Release Orc Notes unsigned through our own Homebrew tap", "Keep the desktop app read-only for work", "Build OR Notes as a Tauri desktop app and a Rust CLI over SQLite", "Let the owner decide the tech stack and agents own the engineering", "Scope workspaces to repositories and keep data out of them", and "Make the CLI as strict as possible for agents". Run the agreement search over every doc, ADR, dated record, the skill, `README.md`, and `.cadre/` file, record each outcome in the phase learning, and note every further decision it finds. Amend `docs/product/overview.md`'s out-of-scope list. List what the Cadre refresh must change in `.cadre/product.md`, `tech-stack.md`, and `guidelines.md` (FR-001, AC-001). <!-- commit: 1c2e481 -->
  - Task dependencies: none
  - Commit group: decisions
- [x] T1.2 Check `docs/adr/` on `main` for the next free numbers. Write the four ADRs of FR-002: the operation format and IDs; the transport (SSE and HTTPS POST); the service storing and relaying without running the rules, with its storage and deployment; and per-machine tokens with the admin secret. Each gives the options considered. List them in `docs/adr/README.md`, and add dated notes to ADRs 0007 and 0011 (FR-002, AC-002). <!-- commit: 1c2e481 -->
  - Task dependencies: T1.1
  - Commit group: decisions
- [x] T1.3 Test first: add `crates/orcnotes-sync-server` to the workspace with `serve` and `healthcheck`, settings read from the environment with every FR-003 refusal, the data folder's write check, and the SQLite store with migrations that back up first and refuse a newer database (FR-004). Add a test that neither `orcnotes` nor `orcnotes-desktop` depends on the server crate or axum. Check and record each new crate's licence. `task check` covers the crate (FR-003, FR-004, AC-003, AC-009). <!-- commit: b742024 -->
  - Task dependencies: none
  - Commit group: service-core
- [x] T1.4 Test first, against the service started in process on a random port with a temporary database: machines with names, global IDs, and slots 1 to 9; connect tokens made, hashed, used once, and expiring after an hour; machine tokens hashed, replaced by a new connect, and stopped by removal; `POST /v1/connect`, `GET /v1/hello`, and `GET /v1/stream` with `hello` and `machines` events and keep-alives; status, last seen, and version; JSON errors with stable codes (FR-006, FR-007, AC-005, AC-006, AC-007). <!-- commit: 775fb2e -->
  - Task dependencies: T1.3
  - Commit group: machine-api
- [x] T1.5 Test first: the web UI with askama templates and one stylesheet, no JavaScript: sign-in with the constant-time digest check, the `__Host-` session cookie stored hashed, sign-out, CSRF tokens on every form, the lockouts per address and in all with the notice after the next good sign-in; the overview, machines with add, new connect token, and remove with its confirmation, the one-time token page, and Connect a machine; the security headers on every response and `no-store` on token pages (FR-005, FR-008, AC-004). <!-- commit: 7659230 -->
  - Task dependencies: T1.4
  - Commit group: web-ui
- [x] T1.6 Test first: `/healthz` and `orcnotes-sync healthcheck`; rate limits for connects, machine requests, and streams with `RATE_LIMITED`, `STREAM_LIMIT`, and `Retry-After`; body size limits; timeouts on every route but the stream; request logs without bodies, tokens, cookies, or secrets; the client address from `X-Forwarded-For` only with `ORCNOTES_SYNC_TRUST_PROXY`; nightly `VACUUM INTO` backups keeping `ORCNOTES_SYNC_BACKUP_KEEP`; clean shutdown on `SIGTERM` (FR-009, FR-004, AC-008). <!-- commit: 2f1b319 -->
  - Task dependencies: T1.5
  - Commit group: limits
- [x] T1.7 Write `deploy/sync/Dockerfile` (multi-stage, static binary, distroless, non-root, `/data` volume, `HEALTHCHECK`) and `deploy/sync/docker-compose.yml` (`build:` from the repository, required variables with `:?`, `expose`, a named volume, the health check). Write the deployment doc in `docs/operations/`, covering Coolify, Dokploy, trying it locally, backups and restore, upgrades, and rotating the secret, and list it in `docs/README.md`. Check `docker compose config` refuses without the required variables; if Docker is installed, build the image once, check its user and `/healthz`, and record its size; if not, say so and test the binary instead (FR-010, AC-010, NFR-007). <!-- commit: 7ee5456 -->
  - Task dependencies: T1.6
  - Commit group: deploy
- [x] T1.8 User Manual Verification <!-- commit: de70ef7 -->

- Phase completion commit: `de70ef7`

## Phase 2: Connecting machines, identity, and the operation catalogue

- Phase dependencies: P1

### Outcome

The CLI and the app connect to the service, show every machine's status, and disconnect; both machines show Live in the web UI and the app. Schema 6 gives every synced row a global ID, workspaces a portable ID and `workspace link`, short IDs slots, sessions a machine, and entries `--runs-on`. Every CLI write records its operation in the outbox, not yet sent, and a recorded stream replayed into an empty database reproduces the same rows. No work leaves a machine. Manual verification: the owner connects the MacBook and the Arch laptop from the CLI and from Settings › Sync to the deployed service, sees both Live in the web UI and both apps, and reads `sync status`; read the migration's backup and the replay test.

- [x] T2.1 Test first: a client crate shared by the CLI and the app, with `ureq` over rustls and the platform verifier, time limits, and the `http://` refusal; check and record each new crate's licence. `orcnotes sync connect`, `sync status`, and `sync disconnect --reason`, with `sync.json`, a 0600 `sync-token`, and every FR-012 refusal, tested against the phase 1 service in process; `SYNC_MACHINE_REMOVED` on writes. Update the skill and amend ADR 0004 (FR-011, FR-012, AC-012). <!-- commit: 43a3bdb -->
  - Task dependencies: none
  - Commit group: cli-connect
- [x] T2.2 Test first: the app's sync worker holds the live stream with reconnect and silence rules; Settings › Sync shows the connection and machines and connects and disconnects through the core; `sync_status`, `sync_connect`, and `sync_disconnect` join ADR 0007's pinned lists, and ADR 0007 is amended (FR-013, AC-013). <!-- commit: f41577a -->
  - Task dependencies: T2.1
  - Commit group: app-connect
- [x] T2.3 Test first: the schema 6 migration, backing up first and inventing nothing: global IDs on every synced row, the portable workspace ID and `workspace link` with `WORKSPACE_NOT_LINKED`, slots for `e`, `f`, and `i` with `instructions.number`, `sessions.machine_id`, `entries.runs_on` with `--runs-on` and `MACHINE_UNKNOWN`, name-only `machine add --reason`, history columns, and idle-after events. Amend ADRs 0002, 0003, 0005, and 0010, and update the skill (FR-014, AC-014). <!-- commit: 9453fca -->
  - Task dependencies: T2.1
  - Commit group: schema-6
- [x] T2.4 Test first: core writes take their time from the caller; every CLI write records its operation, with kind, body version, `expect`, and `effects`, in the outbox in its own transaction, and each write's tests assert it; nothing machine-local enters the outbox (FR-015, FR-022, AC-014). <!-- commit: 65cb15d -->
  - Task dependencies: T2.3
  - Commit group: operations
- [x] T2.5 Test first: replaying a recorded stream into an empty database reproduces rows, versions, and events, local IDs aside; without sync every existing test passes unchanged (FR-015, AC-014, NFR-002). <!-- commit: 65cb15d -->
  - Task dependencies: T2.4
  - Commit group: operations
- [x] T2.6 User Manual Verification <!-- commit: b14956e05bf6c0abfd1756e67447ae3c7006acab -->

- Phase completion commit: `b14956e05bf6c0abfd1756e67447ae3c7006acab`

## Phase 3: A live, read-only view of the other machines

- Phase dependencies: P2

### Outcome

Machines send their operations; the service stores, numbers, and relays them; each machine applies the others' into a read-only copy per machine, and the app shows every machine's sessions and entries live, labelled, with other machines' machine-level instructions and policies read-only. Agents write only to their own machine's workspaces. Sync now, in Settings › Sync and as `orcnotes sync now`, sends and fetches at once and says what happened. Manual verification: the owner uses Sync now in Settings › Sync on each machine, and measures a write showing in the other app within a second, a day offline catching up in seconds, and the CLI's added time when the service is down, and decides with the measurements whether phase 4 starts.

- [x] T3.1 Test first, from PR #77's fix round ([#82](https://github.com/Hexsis-LLC/orc-notes/issues/82)): a workspace created after connecting, or while paused, gets no instruction floor, so another machine can take an old global number there and on this machine the number points at the global instruction. Either count a global renumber record in a workspace only when the workspace existed when it renumbered (`created_at <= renumbered_at`), or give a new workspace the floor and carry it in `workspace.create`; test the issue's case, and correct ADR 0003's note and `ensure_current`'s comment (FR-014, AC-014). <!-- commit: 99cdff3a5c4a039d393768a7b2b07345abd3c068 -->
  - Task dependencies: none
  - Commit group: instruction-floor
- [x] T3.2 Test first, from PR #77's fix round ([#83](https://github.com/Hexsis-LLC/orc-notes/issues/83)): under decision 12, as the orchestrator ruled, disconnecting a removed connection means leaving, not a pause: `sync disconnect` of a connection with `removed_at` keeps no paused connection, so the machine records nothing and numbers as an unconnected one, and re-adding it is a fresh first connect, with a full snapshot and a new identity, forgetting the old identity's `shared:` and `machine_seq:` keys and unsent operations. `Backlog::Adopt` goes. Amend the "Treat disconnecting as a pause" decision with the ruling, and record the case in the learning (FR-012, FR-015, AC-012). <!-- commit: b519b31a9487dfe8c214f704c9afbd1024ffba14 -->
  - Task dependencies: none
  - Commit group: removed-leaves
- [x] T3.3 Test first, from PR #77's fix round ([#84](https://github.com/Hexsis-LLC/orc-notes/issues/84)): connecting to another service also forgets the shares with every other service, deleting the `shared:` and `machine_seq:` keys of every identity but the new connection's, so a return to S1 after S2 is a fresh first connect with no sequence gap; handle or refuse S1's other machines' stale copy of a workspace, and record which; test S1, then S2, then S1 (FR-012, FR-015, AC-015). <!-- commit: a53d716f2b722d1f5829c76b9df991574707e552 -->
  - Task dependencies: none
  - Commit group: service-return
- [x] T3.4 Test first: the service's operations table and migration; `POST /v1/ops` with the core's envelope types, sequence-gap, unknown-kind, and size refusals, and repeats answered with the same `seq`; `GET /v1/ops?after=`; `POST /v1/cursor`; the stream relaying operations with `Last-Event-ID`; the web UI's workspace counts and how far behind each machine is (FR-016, AC-015). <!-- commit: ba49d7c8c6ed3b883280161657ab3019106815f3 -->
  - Task dependencies: T3.1, T3.2, T3.3
  - Commit group: service-ops
- [x] T3.5 Test first: the CLI sends after its commit within 1.5 seconds, skips the network for 30 seconds after a failure, and says `Sync: sent.` or `Sync: queued, …` and the `sync` JSON field; amend ADR 0004 and the skill (FR-017, AC-016, NFR-004). <!-- commit: a7434e5f036e3e77c5fe9aa95ae973203acc4ab3 -->
  - Task dependencies: T3.4
  - Commit group: cli-send
- [x] T3.6 Test first: the app's sync worker sends the outbox, receives operations, applies them into a read-only copy per machine with the cursor in the same transaction, and holds `sync-live.lock`; clock skew over 60 seconds warns in `sync status`, the app, and the web UI (FR-017, FR-018). <!-- commit: a50fe4d5ac545c9473388068d5cd1d919e8b2309 -->
  - Task dependencies: T3.4
  - Commit group: app-sync
- [x] T3.7 Test first: the app shows other machines' sessions, entries, and machine-level instructions and policies, labelled and read-only; run `svelte-autofixer` on every changed component (FR-018, AC-016). <!-- commit: 718a2dfb7a1a4c05726c74ee2d35dc7efb42846d -->
  - Task dependencies: T3.6
  - Commit group: app-views
- [x] T3.8 Test first: nothing on the machine-local list enters the outbox; a day of recorded operations catches up in seconds; amend ADR 0008 (FR-022, AC-015, NFR-004). <!-- commit: c0a0d6b030c59a9212f3ef539cdfc94aa33393ac -->
  - Task dependencies: T3.5, T3.6
  - Commit group: view-checks
- [x] T3.9 Test first, against the service started in process: `orcnotes sync now` sends every queued operation and fetches and applies the other machines' new ones at once, ignoring the 30-second skip after a failed send, which a success ends and a failure starts again; it says how many it sent and received, in text and JSON, or why it couldn't, keeping what's queued; it refuses with `SYNC_NOT_CONNECTED`, `SYNC_SERVICE_UNREACHABLE`, and `SYNC_MACHINE_REMOVED`, each with advice a test follows; run beside the app's sync worker it applies nothing twice. Settings › Sync's Sync now button does the same through the same code with `sync_now`, added to ADR 0007's pinned lists, reconnects a stream that's waiting to, and shows the counts or the reason; run `svelte-autofixer` on every changed component. Update the skill and amend ADRs 0004 and 0007 (FR-024, AC-021). <!-- commit: 4adf9b65a4ec94813ff58bcb17524a7e7660598c -->
  - Task dependencies: T3.5, T3.6
  - Commit group: sync-now
- [x] T3.10 User Manual Verification <!-- commit: d4884de93051ba03c54c2e8b5069f0257b93ee2d -->

- Phase completion commit: `d4884de93051ba03c54c2e8b5069f0257b93ee2d`

## Phase 4: Every machine's work in the main views and the CLI, read-only

- Phase dependencies: P2

### Outcome

The app's Workspaces tab, sidebar, and every workspace view show every machine's workspaces: entries, human notes, maps, sessions, logs, activity, Waiting on you, and workspace instructions. Another machine's views read from its read-only copy, labelled with its machine, how current the copy is, and read-only. References may name the owning machine (`orcnotes://<machine>@<workspace>/…`), and one resolver opens them in the CLI and the app on any machine, so a reference copied on the Mac opens on the Linux machine that owns the workspace. Agents read other machines' work with `--machine`, and every entry shows the session, harness, and machine that own it. Writes stay on the owning machine. No schema change. Manual verification: the owner runs AC-028 on 0.5.1 on both machines, together with phase 3's T3.10.

Before T4.5 starts, `workspace-locations` (#113) is merged on `main`, and this phase's branch merges `main` in, never rebasing. Issue #114's fix lands on `main` first too. Each commit group is its own pull request to `main`.

- [x] T4.1 Load the `docs-governance` and `domain-modeling` skills. Add the register's two entries dated 2026-12-04, quoting the owner exactly as spec FR-025 does (#115, and #116 with its clarification), and a dated Changed note on decision 4 of "Build sync to the approved plan" and on every other decision or doc that says global and harness instructions apply only on their own machine, found by an agreement search and recorded in the phase learning. Check `docs/adr/` on `main` and the open tracks' branches for the next free number, and write the ADR for reading other machines' copies and machine-qualified references, with the options FR-027 considered. Amend ADRs 0003 and 0009 (the reference forms and the routes). Add **Owning machine** and **Machine-qualified reference** to `GLOSSARY.md` (FR-025, AC-022). <!-- commit: 586a72e9fcfc35ac87942e5101bee786c9cda8c6 -->
  - Task dependencies: none
  - Commit group: browse-decisions
- [x] T4.2 Test first: in the `orcnotes` library, the one function that lists what this machine holds, its own database and each copy with machine ID, name, `as_of`, and stopped reason, opening copies read-only, never migrating, writing, or locking them; the core's reference parser and builder for `orcnotes://<machine>@<workspace>/…` and `orcnotes://<machine>@/instruction/<i>`, with ADR 0003's percent-encoding; one resolver with every case of FR-027, `REFERENCE_AMBIGUOUS`, and the notice for a name held here and by a copy; and the rule for when a reference is built qualified. Every entry and session read in the core carries its owner (FR-029). Every reference test from before passes unchanged (FR-026, FR-027, FR-029, AC-023, AC-025). <!-- commit: bf813751a26414982398e1f2207ac7ccd198cae9 -->
  - Task dependencies: none
  - Commit group: holders
- [x] T4.3 Test first: `--machine <name>` on every read command that names a workspace, with a test pinning the list; `WORKSPACE_ON_OTHER_MACHINE` for `--workspace` naming a name only a copy holds, with advice a test follows, and for every write naming another machine's workspace, writing nothing; the `From <machine>'s read-only copy, as of <time>.` line and the envelope's `held_on`; `orcnotes show` and `orcnotes link … --machine` through T4.2's resolver and builder; `workspace list --all-machines` and `instructions list --all-machines`; the owner in `entry` and `session` output. The end-to-end test: two data folders and the service in process, a reference built from the first's copy of the second opens in the second. Reading a copy leaves its bytes unchanged. Update the skill and amend ADR 0004 (FR-028, FR-029, FR-031, AC-023, AC-024, AC-025, AC-027). <!-- commit: 39c76885a9001894d9125e01cb87626264c8df21 -->
  - Task dependencies: T4.2
  - Commit group: cli-reads
- [x] T4.4 Test first: every read command of the app takes an optional `machine` and reads that copy through T4.2; `workspaces` returns every machine's workspaces keyed by owning machine and workspace global ID, using `workspace-locations`' machine-list function once it's on `main`; `waiting_on_you` includes other machines' entries; `resolve_reference` and `build_reference` follow FR-027; `other_machines` keeps only machine status, global friction policies, and stopped copies; the data-folder watcher also watches the copies' databases. ADR 0007's pinned names don't change; amend ADRs 0007 and 0008 and `desktop-app.md`'s command contract (FR-030, AC-026). <!-- commit: 3b592dcd24f37b7a35d175e8275b7bed33468f77 -->
  - Task dependencies: T4.2
  - Commit group: app-reads
- [x] T4.5 Merge `main` in, with `workspace-locations` on it. Test first: the `/m/<machine-id>/w/<workspace>/…` routes over the same view components; the Workspaces tab and sidebar listing every machine's workspaces on `workspace-locations`' card, labelled with machine, open sessions with harness, and activity, with its rows for another machine linking here; the read-only bar with machine, how current the copy is, and a stopped copy's reason, and no action on this machine in those views; Copy link, Open reference, deep links, and Markdown links through FR-027, with the toast for a name held here and elsewhere; Waiting on you labelled by machine; the Instructions screen showing other machines' global and harness instructions, labelled. Use the `svelte` MCP server and run `svelte-autofixer` on every changed component until it reports nothing. Take headless screenshots of every changed view over fixtures, in light and dark, at 360 and 1200 pixels, never of the machine's own screen, and put them in the pull request. Update `desktop-app.md`'s routes and screens (FR-030, AC-026). <!-- commit: 569a27e2ff07b8696e962fce37b5b6513e8e4ef3 -->
  - Task dependencies: T4.4
  - Commit group: app-views
- [x] T4.6 User Manual Verification <!-- commit: d4884de93051ba03c54c2e8b5069f0257b93ee2d -->

- Phase completion commit: `d4884de93051ba03c54c2e8b5069f0257b93ee2d`

## Phase 5: Global, harness, and machine instructions across the owner's machines

- Phase dependencies: P2

### Outcome

Global and harness instructions apply on every connected machine, and an instruction can be scoped to one machine, or to one harness on one machine. Each machine's instructions take numbers that end in its slot followed by 0, so no two machines' numbers clash; the upgrade moves the ones it must, with pointers. Another machine's instructions are kept here as rows this machine doesn't own, refreshed by the CLI from that machine's copy; pending state and acknowledgements stay per session. Manual verification: the owner runs AC-031 on both machines.

Phase 5 depends on phase 2, not phase 4, in the graph, as phase 4 does on phase 2: phase 4's product work is done, in pull requests stacked for 0.5.1, and only its manual check (T4.6) waits, for 0.5.1 on both machines, the release phase 5 ships in too. Phase 5's branch stacks on phase 4's last pull request.

This phase ships in 0.5.1 and takes schema 9. It starts once `workspace-rename`'s schema 8 and its migration of an older snapshot on arrival (its FR-016, built in its T1.5, PR #123) are on `main`; this phase's branch merges `main` in then, never rebasing. 0.5.1's release notes say to upgrade the service before the machines.

- [x] T5.1 Test first, on `main` with `workspace-rename`'s migration on arrival: add its step from schema 8 to 9, so a `workspace.snapshot` or `machine.snapshot` from schema 7 or 8 applies on a schema 9 machine, with a fixture snapshot from schema 8 committed beside rename's schema 7 one; a newer schema is still refused. Record in the learning which steps exist (FR-033, AC-030). <!-- commit: 5b00919e2abec97f65b7fc29b47b629ce8adda0d -->
  - Task dependencies: none
  - Commit group: snapshot-migration
- [x] T5.2 Test first: schema 9, backing up first: `instructions.layer` gains `machine`, and `instructions` gains its scope's machine and its owning machine; T5.1's step for it. The upgrade's renumbering of this machine's own global, harness, and machine instructions to numbers ending in its slot followed by 0, kept in `instruction_renumbers` with `INSTRUCTION_RENUMBERED` pointers, and the fresh `machine.snapshot` the next write records; connecting numbers by the same rule. `instructions.add` and `instructions.edit` at body version 2, with readers of version 1 kept. Amend ADRs 0003, 0015, and 0019 (FR-033, FR-035, AC-030). <!-- commit: 79cde3f2ee08410d43e9f0229bc5f20b48b34b96 -->
  - Task dependencies: T5.1
  - Commit group: instruction-schema
- [x] T5.3 Test first, with two data folders as two machines and two harnesses: `instructions add --layer global|harness|machine|workspace [--harness] [--machine]` with every FR-032 refusal; `instructions edit --machine` and `--any-machine`; other machines' instructions kept as rows this machine doesn't own, refreshed by the CLI from their copies only when a copy's cursor moved; each scope applying to exactly its sessions; pending state, acknowledgements, and `every:N` per session; notices for another machine's edit or removal of an instruction pending here; `INSTRUCTION_ON_OTHER_MACHINE`; a clashing number held back, with `sync status` saying to update that machine; the one-time upgrade notice; `orcnotes instructions` showing scope and owner in text and JSON. Update the skill and amend ADR 0005 (FR-032, FR-034, FR-035, FR-036, AC-029, AC-030). <!-- commit: afed3168 -->
  - Task dependencies: T5.2
  - Commit group: instruction-scopes
- [x] T5.4 Test first: the app's Instructions screen shows each instruction's scope and owning machine, read-only. Use the `svelte` MCP server and `svelte-autofixer`, with headless screenshots over fixtures in light and dark at 360 and 1200 pixels in the pull request (FR-036, AC-029). <!-- commit: 0f1b274e -->
  - Task dependencies: T5.3
  - Commit group: instruction-views
- [x] T5.5 User Manual Verification <!-- commit: d4884de93051ba03c54c2e8b5069f0257b93ee2d -->

- Phase completion commit: `d4884de93051ba03c54c2e8b5069f0257b93ee2d`

## Phase 6: Shared workspaces and two-way sync for session work

- Phase dependencies: P3, P5

### Outcome

A checkout joins another machine's workspace with `orcnotes workspace link`, which moves it from that machine's read-only copy into this machine's database (#193). Every machine applies a linked workspace's operations in the service's order: in its database where it links the workspace, otherwise in the owning machine's copy. Own writes apply at once and are rewound and applied again when the service orders another machine's operation before them. Holds travel as facts; history is rebuilt by replay. Session-work clashes become sync conflicts that agents settle with `sync settle --redo|--drop` on every machine. Sessions move only with `session resume --reason --harness`. The CLI catches up on its own, and a command's network steps share one 1.5-second budget (#202). Unlinked workspaces stay as in 0.6.0. A rewind that can't be made rebuilds the workspace from the service, and one that can't be rebuilt stops that workspace's sync where people see it. Manual verification, run headless by the agents: two temporary machines and a third that doesn't link, on a loopback service, do session work on one linked workspace, including a session move and a settled conflict; read the interleaving tests.

Phase 6 takes schemas 11 and 12, the next free numbers on `main` once `session-overview-harness`'s schema 10 reached it first ([PR #205](https://github.com/Hexsis-LLC/orc-notes/pull/205)); a schema that reaches `main` before phase 6 does renumbers it again. Every check uses temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`, never the owner's data or the deployed service.

- [x] T6.1 Load the `docs-governance` and `domain-modeling` skills. Add the register's six entries dated 2026-12-12, quoting the decisions as spec FR-037 does, with the measurements, and dated Changed notes on every decision FR-037 names and every other an agreement search finds, recorded in the phase learning. Check `docs/adr/` on `main` and the open branches for the next free numbers, and write the shared-workspace and two-way replay ADRs with their options; amend ADRs 0004, 0015, 0017, 0019, 0023, 0024, and 0025 where phase 6 changes them. Add **Linked workspace** and **Unconfirmed operation** to `GLOSSARY.md`, and follow **Owning machine**, **Read-only copy**, and **Sync conflict** (FR-037, AC-032). <!-- commit: 03b6c1a5 -->
  - Task dependencies: none
  - Commit group: shared-decisions
- [x] T6.2 Test first (#202): one network budget of 1.5 seconds per command, timed from its first network step, shared by the catch-up before it and the send after it, with reading the outbox and recording a failure inside it; a test against a listener that never answers pins the budget, and a headless release-build run of 10 writes, 30 seconds apart, records the added time (FR-038, AC-033, NFR-004). <!-- commit: 3fc398ce -->
  - Task dependencies: none
  - Commit group: network-budget
- [x] T6.3 Test first: the schema step (the machines that link each workspace, the log of operations applied in service order, the undo log, sync conflicts, and whether each version is final), backing up first, with the snapshot step from schema 9. `workspace link <workspace> [--machine] --reason` moving the workspace from the copy into this machine's database, the `workspace.link` operation, each FR-039 refusal with advice a test follows, its help, success text, and the skill (#193); `WORKSPACE_NOT_LINKED` in an unlinked checkout and `init`'s notice. Routing on every machine: a linked workspace's operations into the database of each machine that links it, and into its owning machine's copy elsewhere; the holdings and references listing it once under its owning machine. Three machines through the in-process service: owner, linked, and not linking (FR-039, FR-040, FR-043, AC-034, AC-035, AC-038). <!-- commit: 7e885cb9 -->
  - Task dependencies: none
  - Commit group: link
- [x] T6.4 Test first: replay into this machine's database in service order for linked workspaces, with own writes applied at once as unconfirmed operations, an undo log of each, and rewinding and applying them again when an earlier operation arrives, all in one transaction per catch-up with the cursor; holds as facts from `effects`; the checked-again and judged-once split per operation kind, a harness checked only to be well formed; already-so no-ops and moot operations. Record the undo log's choice in the two-way replay ADR, and measure an own write's added time (FR-019, NFR-004, NFR-005). <!-- commit: 570a696c -->
  - Task dependencies: T6.3
  - Commit group: replay
- [x] T6.5 Test first: history rebuilt by replay with `written_on` and `applied_at`; version numbers in service order with `final: false` until confirmed; `changes --since` and `log --since` by time received here (FR-019, AC-018). <!-- commit: 9765c454 -->
  - Task dependencies: T6.4
  - Commit group: history
- [x] T6.6 Test first: `sync_conflicts`, `SYNC_CONFLICT_PENDING`, `sync show`, and `sync settle <id> --redo|--drop --reason` recording `sync.settle`, with held-together operations; conflicts found the same, with the same `sc<N>`, on every machine and in copies, which record them rather than stop; each session-work clash (taken-over entries, links, log lines naming deleted entries, duplicate session names) settling on all three machines; the settle and sync commands running while a conflict holds the session, and ADR 0006's exemptions (FR-020, AC-017). <!-- commit: 8e6611a1 -->
  - Task dependencies: T6.4
  - Commit group: conflicts
- [x] T6.7 Test first ([#224](https://github.com/Hexsis-LLC/orc-notes/issues/224)): two machines recording friction on one key in a linked workspace, by `friction add` or by `checkpoint settle --friction-kind --friction-key [--friction-note]`, each before it has the other's, end with both occurrences on the one key and no sync conflict on either machine, whichever operation the service numbers first. A friction key's global ID is derived from its workspace's global ID and the key, so every machine that makes the key names it alike; replaying a write that made a key another machine made first uses the key here and passes over the global ID the write recorded for it. An operation from a build before this, and every other kind, replays as before, and a key recorded with another kind still conflicts. List in the pull request the other writes that make a row only when it's missing: a status merge's redirected transition, which phase 7's configuration operations replay with `expect` (T7.1). Amend ADR 0028 (FR-020, AC-017). <!-- commit: d85dfe3d5f1d951a1ae8cf432a4adeb2cfbc0900 -->
  - Task dependencies: T6.4, T6.6
  - Commit group: friction-race
- [x] T6.8 Test first ([#227](https://github.com/Hexsis-LLC/orc-notes/issues/227)): a replay that doesn't do what its operation recorded, making more rows than it recorded or fewer, changes nothing on the machine that replays it, whether it applies another machine's operation or applies an own operation again after a rewind, in this machine's database and in a copy: it's recorded as a sync conflict over a change that wasn't applied, and nothing it wrote is left in the undo log. A test shows a `log` replay that makes one row fewer than its operation recorded leaving no line on either machine and its conflict recorded, and `sync settle --redo`, once the replay can make the row, applying it exactly once on both. A replay that does what it recorded, and every refusal, already-so, and moot verdict, applies as before. Amend ADR 0028 (FR-020, AC-017). <!-- commit: 71ca78bcacef402108ed18ad05db5e5326bf3272 -->
  - Task dependencies: T6.4, T6.6, T6.7
  - Commit group: replay-divergence
- [x] T6.9 Test first: session moves with `session resume --reason --harness` on a machine that links the workspace, taking a harness accepted there, and the old machine's queued writes becoming conflicts; `WORKSPACE_ON_OTHER_MACHINE` for another machine's session in a workspace not linked here; `SESSION_ON_OTHER_MACHINE` for a write in another machine's session and for `session keep` or `close` on it; stale sessions on other machines scoped away from this machine's starts and resumes, and shown labelled; `--next-by subagent` requiring `--runs-on` once more than one machine is connected. Update the skill and amend ADRs 0004 and 0005 (FR-021, AC-018, AC-020). <!-- commit: d4f4d711d7eb185b6a4b1ee75dbd843d11b3fe00 -->
  - Task dependencies: T6.6
  - Commit group: sessions
- [x] T6.10 Test first: the CLI's catch-up before a command when no app holds `sync-live.lock`, inside T6.2's budget; a catch-up that runs out of budget keeping what it applied, the next command going on from there, and no 30-second skip once the service answered; a machine stopping at the first operation it can't read with `SYNC_UPDATE_REQUIRED`, an unknown kind or a body version newer than this build reads, in linked workspaces and in copies, and going on once updated, with the test [#228](https://github.com/Hexsis-LLC/orc-notes/pull/228) pins for an unreadable `entry.next` body moved to that stop once it is on `main`; each sync notice of FR-021 given once on a session's next write. Update the skill and amend ADR 0004 (FR-021, FR-050, AC-018, AC-020). <!-- commit: 41723021f1f4e22894d3fbf907187c5ada33b109 -->
  - Task dependencies: T6.2, T6.6
  - Commit group: catch-up
- [x] T6.11 Test first: a fresh connect to the same service under a new identity, by the machine that first shared a linked workspace as by one that links it, re-recording its links and sending no snapshot of a linked workspace, every other machine holding the workspace where it did and applying the new identity's writes there; a snapshot of a workspace linked here applying as nothing, logged; `SYNC_LINKED_UNSENT` while a write to a linked workspace waits unsent, naming them, with `--abandon-unsent`, a person's at a terminal and refused to an agent with `HUMAN_ONLY`. Update the skill and amend ADR 0004 (FR-022, FR-041, AC-036). <!-- commit: 8cca4fa186a116be69811ccc3f7b38e85abb7136 -->
  - Task dependencies: T6.3, T6.6
  - Commit group: fresh-connect
- [x] T6.12 Test first: on another service only the owning machine sharing a linked workspace as a snapshot, or the first linking machine in the old service's order when that service no longer listed the owning machine, the other linking machines refusing writes with `WORKSPACE_NOT_LINKED`, naming it, until it arrives, the first snapshot of a workspace the new service numbers making its machine the owning machine and a later one applying as nothing, logged, a waiting machine taking the first one numbered, and a reference qualified with the former owning machine resolving by the workspace's global ID, a machine that shared it refusing writes with `WORKSPACE_NOT_LINKED` until its catch-up reaches a snapshot of it and, when another machine's came first, taking that one at its place in the order, recording its link, with a write numbered between the two snapshots applying on top and its own snapshot then applying as nothing, and every replacement there backing up this machine's database first into `orcnotes.db.backup-replace-<time>`, never sent, and logging three counts, the workspace's rows with a global ID the snapshot lacks, fact rows included, the operations whose IDs its history rows (the rows FR-014 gives an operation's ID, `written_on`, and `applied_at`) carry that the snapshot's history rows don't, and the checkpoint items settled here that the snapshot holds unsettled, which come back pending and hold the session with `CHECKPOINT_PENDING` until it settles them again, with a `checkpoint run`, a status move, and a settle only the replaced workspace held among them. Update the skill and amend ADRs 0002 and 0004 (FR-022, FR-041, AC-036). <!-- commit: 1fe48ab857eae548393cc0a96790de4e8a81aa4d -->
  - Task dependencies: T6.11
  - Commit group: another-service
- [ ] T6.13 Test first: `workspace link` refused with `MACHINE_UPDATE_REQUIRED` while an owning or linking machine the service lists last reported a version before 0.7.0, naming each such machine and its version and advising to update it and run `orcnotes sync now`, a machine the service no longer lists not counted. Update the skill and amend ADR 0004 (FR-050).
  - Task dependencies: T6.3
  - Commit group: link-versions
- [ ] T6.14 Test first: the app shows a linked workspace in the main views as this machine's, labelled with the machines it's shared with, other machines' sessions and entries labelled, a version not final marked, and Settings › Sync listing conflicts and each workspace whose sync stopped, with its reason and `orcnotes sync rebuild`, read-only; ADR 0007's pinned lists change only as FR-042 says, and ADR 0007 is amended. Use the `svelte` MCP server and `svelte-autofixer` on every changed component; take headless screenshots over demo fixtures, in light and dark, at 360 and 1200 pixels, never of the machine's own screen, for the pull request (FR-042, AC-037).
  - Task dependencies: T6.6
  - Commit group: app-shared
- [ ] T6.15 Test first: recorded two-machine streams of session work on a linked workspace replayed in every interleaving end in identical databases on both machines, with a third machine's copy matching; no write already made is refused on replay because of a hold; recorded 0.6.0 streams still replay, and the service accepts and answers recorded 0.6.0 operations as before (NFR-005, NFR-011, AC-017, AC-038).
  - Task dependencies: T6.5, T6.9, T6.10
  - Commit group: interleavings
- [ ] T6.16 Test first: a rewind that can't be made rebuilding the workspace from the sync service, every operation of it the service numbered from its creation or snapshot, then this machine's unnumbered own operations from the outbox, committing as it goes and carrying on over commands within FR-038's budget, with writes to it refused with `SYNC_WORKSPACE_STOPPED` until it finishes and other workspaces syncing meanwhile; the pc's database ending as the mac's, local IDs aside; a rebuild that fails stopping the workspace's sync, and `sync rebuild <workspace> --reason`, which PR #210 adds to retry the workspace from where it stopped, widened to rebuild it from the service, with its help, the skill, and the two-way replay ADR (FR-019, AC-045).
  - Task dependencies: T6.4, T6.10
  - Commit group: rebuild
- [ ] T6.17 Test first ([#248](https://github.com/Hexsis-LLC/orc-notes/issues/248)): after a switch to another service, a session a resume moved onto this machine's identity on the old service stays this machine's on the new service: this machine writes in it, and every database the new service reaches, a linking machine's and a read-only copy's, holds the writes with no sync conflict over them, in a workspace this machine owns and in a linked one. "Treat disconnecting as a pause" stays whole: another service is still a fresh first connect, sharing every workspace with full snapshots, dropping or refusing the writes still unsent as FR-041 says, forgetting what it shared with every service, and counting the new identity from 1; only which identity the moved session's writes are judged by changes. Record the choice in ADR 0028, and update the skill and ADR 0004 if a command's output changes (FR-041, AC-036).
  - Task dependencies: T6.9, T6.12
  - Commit group: moved-session-switch
- [ ] T6.18 User Manual Verification

- Phase completion commit: pending

## Phase 7: Shared configuration, rename and delete everywhere, merging, and unlinking

- Phase dependencies: P6

### Outcome

Workflow, status, transition, `move-entries`, threshold, idle-after, workspace instruction, and workspace policy operations replay with `expect` on linked workspaces; the three clash walkthroughs and every row of the configuration table pass in both orders. A conflict over the owner's words needs fresh `--user-said` to settle and shows in Waiting on you; agents settle every other. Any machine that links a workspace renames it (agents) and deletes it (a person), and a delete erases it everywhere. Two workspaces for one repository merge explicitly, with the owner's words, a dry run, clashes refused with the flags that settle them, and a backup on every machine. A linked checkout unlinks into a fork, and its sessions go on there. Manual verification, run headless by the agents: AC-020's session of work, including a rename, a merge, an unlink, and a delete, and a 0.6.0 build stopping at the first new operation; read the walkthrough and merge tests.

- [ ] T7.1 Test first: workflow, status, transition, and `move-entries` operations with `expect` on a linked workspace; human notes carried by entry ID and rechecked on replay; `--redo` taking each command's own flags; `status set --position` last writer by service order (FR-023, AC-019).
  - Task dependencies: none
  - Commit group: workflow-ops
- [ ] T7.2 Test first: threshold, idle-after, workspace instruction, and workspace friction policy operations with `expect`; identical concurrent changes as no-ops; a threshold change applying from each session's next write after receipt; conflicts over the owner's words needing fresh `--user-said` for `--redo` and `--drop`, marked `needs_user_said`, and listed in `waiting_on_you`; replay applying another machine's edit or removal of a workspace instruction pending in a session here, which today refuses it with `INSTRUCTIONS_PENDING` as the writer's sync conflict ([#242](https://github.com/Hexsis-LLC/orc-notes/issues/242)), the acknowledgement becoming moot and the session's next write getting FR-021's notice, once (FR-021, FR-023, FR-044, AC-018, AC-019, AC-039).
  - Task dependencies: T7.1
  - Commit group: settings-ops
- [ ] T7.3 Test first: `workspace rename` from any machine that links the workspace, its former names on every holder; a person's delete from any linked machine erasing it from every database, the owning machine's included, and every copy, with the record of deletions; the service taking a rename or delete from any linking machine, learned from stored `workspace.link`, `workspace.merge`, and `workspace.unlink` envelopes, a link or merge adding its machine and an unlink dropping it, and refusing the others with `WORKSPACE_ON_OTHER_MACHINE`, with recorded 0.6.0 operations still accepted as before. Amend ADRs 0017, 0023, and 0024, and the skill (FR-045, AC-040, NFR-011).
  - Task dependencies: none
  - Commit group: shared-rename-delete
- [ ] T7.4 Test first: the merging ADR, with its options; phase 7's schema step (merges, forks, and moved short IDs), backing up first, with its snapshot step; `workspace merge <workspace> --machine --session --reason --user-said [--dry-run] [--rename-session|--rename-workflow|--rename-friction-key <old>=<new>]…` with the dry run, `WORKSPACE_MERGE_CLASH`, `MACHINE_UPDATE_REQUIRED` (FR-050), and each part of FR-047; the `workspace.merge` operation replayed on every machine in service order, each backing its database up first, and a plan that no longer fits becoming a conflict over the owner's words; `WORKSPACE_MERGED` pointers and the notices; the service listing and erasing the merging workspace with the surviving one. Add **Merge** to `GLOSSARY.md` and update the skill (FR-046, FR-047, FR-048, AC-041, AC-043).
  - Task dependencies: T7.2, T7.3
  - Commit group: merge
- [ ] T7.5 Test first: `workspace unlink --reason [--name]` making a fork with a new global ID and new row IDs from this machine's applied state, short IDs kept, the checkout moved to it, this machine's sessions continuing there; the `workspace.unlink` operation closing its sessions in the shared workspace as facts, dropping the link on every machine and the service, and the fork shared as a new workspace; `WORKSPACE_UNLINK_UNCONFIRMED` and `SYNC_CONFLICT_PENDING` before anything is written, and each other FR-051 refusal with advice a test follows; rename, delete in both orders, and merge as FR-051 says, the service marking the fork deleted when the delete is ordered first. Add **Fork** to `GLOSSARY.md`, amend the shared-workspace ADR, and update the skill (FR-051, AC-044).
  - Task dependencies: T7.3, T7.4
  - Commit group: unlink
- [ ] T7.6 Test first: the three walkthroughs and every configuration-table row, in both orders, with the plan's refusal texts; a merge and an unlink against each concurrent change they rely on, in both orders, on three machines. Update the skill, `docs/product/overview.md`, `docs/development/cli.md`, `docs/operations/sync-service.md` (upgrading the service before the machines for 0.7.0), and `docs/design/desktop-app.md` (FR-023, FR-050, AC-019, AC-041, AC-044).
  - Task dependencies: T7.5
  - Commit group: walkthroughs
- [ ] T7.7 Test first: the app's Waiting on you lists conflicts over the owner's words; Settings › Workspaces offers Delete… for a linked workspace; a merged workspace's former name opens the surviving one with a toast; after an unlink, the fork shows as this machine's and the shared workspace under its owning machine, read-only. Use the `svelte` MCP server and `svelte-autofixer`, with headless screenshots over demo fixtures in light and dark at 360 and 1200 pixels for the pull request (FR-044, FR-045, FR-049, FR-051, AC-042).
  - Task dependencies: T7.5
  - Commit group: app-config
- [ ] T7.8 User Manual Verification

- Phase completion commit: pending

## Phase 8: Track-level User Manual Verification

### Outcome

The agents verify the complete track against the approved specification and acceptance criteria, headless with test data, including AC-020: two temporary machines and a third that doesn't link, on 0.7.0 builds through a loopback service, doing real work on one linked workspace, and a 0.6.0 build beside them stopping at the first new operation until updated.

- [ ] T8.1 User Manual Verification

- Phase completion commit: pending

## Approval

Pending. The owner pre-approved the plan on 2026-11-30; the orchestrator approves this track under that pre-approval.

- Revision 23, 2026-12-16: spec revision 20 brings FR-041 and AC-036 up to the owner's "Settle first" of 2026-12-16 and the orchestrator's readings of it, as built in [PR #251](https://github.com/Hexsis-LLC/orc-notes/pull/251), adds [#248](https://github.com/Hexsis-LLC/orc-notes/issues/248)'s case, and adds two risks. T6.11 and T6.12 are complete, with their commits from execution 2026-12-15T13-11-32-700Z, which is superseded. Phase 6 gains T6.17, #248's fix, in a new commit group, `moved-session-switch`, depending on T6.9 and T6.12, after the pending tasks, so T6.13 to T6.16 keep their numbers; the manual verification becomes T6.18. T6.1 to T6.12 keep their text and commits. Approved by the orchestrator under the owner's standing rules.
- Revision 22, 2026-12-15: spec revision 19 says T6.10 gives FR-021's notice for another machine's edit or removal of a pending global, harness, or machine instruction, and phase 7 for a workspace instruction in a linked workspace ([#242](https://github.com/Hexsis-LLC/orc-notes/issues/242)). T7.2 gains replay applying such an edit or removal, the acknowledgement moot, with the notice. T6.9 and T6.10 are complete, with their commits from execution 2026-12-14T13-08-27-929Z, which is superseded. The graph is unchanged. Approved by the orchestrator under the owner's standing rules.
- Revision 21, 2026-12-14: T6.8 is complete, with its commit from execution 2026-12-14T11-09-37-505Z, which is superseded. T6.9 is split into five tasks, each its own commit group and pull request, with its text kept and divided among them: T6.9 sessions across machines (`sessions`), T6.10 the CLI's catch-up, `SYNC_UPDATE_REQUIRED`, now naming an unreadable body version as well as an unknown kind, and sync notices (`catch-up`), T6.11 a fresh connect to the same service (`fresh-connect`), T6.12 another service (`another-service`), and T6.13 `MACHINE_UPDATE_REQUIRED` for `workspace link` (`link-versions`); each updates the skill and amends the ADRs its part changes. The pending tasks after it become T6.14 to T6.16, with T6.15 depending on T6.5, T6.9 and T6.10 and T6.16 on T6.4 and T6.10, and the manual verification becomes T6.17. T6.1 to T6.8 keep their text and commits. Approved by the orchestrator under the owner's standing rules.
- Revision 20, 2026-12-14: spec revision 18 says a replay that doesn't do what its operation recorded changes nothing and is recorded as a sync conflict over a change that wasn't applied ([#227](https://github.com/Hexsis-LLC/orc-notes/issues/227)). T6.7 is complete, with its commit from execution 2026-12-14T00-06-17-690Z, which is superseded. Phase 6 gains T6.8, in a new commit group, `replay-divergence`, depending on T6.4, T6.6 and T6.7, ahead of the pending tasks, which become T6.9 to T6.12, with their dependencies renumbered to match; the manual verification becomes T6.13. T6.1 to T6.7 keep their text and commits. Approved by the orchestrator under the owner's standing rules.
- Revision 19, 2026-12-14: spec revision 17 says two machines recording friction on one key in a linked workspace produce no sync conflict ([#224](https://github.com/Hexsis-LLC/orc-notes/issues/224)). Phase 6 gains T6.7, in a new commit group, `friction-race`, depending on T6.4 and T6.6, ahead of the pending tasks, which become T6.8 to T6.11, with their dependencies renumbered to match; the manual verification becomes T6.12. T6.1 to T6.6 keep their text and commits. Approved by the orchestrator under the owner's standing rules.
- Revision 18, 2026-12-14: spec revision 16 records that phase 6's schemas are 11 and 12, since `session-overview-harness`'s schema 10 reached `main` first ([PR #205](https://github.com/Hexsis-LLC/orc-notes/pull/205)); the merge of `main` into the phase 6 branch renumbered its migrations, snapshot steps, tests, and docs to match. The graph is unchanged, and T6.1 to T6.6 keep their text and commits. Approved by the orchestrator under the owner's standing rules.
- Revision 17, 2026-12-13: spec revision 15 takes in the round-3 review of PR #215: in T6.7, the replacement's row count covers every row with a global ID, fact rows included; history rows are FR-014's; and a third count names the checkpoint items settled here that the snapshot holds unsettled, which come back pending, with a `checkpoint run` and a settle only the replaced workspace held in the test. None of it is built yet, so no PR's code changes. The graph is unchanged, and T6.1 to T6.6 keep their text and commits. Approved by the orchestrator under the owner's standing rules.
- Revision 16, 2026-12-13: spec revision 14 takes in the round-2 review of PR #215: in T6.7, a machine that shared a linked workspace on another service takes the first snapshot at its place in the order, so a write between the two snapshots applies on top, and the test has one; the replacement's backup is `orcnotes.db.backup-replace-<time>`, never sent, which ADR 0002 gains; and its log counts the operations the snapshot's history lacks as well as the rows by global ID, with a status move only the replaced workspace held in the test. None of it is built yet, so no PR's code changes. The graph is unchanged, and T6.1 to T6.6 keep their text and commits. Approved by the orchestrator under the owner's standing rules.
- Revision 15, 2026-12-13: spec revision 13 takes in the round-1 review of PR #215: in T6.7, a machine that shares a linked workspace on another service refuses writes to it until its catch-up reaches its own snapshot, and takes the first one numbered, recording its link, when another machine's came first; every snapshot that replaces a workspace there backs up first and logs how many of its rows here the snapshot lacks. None of it is built yet, so no PR's code changes. The graph is unchanged, and T6.1 to T6.6 keep their text and commits. Approved by the orchestrator under the owner's standing rules.
- Revision 14, 2026-12-13: spec revision 12 takes in the round-3 review of PR #206 (#213): in T6.7, on another service, the new service's order decides a linked workspace's owning machine, the first snapshot of it numbered winning and a later one applying as nothing, logged, a waiting machine taking the first one numbered, and a reference qualified with the former owning machine resolving by the workspace's global ID. None of it is built yet, so no PR's code changes. The graph is unchanged, and T6.1 to T6.6 keep their text and commits. Approved by the orchestrator under the owner's standing rules.
- Revision 13, 2026-12-13: spec revision 11 takes in the round-2 review of PR #206: T6.7's `MACHINE_UPDATE_REQUIRED` counts only the owning and linking machines the sync service lists, and on another service the first linking machine in the old service's order shares a linked workspace whose owning machine that service no longer listed, becoming its owning machine. Neither is built yet, so no PR's code changes. The graph is unchanged, and T6.1 to T6.6 keep their text and commits. Approved by the orchestrator under the owner's standing rules.
- Revision 12, 2026-12-12: spec revision 10 matches FR-019 and FR-039 to the round-1 review fixes of PRs #209, #210, and #212, and to the orchestrator's answer on a rewind that can't be made. T6.10 is new: rebuilding a workspace from the service when a rewind can't be made, and `sync rebuild`, after T6.4 and T6.7, since it replaces a workspace in this machine's database as T6.7's snapshots do; the manual verification becomes T6.11. T6.8 shows a workspace whose sync stopped. PR #210's review fixes, under T6.4's commit group, set aside and put back the rows a rewind would break, run the rewind with the arrival and the reapplying as one step, and stop a workspace's sync, with `SYNC_WORKSPACE_STOPPED` and `sync status`, when a rewind still can't be made, until T6.10 rebuilds it first; they add `sync rebuild <workspace> --reason`, which retries the workspace from where it stopped, so the refusal's advice runs, and T6.10 widens it into the rebuild. T6.1 to T6.6 keep their text and commits. Approved by the orchestrator under the owner's standing rules.
- Revision 11, 2026-12-12: spec revision 9 takes in the round-1 reviews of PRs #206 and #209 to #212. T6.7 gains FR-041 for the machine that first shared a linked workspace and the one snapshot owner on another service, the catch-up keeping what it applied, and `workspace link` refusing with `MACHINE_UPDATE_REQUIRED`; T7.3 counts links from links, merges, and unlinks; T7.4's merge refuses with `MACHINE_UPDATE_REQUIRED`. T6.1 to T6.6 carry their commits from the execution journal, and their text stays as completed: T6.4's "one transaction per catch-up" is now FR-019's transactions of at most 50 arrivals, which PR #210's review fixes build under T6.4's commit group, as PR #209's, #211's, and #212's fixes do under theirs. The graph is unchanged. Approved by the orchestrator under the owner's standing rules.
- Revision 10, 2026-12-12: spec revision 8 rewrites phases 6 and 7 under the owner's decisions of 2026-12-12. Phase 6 (T6.1 to T6.10) adds the decisions and ADRs, one network budget per command (#202), linking a checkout and routing a linked workspace's operations (#193), replay with rewinding, history, conflicts, sessions and fresh connects, the app, and the interleavings. Phase 7 (T7.1 to T7.8) adds rename and delete from any linked machine, conflicts over the owner's words, merging, and unlinking into a fork, beside the configuration operations. Phase 8 is the agents' headless track check. T3.10, T4.6, and T5.5, recorded headless on 2026-12-12 (PR #203), and phases 3, 4, and 5 carry `d4884de` from the execution journal. Phase 6's tasks are all new, under new commit groups, since none had started. Approved by the orchestrator under the owner's standing rules.
- Revision 2, 2026-11-30: spec revision 2 makes sign-in never lock, as the owner answered "No lock", with a secret of at least 64 characters, per-day counts of wrong tries, and a sign-in rate limit; the graph is unchanged. Approved by the orchestrator under the owner's standing rule 2.
- Revision 3, 2026-12-01: spec revision 3 compares the secret before the sign-in rate limit; the graph is unchanged. T1.5's completed text still names the lockouts it first built, which round 2 removed (`07cba87`): Cadre refuses to change a completed task's text, and spec revision 3 governs. Approved by the orchestrator under the owner's standing rule 2.
- Revision 4, 2026-12-02: plan revision 4 adds T3.1 to T3.3, PR #77's fix-round Mediums (#82, #83, #84), as phase 3's first tasks, and renumbers phase 3's other tasks after them; the specification is unchanged. Phase 1's and phase 2's completed tasks carry their commits from the execution journal. The owner chose "Merge now, fix first in phase 3"; the orchestrator approves the revision.
- Revision 9, 2026-12-07: spec revision 7 rewords FR-030 (the Other machines page's summary, and the Instructions screen from phase 5) and FR-033 (a machine instruction stored as `global` with its `scope_machine`), and adds to FR-034 and AC-029 what happens to the instructions kept from a machine the sync service no longer lists, which PR #142's round 1 fixes build under T5.3's commit group. The graph is unchanged. T5.1 to T5.4 carry their commits from the execution journal. Approved by the orchestrator under the owner's standing rules.
- Revision 8, 2026-12-04: phase 5 depends on P2 rather than P4, as phase 4 does on P2: phase 4's manual check waits for 0.5.1, which phase 5 ships in. The graph is otherwise unchanged. T4.4 and T4.5 carry their commits from the execution journal. Approved by the orchestrator under the owner's standing rules.
- Revision 7, 2026-12-04: spec revision 6 puts phase 5 in 0.5.1, as the owner said ("Everything in 0.5.1."), as schema 9 after `workspace-rename`'s schema 8 and its migration on arrival: phase 5's gate, T5.1 (the step from 8 to 9 on rename's migration), and T5.2 (schema 9) change, and the graph is unchanged. T4.1 to T4.3 carry their commits from the execution journal. Approved by the orchestrator under the owner's standing rules.
- Revision 6, 2026-12-04: spec revision 5 adds phases 4 and 5, from the owner's requests of 2026-12-04 (#115, #116). Phase 4 (T4.1 to T4.6) shows every machine's work read-only in the main views and the CLI, with machine-qualified references, and no schema change, for 0.5.1. Phase 5 (T5.1 to T5.5) applies global, harness, and machine instructions across machines, with a schema change, after a snapshot migration on arrival. The pending phases 4, 5, and 6 become 6, 7, and 8, with their tasks renumbered (T4.x to T6.x, T5.x to T7.x, T6.1 to T8.1) and their text unchanged except T6.1's note on phase 4's reads; phase 6 now also depends on P5. Phase 4 depends on P2, because phase 3's manual check waits for 0.5.1. No completed task changes; T3.1 to T3.9 carry their commits from the execution journal. Approved by the orchestrator under the owner's standing rules.
- Revision 5, 2026-12-03: spec revision 4 adds Sync now (FR-024, AC-021), which the owner asked for on 2026-12-03; plan revision 5 adds it as T3.9, after T3.5 and T3.6, in a new commit group (`sync-now`), and phase 3's manual verification moves to T3.10. T2.6 and phase 2's completion carry `b14956e`, as the execution journal records them. Approved by the orchestrator under the owner's standing rules.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
