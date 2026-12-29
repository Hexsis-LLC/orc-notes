# Incremental Learning: Agent paper cuts

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":6,"planRevision":6,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"002a562644a33f64852e9eb28c9bb6a99a474d0fbd223967ba462d6244f8d4c3"},{"path":"patterns/core-invariant-guards.md","sha256":"1ed7607a0d9b093d6b28f9b8899a113d56acf9bb17548465ae78d7b61505468d"},{"path":"patterns/scope-guards-to-the-change.md","sha256":"cc2c8f4eb6a50fcdf79bd9b59d140545563c8a26562f94bbf2d8e65820bb5db3"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 6
- Plan revision: 6

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | Every phase adds or changes a refusal, and phase 3 is about the commands they give. | Give exact commands in backticks, built with `renamed::command` and `renamed::flag`. Run each one in a test, split as a shell does, with the helpers that fill in flags turned off. Never block the command that clears a hold. Phase 6's refusal gives commands and never the words it asks for. |
| `patterns/core-invariant-guards.md` | Phases 4 and 5 refuse a second copy of an instruction and of a friction key, each reachable by more than one command. | Put the check in the core, on every path: `instructions add` and a friction settlement, `friction add` and `checkpoint settle --friction-key`. Test each path, and that nothing was written. Skip it in a replay. |
| `patterns/scope-guards-to-the-change.md` | Copies of instructions and repeated keys already exist, and older releases go on making them. | Refuse only the write that adds one. Existing pairs are listed, never refused, and block no other write. |
Reassessed in revision 2: all three patterns apply as the table says, at the same hashes. `actionable-refusals` also covers the quoting of `--last-words` (FR-058).

Reassessed in revision 3: unchanged.

Reassessed in revision 4: unchanged.

Reassessed in revision 5: all three apply at the same hashes. `actionable-refusals` now also covers the place a command is run from: run each printed command where it was printed, outside a repository too. `scope-guards-to-the-change`: with neither flag given, no printed command changes.

Reassessed in revision 6: all three apply at the same hashes. `actionable-refusals`: a command printed for another machine, another workspace, or several workspaces has no place of its own.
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

Complete. Its execution was recorded at `9fded1a9`. The fixes of review round 1 came after, in `5a524f3c`, `3bc9cf11` and `fe3e9952`, and change no requirement: FR-011 to FR-013 stand as written.

- `Context::store_write` is the one way a session write commits, so it's where the command learns whether it changed something. A command that writes any other way calls `Context::writes_elsewhere` first, or its refusal would claim too much.
- A commit that itself fails leaves the command unable to tell. That refusal ends with `REFUSED <CODE>.`, which the list of refusals that commit doesn't name but FR-010's "or can't tell" covers.
- A `sync_state` key that belongs to a session has to be named in both `removal.rs` and `deletion.rs`. `workspace_delete`'s seeds catch a missing one only when the test's own list has the key.
- Two suites, `refusals_change_nothing` and `retro_refusals`, compare every table before and after a refusal. Anything new a refusal records has to be left out there by its exact key, never by its table.
- Any command that succeeds uses up the notice, a `--json` read inside a script included. A hands-on script that reads JSON between steps hides the notice from the step after it.
- Test a refusal's last line on both streams joined. Each stream looks right by itself even when the instructions due print after the line.
- What a refusal records needs the workspace even when the refusal is about the workspace's name. `refused_write` follows a former name to the workspace's name now, as the refusal log does; a record that phases 3 to 6 add has to as well.
- A usage error is never parsed, so `Command::kind` can't be asked about it. `only_reads` asks it about a line made from the command tree instead. An argument phases 3 to 6 add whose value none of `VALUES` suits, such as one with a parser of its own, fails `tests/only_reads.rs`: add a value there. A read that gains a flag that writes is handled by itself.
- A misspelt subcommand can be followed by a word that is another subcommand's name, as in `entry ad list`, and a subcommand can be left out, as in `retro --summary=Done`. So an unknown word or option of a command that has subcommands makes the path uncertain, and a mistyped read there, such as `retro --bogus`, counts as a refused write. `CommandPath::certain` says whether the words can name no other command; ask it before you trust `command_path_of`.
- What is read, shown and then cleared can grow in between. Take off what was shown, not the row, in one statement.
- A hold's line starts with `Refused: ` in JSON, and `RefusalText` drops it from a repeat's text. Keep that start on a new hold's line.

## Phase 3: Every advised command runs as printed

Complete. Its execution was recorded at `8dcc3262`. The fixes from reading the source before review came after, in `3c53e554` and `f924ac07`, and those of review rounds 1 to 3 in `a1d13d34`, `d9f7ceb5`, and `2de55edd`. They change no requirement: FR-020 stands as written.

- Build a command with `renamed::advised` or `advised_span`, never with `format!`. `tests/advice_is_built.rs` reads the source of the core, the CLI, the sync client, and the desktop app, and fails on a hand-built one, so phases 4 to 6 find out at once.
- `{}` quotes what it's given. A placeholder such as `<entry>` goes in the template or through `{+}`, and a name goes in as it is: one already through `shell_word` came out quoted twice in one hold, which only a session with a space in its name showed.
- A command that names nothing awkward can still be wrong: `session reopen`'s advice had lacked its required `--reason`. Parsing every template with the CLI's own definition found it.
- Where a placeholder stands for listed names, the `--` depends on the names in the list, not on the placeholder: build it with `renamed::advised_for_listed`, or `flag_for_listed` for a flag alone. `--runs-on <machine>` and `--from <status> --to <status>` needed it too, so list every `<…>` in the source when you look for them.
- A friction key and a workspace's name can't need quoting, since their own rules forbid it. A session's, workflow's, status's, or machine's can.
- The CLI turns `WORKSPACE_NOT_FOUND` into `WORKSPACE_ON_OTHER_MACHINE` only when the refusal has `details.workspace`. A new lookup by name needs that detail.
- An operation holds one session, so a rule on the names of one command can't be met in a replay through a page. Check such a rule in a replay with a core test and `scope::replay`.
- A long test path in a machine's name goes over the 40 characters a name may have. A hands-on script then gets no connect token, and nothing says why.
- When a flag moves out of a string, its name moves with the value, through `renamed::flag`. `session start` and `workspace list --all-machines` had kept only the value, as in "Pass demo on every write". No test on the source can catch that: once the flag is gone, the line reads like any other with a name in it.
- A JSON field that is a command holds it bare, and only the text around a command gets `code_span`. Two fields of `FRICTION_OUTCOME_NOT_ALLOWED` had gained backticks, and the helper that collects commands reads both forms the same. `advised_commands` now checks for it.
- To prove that output with plain names prints as before, compare it with main's. Every suite runs the CLI through `CARGO_BIN_EXE_orcnotes`, so a small recorder there keeps each run's arguments and output. Run the same test binaries against both builds, take out times, IDs and paths, and diff. This found the backticks, which the source, the parse and the tests had all passed.
- A walk proves nothing about a refusal it never meets. The friction steps used a key of another kind, so every add was refused and the hold never came. After you add a step to a walk, look at the code it's refused with.
- See a check fail before you trust it. The walk's check that no name ran as code used `touch`, which isn't on the walk's `PATH`, so it passed whatever the names did. It now uses the shell's own `: > ran`, and an unquoted name fails it.
- Key a scan's exception on the path and enough of the text to name one place. A short text alone let the same mistake come back somewhere else.
- A read may pick one of several machines that hold a name. A refusal that sends a person to delete there may not: it follows the one rule on `holders::Elsewhere::pick`. That rule was first written case by case, and two review rounds each found a case it missed. Put a choice over several states in a function that opens no file, and walk every combination in a table test that works out the answer another way (`tests/delete_elsewhere.rs`).
- rustfmt leaves a whole `format!` alone when its string is too long, so the code inside keeps any layout and the check still passes. Bind such code to a `let` first.

## Phase 4: Instructions on several machines

Complete. T4.1 is `8eb14e74`, T4.2 `e9279001`, T4.3 `d9939f7e`. The fixes of review round 1 are in `4538ab33`, those of round 2 in `56aa9287`, and none changes a requirement.

- `ensure_no_copy` compares the stored columns, so it needs no rule of its own for cadences or spaces: `every:010` is stored as `every:10`, the text is stored without the space around it, and `every:10/30m` and `every:10/1800s` are stored as two cadences.
- The rule runs inside `judged_by_its_writer`. A copy can still hold an instruction its owner has removed or that 0.11.0 added twice, so without that a replay would refuse what the writer was allowed. The case is in `replay/pages.rs`; a pair of machines that each add one offline doesn't reach it, since each copy then holds one of the two.
- Many fixtures added one text over and over. Three suites failed only for that: give each instruction in a loop its own text.
- Both agents of a pair see the mark, and may act at the same time. The mark names the same one to remove on every machine, the one with the higher number, so they can't remove both.
- Another machine's copy imports the instructions of the others once and never updates them. A mark there may compare only that machine's own instructions.
- `same_as` is left out of JSON where nobody looked for copies, such as `instructions pending`, and null where one looked and found none.
- The skill can name no fixed instruction ID: `skill_text` reads `i70` as one an agent would act on. Write `<id>`.
- When a decision changes, look for the old rule by its meaning. FR-033 counts five texts; the glossary, the desktop design doc, a comment in `types.ts`, the `SYNC_SHARE_UNCONFIRMED` row of the skill, and ADR 0019 said the same old thing in other words.
- Advice has to work in the state it's shown in. A refused `friction settle` leaves its key pending, and that holds the edit the refusal advised; an instruction pending in an open session can't be edited or removed at all. Test it by running a message's commands in the order it gives them, with the hold still there, and with `--session` named even where it's optional.
- Another machine's copy doesn't record which machine it is of, only its name, so `this_machine` is empty there. A rule about "this machine" needs the ID from `ctx.reading()`.
- `orcnotes instructions` takes no `--machine`; only `instructions list` reads another machine's copy.

## Phase 5: Small faults

Complete. T5.1 is `069dfc5e`, T5.2 `31a750e4`, T5.3 `e9e39af1`, T5.4 `02b2b426`, T5.5 `8a930637`, T5.6 `b6527461`. The fixes of review round 1 are in `5a7494e6`, `58406545`, `b9cb1a43` and `1bd98663`, and none changes a requirement.

- The unfilled template must fail the note's own check. Guidance in HTML comments does that: the check already ignores comments, so each heading still counts as empty.
- A friction key's area is what comes before the first `:`. Two keys that each have a `:` are two causes, so `a:b:x` doesn't repeat `b:x`.
- A settle may name several new keys, and each may be refused. Advice that replaces only the first is refused again when it's run, so it gives the whole settle with every refused key replaced.
- When two machines' clocks can differ, a repeated write that says "already so" on one is a check on the other. A repeat that wrote nothing records no operation, so a replayed repeat was a check where it was written: don't judge it again.
- An unlink that moves the last check needs no field: each copy derives it from the trigger's versions. A copy on 0.11.0 shows the entry overdue sooner until its next check, and doesn't stop.
- The retro reads a park as it was at a past moment, so it needs the trigger's versions up to then, not the trigger as it stands now.
- A new command named in a message can come before the one a test looks for. `human_note_keep` took the first `entry human-note` in the refusal: match the whole command.
- Guidance in a note's comments is part of the note. Every reader that shows a part of one has to leave comments out: `orcnotes waiting` and the app's list both showed the first comment as the ask.
- Advice that repeats a write must carry its `--for`: without it, the pending instruction that write named refuses the advised command. Test the advice with an instruction pending.
- `set -e` doesn't see a failure inside a pipe or a process substitution, and `|| true` hides one. `check-names.sh` writes each list to a file and checks the status of each search.
- To know what was so at a past version, compare the versions' times. A clock set back puts those out of order, but the rows' order isn't safe either: a removal keeps only an entry's last version, with the time the entry finished, so it comes after everything written before the deletion. A clock set back is much rarer than a removal.
- Before a pinned delay counts as reproduced, run its test without the change that causes it. The first version of the `entry_not_updated` test passed both ways, because it lacked the earlier checkpoint.
- No status has a check-within rule by default. A check of overdue entries in a new workspace proves nothing until it sets one and has seen an entry overdue.

## Phase 6: Reads with a session, and proof of context

Complete. T6.1 is `b8711476`, T6.2 and T6.3 `03796bb5`, T6.4 `9e9a307c`, T6.5 `f63c51a2`. #429, found in phase 5's own template, is `03978a97`. The fixes of review round 1 are in `1988c610`, `22ce0eb2` and `ce272a39`, and none changes a requirement.

- When a refusal is lifted, every suite that used it as its example of a refusal breaks. Two used a read with `--session`. Find them by the error code, not by the command.
- clap drops `requires` when the flag it requires conflicts with another one given. `--last-words` with `--missing` needed a conflict of its own.
- A secret argument can leak through what clap says about the next one: an unquoted value leaves its later words as arguments, and the usage error repeats them. Test each way to misquote it.
- The pick of what to prove is worked out again from the session and its last check, on each print and each answer, so nothing about it is stored and there's nothing to sync.
- An instruction can hide only a symbol after its first five words. It proves nothing, so it's asked about last.
- #429: guidance printed inside a note must be refused when it's left there, since the app shows raw HTML as text. The check compares the template's own comments only, skips those quoted as code, and is skipped in a replay.
- A test that builds a history on many machines should write in a session of its own: one used earlier can have a checkpoint open.
- A word of a misquoted value can also be a word of the command, such as `check`. Before an error repeats an argument, look for it after the secret flag as well as before it.
- The Markdown parser drops a quote's `>` from the lines of an HTML block, but leaves it in a comment inside a sentence. Test both forms.
- A read that names its own workspace, as a reference does, must not depend on the checkout: test it in one with no workspace and in one whose workspace was deleted.
- Windows won't read a file that another handle has locked. A test that reads every file goes through `machines::held_in`.
- When comparing a list of suites to run with the tests a change affects, check both crates: core and the CLI each have a `waiting` suite.
- When a comparison made by hand says two outputs differ, check the script before the product. This time the script had changed one side.

## Phase 7: Track-level User Manual Verification

Complete. A separate agent checked `main` at `5aad25ee`, headless and with temporary data, beside a machine on 0.11.0. All 19 acceptance criteria hold, with no regression against 0.11.0. The journal's T7.1 has the evidence and what wasn't checked.

- A criterion narrower than its requirement lets a gap through. FR-020 says that every printed command runs as printed, while AC-020 asks only about names. So every walk ran inside a repository, and none saw that the advice drops `--workspace` and `--machine`.
- A hands-on run finds what a walk of refusals can't: a write that settles an item without saying so, and a message that contradicts the line under it.

## Phase 8: What the final check found

Built in `832df2dc` to `e5e807ea`. The journal's T8.8 has the evidence of the check by hand. The fixes of review round 1 are in `ebf10107` and `8878fbb2`; they changed FR-010 and AC-065 on usage errors and on the data folder's move (revision 6).

- One builder for every printed command made the place a change in one spot. The fixed commands were the work: texts that wrote a command out by themselves. `advice_is_built` now finds those.
- A table that says which command takes which flag drifts from the parser unless a test compares the two. The test found `workspace link` and `unlink` missing.
- A claim said in two places needs one source. `Error::as_unchanged` sets the mark and writes the words together.
- Text added at a message's end reaches whoever reads the message's end: one test took the last piece between backticks, and another used `ends_with`.
- The test helper that splits a command into words knows single quotes only, so fill in `"<their words>"` first.
- Try each example of a pull request by hand: the first one written for this one was a command that gives no advice.
- One rule for every printed command is wrong for the ones meant for somewhere else. For each, ask where the reader runs it: on another machine, in another workspace, in several, or after this command renamed the workspace.
- What a write brings due is built inside the write, so a change of place belongs there too, and has to go back when the write doesn't commit.
- Read the flags of a printed command as the shell splits them. Counting quotes in a word fails at the first `'` that a value holds.
- A message and a mark set apart can still disagree. The data folder's move had words of its own, and `as_unchanged` added its own after them.

## Phase 9: Track-level User Manual Verification

Complete. A separate agent checked `main` at `c05d6e48`, headless and with temporary data, beside a machine on 0.11.0. AC-060 to AC-067 all hold, with no regression against 0.11.0. The journal's T9.1 has the evidence and what wasn't checked.

- A test that runs what is printed is only as good as its list of failures. `lost` in `advised_commands.rs` counts `USAGE` and `…_NOT_FOUND`, so an advised write without `--session`, refused with `SESSION_REQUIRED`, passed. List the refusals that are expected instead, and let every other one fail.
- One command given for several names must fit each of them. `--session <name>` can't be filled with a name that starts with `-`; `flag_for_listed` writes `--session=<name>` when one does.
- A test that is right on the machine it was written on can fail on another system. Ask what each new test does on Linux and on Windows before the push, from the constant the code itself uses.
