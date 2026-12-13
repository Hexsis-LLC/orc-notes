# Plan: Session overview and registered harnesses

- Track: `session-overview-harness`
- Spec revision: 2
- Plan revision: 2
- Status: proposed

The track declares no Cadre dependency. Every phase runs in this checkout, on the branch `feat/session-overview-harness`, and the track reaches `main` in one pull request (T4.2), which the orchestrator merges. Phases 1 and 2 can run side by side; phase 3 waits for both, and for the orchestrator's go-ahead on the prototype.

Rules for every phase:

- Never run the CLI or the app against the owner's real data folder, `~/.claude`, or `~/.codex`, and never point anything at `https://orc.ex3.dev`. Every try-out and test uses temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`. Sync tests start the service in process with a temporary database. Never run `task app:dev` against real data, or `scripts/release/dry-run.sh`.
- Never open an app, window, or browser on the owner's desktop, and never take a screenshot of it. Screenshots come from headless browsers over test data with neutral names such as `acme-shop`.
- Every test is Given/When/Then with `gwt-tester`, following `docs/development/writing-tests.md`, and each asserts only what its name says. Write each test first and see it fail.
- Every Svelte change goes through the `svelte` MCP server's docs, and `svelte-autofixer` runs on each changed component until it reports nothing.
- Before each push, run the affected checks: the touched crates' tests (the desktop crate through `scripts/test-desktop.sh`), Vitest for touched components, the layout tests for touched views, svelte-check, ESLint, Prettier, `cargo clippy -D warnings`, `cargo fmt --check`, and `scripts/check-names.sh` after `git add`. CI runs `task check`; read its conclusion at the head before calling the pull request ready.
- Every User Manual Verification is the agents' to run, headless and with test data ([decision](../../../docs/product-decisions.md#let-agents-run-every-check-headless-never-the-owner)); a part no agent can reach is recorded as not checked.

## Phase 1: Decisions, the harness registry, and resume requiring a harness

- Phase dependencies: none

### Outcome

The register, glossary, and a new ADR record the owner's decisions and the orchestrator's, with the "Changed on" notes. Agents register harnesses with `orcnotes harness add`, list them with `harness list`, and every command that takes a harness accepts a registered one; an unregistered one is refused with advice that registers it. `session resume` requires `--harness`, and every advice that names a resume passes it. Registrations sync to the owner's other machines.

- [x] T1.1 Load `docs-governance` and `domain-modeling`. Add the register entry quoting both of the owner's messages of 2026-12-12 and recording decisions 1 to 8, and the "Changed on 2026-12-12" notes on "Make every write explicit" and "Give each session harness-aware instructions" (FR-029). Redefine **Harness** in `GLOSSARY.md`, adding **Registered harness** if it reads better on its own. Check `docs/adr/` for the next free number and write the ADR of FR-030, with the options considered, and list it in `docs/adr/README.md`; add `HARNESS_REQUIRED` and `HARNESS_EXISTS` to ADR 0004. Record in the learning which schema number is free on `main` (FR-011). <!-- commit: 7430479673aa4b455d8ce66c1c236f17d82c3247 -->
  - Task dependencies: none
  - Commit group: decisions
- [x] T1.2 Test first, in `orcnotes-core`: the schema step of FR-011 (the `harnesses` table with its global ID, the backup, and no rows added), with a migration test from schema 9; a `harness` module with `validate` (built in or registered, else `HARNESS_UNKNOWN` with the advice of FR-008), `validate_id` (shape only), `add` (FR-005, FR-006 with `HARNESS_EXISTS` and the no-op), `list` (FR-007), and `display_name`. Move every caller of `types::validate_harness` (session start and resume, instructions add and list, setup prompt) to the right one of the two, and the setup prompt's custom harness step (FR-009). Add the codes to `ErrorCode::ALL` where the skill test reads them (FR-005 to FR-009, FR-011, AC-006). <!-- commit: 3683d1cff6bd751ec467fb9580a06cf463a5b539 -->
  - Task dependencies: T1.1
  - Commit group: harness-core
- [x] T1.3 Test first, in `crates/orcnotes`: `orcnotes harness add <id> --name` and `orcnotes harness list`, classified as a write that takes no session and a read, through the skill gate, with their text and JSON; every harness flag accepting a registered ID and refusing another with `HARNESS_UNKNOWN`, with a test that runs its advice (`actionable-refusals`). Pin the commands, flags, JSON, and codes in the contract tests (FR-005 to FR-008, AC-003, AC-004). <!-- commit: b5d14b1236c0cd878343607eab9e0b1566ec059c -->
  - Task dependencies: T1.2
  - Commit group: harness-cli
- [x] T1.4 Test first: `session resume` without `--harness` refused with `HARNESS_REQUIRED` (FR-001), never on replay (FR-002), with a test that runs its advice; `harness_changed` unchanged (FR-003); and every message and advice that names `orcnotes session resume` passing `--harness <harness>` (FR-004). Update the many existing tests that resume without `--harness` so each still asserts only what its name says (AC-001). <!-- commit: 129a4c2d436f97f994646794a45743d0e0b2ab3c -->
  - Task dependencies: T1.2
  - Commit group: resume-harness
- [x] T1.5 Test first: the `harness.add` operation (FR-010) in `operation.rs`, `operation_of`, and `command_of`; replay's shape-only check for every operation that names a harness (FR-012); keeping other machines' registrations before validating, beside `kept.rs` (FR-013); the machine snapshot carrying the table, and a snapshot without it accepted (FR-014). Two machines on an in-process sync service: a registration on one accepted by the other's CLI, a session in it replayed into the other's copy, a later-connected machine receiving it by snapshot, and an older `session.resume` without a harness still replaying (FR-002, FR-010 to FR-015, AC-002, AC-005). <!-- commit: 0a5b5dbfddb910e86f0d84a2074e3ab7f3c36687 -->
  - Task dependencies: T1.3, T1.4
  - Commit group: harness-sync
- [x] T1.6 User Manual Verification <!-- commit: 421504c3cd23846829c5d8c926a87a44d214c8e3 -->

- Phase completion commit: `421504c3cd23846829c5d8c926a87a44d214c8e3`

## Phase 2: The Overview's prototype

- Phase dependencies: none

### Outcome

A prototype of the session Overview in the quiet-neutral treatment, with neutral demo data, rendered headless and approved by the orchestrator before the page is built.

- [x] T2.1 Load `impeccable` and read `docs/design/prototypes/quiet-neutral/`. Build a static prototype of the Overview inside the workspace header with Overview and Log tabs, for a session that moved from Claude Code to T3 Code and uses a registered harness elsewhere, with all four groups, pending instructions, a due and a not-due context check, and another machine's read-only session. Render it with headless Chromium in light and dark, with macOS and Linux chrome, and at 375 px, into the scratchpad. Send the screenshots and what each shows to the orchestrator, and wait for the go-ahead; record the feedback in the learning. <!-- commit: 86a87c53 -->
  - Task dependencies: none
  - Commit group: prototype
- [x] T2.2 User Manual Verification <!-- commit: 86a87c53 -->

- Phase completion commit: `3680686e`

## Phase 3: The app

- Phase dependencies: P1, P2

### Outcome

The session's Overview tab, reached from the Sessions menu and session names, for this machine's and other machines' sessions; registered harnesses shown by their display names; and Add a project's Other harness.

- [x] T3.1 Test first, in the Tauri crate: `session_overview` (FR-017 to FR-022, with FR-020's instructions for another machine and FR-021's "Known only on" where a copy lacks what it needs; record in the learning what a copy holds) and `harnesses` (FR-026), in `commands.rs` and `ipc.rs`, the pinned command list, `capabilities/`, and `task bench` (NFR-001, NFR-002). <!-- commit: 72986cda -->
  - Task dependencies: none
  - Commit group: app-commands
- [x] T3.2 Test first: the typed client and the fixture backend for both commands; the route `/w/[workspace]/session/[session]/overview` and its `/m/` form; the Overview and Log tabs, the View menu, the breadcrumb, and `tabFor`; the page, built to the approved prototype, with Copy link, scroll restore, and live reload (FR-016, FR-018 to FR-025, AC-007, AC-008, NFR-003, NFR-004). <!-- commit: ecd6afcf -->
  - Task dependencies: T3.1
  - Commit group: overview-page
- [x] T3.3 Test first: the Sessions menu's Overview, and the session-name links of FR-023, with no link inside another and the workspace card's link above its card layer (FR-023, AC-009). <!-- commit: 18b0a9d3 -->
  - Task dependencies: T3.2
  - Commit group: session-links
- [x] T3.4 Test first: the harness list in the front end, read once and on `data-changed`, `refresh`, and `sync-changed`, and `harnessName` from it everywhere FR-027 lists, workspace cards included; Add a project's Other harness with its ID and name fields and inline refusal (FR-026 to FR-028, AC-010, AC-011). <!-- commit: 65c372c8 -->
  - Task dependencies: T3.1
  - Commit group: harness-names
- [x] T3.5 Add the Overview to `src/lib/testing/views.ts` and the layout tests at every width, light and dark; render the final headless screenshots of AC-012 into the scratchpad for the pull request (NFR-003, AC-012). <!-- commit: 658ec4f0 -->
  - Task dependencies: T3.2, T3.3, T3.4
  - Commit group: overview-layout
- [x] T3.6 User Manual Verification <!-- commit: aaeb10a255750596afc4ade9c3f963a00e33ce75 -->

- Phase completion commit: `aaeb10a2`

## Phase 4: The skill, the docs, and the pull request

- Phase dependencies: P1, P3

### Outcome

The skill and the docs tell agents to pass `--harness` on every resume and to register their harness, and one pull request carries the track to `main` with CI green at its head.

- [x] T4.1 Update `skills/orcnotes/` (resume with `--harness`, registering a harness, the new codes, the skill version) and its tests; `docs/product/overview.md`, `docs/development/cli.md`, `docs/design/desktop-app.md` (the route, the two commands, the Overview, the session links, display names), and the README's first steps. Run `task fmt` on the docs (FR-031, AC-013). <!-- commit: c0af53ba -->
  - Task dependencies: none
  - Commit group: skill-docs
- [x] T4.2 Run the affected checks, push, and open one pull request to `main` with the screenshots and what was and wasn't checked. Read CI's `task check` conclusion at the head and fix until it is green. <!-- commit: b7b07c23dd9a8bf027ec76385abe8261bd2a4db5 -->
  - Task dependencies: T4.1
  - Commit group: pull-request
- [x] T4.3 User Manual Verification <!-- commit: b7b07c23dd9a8bf027ec76385abe8261bd2a4db5 -->

- Phase completion commit: `b7b07c23dd9a8bf027ec76385abe8261bd2a4db5`

## Phase 5: Track-level User Manual Verification

### Outcome

The agents verify the complete track against the approved specification and acceptance criteria, headless and with test data.

- [x] T5.1 User Manual Verification <!-- commit: 798e70102f04df9fbe81f86a4b7cbcf9418b6eee -->

- Phase completion commit: `798e70102f04df9fbe81f86a4b7cbcf9418b6eee`

## Approval

Pending: the orchestrator approves on the owner's behalf under the owner's standing rules.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
