# Incremental Learning: Reduce agent friction at checkpoints and in everyday writes

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":2,"planRevision":2,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"4800e090b4116ccb21e0422830a3fb237203c38ec528437347c90e99b952b9b9"},{"path":"patterns/core-invariant-guards.md","sha256":"1ed7607a0d9b093d6b28f9b8899a113d56acf9bb17548465ae78d7b61505468d"},{"path":"patterns/scope-guards-to-the-change.md","sha256":"cc2c8f4eb6a50fcdf79bd9b59d140545563c8a26562f94bbf2d8e65820bb5db3"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 2
- Plan revision: 2

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | Most of the track is refusal advice: `ENTRY_DRIFTING` for `log add` (FR-008), `CONTEXT_CHECK`'s `--reload` (FR-009), `TRANSITION_NOT_ALLOWED`'s path and add command (FR-010), `HUMAN_STEP_NEEDS_HUMAN_STATUS` quoting the step (FR-011), `HUMAN_NOTE_REQUIRED`'s way to keep the note (FR-012), the friction item's new alternative (FR-005), and from phase 3 `ENTRY_DRIFTING`'s and the `drifting` item's `--still-current` (FR-021) and `HUMAN_NOTE_REQUIRED`'s `--human-note-unchanged` (FR-023). | Give exact backticked commands from where the agent stands, with `details` listing what's involved (`details.path`, `details.add_transition`). For each new piece of advice, a test extracts the commands and runs them in temporary folders, then checks the refused command, or the move, now succeeds. Never let a refusal block the command that clears it: the combined commands keep every exemption the commands they combine have. |
| `patterns/core-invariant-guards.md` | `log add --next-step` and `checkpoint settle --friction` are new paths into rules the core already guards: the next-step rules (human step, finished entry, acting session) and friction's kind, key, and pending checks. Phase 3's `--still-current` and `--human-note-unchanged` enter the next-step, drift, and human-note rules the same way. | Run those guards in the core inside the command's one transaction, through the same functions `entry next` and `friction add` use, never a copy of their checks in the CLI. Test that each refused combination changes nothing: no line, no occurrence, no settlement, no version, no write counted, only the refusal log's row. |
| `patterns/scope-guards-to-the-change.md` | FR-007's skips: a `log add` that gives its entry a new next step skips `ENTRY_DRIFTING`, `NEXT_STEP_REQUIRED`, and `ENTRIES_OVERDUE` for that entry only. Phase 3: a declared `log add` skips only `CHECKPOINT_PENDING` (FR-019), and `--still-current` skips `ENTRY_DRIFTING`, `ENTRIES_OVERDUE`, and `CHECKPOINT_PENDING` for its entry only (FR-021). | Pass the entry the command resolves to the existing skip path (`session_work::session_write`'s resolving subject, `next_step::is_current`), so a repeat of the current pair gets no skip and every other entry stays checked. Test the boundary both ways. |
<!-- cadre:pattern-seed:end -->

## Phase 1: Checkpoint load

### Inputs read

- The spec (revision 2) and plan (revision 2), `.cadre/workflow.md`, the pattern seed's patterns, and the 2026-12-14 register entry "Take the recommended options for agent friction".
- Code: `crates/orcnotes-core/src/{checkpoint,context_check,drift,friction,log,next_step,session_work}.rs`, `sync/operation.rs`, and `crates/orcnotes/src/{cli,contract,main}.rs`, `commands/{checkpoint,log,session}.rs`, `operations/map.rs`, with their tests (`checkpoint_text`, `context_check`, `retro_refusals`, `operations`, `replay`, `skill_text`, `contract`, `checkpoint_open`).
- Docs: `skills/orcnotes/SKILL.md`, `docs/development/cli.md`, `docs/product/overview.md`, ADR 0019, ADR 0022.

### Task observations

- T1.1 (d4451907): `remaining()` prints one line, using `checkpoint::pending_line` for the next item. The tests that read the old list now check only what their names say.
- T1.2 (f9e37097): `checkpoint::settle_recording` records each occurrence through `friction::add` and then settles, in one `session_write_with(skipping_checkpoint)` transaction. Clippy's `large_enum_variant` forced `Box<FrictionFlags>` in `CheckpointCommand::Settle`. These tests were written after the core code; the other tasks' tests were seen red first.
- T1.3 (eac362cc): `log::add_giving_next_step` leaves out the drift and missing-next-step checks for the one entry only when its step is new (`next_step::is_current`). A new step resolves `ENTRIES_OVERDUE` the same way `entry next` does: the existing resolving path lets the whole hold through, so the test checks parity with `entry next`, not that only that entry gets through.
- T1.4 (137fe99a): the `CONTEXT_CHECK` message is the full `session check` listing (`context_check::list_lines` and `answer_lines`, which `session check` shares). `main.rs` records the print through `context_check::record_refused_print` after the refusal log's row, so `--have-all` answers it next.
- T1.5 (24036f23): the replay workday writes a `log add --next-step` and a friction settle. So the full-stream replay and the two-machine catch-up cover both version 2 bodies, and the workday's plain line and settle cover version 1.
- T1.6 (796ba70c): the skill, `docs/development/cli.md`, `docs/product/overview.md`, ADR 0019 and ADR 0022 are updated; the ADR notes use the existing "> Amended on" form.
  - Agreement search over `docs/`, the skill and `.cadre/product.md` for the changed commands. Searched for: `CONTEXT_CHECK` "in one line", "Still pending in", "print first", "once you have recorded it with `friction add`", and `log add`/drift wording.
  - Fixed: the skill's error-table rows for `ENTRY_DRIFTING` and `CONTEXT_CHECK`, and its order-of-refusals lines.
  - Left as it is: history that a dated note supersedes, namely ADR 0022's body under its 2026-12-14 note and the 2026-12-02 register entry under the 2026-12-14 one.
- 6ca39de5: `checkpoint_open`'s friction-ways test now expects FR-005's one-command form.
- A full suite run showed spurious `operations` and `overdue` failures: a concurrent `cargo test` rebuilt the `orcnotes` binary in the middle of the run (`cargo_bin(...).unwrap()` panicked). Never run two cargo test runs at once.
- Review round 1 of #222 fixes:
  - M1: `log add --runs-on`, carried in `log.add` v2's `next_step.runs_on`. A true repeat keeps its machine and counts as a plain line. The drift advice names the entry's machine.
  - L1: the same-command advice is offered only for an entry in the acting session.
  - L2: the skill says the friction form meets checks 6 to 8 and 10 and skips only 9. Start step 10 answers a `CONTEXT_CHECK` refusal from what it printed.
  - L3: the exit-2 tests assert the "pair by order" message. New tests cover a refusal partway through the occurrences, a key of the wrong shape, and a line item left pending.
  - L4: contract pins for `details.instructions`, `log add`'s `next`, and the settle's `friction`.
- Review round 2 of #222 fixes (7db9e1eb):
  - The skill says a repeat of the step, owner and machine is held by drift, and that leaving out `--runs-on` clears the machine and counts as a new step, as `entry next` does. A test pins this.
  - The partway friction-settle tests assert "keeps its kind" and that the first occurrence's key isn't kept.
  - `setup_e1`'s doc comment is back on it.
- The bookkeeping commit b7e01a13 committed the execution journal and this learning, so the review could read the phase's progress. The plan's task checkboxes and commit markers wait until the execution finishes.
- T1.7's handoff was recorded with a placeholder sha256 of all zeros for `crates/orcnotes/src/commands/log.rs`. Its real sha256 at 7db9e1eb is `4db8c7de6877bcd6867d964bbf313db53166834038d8d5953615beb51b53c265`. The journal is Cadre's, so it was left as recorded.

### Decisions and corrections

- A kind's newest body version is written only when its new field is given (`Operation::set_body_version`), so older machines keep replaying every write that doesn't use it. ADR 0019's note records this.
- The context-check refusal's repeat prints the full list too, since it counts as the print. The hold's one-line repeat form doesn't apply to it.
- Review M1: a next step's machine is part of what "the same step" means. A command that gives a next step must take `--runs-on` wherever `entry next` does, or a repeat silently clears the machine.
- Review L1: advice that gives a command run in the acting session is offered only when that command can succeed there.
- Review L2: a settle that records friction is a session write, so the skill's holds must describe it the way they describe `friction add`, not the way they describe a plain settle.

### Reusable pattern candidates

- When a command gains a way to give a next step, give it the whole next-step flag set (`--next-step`, `--next-by`, `--runs-on`) and test a true repeat on an entry whose step runs on a machine.
- A test that a usage error exits 2 also asserts the rule's message, since clap gives exit 2 for any unknown flag.

### Phase completion

- Commit: 7db9e1eb915f0d01cdf1f08cef740f587544270d (PR #222; CI `task check` green at this head).
- Human verification: none needed. T1.8 ran headless by the agent, on temporary data, at 33cc9fe4 and repeated at 7db9e1eb, under the decision to let agents run every check headless.

## Phase 2: Paper cuts

### Inputs read

- The spec (revision 2) and plan (revision 2), and phase 1's learning above.
- Code: `crates/orcnotes-core/src/{entry,workflow,human_step,renamed}.rs`, `crates/orcnotes/src/{cli,contract}.rs`, `commands/entry.rs`, `commands/reference.rs`, `render.rs`, and the tests `human_step`, `human_note_guards` (CLI and core), `retro_refusals`, `contract`, `skill_text`, `filter_validation`, and `support/mod.rs` in both crates.
- Docs: `skills/orcnotes/SKILL.md`, `docs/development/cli.md`, `docs/product/overview.md`, and `scripts/bench-cli.sh`.

### Task observations

- T2.1 (afd7ebf2): `Workflow::shortest_path` is a breadth-first search over the transitions. `TRANSITION_NOT_ALLOWED` keeps its first sentence and adds either the path's commands, with each move's required flags (`--reason`, `--human-note-file`, the next-step pair), or, with no path, only the `workflow transition add` command. `details.path` is null when no path reaches the target.
- T2.2 (d57a02dc): `human_step::ensure_placed` shell-quotes the given step (`renamed::shell_quote`) in both of its `entry status` advices. Two existing tests split advice on whitespace and broke on the quoted step, so `support::shell_words` now splits it as a shell does, and `human_step` and `retro_refusals` use it.
- T2.3 (81131ee5): the keep-the-note advice is a sentence after the body-change refusal's existing one, in `entry::edit` only. The test runs the advice: it writes the text output of `entry human-note e1` to a file, as the shell redirect does, then runs the same edit with `--human-note-file`. The note round-trips unchanged.
- T2.4 (b579b859): `entry::list` builds its `WHERE` in `list_conditions`, which `entry::finished_matches` shares with a done-only scope. `TextSearch` gives one condition per place in `TEXT_PLACES` order: `LIKE` for the substring, and, for `#<n>`, `(' ' || column || ' ') GLOB '*[^0-9]<n>[^0-9]*'` for the whole number. `text_places` evaluates the five conditions as columns for the listed entries only, through `json_each`. The CLI tests were seen red first; the core `text_search` tests were written after the core code.
- T2.5: the skill's Entries, Next steps, Human notes and Workflows sections and the `HUMAN_NOTE_REQUIRED` row of its error table describe the changes, with tests in `skill_text`. `docs/product/overview.md` and `docs/development/cli.md` agree.
  - Agreement search over `docs/`, `GLOSSARY.md`, the skill, and the CLI's help text for the changed refusals and `--text`. Searched for: `--text`, "title or body", `TRANSITION_NOT_ALLOWED`, "allowed statuses", and `HUMAN_NOTE_REQUIRED`, `HUMAN_STEP_NEEDS_HUMAN_STATUS`.
  - Fixed: the `--text` help in `cli.rs` ("Only entries whose title or body contains this text"), the skill's `HUMAN_NOTE_REQUIRED` row, and the bench line in `cli.md`.
  - Left as it is: ADR 0004's example envelope with empty `details`, which illustrates the envelope, not this code's details.

### Decisions and corrections

- With exactly 1 finished match, the line reads "1 finished entry also matches; add --all to list it.", and with more, FR-016's "<n> finished entries also match; add --all to list them.". With none, there is no line, and the JSON gives `finished_matches: 0`.
- `finished_matches` is 0, not left out, when the filter already lists finished entries (`--deleted`, `--group`, or `--status`), since FR-016 has it present whenever `--text` is given without `--all`.
- FR-012 adds no details field: the advice is text only, so the refusal's details stay as the contract has them.

### Reusable pattern candidates

- When a refusal's advice gives a command with user text in it, a test that runs the advice must split it as a shell does (`support::shell_words`), never on whitespace.
- A list filter that searches related tables builds its conditions once and runs them both as the filter and, for the listed rows only, as columns that say where each row matched.

### Phase completion

- Commit: pending
- Human verification: pending

## Phase 3: The owner's answers of 2026-12-14

### Inputs read

Pending.

### Task observations

Pending.

### Decisions and corrections

Pending.

### Reusable pattern candidates

Pending.

### Phase completion

- Commit: pending
- Human verification: pending
