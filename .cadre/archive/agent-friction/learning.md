# Incremental Learning: Reduce agent friction at checkpoints and in everyday writes

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":4,"planRevision":5,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"4800e090b4116ccb21e0422830a3fb237203c38ec528437347c90e99b952b9b9"},{"path":"patterns/core-invariant-guards.md","sha256":"1ed7607a0d9b093d6b28f9b8899a113d56acf9bb17548465ae78d7b61505468d"},{"path":"patterns/scope-guards-to-the-change.md","sha256":"cc2c8f4eb6a50fcdf79bd9b59d140545563c8a26562f94bbf2d8e65820bb5db3"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 4
- Plan revision: 5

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
- T2.6: `scripts/bench-cli.sh` at b579b859: `entry list --text` 12.1 ms over 1,000 entries and 5,000 log lines; reads average 10.6 ms, writes 23.9 ms, the slowest a `log add` opening a checkpoint at 64.3 ms. `scripts/bench-desktop.sh` at c0091c30: every read under 7 ms, `entries (text filter)` 2.2 ms. The desktop app's `entries` command calls `entry::list`, so its text filter searches the same places and its JSON carries `matched_in` with a text filter; `scripts/test-desktop.sh` passes. PR #223 opened at 3f900eb2.
- T2.7, headless, at 3f900eb2's product code, on temporary `HOME`, `ORCNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR`:
  - `entry status e1 done` from `needs-human` was refused with the path `needs-human, doing, done`, the two `entry status` commands, and `orcnotes workflow transition add work --from needs-human --to done --session umv` (AC-007).
  - `entry next e2 --next-step "Ask the user's OK" --next-by human` on an entry in `doing` was refused, advising `--next-step 'Ask the user'\''s OK'` (AC-008).
  - `entry edit e1 --append` on `needs-human` was refused with the keep-the-note advice; `entry human-note e1 > kept.md`, then the same edit with `--human-note-file kept.md`, succeeded (version 3), and the note was byte-for-byte the note written before (AC-009).
  - AC-010's workspace: `--text '#212'` listed e1 with `matched in: body` and "1 finished entry also matches; add --all to list it."; `#213` listed e2 with `matched in: log`; `21` listed e1 and e2; `#21` listed e2 only. JSON gave `matched_in: ["body"]` and `finished_matches: 1`.

- Review round 1 of #223 fixes (141d4948), each test seen failing first (16 of them):
  - M1: the transition advice quotes the workflow, status and session names with `renamed::shell_word`, now in the core and shared with `log add`'s advice, for any name outside `[A-Za-z0-9._/-]`. Tests run both the path's commands and the add command with a status `in review`.
  - M2: the advised `workflow transition add` out of a done-group status takes `--requires-reason`, so following it can't reopen an entry without a reason. A test checks that the next move is refused with `REASON_REQUIRED`.
  - M3: `shortest_path` never steps into a done-group or needs-human status in the middle of a path; with no other path, the refusal gives only the add command. Tests cover `doing` to `todo` and a status reached only through `needs-human`.
  - M4: `entry::edit` keeps the stored note's bytes when the given note equals it after `trim_end`, so a note printed to a file and given back records no note change. Tests cover a note with no trailing line break and one with two.
  - L1: `move_requires_reason`'s doc comment is back on it.
  - L2: an advised command holding a backtick goes in a two-backtick code span (`human_step::code_span`).
  - L3: `entry list --overdue --text` prints `matched in:` and the finished line, and gives `finished_matches`.
  - L4: `transition_advice`'s `run_command` splits with `support::shell_words`.
  - L5: the human-note test asserts only that e3 isn't listed.
  - The skill says a path never passes through a finished or needs-human status, and that the advised transition out of a finished status takes `--requires-reason`.

- Review round 2 of #223 fixes, each test seen failing first:
  - M: `entry list --overdue --text` gives `finished_matches: 0` and no finished line, since no finished entry is ever overdue and `--overdue --all` lists none.
  - L1: `renamed::flag` gives a flag's value after `=` when it starts with `-`. `renamed::command` puts the positional arguments after `--`, with the flags first, when a name or text starts with `-`. Tests run the advised commands with a status `-x` and a log line `- Fourth.`, and check that a step starting with `-` still runs.
  - L2: `renamed::code_span` fences a command with one more backtick than its longest run of backticks, padding with a space when it starts or ends with one. The transition refusal's spans use it, and so do the human-step advice and the drift refusal's same-command `log add`. Tests use a status ``in`review`` and a log line holding a backtick.
  - The pre-existing bug on `main`: `human_step`'s `workflow transition add` advice quotes its names and takes `--requires-reason` out of a done-group status. A test checks the next move is refused with `REASON_REQUIRED`.
  - Also: every human-step advice and phase 1's `log add` same-command advice now build their commands with `flag` and `command`; the line text stays always quoted (`Arg::Text`), so phase 1's pinned `'Fourth.'` holds. `tests/advice_words.rs` covers the helpers.
  - Left as it is: a name holding a backtick in the refusal's prose, such as `'in`review'`, can still upset a Markdown renderer. Agents read the text as it is, and every command is in a span it can't end.

- Merge of `origin/main` at 259d3c97 (sync phase 6, #206) as 0c8d359c. The one conflict was the skill's Entries section: phase 2's `--text` sentences in the `entry list` bullet and main's sync wording in the history bullet, both kept. Phase 2 adds no operation, body version, table or schema, so nothing needs a route, a `LOCAL_TABLES` entry or schema 13. `linked_replay` gains a test of `entry edit` keeping a printed note on a linked workspace: the mac applies it with the note byte-for-byte as it was.
- Review round 3 of #223 fixes (c53faa47), each test seen failing first:
  - L1: the human-step advice that leaves the status to fill (after a workflow move or restore) puts its flags first and `-- <entry> <status>` when a listed status starts with `-` (`renamed::command_with`); the follow-up advice, which can't see the statuses, always does. Tests run both with a status `-human` and check the entry moved.
  - L2: the advised move gives `--reason <text>` where `move_requires_reason` says so. A test runs it on a reopen whose transition to `needs-human` requires a reason.
  - L3: three test names now say what they assert.
  - Left for #225: older advice on `main` that prints a name starting with `-` bare.

### Decisions and corrections

- Review round 2: an advised command must parse for every name `validate_name` allows. Use the `=` form for a value and `--` before positional arguments only when a name starts with `-`, so the usual advice keeps the form the skill teaches.
- Review M3 (the orchestrator's decision): a path that finishes the entry, or shows it as waiting on the person, on the way isn't a path to advise. With no other path, the refusal gives only the add command.
- Review M2: advice that adds a transition must keep the workflow's holds. A transition out of a finished status reopens, so it requires a reason, as the baseline's reopening transitions do.
- With exactly 1 finished match, the line reads "1 finished entry also matches; add --all to list it.", and with more, FR-016's "<n> finished entries also match; add --all to list them.". With none, there is no line, and the JSON gives `finished_matches: 0`.
- `finished_matches` is 0, not left out, when the filter already lists finished entries (`--deleted`, `--group`, or `--status`), since FR-016 has it present whenever `--text` is given without `--all`.
- FR-012 adds no details field: the advice is text only, so the refusal's details stay as the contract has them.

### Reusable pattern candidates

- When a refusal's advice gives a command with user text in it, a test that runs the advice must split it as a shell does (`support::shell_words`), never on whitespace.
- A list filter that searches related tables builds its conditions once and runs them both as the filter and, for the listed rows only, as columns that say where each row matched.

### Phase completion

- Commit: 9a000ec956f6e25d395f0029f52fb6a51fae561b (PR #223, with origin/main 259d3c97 merged in at 0c8d359c; CI `task check` green at this head).
- Human verification: none needed. T2.7 ran headless by the agent, on temporary data, at 3f900eb2's product code, under the decision to let agents run every check headless; the review rounds' fixes are covered by their tests at 9a000ec9.

## Phase 3: The owner's answers of 2026-12-14

### Inputs read

- The spec (revision 2) and plan (revision 2), `.cadre/workflow.md`, the pattern seed's patterns, and phases 1 and 2's learning above.
- `main` at bc614256 (#223's merge), with #206 merged as 259d3c97; and #228's branch (`feat/wake-triggers-deadlines`, 587f144d, open) for its schema step and body versions.

### Task observations

- T3.1 (gate): #206 merged on `main` as 259d3c97, and `feat/reduce-agent-friction-p3` starts from `main` at bc614256, which holds it. `main`'s schema is 12 (`SCHEMA_VERSION` is `MIGRATIONS.len()`); its body versions are `log.add` 2, `entry.next` 2, and `entry.edit` 1.
  - #228 (#140 phase 2, open) takes schema 13, and moves `entry.next`, `entry.touch`, and `entry.status` to body version 3 (`wake_on`, and `entry.next`'s `reason`), written only with them. It leaves `log.add` and `entry.edit` alone.
  - Taken here, by the orchestrator's decision `schema-step-number` (`thirteen-now-renumber`): schema 13, `log.add` 3 (`no_promise`), `entry.next` 3 (`still_current`), and `entry.edit` 2 (`human_note_unchanged`), each the next after `main`'s.
  - The plan to renumber: whichever of phase 3 and #228 lands second merges `main` in and moves to the next free numbers. If #228 lands first, this step becomes schema 14 (the migration, its `after()` hook, the `sync/snapshot.rs` step, the schema test, and ADR 0002's note), and `entry.next` with `still_current` becomes body version 4, whose reader reads #228's version 3 fields (`wake_on`, `reason`) and this phase's; a test then replays a #228 version 3 `entry.next` and a `still_current` one on one machine. `log.add` 3 and `entry.edit` 2 don't clash.
- T3.2 (3100fa91): `MIGRATION_13` adds the two columns, with no `after()` hook. `sync/snapshot.rs`'s `step_12_to_13` refuses a schema 12 snapshot that already carries either column, and `migrate_machine`'s step 12 is empty. The app's readable range is pinned at 3 to 13.
- T3.3 (a3121e16): `log::Line` replaces `add_giving_next_step`; `declares_its_promise()` is the one place that says a line goes through an open checkpoint. The checkpoint's `log_line` query leaves out `no_promise = 1`. A first test of "no item for a declared line" passed only because the setup's `log add`s failed: the setup now uses `env.write`, which requires success, and the test was seen red before the filter.
- T3.4 (43910379): `entry::confirm_next_step` sets `next_step_changed_at` and `next_step_log_mark` to the latest line, and writes a version `[next_step_confirmed]` with the note as its reason. `WriteOptions::confirming_next_step` gives it what a new next step skips for its entry. A confirmation with no counted line is a repeat. `changes` merges the window's versions per entry, so it carries the latest confirmation's note on `Change.confirmed`, text only.
  - clap's `requires` on a bool flag didn't refuse `--note` without `--still-current`; `--note` now conflicts with the change flags, which `entry next` requires otherwise.
  - The stale-item setup that edits before the line raises `entry_not_updated`, not `next_step_stale`: the line comes first.
- T3.5 (c7d3c5f2): `--human-note-unchanged` is refused before any change unless `--append` is the only body or note change and the status needs the human. `HUMAN_NOTE_REQUIRED` for an append-only edit gives that command first, built with the renamed.rs helpers.
  - T3.4 and T3.5 were first written in the same files. T3.5's edits were taken out to commit T3.4 on its own, then put back.
- T3.6 (2147288e): the linked replay of a kept note failed on both machines, which showed a T3.5 defect: `write_entry_version` returns the version's number, not its row, so the flag went to the row whose ID equalled it. The single-entry CLI tests passed only because both were 2. The fix and a two-entry test are in T3.6's commit.
- T3.7 (49dc1481): the entry's version list named a kept note only as `body`; it now adds `human note kept`. `next_step_confirmed` already read as words through `fieldName`'s fallback, and is named explicitly now. The version page shows only the snapshot.
- T3.8: the skill (Next steps, Drift, Human notes, Session log, Checkpoints, the order of refusals), `docs/development/cli.md`, `docs/product/overview.md`, and notes on ADRs 0002, 0004, 0006, 0007 and 0019. `GOES_THROUGH`, the checkpoint refusal's list of what goes through, now names `entry next --still-current`, with a test.
  - Agreement search over `docs/`, the skill, `.cadre/product.md`, `README.md` and `GLOSSARY.md` for the changed commands. Searched for: "stay held, even with", "without a follow-up", "created no follow-up", "Only a new next step", "until the same command changes its next step", "3 to 12", "schema 12", "must also rewrite its human note", and the `log_line` row.
  - Fixed beyond the plan's list: ADR 0007's readable range (3 to 13), ADR 0004's contract note for the three flags and two JSON fields, and ADR 0006's note that a declared `log add` and `entry next --still-current` skip the checkpoint. The skill's order of refusals no longer lists "a follow-up" as held.
  - Left as it is: the register's 2026-11-29 entries under their 2026-12-14 "Changed" lines, and ADR 0006's body under its new note.
- Renumber after #228 (revision 4): #228 merged on `main` first, as cffc5a37, with schema 13 and `entry.next` version 3. `main` was merged into the branch as 5f5f5895, which keeps main's schema 13 and puts this step after it as 14, since two steps can't share a number. Then:
  - 3f76d27d: schema 14, with `sync/snapshot.rs`'s `step_13_to_14` refusing a schema 13 snapshot that carries either column, an empty machine step 13, `schema_14.rs`, and the readable range pinned at 3 to 14.
  - e9079cce: `still_current` at `entry.next` version 4; a park is written at 3 and a plain next step at 2. `log.add` 3 and `entry.edit` 2 don't clash with #228, which leaves those kinds at 2 and 1. A linked replay writes #228's version 3 park on the pc and a version 4 confirmation on the mac, with a third machine holding the workspace in a copy, and all three end with the same entries. Main's test of a body raised past this build's version moved from 4 to 5. It checks this build's own version check, which refuses the body and lists it as ignored. A real version-3 reader, such as `main` at cffc5a37, doesn't get that far: `EntryNext` requires `next_step`, so it can't parse a version 4 confirmation, and it stops that workspace's sync with `SYNC_WORKSPACE_STOPPED`.
  - 1b9a0c1a: `--still-current` refuses #228's `--wake-on` and `--reason` (exit 2), which it otherwise ignored.
  - Numbers taken: schema 14, `log.add` 3, `entry.next` 4, `entry.edit` 2.
- Review round 2 of #233 (fe5a861e): one Low, the version 5 test's wording, which said a version-3 reader lists the body as ignored. 1a9cd4b8 rewrote the test's doc comment and the PR body; the learning's renumber note above is reworded with this bookkeeping.
- T3.9: `task bench` failed on `main` too: #228 made `entry next --revisit` require `--reason`, and `scripts/bench-cli.sh` parked entries without one ("parking e701 needs a reason"). dc8fba97 gives the parked entries a reason. Then, at dc8fba97: reads average 10.8 ms and writes 30.7 ms, the slowest a `log add` opening a checkpoint at 90.3 ms; `retro` 61.4 ms, `session check` 14.1 ms; every desktop read under 50 ms. At dc8fba97 the affected checks passed: `cargo test` of `orcnotes-core` and `orcnotes`, and the desktop crate through `scripts/test-desktop.sh` (280 test binaries, 6019 tests), with `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all --check` clean. CI's `task check` green at dc8fba97.
- T3.10, headless, at dc8fba97 on temporary `HOME`, `ORCNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR`, with the built `target/debug/orcnotes`:
  - AC-013: with c1 open, `log add --no-promise` and `log add --follow-up` succeeded and a plain `log add` was refused with `CHECKPOINT_PENDING`; `--no-promise --follow-up` was refused with `INVALID_INPUT` and wrote no line. Once c1 was settled, a plain line and `checkpoint run` gave c2 one `log_line` item, for the plain line only. `log --json` gave `no_promise: true` for the declared line and false for the others.
  - AC-014: e1, named by three lines, was drifting; an `entry edit` on it was refused with `ENTRY_DRIFTING`, whose advice ends with `entry next e1 --still-current --note <why>`. c2 raised a `drifting` item. `entry next e1 --still-current --note …` succeeded at version 2 (`changed: ["next_step_confirmed"]`, the note as its reason, `next step confirmed: <note>` in history), settled the item as `resolved`, and left the next step and owner as they were, not drifting. The same command straight after gave `changed: false`. Two more lines left it not drifting and a third made it drift again, at 3 lines since the confirmation. Without `--note`, and with `--next-step`, `--next-by`, `--revisit`, `--wake-on` or `--reason`, it exited 2.
  - The review's M1 case: two `entry edit`s and no line made e1's next step stale; `--still-current` gave `changed: true` and settled the `next_step_stale` item as `resolved`, and the repeat gave `changed: false`.
  - AC-015: on e1 in `needs-human`, a plain `--append` was refused with `HUMAN_NOTE_REQUIRED`, whose first command, run as given, succeeded at version 3 with `human_note_unchanged: true`, `body edited; human note kept` in history, and the note's hash the same before and after. `--human-note-unchanged` with `--body`, without `--append`, and on e2 in `doing` was refused with `INVALID_INPUT`, writing no version.
  - AC-016, by hand: a database written by `main`'s build at cffc5a37 (schema 13, neither column) opened with this build at schema 14 with both columns, left `orcnotes.db.backup-v13-…` at schema 13, and read every existing line and version as false; a `--no-promise` line then wrote `no_promise: true`. The snapshot step and the two-machine replay are checked by `schema_14`, `snapshot_migrate` and `read_only` (57 passed) and `linked_replay` (115 passed, on the in-process sync service), not by hand.
  - AC-012: the bench above; `contract` (40), `skill_text` (34), `no_promise` (27), `still_current` (41) and `human_note_unchanged` (24) passed.
  - Not checked: the desktop app's version views by eye (T3.7's tests cover them); a two-machine replay outside the tests.

### Decisions and corrections

- Decision `schema-step-number`: `thirteen-now-renumber` (see T3.1).
- A field's flag written only when given keeps every write without it at the kind's earlier body version, so a machine on an older release replays it; T3.6 checks the bodies written without the flags go out at 1, 2, and 1.
- A version's number is not its row: mark a version by `(entry_id, version)`.

### Reusable pattern candidates

- A test whose setup has only one row of a kind can pass when the code picks the wrong row: give such tests a second row before the one under test (T3.6's finding).

### Phase completion

- Commit: dc8fba97fe2fd18a71bd41487c46ee40ab1f865c (PR #233, with origin/main cffc5a37 merged in at 5f5f5895; CI `task check` green at this head).
- Human verification: none needed. T3.10 ran headless by the agent, on temporary data, at dc8fba97, under the decision to let agents run every check headless; the orchestrator approves on the owner's behalf under the owner's standing rules.

## Phase 4: Track-level User Manual Verification

### Task observations

- T4.1, headless, at `main` 47526da6 (#233's merge, CI `task check` green there), with `target/debug/orcnotes` built from it, on temporary `HOME`, `ORCNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR`. Each AC ran in its own new workspace:
  - AC-001: with three items pending, settling the first printed its line and `c2 has 2 pending items; next: c2.2 …`, with no line for the other items. Settling the last printed `The checkpoint c2 is fully settled.`. The JSON of a settle that left one item pending still listed all three.
  - AC-002: one `checkpoint settle` with two kind and key pairs and two notes recorded both occurrences and settled the item as `recorded`, and `friction show` listed each with its note. Three cases were each refused, recording and settling nothing: an unknown kind (`FRICTION_KIND_UNKNOWN`), a `log_line` item among those named (`INVALID_INPUT`, naming it), and a key already pending (`FRICTION_PENDING`).
  - AC-003: with friction-after 2, the settle that recorded a key's second occurrence printed `Friction due:`, and the next write was refused with `FRICTION_PENDING`.
  - AC-004: with e1 named twice, a third line with `--next-step` and `--next-by` wrote the line and version 2 (`next_step`), and left e1 not drifting. Two more lines didn't make it drift, and a third did. On the drifting entry, a line without the flags was refused with `ENTRY_DRIFTING`, and its first command, run with a real step, succeeded.
    - The AC's "Without the flags, the line is refused" reads as the third line. The product, and phase 1's tests (`given_e1_drifting`), refuse the line after it, since an entry drifts once drift-after lines name it, and the third line is what makes it drift.
  - AC-005: `--next-step` with two `--entry` flags was refused with `INVALID_INPUT`, and `--next-by human` on an entry in `doing` with `HUMAN_STEP_NEEDS_HUMAN_STATUS`, neither writing a line. The entry's current next step, on a drifting entry, was refused with `ENTRY_DRIFTING`.
  - AC-006: with context-check-every 3, the refusal printed the session check: each instruction's ID and first five words, `--have-all`, `--missing` and `--reload`. `session check --have-all` straight after it succeeded, and so did the write after that. In a second session, `--reload` after the refusal, then the write, succeeded.
  - AC-007:
    - `entry status e1 done` from `needs-human` was refused with `TRANSITION_NOT_ALLOWED`, giving the path through `doing` as two commands and `workflow transition add work --from needs-human --to done`; its details gave `path` and `add_transition`.
    - The two path commands, with real values, finished e2.
    - The add command, then the move again, finished e1.
  - AC-008: the refusal's advice held `--next-step 'Ask the user about it'`.
  - AC-009: `HUMAN_NOTE_REQUIRED`'s keep-the-note commands (`entry human-note e3 > kept.md`, then the edit with `--human-note-file`) appended the text, and the note's hash was the same before and after.
  - AC-010: `--text '#212'` listed e1 with `matched in: body` and "1 finished entry also matches; add --all to list it."; `#213` listed e2 with `matched in: log`; `21` listed both; `#21` listed e2 only. The JSON gave `matched_in` and `finished_matches`.
  - AC-013 to AC-016: T3.10's scripts ran again, with the same output as at dc8fba97. That covers the migration of a database written by `main` at cffc5a37: schema 13 to 14, a v13 backup, and every existing row read as false.
  - AC-011 and AC-016's replays: covered by `linked_replay` and `replay`, on the in-process sync service, not by hand.
  - AC-012: `task bench` passed. Reads average 13.5 ms and writes 25.6 ms; `entry list --text` takes 13.4 ms over 5,000 log lines; `retro` takes 72.3 ms and `session check` 16.5 ms; every desktop read is under 9 ms.
  - Tests: `cargo test --no-fail-fast -p orcnotes-core -p orcnotes` passed, 5567 tests in 243 binaries, and so did `scripts/test-desktop.sh`.
    - On a first run, with the machine's load average at 33 from another worktree's tests, `replay`'s timing test (`when_another_machine_catches_up_then_it_takes_seconds`, under 10 s) took 10.4 to 13.1 s. It passed in the full run at a load of 14, and at dc8fba97, whose product code is the same.
  - Not checked by hand: the desktop app's version views (T3.7's tests cover them), and a replay outside the tests.
- The issues, against `main` 47526da6:
  - #157 is fully delivered by FR-002 to FR-005: recording friction at a checkpoint takes one command, `checkpoint settle <item> --outcome recorded --friction-kind … --friction-key … [--friction-note …]`. The friction item offers it right after `--outcome none`, in `checkpoint show`'s `alternatives`, in the `Checkpoint c<N> due:` block and in `CHECKPOINT_PENDING`, and the skill's Checkpoints and Friction sections teach it.
  - #151 (FR-009, AC-006), #154 (FR-010 and FR-011, AC-007 and AC-008) and #155 (FR-013 to FR-016, AC-010) behave as their issues ask.

### Phase completion

- Commit: 47526da6cdae12b7e86663de86769a5bbeb34624 (`main`, #233's merge; CI `task check` green at this head).
- Human verification: none needed. T4.1 ran headless by the agent, on temporary data, at 47526da6, under the decision to let agents run every check headless; the orchestrator approves on the owner's behalf under the owner's standing rules.

## Phase 5: Review remediation 1, an overdue confirmation and the drift wording

### Inputs read

- `bugs/review-1.md` (review cycle 1: BUG-001 and BUG-002, and AC-004's wording, recorded without remediation), the spec (revision 4) and plan (revision 5), and phases 1 to 4's learning above.
- `main` at ce42e71d (#238's merge), where this phase's branch, `feat/reduce-agent-friction-p5`, starts; `main` at 17ae00b9 (#236, #140 phase 3, deadlines), merged in during review.

### Task observations

- T5.1 (27fca361): in the repeat case, `entry::confirm_next_step` calls `check_if_overdue` with the note as its reason before returning `NO_CHANGE`, so `--still-current` on an overdue entry with nothing to confirm writes a `touched` version, gives `changed: true`, and the session's next write goes through. A not-overdue repeat still exits 0 with `changed: false` and writes nothing. The skill's Next steps section says so, with a `skill_text` test.
- T5.2 (cd32982e): the one-entry and several-entry `ENTRY_DRIFTING` messages, `GLOSSARY.md`'s **Drift**, the skill's Drift section and `docs/product/overview.md` say the count runs since the next step last changed or was confirmed. A test refuses a line after a confirmation and three more lines and asserts that wording.
- T5.3: PR #239. Four review rounds found 0 High, 3 Medium and 7 Low in all, each fixed test first on the branch:
  - Round 1 (6b77c0e1, 9953a343, 5f831ff1): a confirmation recorded as a check made the step stale at once, since `check_if_overdue`'s `touched` version came after the clock; `restart_next_step_clock` now runs first. The skill's `next_step_stale` row, the drift marker and `entry show`'s "(changed or confirmed <age>)" say "or was confirmed".
  - Round 2 (d9b200bb, 1a8f7976): a confirmation moved `next_step_changed_at`, which hid a finished blocker's `blocker_finished` item. The three blocker queries now compare with the latest version that changed `next_step` or `next_by`, or created the entry (`next_step_last_changed_at!`); the `(entry_id, version)` index serves it. ADR 0010 gained a dated note.
  - #236 merged in at ff331bd3: the skill's `next_step_stale` row keeps both "or was confirmed" and "the checklist or the deadline". 28deca8b pins that a deadline-only version neither hides nor raises a `blocker_finished` item.
  - Round 3 (4e77f393, dd59fbc8), whose Medium went to the owner, who chose the fix: an `entry next` that changed only the park named `next_step`, so it hid a finished blocker; it now names it only when it wrote one, as `entry edit` does. `drift_after`'s description and a dated note on ADR 0004 say "or was confirmed".
  - Round 4 (4df351a1): an `entry status`, `workflow`, `restore` or reopen that changed only `--runs-on` moved the clock without naming `next_step`, so it raised `blocker_finished` where `main` doesn't. `ChangeNotes::write_next_step` says whether it wrote, and the version names `next_step` when it did.
  - CI's `task check` failed at 4df351a1, in `orcnotes-core`'s `retro` suite, which the affected-tests list had left out. It passed at 28deca8b and failed from 4e77f393 on. Round 3's fix had dropped `next_step` from a park-only `entry next`, so parking again on a trigger that finished and was reopened, with the same step and reason, changed only the park's `wake_on_version`, which no snapshot field shows: it answered `changed: true` but wrote no version, and retro counted the entry overdue from the earlier one. 5e68c430 names `wake_on` on that version, with a `wake_on` test seen failing first; the `retro` test is unchanged.
  - At 5e68c430: `cargo test --no-fail-fast -p orcnotes-core -p orcnotes` passed, 5782 tests in 247 binaries, and so did `scripts/test-desktop.sh` (452 tests). `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all --check` are clean, and `task bench` passed at 1a8f7976 (reads 17.6 ms, writes 33.1 ms).
- T5.4, headless, at 5e68c430 with `target/debug/orcnotes` built from it, on temporary `HOME`, `ORCNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR`, each case in its own new workspace:
  - BUG-001: with e1 aged past its 1d check and no line naming it, `entry edit e2 --title renamed` was refused with `ENTRIES_OVERDUE`. `entry next e1 --still-current --note "still right"` gave `changed: true`, e1's latest version had `changed: ["touched"]` with the note as its reason, and the edit of e2 then succeeded. On an entry neither overdue nor stale, the same command exited 0 with `changed: false`, and e1 kept only its `created` version.
  - BUG-002: three lines named e1, `--still-current` confirmed it, and three more lines named it. The next `log add --entry e1` was refused with "the session log has named it 3 times since its next step last changed or was confirmed", listing lines 4 to 6.
  - CI's `task check` green at 5e68c430.

### Decisions and corrections

- A confirmation restarts the drift and staleness clock, and is no change of the next step: what compares with the step's last change, as `blocker_finished` does, reads the versions that changed it, not `next_step_changed_at`.
- A version names `next_step` only when the command wrote one: a park-only or deadline-only write doesn't, and a machine-only change does, since it rewrites the step and restarts its clock. A park written anew on a trigger that finished since names `wake_on`, since only its `wake_on_version`, outside the snapshot, changes.

### Reusable pattern candidates

- When a column starts to mean two things (here, "changed" and "confirmed"), list every reader of it and decide for each which it means; rounds 2 to 4 each found one more.
- Taking a field out of a version's changed list can leave the list empty, and then no version is written at all: check what else the write changes outside the snapshot, and run the full suites, not only the affected ones, when a change touches what versions record.

### Phase completion

- Commit: 5e68c430f73396aea0bd3e08e04ef386d1af2cfb (PR #239's head, with origin/main 17ae00b9 merged in at ff331bd3; CI `task check` green at this head).
- Human verification: none needed. T5.4 ran headless by the agent, on temporary data, at 5e68c430, under the decision to let agents run every check headless; the orchestrator approves on the owner's behalf under the owner's standing rules.

## Phase 6: Track-level User Manual Verification

### Task observations

- T6.1, headless, at `main` 87a4ab5b (#239's merge, CI `task check` green there, run 49534440040), with `target/debug/orcnotes` built from it, on temporary `HOME`, `ORCNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR`. Each AC ran in its own new workspace, with Phase 4's scripts:
  - AC-001 to AC-010, AC-013 and AC-015, and the review's M1 case: the same output as Phase 4's at 47526da6, once paths, IDs and times are set aside.
  - AC-004: as `bugs/review-1.md` records under "Recorded without remediation". With e1 named twice, a third line with `--next-step` and `--next-by` wrote the line and a `next_step` version and left e1 not drifting; two more lines didn't make it drift and a third did, and the line after that, without the flags, was refused with `ENTRY_DRIFTING`, whose first command, run with a real step, succeeded. The AC's wording reads as refusing the third line; the product refuses the next one, by the drift rule.
  - AC-014: the same as Phase 4's, except that the drift marker and `ENTRY_DRIFTING` now say "since the next step changed or was confirmed" and `entry show` says "(changed or confirmed <age>)", as Phase 5 approved.
  - AC-016: a database written by `main`'s build at cffc5a37 (schema 13) opened at schema 14 with both columns, left a v13 backup at schema 13, and read every existing line and version as false; a `--no-promise` line then wrote `no_promise: true`. The same output as Phase 4's.
  - BUG-001: with e1 overdue and no line naming it, `entry edit e2` was refused with `ENTRIES_OVERDUE`; `entry next e1 --still-current --note "still right"` gave `changed: true` and a version of `changed: ["touched"]` with the note as its reason, and the edit of e2 then succeeded. On an entry neither overdue nor stale, the same command exited 0 with `changed: false` and wrote no version.
  - BUG-002: after three lines, a confirmation and three more lines, `log add --entry e1` was refused with "the session log has named it 3 times since its next step last changed or was confirmed".
  - AC-011 and AC-016's replays: covered by `linked_replay` (115) and `replay` (22), on the in-process sync service, with `schema_14` (6), `snapshot_migrate` (35) and `read_only` (16), not by hand. `replay`'s timing test passed, at a load average of 4.
  - AC-012: `task bench` passed. Reads average 11.2 ms and writes 25.6 ms; `entry list --text` takes 12.3 ms, `retro` 60.5 ms and `session check` 14.4 ms; every desktop read is under 9 ms. `contract` (44), `skill_text` (37), `skills` (61), `skill_ack` (26) and `skill_gate` (27) passed.
  - Not checked by hand: the desktop app's version views (T3.7's tests cover them), and a replay outside the tests.

### Phase completion

- Commit: 87a4ab5b5a4f41ce48a4e913df24d31094636366 (`main`, #239's merge; CI `task check` green at this head).
- Human verification: none needed. T6.1 ran headless by the agent, on temporary data, at 87a4ab5b, under the decision to let agents run every check headless; the orchestrator approves on the owner's behalf under the owner's standing rules.
