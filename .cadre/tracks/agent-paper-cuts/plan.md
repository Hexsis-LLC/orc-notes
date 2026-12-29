# Plan: Agent paper cuts

- Track: `agent-paper-cuts`
- Spec revision: 6
- Plan revision: 6
- Status: proposed

Seven pull requests against `main`, one per delivery phase, each merged with a merge commit so the commits Cadre records stay reachable. Phases 1, 2, and 3 run in that order, since they share `checkpoint.rs` and `main.rs`. Phases 4 and 5 may run beside them. Phase 6 follows phase 2. Every phase edits the skill, so a phase that runs beside another merges `main` again before its last push. `main` can be released after any phase. Execution uses `approvalMode: track`, as `harness-agent-skills` did.

Rules for every phase:

- Never run the installed CLI, and never read or write Orc Notes' real data or a real harness folder. Every shell that runs a CLI built here sets a temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`. Nothing reaches `https://orc.ex3.dev`; sync tests start the service in process. Open nothing on the owner's desktop and capture nothing of it.
- Tools come from asdf. One Rust build at a time.
- Write each test first and see it fail for the right reason. Tests follow `docs/development/writing-tests.md` and `gwt-tester`. Before adding a test beside others, search for its neighbours' names and run each file that has them.
- No schema step, operation, body version, or new field in an operation (NFR-001). If one seems needed, stop and ask.
- Each new refusal in the core is skipped in a replay, with a case in `crates/orcnotes/tests/replay/pages.rs`, and its advice is run by a test (`actionable-refusals`).
- A change to the CLI updates `SKILL.md`, the contract lists, and the skill text tests in the same commit group. ADRs get a dated note under their title. The phase that builds an owner's answer replaces "Until it's built, …" in that decision's note with "Built on <date>".
- Each commit group gets its own product commit. A phase starts without `worktreePath` or `branch` unless Cadre made the worktree.
- Before each push, run the affected tests, clippy, `cargo fmt --check`, Prettier on touched docs, and `scripts/check-names.sh` after `git add`. Nothing merges until CI is green at the head. Bring `main` in by merge; never force-push.
- Never put a closing keyword before an issue number unless the pull request finishes that issue.

## Phase 1: Checkpoints ask less and remember

- Phase dependencies: none

### Outcome

A checkpoint asks about a step only when its entry changed, and about a line only when no entry tracks it. "Still right" takes a note and lasts. Each row of the spec's table is covered.

Docs: the skill's Next steps, Session log, Checkpoints, and Retros sections; notes on ADR 0004, 0010, 0021, and 0029; `docs/product/overview.md`, "Checkpoints and friction".

- [x] T1.1 Test first, in the core: a model test over every order of up to five events (AC-002, AC-003), checklist and deadline changes after a line included, its expected items written from the spec's table. Then split the stale rule in two and add the delay for `entry_not_updated` (FR-001 to FR-003, FR-008). <!-- commit: 029fb9bb003fd4f4056a85512c840568bb53ccb3 -->
  - Task dependencies: none
  - Commit group: raise-less
- [x] T1.2 Test first: every mix of named entries and marks in AC-004. Then skip the tracked lines (FR-004). <!-- commit: 029fb9bb003fd4f4056a85512c840568bb53ccb3 -->
  - Task dependencies: T1.1
  - Commit group: raise-less
- [x] T1.3 Test first: the refusals of FR-005 and FR-006, each advised command run as printed, and both answers from older releases in a replay (AC-005, AC-006). Then change the outcomes, the item's `settle` and `alternatives`, and the skill's text. <!-- commit: 387750bb651e7f53212a78a3d4d112e44d31bdaa -->
  - Task dependencies: T1.1
  - Commit group: remember
- [x] T1.4 Test first: `outcomes` in every JSON form of an item and in the text (AC-007). Then add it, with the app's types, fixtures, and contract tests (FR-007). <!-- commit: 15e17a2c21c7aebb92c894f91b57ed809cf7e1f5 -->
  - Task dependencies: T1.3
  - Commit group: outcomes
- [x] T1.5 Amend the ADRs, the overview, and the register's notes for answers 1 and 2; run `task bench` on `main` and on the branch (NFR-006). <!-- commit: 62d96496c6810e063f69a4a2cf56898c0969170c -->
  - Task dependencies: T1.2, T1.4
  - Commit group: checkpoint-docs
- [x] T1.6 User Manual Verification <!-- commit: 0758c56a9156de1b96500ae87565ccbe4b546875 -->
- Phase completion commit: `0758c56a9156de1b96500ae87565ccbe4b546875`

## Phase 2: A refusal can't be missed

- Phase dependencies: P1

### Outcome

The last line of any refusal says so, and a refused write nobody read shows on the session's next command.

Docs: the skill's "JSON output and notices", "The order of refusals", and its lines on running writes (FR-014); notes on ADR 0004 and 0021; `docs/product/overview.md` on the CLI; `docs/development/cli.md`.

- [x] T2.1 Test first: the last line for every error code, a usage error, a repeated hold, a repeated context check, a refusal printed with due instructions, and both refusals of a `session close`, both streams joined (AC-010). Then print it from one place, and update the tests that pin refusal text so each still asserts only what its name says (FR-010, FR-011). <!-- commit: 419bc6ab15fa9dba4eadc1d1d22ec40cb97b3769 -->
  - Task dependencies: none
  - Commit group: last-line
- [x] T2.2 Test first: the notice of AC-011, for one refusal and several, a usage error, a read as the next command, a refused close that committed, and a database that can't be written; and that no operation, full copy, removal, or workspace deletion keeps the marker. Then build it (FR-012, FR-013). <!-- commit: fdc94ca0ff90b1b4d0e0bfd553237390686b2b4c -->
  - Task dependencies: T2.1
  - Commit group: refused-notice
- [x] T2.3 Write the skill's lines of FR-014, with a test that runs `--session=<name>` from a shell variable, and the ADR notes and docs. <!-- commit: 9fded1a97325da0a6247c6b31c84b06a3ad723ca -->
  - Task dependencies: T2.2
  - Commit group: refusal-docs
- [x] T2.4 User Manual Verification <!-- commit: 9fded1a97325da0a6247c6b31c84b06a3ad723ca -->
- Phase completion commit: `9fded1a97325da0a6247c6b31c84b06a3ad723ca`

## Phase 3: Every advised command runs as printed

- Phase dependencies: P2

### Outcome

No name breaks a command Orc Notes gives.

Docs: the skill's `STALE_SESSIONS`, `WORKSPACE_ON_OTHER_MACHINE`, and `session keep` text; a note on ADR 0004; `docs/development/cli.md` on building advice and on deleting a workspace.

- [x] T3.1 Test first: one test that walks the refusals in a session named `-Release 0.9`, with the other names of AC-020, and parses every printed and returned command. Then build them all with the `renamed` helpers, `--` included (FR-020, FR-023's first sentence). <!-- commit: b5d1596404f9e62144f232061977048d184efe0e -->
  - Task dependencies: none
  - Commit group: quoting
- [x] T3.2 Test first: `--machine` with a command that has a `--` (FR-021), and `session keep a a`, live and in a replay (FR-023). Then fix both. <!-- commit: c4ab06ca4910e5cf7d90fe7b5c1d0a63e9086528 -->
  - Task dependencies: T3.1
  - Commit group: advice-order
- [x] T3.3 Test first: `workspace delete` at a terminal for another machine's workspace, and an agent's `HUMAN_ONLY` before it (AC-021). Then give the detail and the way out (FR-022). <!-- commit: c746799ab04db487db0ce83b2aac6920bd24aafe -->
  - Task dependencies: none
  - Commit group: delete-elsewhere
- [x] T3.4 Amend the ADR and the docs. <!-- commit: 8dcc326226b94a64d281200d139419a0736c198f -->
  - Task dependencies: T3.2, T3.3
  - Commit group: advice-docs
- [x] T3.5 User Manual Verification <!-- commit: 8dcc326226b94a64d281200d139419a0736c198f -->
- Phase completion commit: `8dcc326226b94a64d281200d139419a0736c198f`

## Phase 4: Instructions on several machines

- Phase dependencies: none

### Outcome

The same instruction isn't added twice, existing pairs show, and no text says an instruction applies only where it was written when it applies everywhere.

Docs: the skill's Instructions, Sync, and Error codes sections; a note on ADR 0004.

- [x] T4.1 Test first: every single difference between two instructions (layer, harness, machine, workspace, cadence, text) is accepted and none is refused, live, through a friction settlement, and in a replay (AC-030). Then refuse the copy (FR-030, FR-031). <!-- commit: 8eb14e749795f0016c2a8ef9c7f3e3268787cdcc -->
  - Task dependencies: none
  - Commit group: refuse-copies
- [x] T4.2 Test first: a pair that came by sync is marked both ways, and a removed or held-back one isn't. Then add the mark and `same_as` (FR-032). <!-- commit: e9279001241a03275910c6791471b36a79346b3e -->
  - Task dependencies: T4.1
  - Commit group: mark-copies
- [x] T4.3 Test first: `owner` in `--all-machines --json`, and what the five texts claim for each layer and for friction policies (AC-031). Then fix them, using the `svelte` MCP server for Settings (FR-033, FR-034). <!-- commit: d9939f7e5abe88d375c2488508a4f302e7b4d36c -->
  - Task dependencies: none
  - Commit group: applies-where
- [x] T4.4 User Manual Verification <!-- commit: d9939f7e5abe88d375c2488508a4f302e7b4d36c -->
- Phase completion commit: `d9939f7e5abe88d375c2488508a4f302e7b4d36c`

## Phase 5: Small faults

- Phase dependencies: none

### Outcome

Six small faults are gone, each with a test that failed before (AC-040).

Docs: the skill's Human notes, Friction, Maps, and Error codes sections; `CLAUDE.md` on `check-names.sh`; notes on ADR 0004 and 0029. `.cadre/guidelines.md` also says the script reads only tracked files; the next Cadre refresh corrects it.

- [x] T5.1 Test first, then the map's blockers (FR-040). <!-- commit: 069dfc5e6df7bce27e738097fa948d44ee797365 -->
  - Task dependencies: none
  - Commit group: map-blockers
- [x] T5.2 Test first, in `crates/release-tools`: an untracked file is read and an ignored one isn't. Then the script and its docs (FR-041). <!-- commit: 31a750e4724ebf770240c5b7affc21bbd8b623e5 -->
  - Task dependencies: none
  - Commit group: check-names
- [x] T5.3 Test first, then the retro's holds and labels, and the rounding of time left at each unit's edges (FR-042, FR-043). <!-- commit: e9e39af17cdd151cbd467f5fbfbfb7e187b6769f -->
  - Task dependencies: none
  - Commit group: retro-text
- [x] T5.4 Test first, then `human-note --template`, whose output passes the note's own check once filled in (FR-044). <!-- commit: 02b2b4265a24790cf10e3b9624962f51f8ac4d17 -->
  - Task dependencies: none
  - Commit group: note-template
- [x] T5.5 Test first: every pair of prefixed and bare keys, equal and different, live, through `checkpoint settle`, and in a replay. Then refuse the repeat (FR-045). <!-- commit: 8a9306374217f819c8a448f11d87a8a954c98eaf -->
  - Task dependencies: none
  - Commit group: friction-keys
- [x] T5.6 Test first: every order of check, park, trigger finished or deleted, and unlink, with one expected overdue time for the live rule and the retro. Then fix the unlink (FR-046). <!-- commit: b6527461cbd6bafb6ba49a3b86e2da40a708cae7 -->
  - Task dependencies: T5.3
  - Commit group: unlinked-trigger
- [x] T5.7 User Manual Verification <!-- commit: c862edf6fb4dcc166f1109c35e7ebc72d64e3ffb -->
- Phase completion commit: `c862edf6fb4dcc166f1109c35e7ebc72d64e3ffb`

## Phase 6: Reads take a session, the context check asks for proof, and missing rules show

- Phase dependencies: P2

### Outcome

A read takes a real session's name. An agent whose context was compacted can't say it has every instruction. A workflow shows which statuses have no check-within rule.

Docs: the skill's Start, After compaction, The order of refusals, Staleness rules, and Error codes sections; notes on ADR 0004, 0006, and 0022; `GLOSSARY.md`, **Context check**; `docs/product/overview.md` and `docs/development/cli.md` on the check.

- [x] T6.1 Test first: a walk over every command by kind, with a real, a made-up, and a deleted session, here and with `--machine`, that also pins what each read that takes the flag today prints with it (AC-050). Then accept the flag on the reads that refuse it (FR-050). <!-- commit: b8711476e256460372e77c87d09abc64c1032e14 -->
  - Task dependencies: none
  - Commit group: read-session
- [x] T6.2 Test first, in the core: the pick for every set of up to four instructions of 0 to 12 words, with separators such as `/` between them, and the comparison for every way to drop, add, or change a word, case, space, and punctuation (AC-051). Then the two functions (FR-052 to FR-054). <!-- commit: 03796bb5da3819941fb4cdb66245b63c6c01988b -->
  - Task dependencies: none
  - Commit group: proof
- [x] T6.3 Test first: the print, the refusals, and what they never show; the search of every file and operation for the words given (AC-052); the shown form run through a shell (AC-054); `session.check` from older releases. Then `--last-words`, `prove`, and the skill's text (FR-051, FR-055, FR-056, FR-058). <!-- commit: 03796bb5da3819941fb4cdb66245b63c6c01988b -->
  - Task dependencies: T6.2
  - Commit group: proof
- [x] T6.4 Test first, then the listing of statuses without a rule, and the skill's recommended times (FR-057, AC-053). <!-- commit: 9e9a307c136410e069708791169e7e1f1cfcee20 -->
  - Task dependencies: none
  - Commit group: missing-rules
- [x] T6.5 Amend the ADRs, the glossary, the docs, and the register's notes for answers 3 and 4. <!-- commit: f63c51a22e818fad835a89d137a216b2ff3c60c5 -->
  - Task dependencies: T6.1, T6.3, T6.4
  - Commit group: context-docs
- [x] T6.6 User Manual Verification <!-- commit: 12fc46fbedffffcf771e3327d35b0473e7971e5f -->
- Phase completion commit: `12fc46fbedffffcf771e3327d35b0473e7971e5f`

## Phase 7: Track-level User Manual Verification

### Outcome

Agents check the merged result against every acceptance criterion, headless, with temporary data: two machines on an in-process service, one of them on 0.11.0, then the CLI by hand through a checkpoint, a filtered refusal, and a context check. They record the evidence and list what couldn't be checked.

- [x] T7.1 User Manual Verification <!-- commit: 5aad25ee4d8a7efda9da7fcf71925c673dbd02ef -->
- Phase completion commit: `5aad25ee4d8a7efda9da7fcf71925c673dbd02ef`

## Phase 8: What the final check found

- Phase dependencies: P7

### Outcome

A printed command runs where it was printed: outside a repository, and for another machine's copy. A write says what it settled, no refusal contradicts its last line, and two long refusals are short.

Docs: the skill's "Read how every write ended", Checkpoints, Human notes, Sync, and Error codes sections, and what follows a write; notes on ADR 0004; `docs/development/cli.md` on building advice and on the last line. The pull request leaves #426, #427, #428, #431, and #432 open.

- [x] T8.1 Test first: extend `advised_commands` with a walk from outside a repository with `--workspace` (AC-060) and one of refused reads of another machine's copy (AC-061), run what they print, and search every stored file and operation for the place (AC-062). Extend `advice_is_built` so that no command that uses a workspace is written past the helpers. Then add the place in the helpers, and send the fixed commands through them (FR-020, FR-021). <!-- commit: 832df2dce0149429c73afb6b819d27177cc7df61 -->
  - Task dependencies: none
  - Commit group: advice-place
- [x] T8.2 Test first: `instructions list` with both flags inside the repository, beside outside it (AC-063). Then find the workspace in the copy (FR-060). <!-- commit: 6e8906afc535cf09089214eec20c11e8a4cd57dd -->
  - Task dependencies: T8.1
  - Commit group: copy-instructions
- [x] T8.3 Test first: a write that settles one item, the last, several, none, and another session's, in text and JSON, and the order of what follows (AC-064). Then print it (FR-061). <!-- commit: 7ceede8b84d3af61743d81fbc655b220ee7051ba -->
  - Task dependencies: T8.1
  - Commit group: write-settles
- [x] T8.4 Test first: every refusal of the skills, sync, and update commands says the same in its message and its last line (AC-065). Then mark those that know, and reword those that can't (FR-010). <!-- commit: 827685b679208cb047b8235e2ea61479b1335c2b -->
  - Task dependencies: T8.1
  - Commit group: last-line-claims
- [x] T8.5 Test first: a note with only comments left, with a heading missing, and with both; and the refusal of an outcome for one item and for several (AC-066). Then shorten both (FR-005, FR-062). <!-- commit: dc3ff0c808711b2b5995a3b775dfe2854668f0f3 -->
  - Task dependencies: T8.1
  - Commit group: short-refusals
- [x] T8.6 Test: `STALE_SESSIONS` by itself, for a session whose name starts with `-` (AC-067). The walk of AC-020 already meets this refusal among others and runs its commands with such a name; this test says so by name. Fix what it finds (FR-023). <!-- commit: 6512cb4263cb2d08680a520ea3c6482fa9feb4ab -->
  - Task dependencies: T8.1
  - Commit group: stale-dashes
- [x] T8.7 Amend the ADR and the docs. <!-- commit: e5e807ea2267b8acbbbcde01910fe067bf85a411 -->
  - Task dependencies: T8.2, T8.3, T8.4, T8.5, T8.6
  - Commit group: final-docs
- [x] T8.8 User Manual Verification <!-- commit: e5e807ea2267b8acbbbcde01910fe067bf85a411 -->
- Phase completion commit: `e5e807ea2267b8acbbbcde01910fe067bf85a411`

## Phase 9: Track-level User Manual Verification

### Outcome

An agent checks the result against AC-060 to AC-067, headless, with temporary data: two machines on a local service, one of them on 0.11.0, with every printed command it meets run as printed from inside and outside a repository. It also checks that nothing phase 7 found to hold has changed, by the tests CI runs. It records the evidence and lists what couldn't be checked.

- [x] T9.1 User Manual Verification <!-- commit: c05d6e48e284e20dc60abf8249da58df92a8ae33 -->
- Phase completion commit: `c05d6e48e284e20dc60abf8249da58df92a8ae33`

## Approval

Pending.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
