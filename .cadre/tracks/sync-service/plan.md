# Plan: Sync the owner's machines through a self-hosted service

- Track: `sync-service`
- Spec revision: 4
- Plan revision: 5
- Status: proposed

The phases run in order, each on the last:

1. Phase 1 records the owner's decisions and the ADRs, then builds the sync service, its web UI, per-machine tokens, and its Docker deployment. It adds no client code. One pull request.
2. Phase 2 connects the CLI and the app to the service, then adds identity, the schema 6 data model, and the operation catalogue. No work moves.
3. Phase 3 sends operations and shows other machines' work live and read-only. Its manual gate holds the measurements the plan asks for before two-way sync.
4. Phase 4 is the plan's phase 4a: two-way sync for session work.
5. Phase 5 is the plan's phase 4b: shared workspace configuration.
6. Phase 6 is the owner's track-level check.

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

- [ ] T3.1 Test first, from PR #77's fix round ([#82](https://github.com/Hexsis-LLC/orc-notes/issues/82)): a workspace created after connecting, or while paused, gets no instruction floor, so another machine can take an old global number there and on this machine the number points at the global instruction. Either count a global renumber record in a workspace only when the workspace existed when it renumbered (`created_at <= renumbered_at`), or give a new workspace the floor and carry it in `workspace.create`; test the issue's case, and correct ADR 0003's note and `ensure_current`'s comment (FR-014, AC-014).
  - Task dependencies: none
  - Commit group: instruction-floor
- [ ] T3.2 Test first, from PR #77's fix round ([#83](https://github.com/Hexsis-LLC/orc-notes/issues/83)): under decision 12, as the orchestrator ruled, disconnecting a removed connection means leaving, not a pause: `sync disconnect` of a connection with `removed_at` keeps no paused connection, so the machine records nothing and numbers as an unconnected one, and re-adding it is a fresh first connect, with a full snapshot and a new identity, forgetting the old identity's `shared:` and `machine_seq:` keys and unsent operations. `Backlog::Adopt` goes. Amend the "Treat disconnecting as a pause" decision with the ruling, and record the case in the learning (FR-012, FR-015, AC-012).
  - Task dependencies: none
  - Commit group: removed-leaves
- [ ] T3.3 Test first, from PR #77's fix round ([#84](https://github.com/Hexsis-LLC/orc-notes/issues/84)): connecting to another service also forgets the shares with every other service, deleting the `shared:` and `machine_seq:` keys of every identity but the new connection's, so a return to S1 after S2 is a fresh first connect with no sequence gap; handle or refuse S1's other machines' stale copy of a workspace, and record which; test S1, then S2, then S1 (FR-012, FR-015, AC-015).
  - Task dependencies: none
  - Commit group: service-return
- [ ] T3.4 Test first: the service's operations table and migration; `POST /v1/ops` with the core's envelope types, sequence-gap, unknown-kind, and size refusals, and repeats answered with the same `seq`; `GET /v1/ops?after=`; `POST /v1/cursor`; the stream relaying operations with `Last-Event-ID`; the web UI's workspace counts and how far behind each machine is (FR-016, AC-015).
  - Task dependencies: T3.1, T3.2, T3.3
  - Commit group: service-ops
- [ ] T3.5 Test first: the CLI sends after its commit within 1.5 seconds, skips the network for 30 seconds after a failure, and says `Sync: sent.` or `Sync: queued, …` and the `sync` JSON field; amend ADR 0004 and the skill (FR-017, AC-016, NFR-004).
  - Task dependencies: T3.4
  - Commit group: cli-send
- [ ] T3.6 Test first: the app's sync worker sends the outbox, receives operations, applies them into a read-only copy per machine with the cursor in the same transaction, and holds `sync-live.lock`; clock skew over 60 seconds warns in `sync status`, the app, and the web UI (FR-017, FR-018).
  - Task dependencies: T3.4
  - Commit group: app-sync
- [ ] T3.7 Test first: the app shows other machines' sessions, entries, and machine-level instructions and policies, labelled and read-only; run `svelte-autofixer` on every changed component (FR-018, AC-016).
  - Task dependencies: T3.6
  - Commit group: app-views
- [ ] T3.8 Test first: nothing on the machine-local list enters the outbox; a day of recorded operations catches up in seconds; amend ADR 0008 (FR-022, AC-015, NFR-004).
  - Task dependencies: T3.5, T3.6
  - Commit group: view-checks
- [ ] T3.9 Test first, against the service started in process: `orcnotes sync now` sends every queued operation and fetches and applies the other machines' new ones at once, ignoring the 30-second skip after a failed send, which a success ends and a failure starts again; it says how many it sent and received, in text and JSON, or why it couldn't, keeping what's queued; it refuses with `SYNC_NOT_CONNECTED`, `SYNC_SERVICE_UNREACHABLE`, and `SYNC_MACHINE_REMOVED`, each with advice a test follows; run beside the app's sync worker it applies nothing twice. Settings › Sync's Sync now button does the same through the same code with `sync_now`, added to ADR 0007's pinned lists, reconnects a stream that's waiting to, and shows the counts or the reason; run `svelte-autofixer` on every changed component. Update the skill and amend ADRs 0004 and 0007 (FR-024, AC-021).
  - Task dependencies: T3.5, T3.6
  - Commit group: sync-now
- [ ] T3.10 User Manual Verification

- Phase completion commit: pending

## Phase 4: Two-way sync for session work

- Phase dependencies: P3

### Outcome

Each machine replays every operation into its main database in service order, with rewind and replay, holds as facts, the checked-again and judged-once split, and history rebuilt by replay. Session-work clashes become sync conflicts that `sync settle --redo|--drop` ends on every machine. Sessions move only with `session resume --reason`. The CLI catches up on its own. Manual verification: two machines do session work on one workspace through the deployed service, including a session move and a settled conflict; read the interleaving tests.

- [ ] T4.1 Test first: replay into the main database in service order, rewinding to the last confirmed state and reapplying unconfirmed operations; `sync_log`, `sync_state`, and the cursor in the replay's transaction; holds as facts; the checked-again and judged-once split per operation kind; already-so no-ops and moot operations; phase 3's copies folded in (FR-019, FR-020).
  - Task dependencies: none
  - Commit group: replay
- [ ] T4.2 Test first: history rebuilt by replay with `written_on` and `applied_at`; version numbers in service order with `final: false`; `changes --since` and `log --since` by time received here (FR-019).
  - Task dependencies: T4.1
  - Commit group: history
- [ ] T4.3 Test first: `sync_conflicts`, `SYNC_CONFLICT_PENDING`, `sync show`, and `sync settle --redo|--drop` with held-together operations; each session-work clash (taken-over entries, links, log lines naming deleted entries, duplicate session names) produces its conflict and settles on both machines (FR-020, AC-017).
  - Task dependencies: T4.1
  - Commit group: conflicts
- [ ] T4.4 Test first: session moves with `session resume --reason`; `SESSION_ON_OTHER_MACHINE`; stale sessions scoped to this machine; `--next-by subagent` requiring `--runs-on`; the CLI's catch-up within 1.5 seconds with no app live; `SYNC_UPDATE_REQUIRED`; sync notices. Update the skill and amend ADRs 0004 and 0005 (FR-021, AC-018).
  - Task dependencies: T4.3
  - Commit group: sessions
- [ ] T4.5 Test first: recorded two-machine streams replayed in every interleaving end in identical databases on both machines, and no write already made is refused on replay because of a hold (NFR-005, AC-017).
  - Task dependencies: T4.2, T4.4
  - Commit group: interleavings
- [ ] T4.6 User Manual Verification

- Phase completion commit: pending

## Phase 5: Shared workspace configuration

- Phase dependencies: P4

### Outcome

Workflow, status, transition, `move-entries`, threshold, idle-after, workspace instruction, and workspace policy operations replay with `expect`; the three clash walkthroughs and every row of the configuration table pass in both orders. Manual verification: the owner reshapes a workflow on one machine while the other moves entries, and settles the conflict; read the walkthrough tests.

- [ ] T5.1 Test first: workflow, status, transition, and `move-entries` operations with `expect`; human notes carried by entry ID and rechecked on replay; `--redo` taking each command's own flags; `status set --position` last writer by service order (FR-023, AC-019).
  - Task dependencies: none
  - Commit group: workflow-ops
- [ ] T5.2 Test first: threshold, idle-after, workspace instruction, and workspace friction policy operations with `expect`; fresh `--user-said` on a threshold or policy redo; identical concurrent changes as no-ops; a threshold change applying from each session's next write after receipt (FR-023, AC-019).
  - Task dependencies: T5.1
  - Commit group: settings-ops
- [ ] T5.3 Test first: the three walkthroughs and every configuration-table row, in both orders, with the plan's refusal texts. Update the skill and the docs (FR-023, AC-019).
  - Task dependencies: T5.2
  - Commit group: walkthroughs
- [ ] T5.4 User Manual Verification

- Phase completion commit: pending

## Phase 6: Track-level User Manual Verification

### Outcome

The human verifies the complete track against the approved specification and acceptance criteria, including AC-020: two machines doing real work on one workspace through the deployed service.

- [ ] T6.1 User Manual Verification

- Phase completion commit: pending

## Approval

Pending. The owner pre-approved the plan on 2026-11-30; the orchestrator approves this track under that pre-approval.

- Revision 2, 2026-11-30: spec revision 2 makes sign-in never lock, as the owner answered "No lock", with a secret of at least 64 characters, per-day counts of wrong tries, and a sign-in rate limit; the graph is unchanged. Approved by the orchestrator under the owner's standing rule 2.
- Revision 3, 2026-12-01: spec revision 3 compares the secret before the sign-in rate limit; the graph is unchanged. T1.5's completed text still names the lockouts it first built, which round 2 removed (`07cba87`): Cadre refuses to change a completed task's text, and spec revision 3 governs. Approved by the orchestrator under the owner's standing rule 2.
- Revision 4, 2026-12-02: plan revision 4 adds T3.1 to T3.3, PR #77's fix-round Mediums (#82, #83, #84), as phase 3's first tasks, and renumbers phase 3's other tasks after them; the specification is unchanged. Phase 1's and phase 2's completed tasks carry their commits from the execution journal. The owner chose "Merge now, fix first in phase 3"; the orchestrator approves the revision.
- Revision 5, 2026-12-03: spec revision 4 adds Sync now (FR-024, AC-021), which the owner asked for on 2026-12-03; plan revision 5 adds it as T3.9, after T3.5 and T3.6, in a new commit group (`sync-now`), and phase 3's manual verification moves to T3.10. T2.6 and phase 2's completion carry `b14956e`, as the execution journal records them. Approved by the orchestrator under the owner's standing rules.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
