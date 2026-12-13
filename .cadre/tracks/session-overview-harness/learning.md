# Incremental Learning: Session overview and registered harnesses

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":2,"planRevision":2,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"4800e090b4116ccb21e0422830a3fb237203c38ec528437347c90e99b952b9b9"},{"path":"patterns/core-invariant-guards.md","sha256":"1ed7607a0d9b093d6b28f9b8899a113d56acf9bb17548465ae78d7b61505468d"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 2
- Plan revision: 2

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | New and changed refusals: `HARNESS_REQUIRED`, `HARNESS_UNKNOWN`'s new advice, `HARNESS_EXISTS`, and every message that names `orcnotes session resume`. | Each advice is an exact backticked command an agent can run as written: `orcnotes session resume <name> --harness <recorded>` and `orcnotes harness add <id> --name <display name>`. A test extracts each advice and runs it in temporary folders, then checks it succeeds. No refusal blocks the command that clears it: `harness add` needs no session and no registered harness. List the new codes in `ErrorCode::ALL` where the skill test reads them. |
| `patterns/core-invariant-guards.md` | "A harness is built in or registered" is a core rule that session start, resume, instruction add and list, and the setup prompt can each break. | Put the check in the core, on every agent-run path. The registration check runs only when the command's `Context` isn't replaying (`Context::is_replaying()`); replay checks the ID's shape only, since the writing machine checked. Test that every refused command leaves nothing changed, with only the refusal log's row written. |

The scope-guards pattern doesn't apply: the track adds no rule over many rows or a derived property.
<!-- cadre:pattern-seed:end -->

## Phase 1: Decisions, the harness registry, and resume requiring a harness

### Inputs read

- The Pattern Seed above: `patterns/actionable-refusals.md` and `patterns/core-invariant-guards.md`, at the hashes in its memory block.
- Code read before building: `crates/orcnotes-core/src/{types,session,instruction,machine,schema,setup_prompt,error}.rs`, `sync/{scope,operation,snapshot,delete}.rs`; `crates/orcnotes/src/{cli,context,contract,kept}.rs`, `operations/map.rs`, `commands/{machine,session,instructions}.rs`; and the CLI's `tests/support`.

### Task observations

- **T1.1** (`74304796`): the register entry quoting both owner messages, decisions 1 to 8, Changed notes on "Make every write explicit" and "Give each session harness-aware instructions", Harness and Registered harness in the glossary, ADR 0026, and ADR 0004's note. **Schema 10 was free on `main`** at `d4884de9` and still is at `c1178a60` (no `MIGRATION_10` there), so FR-011 takes 10.
- **T1.2** (`3683d1cf`, finished in `421504c3`): schema 10's `harnesses` table, the core `harness` module, `HARNESS_REQUIRED` and `HARNESS_EXISTS`, and every caller moved to `harness::check`. 40 core harness tests and 6 schema 10 tests. The module was written before its tests in this group. `421504c3` added the setup prompt's custom harness step (FR-009), left out of `3683d1cf`, test first, and removed `types::HARNESSES` and `validate_harness`.
- **T1.3** (`b5d14b12`): `harness add` and `harness list`, the `harness.add` operation and its mapping both ways, contract pins for the commands, codes, and shapes, and the skill text, brought forward from T4.1 because the skill-text tests need every top-level command and new code named.
- **T1.4** (`b5d14b12`, `129a4c2d`): `HARNESS_REQUIRED` raised in the core except on replay; `--harness` in every advice that resumes (the context check's text, `SESSION_EXISTS`, the setup prompt, the README, and the 0.3.0 upgrade steps); `--harness claude-code` added to 43 CLI test resumes across 20 files and to 9 core ones across 6 files. T1.3 and T1.4 shared one commit, and Cadre needs a distinct one per group, so `129a4c2d`, the README and docs part of FR-004, is T1.4's.
- **T1.5** (`0a5b5dbf`): replay into copies, keeping in `kept.rs`'s loop on the copy's cursor, the machine share carrying `harnesses`, schema 9 to 10 steps for both snapshots, and 10 two-machine tests on the in-process service, plus core share and keeping tests.
- **T1.6:** run headless with temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR` over a scratch repository `acme-shop`: the unknown harness refusal, its advice registering it, the repeat and `HARNESS_EXISTS`, `harness list`, a session in the registered harness, `HARNESS_REQUIRED` with its exact command, and a resume that printed the harness change. A real sync service was not checked, by rule.

### Decisions and corrections

- **Harness IDs allow 64 characters** (FR-005, ADR 0026) through `harness::validate_id`; `types::validate_slug` keeps 63 for workspace names.
- **`HARNESS_REQUIRED` lives in the core's `session::resume`,** keyed on `scope::replaying()`, rather than in the CLI handler, so every path is strict and replay of an old `session.resume` keeps the harness. The clap field stays `Option<String>`.
- **A repeat `harness add` is a `NO_CHANGE` marked as a repeat,** so its transaction rolls back and records no operation, and the CLI answers `{harness, added: false}`.
- **`harness.add` isn't scrubbable:** it takes no session, as `machine add` takes none.
- **A machine with its own registrations sends its machine share even with no instructions or policies,** and the share's confirmation doesn't list them, so `MachineShare`'s pinned shape and the desktop app's types stay as they are (ADR 0026).
- **The setup prompt registers a custom harness right after the skill step,** not first as FR-009 words it: `harness add` is a write, which the skill gate holds until the skill is installed and acknowledged. Without a display name a custom harness is refused with `HARNESS_UNKNOWN`.
- **Operation arguments are flattened into the envelope's `body`,** so a test that edits a stored operation targets `$.body.harness`, not `$.body.args.harness`.
- **The context check's text names the acting session's harness** from the `session_check` closure, so `SessionCheck`'s pinned JSON is unchanged.

### Reusable pattern candidates

- **Editing a stored envelope on the in-process sync service** (`json_set`/`json_remove` on `operations.envelope`) stands in for an older build's operation, or for a writer's state this machine never receives, without hand-building an envelope.

### Phase completion

- Commit: `421504c3`
- Human verification: run headless by the agent (T1.6); a real sync service not checked.

## Phase 2: The Overview's prototype

### Inputs read

- `docs/design/prototypes/quiet-neutral/` and its notes; the `impeccable` skill; `WorkspaceHeader.svelte`'s tab row and its 680 px and 500 px container breakpoints; the dev fixtures.

### Task observations

- T2.1 (commit 86a87c53): the prototype drops the Overview into the real app shell over the dev fixtures, headless, with every fixture name swapped for neutral demo data, so it shows the real header, sidebar and tokens. Recorded under `docs/design/prototypes/session-overview/`.
- With seven tabs the row needs about 775 px with icons and 573 px without, past the header's 680 px and 500 px breakpoints; a width sweep from 320 px to 1400 px catches what nine screenshots miss.

### Decisions and corrections

- Round 1 put Overview last; the owner asked for it first (Glass Page comment, 2026-12-12). Round 2, Pane v3, approved on 2026-12-13 with the groups in its order: Harness and Basics, Its work and Context check, then Instructions.
- With a session chosen, the tab row drops its icons below an 800 px bar and folds into the View menu below 600 px (orchestrator-approved build fix).

### Reusable pattern candidates

- Prototype a new view inside the real app shell over scrubbed dev fixtures, and sweep widths for overflow rather than trusting a few screenshots.

### Phase completion

- Commit: 86a87c53
- Human verification: the owner approved Pane v3 on 2026-12-13, relayed by the orchestrator

## Phase 3: The app

### Inputs read

- The approved Pane v3 and `docs/design/prototypes/session-overview/`; `commands.rs`, `ipc.rs` and every place a new read command is pinned (`build.rs`, `capabilities/default.json`, `tests/boundary.rs`, `tests/support/mod.rs`, `tests/renamed.rs`, `examples/bench_reads.rs`, the front end's `commandNames` and `views.svelte.test.ts`); `live.svelte.ts`, `events.ts`, `WorkspaceHeader.svelte`, `SessionsMenu.svelte`, the Add a project page; `tests/layout/`; docs/development/writing-tests.md.

### Task observations

- T3.1 (72986cda): `session_overview` and `harnesses` in the Tauri crate. A copy holds `sessions` (with write_count and context_active_secs), `session_events` and `pending_instructions` through snapshot and replay, so a copy's Overview reads moves, the check and pending marks from the copy; its global, harness and machine instructions come from this machine's store, filtered to the copy's machine, and its workspace instructions from the copy. The check reads as Unknown ("Known only on <machine>") only when the copy holds no counted event. Bench: 0.2 ms and 0.0 ms.
- T3.2 (ecd6afcf): the Overview route, its `/m/` form, the tab first in the header row and View menu, the page built to v3.
- T3.3 (18b0a9d3): one `SessionLink` component links every session name to its Overview; a session map gained a header with "Open overview", since it had none; map lane names now open the Overview rather than the session map.
- T3.4 (65c372c8): `harnessName` reads the root layout's live `harnesses` read, which also re-reads on sync-changed; Add a project's Other harness passes `harness_name` to the core.
- T3.5 (658ec4f0): the Overview joins the every-view checks and gets its own layout spec, light and dark. Rendering it next to v3 caught three slips the tests had missed: a lost space in "Open · active", the missing "This machine" note, and the Moves label taking the instruction groups' `h4` rule.
- T3.6 (aaeb10a2): a headless click-through of every path to the Overview found the dev fixtures' copied card naming a session the fixtures couldn't read.

### Decisions and corrections

- Overview is the first tab whenever a session is chosen (owner, Pane v3), which went past FR-016's "Overview and Log side by side"; revision 2 brings FR-016 and the register's decision 2 into line.
- Started's exact time uses the app's `exactTime`, as tooltips do, not v3's shorter form.
- Settings' skill rows keep calling `harnessName`; the built-in names are the same from the list.

### Reusable pattern candidates

- Compare a headless render of the built view with the approved prototype's screenshot at the same width: it catches spacing and copy slips that unit and layout tests pass.
- Module-level Svelte state that a root layout feeds should read the live query directly, not be copied in an `$effect`; `svelte-autofixer` flags the copy.
- Give `followX()` helpers that need `onMount` a one-line test component, so the test exercises the real lifecycle.

### Phase completion

- Commit: aaeb10a2
- Human verification: run headless by the agent (16 checks), per the owner's rule that agents run every check

## Phase 4: The skill, the docs, and the pull request

### Inputs read

- Phase 1 and phase 3 learning; `skills/orcnotes/SKILL.md`; `docs/product/overview.md`, `docs/development/cli.md`, `docs/design/desktop-app.md`, the README; the register entry as revision 2 left it; PR #205's description.

### Task observations

- T4.1 (c0af53ba): the skill and the README's first steps already said what FR-031 asks, from phase 1 (b5d14b12), which changed them with the CLI as `cli.md` requires. The skill's version is the CLI's and its marker hash follows the text, so it needs no bump of its own. What remained was the app: `desktop-app.md`'s route, the two commands, `setup_prompt`'s `harness_name`, and a section on the Overview; `overview.md`'s Overview tab and display names; and `cli.md`'s 0.2.0 upgrade step, which still resumed without `--harness`.
- T4.2 (b7b07c23, CI green): PR #205 already carried the track, so its description was rewritten for the whole track rather than a new pull request opened. GitHub runs no `pull_request` check on a pull request that conflicts with `main`: before phase 4, `main` was merged in (c3c92ae9), with the command lists at 43 (`main`'s three close commands and this track's two) and the register keeping `main`'s two new entries before this track's.
- T4.3, headless with temporary `HOME`, `ORCNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR`: the skill the built CLI installs names `--harness` on every resume, after compaction too, `harness add`, and both new codes; `harness add`, `session start` in a registered harness, a resume refused without `--harness` with the exact command, and a resume with it all behave as the skill says.

### Decisions and corrections

- Revision 2 (3aa1c095, approved by the orchestrator on digest e5438a49…): FR-016, the scope, decision 2 and the register say Overview comes first, before List, as the owner chose on 2026-12-13. The plan gained completed-task markers copied from the journal exactly as it recorded them, short SHAs included: Cadre refused full SHAs where the journal held short ones.

### Reusable pattern candidates

- When a revise must carry completed-task markers, copy each commit string exactly as the execution journal records it.
- A pull request that conflicts with `main` gets no `pull_request` CI run; merge `main` in before waiting on CI.

### Phase completion

- Commit: b7b07c23
- Human verification: run headless by the agent (T4.3)

## Phase 5: Track-level User Manual Verification

### Inputs read

- The spec's AC-001 to AC-013; phases 1, 3 and 4 learning; PR #205's three review rounds (round 1 at 0aa9b2b5, round 2 at 5795a445, round 3 at 0502397f) and issue #217.

### Task observations

- Review round 1 fixed three Medium findings in 5795a445 and eight Low findings in 4e828798:
  - `instructions list --harness --machine` checks the harness against this machine before reading the copy;
  - `harness add` refuses a name another harness has;
  - setup-prompt refusals name their field in `details.field`.
- Review round 2 fixed, in 0502397f, a replayed `harness add` refused for a name a later release builds in.
- Review round 3's Medium is issue #217, which the owner chose to merge with: a replayed `harness add` for an ID a later release builds in writes no row, so its copy stops. It must land before a release adds a built-in harness.
- T5.1 (798e7010), headless with temporary `HOME`, `ORCNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR`, covered:
  - the CLI flows of AC-001, AC-003 and AC-004 with the built binary;
  - the sync, upgrade and replay tests for AC-002, AC-005 and AC-006;
  - 21 headless Chromium checks over the dev fixtures for AC-007 to AC-011;
  - the layout suite (225) for AC-012;
  - `pnpm lint:docs` and link checks for AC-013.
- The run found the dev fixture's setup prompt lacking `details.field`, so dev mode marked no refused field. That was fixed in 798e7010.

### Decisions and corrections

- A replay checks only the shape of a harness ID and a display name, never whether it is known or taken: the writer checked. Only a later release can make the check disagree with what an earlier one accepted.
- In zsh, `echo "$json"` turns a JSON `\\` into `\`; pipe the CLI straight into `jq` instead.

### Reusable pattern candidates

- When the core changes a refusal's shape, change the dev fixtures' stand-in for it in the same change, so dev mode doesn't drift from the core.
- Every check a replay makes must hold for any later release's built-ins, or a copy can stop for good.

### Phase completion

- Commit: 798e7010
- Human verification: run headless by the agent (T5.1)
