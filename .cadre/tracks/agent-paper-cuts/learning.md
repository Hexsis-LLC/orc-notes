# Incremental Learning: Agent paper cuts

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":4,"planRevision":4,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"002a562644a33f64852e9eb28c9bb6a99a474d0fbd223967ba462d6244f8d4c3"},{"path":"patterns/core-invariant-guards.md","sha256":"1ed7607a0d9b093d6b28f9b8899a113d56acf9bb17548465ae78d7b61505468d"},{"path":"patterns/scope-guards-to-the-change.md","sha256":"cc2c8f4eb6a50fcdf79bd9b59d140545563c8a26562f94bbf2d8e65820bb5db3"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 4
- Plan revision: 4

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | Every phase adds or changes a refusal, and phase 3 is about the commands they give. | Give exact commands in backticks, built with `renamed::command` and `renamed::flag`. Run each one in a test, split as a shell does, with the helpers that fill in flags turned off. Never block the command that clears a hold. Phase 6's refusal gives commands and never the words it asks for. |
| `patterns/core-invariant-guards.md` | Phases 4 and 5 refuse a second copy of an instruction and of a friction key, each reachable by more than one command. | Put the check in the core, on every path: `instructions add` and a friction settlement, `friction add` and `checkpoint settle --friction-key`. Test each path, and that nothing was written. Skip it in a replay. |
| `patterns/scope-guards-to-the-change.md` | Copies of instructions and repeated keys already exist, and older releases go on making them. | Refuse only the write that adds one. Existing pairs are listed, never refused, and block no other write. |
Reassessed in revision 2: all three patterns apply as the table says, at the same hashes. `actionable-refusals` also covers the quoting of `--last-words` (FR-058).

Reassessed in revision 3: unchanged.

Reassessed in revision 4: unchanged.
<!-- cadre:pattern-seed:end -->

## Phase 1: Checkpoints ask less and remember

Complete. Opening a checkpoint takes as long as before: a median of 26.2 ms, against 25.7 ms on `main`.

- Readers of an outcome live outside the crates too. `scripts/bench-cli.sh` settled `next_step_stale` items with `still-current`, and seeded its 100,000 old items from log lines that no longer raise one. Only running it showed that. Search `scripts/` for every command and outcome a phase changes.
- A test that needs `entry_not_updated` straight away has to give its entry a next step older than the session's previous checkpoint: set `next_step_changed_at` back with `checked_at` and `updated_at`.
- An entry's step tracks a line only when the step was set or confirmed with it or after it. A test that needs a `log_line` item about an entry writes the line after the step.
- `entry link` is a change to the entry, so an entry linked after its step was set is asked about.
- `STALE_RAISED_SQL` decides what a checkpoint raises, and the wider `STALE_SQL` what a confirmation confirms and what settles an item. A change to one needs a look at the other, and `checkpoint_walk` checks both.
- The commands in `Ways` still print a session's name unquoted, except the confirmation. Phase 3 (FR-020) covers the rest.
- A rule that delays a question has to say what happens when another kind takes the question's place at the later checkpoint. `blocker_finished` is the one kind above `entry_not_updated` that can be settled with no change to the entry, so the question has to wait past it.
- A walk over every order of events only finds what its length and its events reach. Give a case that needs one more event its own test.
- To benchmark on a busy machine, seed each side's database once and alternate only the timed part from copies of it. A run then takes a minute, and one the load spoils can be left out.

## Phase 2: A refusal can't be missed

Complete.

- `Context::store_write` is the one way a session write commits, so it's where the command learns whether it changed something. A command that writes any other way calls `Context::writes_elsewhere` first, or its refusal would claim too much.
- A commit that itself fails leaves the command unable to tell. That refusal ends with `REFUSED <CODE>.`, which the list of refusals that commit doesn't name but FR-010's "or can't tell" covers.
- A `sync_state` key that belongs to a session has to be named in both `removal.rs` and `deletion.rs`. `workspace_delete`'s seeds catch a missing one only when the test's own list has the key.
- Two suites, `refusals_change_nothing` and `retro_refusals`, compare every table before and after a refusal. Anything new a refusal records has to be left out there by its exact key, never by its table.
- Any command that succeeds uses up the notice, a `--json` read inside a script included. A hands-on script that reads JSON between steps hides the notice from the step after it.
- Test a refusal's last line on both streams joined. Each stream looks right by itself even when the instructions due print after the line.
