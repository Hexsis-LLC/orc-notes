# Specification: Agent paper cuts

- Track: `agent-paper-cuts`
- Type: `feature`
- Decides experiment: none
- Revision: 6
- Status: proposed

## Goal and scope

Agents work with fewer needless stops, and nothing slips because of it. Checkpoints ask only about what changed and remember the answer, a refused write can't pass for a success, every command Orc Notes advises runs as printed, and the context check asks for proof. Smaller faults agents filed go with them.

The owner's four answers of 2026-12-28 are in the register ([decision](../../../docs/product-decisions.md#take-the-recommended-options-for-agent-paper-cuts)). Seven delivery phases, one pull request each:

| Phase | Delivers | Issues |
| --- | --- | --- |
| 1 | Checkpoints ask less and remember | #45, #63, #98, #42, #177's listing |
| 2 | A refusal can't be missed | #176, #204, and the skill lines for #179 |
| 3 | Every advised command runs as printed | #225, #407, #197, two items of a comment on #366 |
| 4 | Instructions on several machines | #181, #191 |
| 5 | Small faults | #18, #58, #90, #180, #246, #256 |
| 6 | `--session` on reads, proof, the listing | #363, #379, #65's listing |
| 8 | What the final check (phase 7) found: advice keeps its place, and five texts | None; #432 holds the rest |

**Out:** #426, #427, #428, #431, and #432; #255; #178, which stays open because log lines are never edited; a limit on confirmations in a row, against "Confirm with a note" of 2026-12-14; several outcomes in one settle call, to measure again after phase 1; an `entry add --blocks` flag; a short form of the human note; refusing an `instructions edit` that makes a copy, which FR-032 lists instead.

Words used below: the **step** is an entry's next step. The step's **mark** is the newest log line when the step was last set or confirmed (`next_step_log_mark`). A **confirmation** is `orcnotes entry next <entry> --still-current --note <why>`. A command's **place** is the `--workspace` and `--machine` it was given. A **replay** is a machine applying an operation another machine, or an older release, recorded.

## Functional Requirements

### Phase 1: checkpoints

- FR-001: A checkpoint raises `next_step_stale` for an entry that isn't parked only when a version of it was written after the version that recorded its step being set or confirmed. Versions that change only the deadline or only `touched` don't count. One that changes only the checklist counts only when a log line past the step's mark names the entry, since such a change also settles whether the entry was updated after that line. Log lines don't count by themselves. When times tie, it asks.
- FR-002: What a confirmation has to confirm, and what resolves a pending `next_step_stale` item, stay as they are: a log line past the step's mark counts there, as does any version that counts today. So a confirmation still clears drift, and an item an older release raised over a line is still settled only by a write that settles it there too.
- FR-003: A checkpoint doesn't raise `entry_not_updated` for an entry whose step was set or confirmed since the session's previous checkpoint opened. The next checkpoint asks instead, once, if a line named the entry after its step and the entry still hasn't changed. After that, only new lines count, as today: a line a checkpoint already asked about doesn't come back. The checkpoint after one that raised `blocker_finished` for the entry instead asks about every line past both the step's mark and the last checkpoint that asked, so a question that a finished blocker displaced comes at the next checkpoint. When the checkpoint before the previous one is missing, the question may come twice and is never lost. A session's first checkpoint works as today.
- FR-004: A checkpoint doesn't raise a `log_line` item when the line names a live, unfinished entry whose step's mark is at or past the line. Rows are compared, never times. Every other line with neither a follow-up nor `--no-promise` is raised as today.
- FR-005: `next_step_stale` takes no `--outcome`. Its item offers a new step, the confirmation, and parking. `checkpoint settle --outcome still-current` naming such items is refused with `INVALID_INPUT`, settles nothing, and gives the exact `orcnotes entry next <entry> --still-current --note <why> --session <session>` for each. The refusal of an outcome an item doesn't take gives the commands first, then why, and says that one outcome must suit every item only when more than one was named. A replay still accepts it.
- FR-006: `blocker_finished` keeps `still-current` and refuses it without `--note`, as the skill already says. A replay accepts it without one.
- FR-007: Each checkpoint item says which outcomes its kind takes: `outcomes`, a list that may be empty, in every JSON form of an item (the checkpoint commands, `CHECKPOINT_PENDING`'s details, `session resume`, `session show`, and the app's read), and in text "takes no --outcome" where the list is empty. When an outcome is refused for a `drifting` item, the refusal gives the confirmation too.
- FR-008: Drift is unchanged: it counts log lines, and holds the entry at the workspace's threshold.

### Phase 2: refusals

- FR-010: In text, the last line of every refusal, on standard error and after everything else the command prints on either stream, is `REFUSED <CODE>: nothing was changed.` when the command committed nothing, and `REFUSED <CODE>.` when it did or can't tell. A usage error (exit 2) ends the first way, with `USAGE`. `--help` and `--version` have no such line, and neither has output that couldn't be written, which isn't a refusal. What this machine records about a refusal, its refusal log row, FR-012's marker, and the context check's print, isn't a change. Neither is what any command does as it starts: moving the data folder, refreshing the skill, renumbering this machine's instructions, and applying other machines' changes. Additional Information lists the refusals that commit. A message never says that nothing was changed when the last line doesn't. A command of several steps, on skills, sync, or updates, makes the claim in both where it knows that no step changed anything, and in neither where it can't tell. Its usage errors (exit 2) make it in the last line only, since their message is the argument parser's. When the data folder can't be moved, or its move can't finish, both make the claim where the move knows that it changed nothing, and neither does otherwise, whatever the command.
- FR-011: A repeated hold stays one line, which starts with FR-010's text and goes on with today's pointer, except `CONTEXT_CHECK`, whose repeat prints the whole list again, and the instructions to prove (FR-051), before the last line. The text form drops the line `repeated: false`. JSON keeps `repeated`.
- FR-012: After a write that names a session is refused and committed nothing, a usage error with a readable `--session` included, the machine keeps a marker for the session: how many were refused since the last one shown, and the newest one's code, command name without arguments, and time. The session's next command that succeeds, a read included, prints one notice from it and clears it: `notice: 2 writes in this session were refused and changed nothing, the last of them entry status (CHECKPOINT_PENDING).` In JSON it's one more line in `notices`.
- FR-013: The marker never syncs, goes in no full copy, holds no argument or text, goes with its session's removal and its workspace's deletion, and never makes a command fail. A usage error whose session can't be read leaves none.
- FR-014: The skill says never to filter or discard a write's output, to read its exit code, and to write `--session=<name>` as one word when the flag is kept in a shell variable. This settles #179.

### Phase 3: advised commands

- FR-020: Every command Orc Notes prints or returns, in a refusal, a notice, a checkpoint item, or JSON, runs as printed whatever the names in it hold: spaces, quotes, `$`, backticks, or a leading `-`. All of them are built through the core's `renamed` helpers. A command whose names need no quoting prints as today. A printed command also keeps the running command's place: one that acts in or reads a workspace carries the `--workspace` the running command was given, and one that reads and takes `--machine` carries the `--machine` too. A write never gains `--machine`, since it can't take it. A command that already names a workspace or a machine keeps its own, and one to run on another machine gains neither. After `workspace rename`, the new name is carried. With neither flag given, nothing changes. What is stored or synced never holds a place: no checkpoint item, instruction, operation, or refusal log row. A workspace that another machine's copy lacks is refused without advice to `init` one here.
- FR-021: `--machine <name>` or `--workspace <name>` that Orc Notes adds to a command goes before the first `--` (#407).
- FR-022: `workspace delete`, by a person, of a workspace only another machine has is refused with `WORKSPACE_ON_OTHER_MACHINE` in place of `WORKSPACE_NOT_FOUND`, and says to delete it on that machine (#197). An agent is still refused first with `HUMAN_ONLY`.
- FR-023: `STALE_SESSIONS` and the `session delete` refusal put `--` before a session name that starts with `-`. `session keep` given one name twice is refused with `INVALID_INPUT` naming it, and keeps nothing; a replay isn't refused for it.

### Phase 4: instructions

- FR-030: `instructions add` refuses an exact copy of a live instruction that applies here: same layer, harness, machine, workspace, cadence, and text. The code is the new `INSTRUCTION_EXISTS`; the refusal names the instruction and its machine, and adds nothing. The same holds where a friction settlement adds an instruction. A replay isn't refused.
- FR-031: The refusal compares nothing looser than that: another cadence, machine, or wording is another instruction.
- FR-032: `instructions` and `instructions list` mark each live instruction that is an exact copy of another that applies here, however it came to be, such as `same as i70 from MacBook Pro; remove one`. JSON gains `same_as`, the other's ID or null.
- FR-033: The five texts that say another machine's instructions apply only there (`instructions list --all-machines`, `sync connect` in the CLI and the sync client, Settings › Sync, and the skill) say what is true: global and harness instructions apply on every connected machine, machine instructions on theirs, and global friction policies only on their own machine.
- FR-034: In `instructions list --all-machines --json`, the `owner` of another machine's own global, harness, and machine instructions names that machine instead of `null`.

### Phase 5: small faults

- FR-040: `orcnotes map` prints only unfinished blockers. JSON keeps `blocked_by` and gains `blocked_by_open` (#18).
- FR-041: `scripts/check-names.sh` also reads files Git doesn't track yet and doesn't ignore (#58).
- FR-042: `orcnotes retro` counts distinct context-check holds, not refused writes, and labels a harness instruction with its harness, as other lists do (#90).
- FR-043: Time left, such as `in 2d`, rounds to the nearest unit. Ages still round down (#90).
- FR-044: `orcnotes entry human-note --template` prints the note's six headings with their guidance, needs no entry, session, or workspace, and goes with no other argument. The note flags' help and `HUMAN_NOTE_REQUIRED` name it (#180).
- FR-045: `friction add`, and `checkpoint settle --friction-key`, refuse a key that is new in the workspace and equals an existing one but for an `area:` prefix that only one of them has. The code is the new `FRICTION_KEY_EXISTS`, and the refusal gives the command with the existing key. Two different prefixes are two causes. A replay isn't refused (#246).
- FR-046: Unlinking a finished or deleted wake trigger leaves the entry's staleness clock where the end of its park put it: the last check becomes the later of itself and the trigger's end. The live rule and the retro agree (#256).

### Phase 6: reads, proof, and rules

- FR-050: Every command of kind read that refuses `--session` today accepts it, checks that the session exists and isn't deleted in the workspace the command names or runs in (with `--machine`, in that machine's copy), and prints what it prints without the flag. That includes reads that name a session or an entry themselves. A name no session has is refused with `SESSION_NOT_FOUND`, and where there is no workspace to check in, with today's refusal for that. A read that already takes the flag goes on using it as today, such as `entry list`, `fog list`, `log`, `changes`, `map`, and `waiting`, which print only that session's work. Commands that neither read nor act in a session, such as those on skills, sync, and updates, still refuse the flag. Help says what the flag does on each read.
- FR-051: A plain `session check` and the `CONTEXT_CHECK` refusal name the instructions to prove, two of those listed, by ID, and `--have-all` needs `--last-words <id>=<words>` for each: its last five words. JSON gains `prove`, the IDs, and `prove_words`, 5.
- FR-052: An instruction the list prints whole, by the same count the list uses, is never asked about, and only such an instruction is exempt. An instruction's last five words are the last five that hold a letter or a digit, or all of them when it has fewer. Instructions with none of those words among the printed ones are picked first, and the others only when fewer than two of the first kind apply. One whose unprinted part has no letter or digit proves nothing, which is accepted. Two with the same text are never both picked. With one to pick, one is asked; with none, `--have-all` works as today.
- FR-053: The pick stays the same for one context check, on every print, and changes with the next. The agent can't choose it.
- FR-054: An answer is right when its letters and digits, with case, spaces, punctuation, and every other character ignored, are the end of the instruction's, and at least as long as those of its last five words. So a quote or backtick a shell drops doesn't matter, and giving more than five words is fine.
- FR-055: `--have-all` with a proof missing or wrong is refused with `CONTEXT_CHECK`. The refusal names the instructions whose proof is missing or wrong, says how many words are asked and how they're compared, and gives `--reload` as the one command that clears the check for an agent that can't give them, since an agent that lacks one instruction's words may lack every instruction. It doesn't name `--missing`. It never prints the words, how many matched, or the text. `--last-words` for an instruction not asked about is refused with `INVALID_INPUT`; without `--have-all` it's a usage error.
- FR-056: Nothing about the proof is stored, logged, or synced: not the answer, the pick, or that one was wrong beyond the refusal log's usual row. The `session.check` operation is unchanged, and a replay asks for no proof. `--missing`, `--reload`, `session resume`, and "print first, then answer" are unchanged: the plain `session check` and the first refusal go on offering `--missing`, for an agent that knows which instructions it lacks. A repeated refusal offers `--have-all` with the proof and `--reload`, and doesn't name `--missing`, in text and in JSON. A refusal already knows that it's a repeat, so nothing is stored for this. `--missing` works as today whenever it's given.
- FR-057: `workflow show` and `instructions` list each workflow's unfinished statuses with no check-within rule, with the command that sets one. JSON gains `no_check_within`. Nothing is refused over it, and no rule gets a default. The skill recommends times for each kind of status (#65).
- FR-058: Every place that prints or teaches `--last-words` (the prints, the refusals, help, and the skill) shows its value in single quotes, `--last-words '<id>=<words>'`, and says why: inside double quotes a shell runs what is in backticks and expands `$`, so an instruction's words could run as a command. It also says to leave an apostrophe out, which FR-054 allows, since one ends a single-quoted value.

### Phase 8: what the final check found

- FR-060: `instructions list --machine <machine> --workspace <workspace>` finds the workspace by name in that machine's copy, inside a repository as outside one, as `entry list` does.
- FR-061: A write that settles checkpoint items says so, in the lines `checkpoint settle` prints: `Settled <item> as resolved.` for each, then what its session's checkpoint has left and the next command, or that it's fully settled. They come straight after the write's own text, before anything due. An item of another session's checkpoint gets the first line only. In JSON the envelope gains `settled`, null when the write settled none. A write that settles nothing prints what it prints today.
- FR-062: `HUMAN_NOTE_INVALID` names each of the template's comments left in the note once, and prints the template only when a heading is missing, empty, or wrong. Its JSON details stay as they are.

## Non-Functional Requirements

- NFR-001: No schema step, no new sync operation, no new body version, and no new field in an operation or its effects. A machine on 0.7.0 to 0.11.0 keeps applying a newer machine's work, and a newer one theirs, with no copy stopped.
- NFR-002: Every new refusal in the core is skipped in a replay, and `crates/orcnotes/tests/replay/pages.rs` gains a case for it.
- NFR-003: `--json` only gains fields. New codes: `INSTRUCTION_EXISTS`, `FRICTION_KEY_EXISTS`. New envelope field: FR-061's `settled`. Changed code: FR-022's. Changed strings: a `next_step_stale` item's `alternatives`, quoting inside commands, and refusal messages.
- NFR-004: Guardrails work through the CLI alone: no harness hook and no block in a harness's instruction file. Where a command is unclear, it's refused, never guessed.
- NFR-005: Nothing can be forgotten that is caught today, but for the one case the owner accepted. The table under Additional Information is the contract, and phase 1's tests cover each row.
- NFR-006: Opening a checkpoint isn't measurably slower. `task bench` runs before and after phase 1, with both results in the pull request.
- NFR-007: Tests are Given/When/Then as `docs/development/writing-tests.md` asks. Where a rule has a small state space, a test walks all of it (FR-001 to FR-004, FR-020, FR-045, FR-046, FR-052, FR-054).
- NFR-008: Agents run every check, headless, with temporary data. The owner runs none.

## Acceptance Criteria

- AC-001: An entry named by one or two log lines since its step was set, with no version since, isn't raised as `next_step_stale`. One edited since is, and so is one whose checklist changed since when a line past the step's mark names it. After a confirmation it isn't raised again until another edit (FR-001, FR-005).
- AC-002: A test over every order of up to five events (set step, confirm, edit, touch, change the checklist, change the deadline, name in a line, finish a blocker, open a checkpoint) finds the items FR-001 to FR-003 give, that three lines still make the entry drift, and that a confirmation clears every pending `next_step_stale` item. The clock in it never goes back.
- AC-003: A line named after a fresh step raises nothing at the next checkpoint, `entry_not_updated` at the one after when the entry hasn't changed, and nothing at the third (FR-003).
- AC-004: A line is skipped or raised as FR-004 says for every mix of: names no entry, a finished, a deleted, or an unfinished one, with a step from before, with, or after the line.
- AC-005: `--outcome still-current` on a `next_step_stale` item is refused, and running each command the refusal gives settles the items (FR-005). On `blocker_finished` it needs a note (FR-006).
- AC-006: Operations recorded by 0.7.0 to 0.11.0 that settle both kinds with `still-current` and no note apply on the new build. The operations the new build records keep the form those releases read, and a 0.11.0 build applies them (NFR-001).
- AC-007: Every JSON form of an item carries `outcomes`, and the app's contract tests pass with it (FR-007).
- AC-010: For each error code, a refusal's last line with both streams joined is FR-010's, also when due instructions are printed with it. The first `session close` refused over a close instruction ends with `REFUSED INSTRUCTIONS_PENDING.`, and the instruction is pending afterwards; closing again before it's acknowledged ends with the claim. A repeated hold prints one line, except `CONTEXT_CHECK`, whose repeat names the same instructions to prove.
- AC-011: After two refused writes with their output discarded, the session's next successful command shows the notice once, and the one after shows none. The first refused close of AC-010 sets no marker. The marker is in no operation and no full copy (FR-012, FR-013).
- AC-020: In a session named `-Release 0.9`, with a workspace, workflow, status, machine, and friction key whose names need quoting, each refusal's commands parse, and run where a test can run them (FR-020, FR-021, FR-023).
- AC-021: A person's `workspace delete` of another machine's workspace gives FR-022's refusal.
- AC-030: Adding a copy of another machine's global instruction is refused and names it; a different cadence is accepted; two copies that came by sync are marked both ways (FR-030 to FR-032).
- AC-031: The five texts and `owner` read as FR-033 and FR-034 say.
- AC-040: Each of FR-040 to FR-046 has a test that fails on `47cc1c9e`.
- AC-050: Each read that refuses the flag today, with a real session, prints what it prints without the flag, and with a made-up one is refused. Each read that takes it today prints what it printed before with a session named, so `entry list --session a` still prints only `a`'s entries. Each command FR-050 leaves out still refuses (FR-050).
- AC-051: An agent that holds only the printed first words can't clear the check with `--have-all`, whichever instructions apply, but for those FR-052 accepts. One that holds the texts can, also after a shell has dropped quotes (FR-051 to FR-055). With five instructions applying, the refusal of a wrong proof gives `--reload` and no `--missing` command. When a write is refused, a proof then fails, and the write is run again, the first refusal names all three answers, and the repeat names `--have-all` with `--last-words` and `--reload` but not `--missing`, in its text and in its JSON (FR-056).
- AC-052: After a wrong proof and a right one, the words given are in no file of the data folder and no operation (FR-056).
- AC-053: The listing shows an unfinished status without a rule, and drops it once the rule is set (FR-057).
- AC-054: An instruction that ends with a backticked command, a `$` word, and a word with an apostrophe is proved by the form the refusal shows, run through a shell with the apostrophe left out, and nothing in it runs (FR-058).

- AC-060: From outside any repository, with `--workspace`, a walk of refusals, checkpoint items, notices, and what a write leaves due finds that every printed and returned command that uses a workspace carries the flag, and runs there where a test can run it. From inside the repository with neither flag, the same walk prints what it prints today (FR-020).
- AC-061: Refused reads of another machine's copy, inside and outside a repository, advise reads that carry both flags and print that machine's work, and writes that carry no `--machine`. An unknown workspace there gets no advice to `init` (FR-020, FR-021).
- AC-062: After both walks, no file of the data folder holds the place in a stored command, and no operation holds it. No command that uses a workspace is written in the source past the one place that adds it (FR-020, NFR-001).
- AC-063: Inside a repository, `instructions list` with both flags prints what it prints outside one (FR-060).
- AC-064: A write that settles one item, the last item, several items, or none prints and returns what FR-061 says, in the order the skill gives.
- AC-065: Every refusal of the skills, sync, and update commands, but a usage error, makes the claim in both its message and its last line, or in neither. A usage error of theirs makes it in its last line only. A data folder that couldn't be moved is refused with the claim in both when the move fails before its commit, and in neither when it fails after, for each kind of command. `sync connect` without a yes, and `skills ack` with nothing to do, make it in both (FR-010).
- AC-066: A note with only the template's comments left is refused naming each once, with no template; one with a heading missing too gets the template (FR-062). The refusal of one item's outcome starts with its command and says nothing of several items (FR-005).
- AC-067: With a stale session whose name starts with `-`, each command `STALE_SESSIONS` prints has its `--`, and runs with that name filled in (FR-023).

## Dependencies

None.

## Experiment dependencies

None: no experiment track exists.

## Approach

See [design.md](design.md).

## Additional Information

Each way an entry or a promise can be forgotten today, and what catches it after phase 1:

| How it's forgotten | Caught today by | After phase 1 |
| --- | --- | --- |
| The entry changed and its step wasn't looked at | `next_step_stale` | The same (FR-001) |
| The log names the entry and the entry isn't updated | `entry_not_updated` | The same; one checkpoint later when the step was fresh (FR-003) |
| The log names it, then its checklist changes and its step isn't looked at | `next_step_stale` | The same, since the line makes the checklist change count (FR-001) |
| The log names it, then its deadline changes | `entry_not_updated`, since a deadline doesn't count as an update | The same; one checkpoint later when the step was fresh (FR-003) |
| The log keeps naming it and the step stands still | Drift at 3 lines | The same (FR-008) |
| It's confirmed or answered without a look | Nothing; any number in one call, with no note | One entry per command, with a note kept in its history (FR-005) |
| It was only touched | `next_step_stale`, at each checkpoint | A touch says it was checked. The log, drift, and its check-within rule still catch it |
| Its blocker or wake trigger finished | `blocker_finished` | The same, with a note (FR-006) |
| It's overdue, lost its step, waits on a person in a wrong status, or its park, deadline, or checklist is due | Their own kinds and holds | The same |
| Nobody names or changes it | Its check-within rule, if set; closing the session | The same, and phase 6 lists statuses with no rule |
| It moved to another session | `next_step_stale` there, since a move writes a version | The same |
| A line's promise is in no entry | `log_line` | The same (FR-004) |
| A line's promise belongs to a finished or deleted entry, or to one whose step is older than the line | `log_line` | The same |
| A line's promise is in an unfinished entry's newer step | `log_line` | That entry, by the rows above |
| A line names an entry with a newer step, and promises something else | `log_line` | **Nothing.** The owner accepted this (1 of 405 lines hid a promise). The skill says to use `--follow-up` |
| A line is wrongly declared `--no-promise` | Nothing | The same |

Refusals that commit something (FR-010), found by reading how each command writes:

- The first `session close` refused over close instructions it hasn't stored yet. It stores them as pending, and on a connected machine records an operation. Closing again before they're acknowledged commits nothing. This is the only session write of the kind.
- Commands on skills, sync, and updates, which take several steps, so an earlier one can stand when a later one fails. Each of their refusals that comes before any step has changed something says so itself, and then its last line makes the claim; every other one leaves it out.
- Any command that fails after its write committed, such as a person's `workspace delete` when the database can't be used straight after. It's rare, and never one of the CLI's own rules.

Known rare case: if the machine's clock is set back after a step is set, an edit made before the clock catches up can raise a `next_step_stale` item that a confirmation doesn't settle, since what counts as confirmed goes by times. Parking or finishing the entry settles it, and so does a new step once the clock has caught up. Settling it at once would need a second rule for what resolves an item, and releases to 0.11.0 would skip that confirmation when they apply it, so their copy would miss its version.

Risks: a confirmation counts as a session write and a settle doesn't, so confirming many entries brings the next checkpoint sooner; with far fewer questions this should cost less than today. The retro's count of `still-current` falls for the same reason, and the skill's retro section says so.

The owner's answer 1 covers a step the log "just mentioned". `entry_not_updated` asks something else, whether the entry was updated after a line, so FR-003 delays it instead of dropping it. Dropping it would leave one line after a fresh step with nothing to catch it.

## Dependent-track impact

`sync-service` and `workspace-locations` aren't changed: no operation, schema, or stored form changes. `harness-agent-skills` is complete.

## Approval

Pending.
