# Incremental Learning: Orc Notes skills for Claude Code, Codex, Antigravity, and Grok Build

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":8,"planRevision":8,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"002a562644a33f64852e9eb28c9bb6a99a474d0fbd223967ba462d6244f8d4c3"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 8
- Plan revision: 8

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | The track adds and changes CLI refusals: `skills install` and `skills remove` without a harness, an unmanaged harness, the shared folder (`SKILL_FOLDER_SHARED`), a file Orc Notes didn't write (`SKILL_FOREIGN_COPY`), the per-harness gate (`SKILL_MISSING_FOR_HARNESS`), stale copies in other skill folders (`SKILL_OTHER_COPY_OUTDATED`), and `NOT_INSTALLED_CLI` with the home folder. | Give exact backticked commands that clear each refusal (`orcnotes skills install --harness <harness>`, `orcnotes skills remove --all`); never let a refusal block `skills install`, `status`, or `remove`, and let `ack` meet only the checks on copies; run each refusal's advice in a test, or pin it where only a person can follow it; name every path and the harnesses that read it in `details`. |

`core-invariant-guards` and `scope-guards-to-the-change` don't apply: the track adds no rule over entries, workflows, or rows that commands change, and the skill gate is a check of files before a write, not an invariant inside a command's transaction.

Reassessed in refresh `20261226`: `actionable-refusals` gained rules on splitting and quoting advised commands, names that start with `-`, test helpers that fill in flags, and wrapped errors, and its install advice covers `.deb`, `.rpm`, and Windows, so its hash moves from `4800e090…` to `002a5626…`. It still applies as the table says: the new refusals name harnesses and paths, so quote them and split them in tests as the pattern now says. The spec and plan are unchanged.

Reassessed in revision 8: `actionable-refusals` still applies, at the same hash, and the table above names the new codes. Advice that names a path must hold for Windows paths too. The two patterns left out still don't apply.
<!-- cadre:pattern-seed:end -->

## Phase 1: Skill folders, a safe home, and the built-in harnesses

### Task observations

- T1.2, T1.3: `skill/folders.rs` holds every folder with its readers. A link at `skills`, `orcnotes`, or the file is refused, so a test that needs one uses `support::link_folder`, which makes a junction on Windows.
- T1.4: `skill::isolation::missing()` says why a build that isn't the installed CLI may not run, and `SETUP` gives the commands. Any test, script, or doc that runs such a build needs all of them, `HOME` included.
- **A test that changes the home must not be able to reach the real one.** The tests give a stand-in for the account's home through `ORCNOTES_TEST_ACCOUNT_HOME`, which only debug builds read; a missing `HOME` is covered by the pure function alone.
- T1.5: the setup prompt sends agents in Antigravity and Grok Build to the installed file by its path, since Claude Code's copy is the only one until phase 2.

### Constraints for later phases

- `SKILL_MISSING` applies only while neither skill folder and no per-project folder holds a copy, never because Claude Code's own folder is empty.
- `README.md` lists the released version's harnesses, and gains the two new ones when a release has them.

### Open questions for later phases

- On macOS, `HOME` spelled through `/System/Volumes/Data/Users/` isn't recognised as the account's home, since the system doesn't resolve that spelling.

## Phase 2: Commands, gate, and skill text for all four

### Task observations

- T2.1: `skill::Place` is one of Orc Notes' own copies, with the harness its advice names. The core's `install` takes a `Place` and rewrites a current copy; the CLI's `install_all` refuses with `NO_CHANGE` instead. The app passes Claude Code's `Place`.
- T2.2: `skill::Copies` holds every copy a write finds, and `Copies::steps` gives what is still to do for a session's harness. Each refusal over a copy ends with those steps, so one refusal is enough after an upgrade.
- T2.2: only a write in a session has a harness: the one `--harness` names on `session start` and `session resume`, else the one the session's record names.
- T2.3: `skill_text.rs` checks what must stay within the skill's first 16,000 bytes, and that the size it gives is within a tenth of the real one.
- **Prettier formats the setup prompt's fixture.** After `ORCNOTES_WRITE_FIXTURES=1`, run it over `setup-prompts.json`, or `check:app` fails.

### Constraints for later phases

- The app still installs, updates, and removes Claude Code's copy only (`claude_copy` in `commands.rs`), and Settings' project copies are still `.claude/skills` only, while the gate reads six folders. Phase 3 changes both.
- At the release that has this, `README.md` and `docs/operations/install.md` drop the bare commands of 0.10.0 and name the four harnesses.

### Open questions for later phases

- A session started in T3 Code passes with either copy, so an agent T3 Code runs as Codex isn't told when only Claude Code's copy is there. The spec accepts that, since the session's record doesn't say which harness T3 Code runs.

## Phase 3: Settings manages both copies

### Task observations

- T3.1: the app's commands take a skill folder's ID, `claude-code` or `shared` (`SkillFolder::id`), and `Host::skills_held` says why a development build may not run them. A desktop test gives the home, the variables, and the accounts' homes through `support::surroundings`, never the real ones.
- T3.2: a Settings row is named for the agents its copy serves, through `harnessNames`, and each of its buttons is described by the row's name, since the two rows' buttons have the same words.
- T3.2: one acknowledgement covers both copies, so Settings says that agents must acknowledge an installed copy only while none has.
- **`app_versions` lists a copy elsewhere only when it isn't current.** It covers every folder the write gate reads, so Settings and the gate can't disagree about which folders count.

### Constraints for later phases

- Phase 4 checks the merged result, and lists that no harness on a real Windows machine has loaded the skill.
- `?skills=foreign` in the browser fixtures shows the foreign row; the other states need no address of their own.

## Phase 4: Track-level check of the merged result

### Task observations

- T4.1: every criterion passes at `5d4c9745`, AC-016 with one exception: `README.md` gives the bare command that the released 0.10.0 takes.
- T4.1: after a review changes the install code, AC-015 needs a new release dry run at the merged commit.

### Constraints for later work

- The release that ships this track changes `README.md` and `docs/operations/install.md` to `orcnotes skills install --all` alone, and the README names the four harnesses.
- No real harness has loaded the installed skill, on any system.
