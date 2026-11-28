# Specification: CLI proof of concept

- Track: `cli-proof-of-concept`
- Type: `feature`
- Revision: 1
- Status: proposed

## Goal and scope

Deliver OR Notes' first code: the `ornotes` CLI proof of concept and its skill for Claude Code, so the orchestrator can install both and track its own work on OR Notes in OR Notes ([decision](../../../docs/product-decisions.md#build-a-cli-proof-of-concept-and-dogfood-it)). It delivers GitHub issue [#3](https://github.com/exaby73/or-notes/issues/3), "CLI proof of concept".

This spec builds on decisions it doesn't reopen: `docs/product-decisions.md` (especially "Build a CLI proof of concept and dogfood it", "Give each session harness-aware instructions", "Give agents a CLI and nothing else", "Version every change to an entry", "Let agents define and evolve their own workflows", "Organise work into resumable orchestration sessions", "Borrow wayfinder's map and fog without its workflow", "Scope workspaces to repositories and keep data out of them", and "Install and update the skill from the CLI"), `docs/product/overview.md`, `GLOSSARY.md`, ADR 0001, and `.cadre/product.md`, `.cadre/tech-stack.md`, and `.cadre/guidelines.md`. Code, commands, and docs use the glossary's terms.

In scope:

- A Cargo workspace with a core crate (`crates/ornotes-core`, the domain and storage) and the CLI crate (`crates/ornotes`, binary `ornotes`), with `rust-toolchain.toml` and a `task check` task.
- The SQLite store, workspace detection, sessions with their harness, agent-defined workflows with enforced transitions and migrations, `ornotes init`, versioned entries with links, fog items, three layers of instructions with cadences, `ornotes://` references, and text and `--json` output on every command.
- The OR Notes skill for Claude Code (`skills/ornotes/SKILL.md`) and `ornotes skills install`, which writes it into Claude Code's global skill folder and refreshes it when the CLI version changes.

The acceptance bar is dogfoodability: the orchestrator runs `cargo install --path crates/ornotes`, then `ornotes skills install`, and tracks its own work with it.

## Functional Requirements

### Workspace and store

- FR-001: All data lives in one SQLite database, `ornotes.db`, in the OS app-data folder under the identifier `com.exaby73.ornotes` (on macOS `~/Library/Application Support/com.exaby73.ornotes/`), the folder Tauri's `app_data_dir` resolves for that identifier, so the desktop app can open the same database later. The environment variable `ORNOTES_DATA_DIR` replaces the folder, so tests and experiments never touch real data. The CLI creates the folder readable only by the user's account.
- FR-002: The core opens the database in WAL mode with a busy timeout of at least 5 seconds and foreign keys on, applies versioned forward-only schema migrations, and copies the database to a backup file in the same folder before it migrates an existing database to a newer schema. The schema's shape is recorded in an ADR.
- FR-003: The CLI finds the workspace from the Git repository it runs in: the root of the repository's main worktree, so every worktree of one repository shares one workspace. It reads the repository layout from the filesystem (`.git` directory, `.git` file, and `commondir`) and needs no `git` binary. `--workspace <name>` on any command selects a workspace by name instead, inside or outside a repository. Outside any repository and without `--workspace`, a command that needs a workspace fails with an error that names both remedies.
- FR-004: Each workspace has a name that is unique on the machine and is a lowercase slug (letters, digits, hyphens). For a repository it defaults to the slug of the main worktree's folder name, with `-2`, `-3`, and so on added when that name is taken; `init --name` sets it. `ornotes workspace list` lists every workspace with its repository path and last activity; `ornotes workspace show` shows the current one.
- FR-005: `ornotes init` creates the current workspace from the **Baseline** (the default), from nothing (`--empty`), or from another workspace's workflows and workspace instructions (`--from <workspace>`). It refuses a workspace that already exists. Every other command on a workspace that doesn't exist yet fails with an error that tells the agent to run `ornotes init`. CLI updates never change an existing workspace's workflows or instructions.
- FR-006: The Baseline is exactly these three workflows and three workspace instructions. Each name below is the exact stored name; "any" means a transition from every status, including statuses added later.
  - `work`: `todo` (to do), `doing` (in progress), `waiting` (waiting), `needs-human` (waiting, needs the human), `done` (done), `dropped` (done). Transitions: `todo`→`doing`, `doing`→`waiting`, `waiting`→`doing`, `doing`→`needs-human`, `needs-human`→`doing`, `doing`→`done`, `done`→`doing`, any→`dropped`.
  - `question`, for a question the orchestrator owes the user: `open` (to do), `asked` (waiting, needs the human), `answered` (done), `dropped` (done). Transitions: `open`→`asked`, `asked`→`answered`, `open`→`answered`, `asked`→`open`, any→`dropped`.
  - `check`, for something to check, test, research, or prototype: `todo` (to do), `doing` (in progress), `done` (done), `dropped` (done). Transitions: `todo`→`doing`, `doing`→`todo`, `doing`→`done`, any→`dropped`.
  - Workspace instructions: "Record every commitment as an entry before you act on it: work, a question you owe the user, or something to check, test, research, or prototype." (cadence: session start or resume); "List the unfinished entries and pick up any that have slipped." (cadence: every 10 writes); "Before you close the session, move or abandon every unfinished entry and resolve every fog item." (cadence: session close).

### Sessions

- FR-007: `ornotes session start <name> --harness <harness>` starts a session in the workspace. Session names are unique within a workspace among sessions that aren't deleted; starting a name that exists fails and points to `resume`. A **Harness** is a lowercase slug such as `claude-code`, `codex`, or `t3-code`.
- FR-008: `ornotes session resume <name>` prints the session's unfinished entries, its fog items, and its 10 most recent versions, and accepts `--harness` to record that the session now runs in another harness. Resuming a closed session fails and points to `reopen`.
- FR-009: `ornotes session list` lists the workspace's open sessions with their harness, last activity, and unfinished-entry and fog counts; `--all` adds closed sessions.
- FR-010: `ornotes session close <name>` closes the session, and refuses while the session holds any fog item or any unfinished entry (one that isn't deleted and whose status is outside the done group), listing each one. `session reopen` reopens a closed session. `session delete` deletes a closed session, hiding it and its entries from every list and query, and `session restore` brings it back.
- FR-011: Every write to a workspace's entries, fog items, workflows, and workspace instructions names its acting session with `--session <name>`, or the `ORNOTES_SESSION` environment variable when the flag is absent; a write with neither, or naming a session that isn't open, fails. The `session` commands name their session as an argument. `init`, global and harness instruction changes, and `skills install` name no session. Each write that names an acting session adds one to that session's write count.

### Workflows

- FR-012: Agents create, rename, and delete workflows, and add, rename, reorder, regroup, mark or unmark as needing the human, merge, and remove statuses. Every status maps to exactly one **Status group**: to do, in progress, waiting, or done. Workflow names are unique within a workspace and status names within a workflow, compared without regard to case.
- FR-013: Agents add and remove **Transitions** between two statuses, or from any status to one status. `ornotes entry status <entry> <status>` refuses a change that no transition allows, and its error lists the statuses the entry can move to. `ornotes entry transitions <entry>` lists them too.
- FR-014: Each workflow change that affects entries maps every affected entry to a status the agent names: removing or merging a status requires the status its entries move to, deleting a workflow requires the workflow and status its entries move to, and `ornotes workflow move-entries` moves every entry in one status of one workflow to a status of another workflow. Each change happens all at once or not at all, every affected entry gets a new **Version**, and the change itself is kept in the workflow's history.

### Entries

- FR-015: An **Entry** has an ID unique within its workspace, of the form `e<N>` (`e1`, `e2`, …, never reused), a title, a workflow and status, a Markdown body, its session, and its creation and last-change times. `ornotes entry add <title> --workflow <workflow>` creates one in the acting session, in the status given by `--status` or else the workflow's first status, with an optional body (`--body <text>`, or `--body-file <path>`, where `-` reads standard input) and optional links.
- FR-016: `ornotes entry edit` changes the title, replaces the body, or appends text to the body (`--append`). `ornotes entry workflow <entry> <workflow> --status <status>` moves an entry to another workflow. `ornotes entry move <entry> --to-session <session>` moves it to another session together with the fog items attached to it, in one transaction.
- FR-017: Every change to an entry, including its creation, edits, status and workflow changes, session moves, links, deletion, and restoration, writes a new whole **Version** in the same transaction, numbered from 1 per entry and recording its time, the acting session, and which fields changed. `ornotes entry show <entry> --version <n>` shows any version, `ornotes entry history <entry>` lists them, and `ornotes entry diff <entry> <from> [<to>]` compares two (the latest when `<to>` is absent), showing changed fields and a line diff of the body.
- FR-018: `ornotes changes --since <point>` lists the entries changed in the workspace, or in one session with `--session`, since a point: an RFC 3339 time, a duration back from now (`90s`, `30m`, `2h`, `3d`), or a version written as `<entry>@<n>` (everything written after that version). Each listed entry shows its latest version and which fields changed.
- FR-019: `ornotes entry list` lists the workspace's unfinished entries with each one's status, status group, session, and last-change time, most recently changed first. Filters: `--session`, `--workflow`, `--status`, `--group`, `--needs-human`, `--parent`, and `--text` (matching title and body); `--all` includes done entries and `--deleted` lists only deleted ones.
- FR-020: Entries **Link** as "part of" (a parent, nested to any depth; one parent per entry), "blocked by", and "related to", through `ornotes entry link <entry> --part-of|--blocked-by|--related-to <entry>` and `ornotes entry unlink`, and through the same flags on `entry add`. The CLI refuses a link from an entry to itself and a "part of" or "blocked by" link that would make a loop. Links may cross sessions.
- FR-021: `ornotes entry delete <entry>` hides an entry from every list and from unfinished counts while keeping its history; `ornotes entry restore <entry>` brings it back. Both write a version. Links to a deleted entry stay, and `entry show` marks the linked entry as deleted.

### Maps and fog

- FR-022: A **Fog item** has an ID unique within its workspace, of the form `f<N>`, a title, and its session, and attaches either to its session's top level or to an entry that has children (`ornotes fog add <title> [--entry <entry>]`). `ornotes fog list` lists them; `fog edit` retitles one; `fog promote <fog> --workflow <workflow> [--status <status>]` turns one into an entry in the same session, part of the entry the fog was attached to, and removes the fog item; `fog move <fog> --to-session <session> [--entry <entry>]` moves one to that session's top level or to an entry there; `fog remove` removes one.
- FR-023: `ornotes map` prints a **Map**: the workspace map by default, one session's map with `--session`, or one entry's map with `--entry`, showing entries nested by "part of", their status, their "blocked by" links, and fog items where they attach.

### Instructions

- FR-024: **Instructions** come in three layers in the same database: global (every session on the machine), harness (every session in one harness), and workspace. `ornotes instructions add <text> --layer global|harness|workspace [--harness <harness>] --cadence <cadence>` adds one, and `instructions edit`, `instructions remove`, and `instructions list` manage them. Each instruction has an ID of the form `i<N>`.
- FR-025: Each instruction has one **Cadence**: `start` (when a session starts or resumes), `every:<N>` (every N writes in a session, for N of at least 1), or `close` (when a session closes).
- FR-026: The CLI adds the instructions that are due to its normal output: on `session start` and `session resume` the `start` instructions; on a write the `every:<N>` instructions whose N divides the session's new write count; and on every `session close`, including one it refuses, the `close` instructions. Due instructions are those of the global layer, the harness layer for the session's harness, and the session's workspace.
- FR-027: `ornotes instructions` prints every instruction that applies to the acting session (or to `--harness` when no session is named), grouped by layer with each cadence, followed by a reference generated from the workspace's live workflows: each workflow's statuses, with their status groups and needing-the-human marks, and its transitions.

### References

- FR-028: `ornotes link` builds **References** and prints them: `ornotes://<workspace>` (workspace), `ornotes://<workspace>/session/<session>`, `ornotes://<workspace>/entry/<entry>`, `ornotes://<workspace>/entry/<entry>/version/<n>`, `ornotes://<workspace>/entry/<entry>/compare/<from>..<to>`, and `ornotes://<workspace>/entries?<filters>` for a filtered view, with the filters of `entry list` as query parameters. Session names and filter values are percent-encoded. The format is recorded in an ADR.
- FR-029: `ornotes show <reference>` prints what a reference names, as the matching read command would, from any directory. It rejects a malformed reference, and one that names something that doesn't exist, with a clear error.

### Output

- FR-030: Every command prints short, readable text by default and JSON with the global `--json` flag. JSON output is one object: on success `{"ok": true, "data": …, "instructions": […], "notices": […]}`, and on failure `{"ok": false, "error": {"code", "message", "details"}, "instructions": […], "notices": […]}`, with stable upper-snake-case error codes such as `TRANSITION_NOT_ALLOWED`. Field names are snake_case and times are RFC 3339 in UTC. The contract is recorded in an ADR.
- FR-031: In text mode, due instructions follow the command's output under an `Instructions due` heading, one line each naming its layer and cadence, and notices go to standard error. Errors go to standard error in text mode and standard output in JSON mode.
- FR-032: Exit codes: 0 on success, 1 when a rule refuses the command or what it names doesn't exist or the database can't be written, and 2 for a usage error. `--verbose` writes diagnostic logging to standard error.

### The skill

- FR-033: The repository holds the OR Notes skill at `skills/ornotes/SKILL.md`, and the CLI embeds it. The skill tells an orchestrator to use OR Notes for every commitment; describes the Baseline; explains how to use the CLI, including sessions and harnesses, entries, workflows and transitions, links, fog, instructions, references, and `--json`; tells the agent to read `ornotes instructions` at the start of each agent conversation, after compaction, and whenever the CLI prints instructions it hasn't acted on; and tells it to look for stale sessions when a new agent conversation starts and ask the user whether to clean them up.
- FR-034: `ornotes skills install` writes the skill to `<claude-config>/skills/ornotes/SKILL.md`, where `<claude-config>` is `CLAUDE_CONFIG_DIR` when set and `~/.claude` otherwise, adding a marker with the CLI's version, and prints the path. `ornotes skills status` prints the installed copy's version beside the CLI's.
- FR-035: On every run, when an installed copy exists and its version marker differs from the CLI's version, the CLI rewrites it and adds a notice saying so. It never creates a copy that isn't installed, and a failed refresh is a notice, never a failed command.

## Non-Functional Requirements

- NFR-001 (offline): OR Notes makes no network connection. The proof of concept has no update check, so no dependency may open a network connection; a test fails if `Cargo.lock` gains an HTTP client crate (such as `hyper`, `reqwest`, `ureq`, `isahc`, or `curl`).
- NFR-002 (one transaction per command): each command runs in at most one database transaction, taken with `BEGIN IMMEDIATE` for writes, so a command that fails leaves the database exactly as it was.
- NFR-003 (concurrency): concurrent CLI calls wait on SQLite's busy timeout instead of failing; a call that still can't write exits 1 with a clear error.
- NFR-004 (start-up and response time): fast enough for an agent to make many calls in one turn. Measured on the owner's Apple-silicon Mac with a release build and a workspace of 1,000 entries: a read (`entry list`, `entry show`) averages under 50 ms, and a write (`entry add`, `entry status`) under 100 ms, over 100 calls each. This proposes the numeric targets `.cadre/product.md` leaves open. The CLI starts no async runtime and checks the schema version with one query before doing work.
- NFR-005 (output contract): the commands, flags, JSON fields, error codes, exit codes, and reference format are public interfaces that follow semantic versioning. Tests pin the command and flag tree and each command's JSON fields exactly, so an addition needs review.
- NFR-006 (no files in repositories): the CLI writes nothing into any repository; its only files are the database and its backups in the app-data folder and the installed skill in Claude Code's global skill folder.
- NFR-007 (privacy): the database folder is readable only by the user's account; the CLI stores no secrets and asks for none.
- NFR-008 (quality gates): `task check` runs `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`, and passes. Every test is Given/When/Then and asserts only what its name says.

## Acceptance Criteria

Each criterion names the requirements it covers. Tests set `ORNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR` to temporary folders.

- AC-001 (FR-001, NFR-006, NFR-007): Given `ORNOTES_DATA_DIR` names an empty temporary folder, when a command creates a workspace, then the database is created in that folder, the folder's permissions allow only the user, and no file is written into the repository.
- AC-002 (FR-002): Given a database at an older schema version, when the CLI opens it, then a backup copy exists in the data folder and the database reports the newest schema version.
- AC-003 (FR-003): Given a repository with a linked worktree, when `ornotes workspace show` runs in the main worktree and in the linked worktree, then both report the same workspace.
- AC-004 (FR-003): Given a folder outside any repository, when a command that needs a workspace runs without `--workspace`, then it exits 1 with an error naming `--workspace` and `ornotes init`; and when it runs with `--workspace <name>` for an existing workspace, then it succeeds.
- AC-005 (FR-005, FR-006): Given a new repository, when `ornotes init` runs, then the workspace holds exactly the Baseline's workflows, statuses, groups, needs-the-human marks, transitions, and workspace instructions; when `ornotes init` runs again, then it exits 1 and changes nothing.
- AC-006 (FR-005): Given workspace A with a custom workflow and a workspace instruction, when `ornotes init --from A` runs in another repository, then the new workspace has A's workflows and workspace instructions and none of A's sessions or entries; and given `ornotes init --empty`, then the workspace has no workflows.
- AC-007 (FR-007, FR-008): Given a session `s1` started with `--harness claude-code` holding an unfinished entry and a fog item, when `ornotes session resume s1` runs, then the output lists the entry, the fog item, and its recent versions, and includes the due `start` instructions.
- AC-008 (FR-010): Given a session with one unfinished entry and one fog item, when `ornotes session close` runs, then it exits 1, names both, and includes the `close` instructions; when the entry moves to a done-group status and the fog item is removed, then `session close` succeeds, and the session can be reopened.
- AC-009 (FR-011): Given an open session, when `ornotes entry add` runs with neither `--session` nor `ORNOTES_SESSION`, then it exits 1 and writes nothing; when it runs with `ORNOTES_SESSION` set, then the entry belongs to that session.
- AC-010 (FR-013): Given an entry in `todo` in the Baseline `work` workflow, when `ornotes entry status <entry> done` runs, then it exits 1 with code `TRANSITION_NOT_ALLOWED` and its details list `doing` and `dropped`; when it moves to `doing`, then it succeeds.
- AC-011 (FR-013): Given a workflow with a transition from any status to `dropped`, when a new status is added and an entry in it moves to `dropped`, then the move succeeds.
- AC-012 (FR-014, NFR-002): Given entries in status `waiting`, when `waiting` is removed with `--move-to doing`, then every such entry is in `doing` with a new version; and when the named target status doesn't exist, then the command exits 1 and no entry or status changes.
- AC-013 (FR-015, FR-017): Given an entry edited twice, when `ornotes entry history` runs, then it lists versions 1 to 3; `entry show --version 1` prints the original body; and `entry diff <entry> 1 3` shows the changed fields and the body's changed lines.
- AC-014 (FR-018): Given entries changed before and after version `e1@2` was written, when `ornotes changes --since e1@2` runs, then it lists only the entries changed afterwards; and given `--since 1h`, then it lists the entries changed in the last hour.
- AC-015 (FR-019): Given done, unfinished, and deleted entries, when `ornotes entry list` runs, then it lists only the unfinished ones, most recently changed first, each with its last-change time; and `--group waiting` lists only entries whose status is in the waiting group.
- AC-016 (FR-020): Given `e2` blocked by `e1`, when `e1` is linked as blocked by `e2`, then the CLI exits 1 and writes nothing; and given `e2` part of `e1`, when `e1` is linked as part of `e2`, then it also exits 1.
- AC-017 (FR-021): Given an entry, when it's deleted, then it's absent from `entry list` and from the session's unfinished count, and `entry history` still lists its versions; when it's restored, then it's listed again.
- AC-018 (FR-016, FR-022): Given an entry with children and a fog item attached to it, when the entry moves to another session, then the fog item belongs to that session too, in the same transaction.
- AC-019 (FR-022): Given a fog item attached to `e1`, when it's promoted with `--workflow check`, then a new entry exists in the same session, part of `e1`, in `check`'s first status, and the fog item is gone; and attaching a fog item to an entry with no children exits 1.
- AC-020 (FR-023): Given a session with nested entries, a blocked-by link, and fog, when `ornotes map --session` runs, then the output shows each child under its parent, the blocking link, and the fog item.
- AC-021 (FR-024, FR-025, FR-026): Given a global `every:2` instruction, a `claude-code` harness instruction with cadence `start`, and a `codex` harness instruction with cadence `start`, when a `claude-code` session starts and then makes two writes, then the start output includes the `claude-code` instruction and not the `codex` one, the first write's output includes no `every:2` instruction, and the second write's output includes it.
- AC-022 (FR-025): Given `--cadence every:0` or an unknown cadence, when `instructions add` runs, then it exits 2 with an error naming the valid cadences and adds nothing.
- AC-023 (FR-027): Given the Baseline, when `ornotes instructions` runs for a session, then the output includes the global, harness, and workspace instructions that apply and a reference that names each workflow, each status with its group, and each transition; and after a status is added, the reference names it.
- AC-024 (FR-028, FR-029): Given an entry with three versions, when `ornotes link` builds each kind of reference and `ornotes show` opens it from a folder outside the repository, then each shows what it names; and a malformed reference, or one naming a missing entry, exits 1.
- AC-025 (FR-030, FR-031, FR-032, NFR-005): Given any command, when it runs with `--json`, then standard output is one JSON object in the success or error shape; a refused command exits 1, and a usage error exits 2; and the pinned command-and-flag tree and JSON fields match the tests exactly.
- AC-026 (FR-033, FR-034): Given `CLAUDE_CONFIG_DIR` names a temporary folder, when `ornotes skills install` runs, then `<folder>/skills/ornotes/SKILL.md` holds the embedded skill with the CLI's version marker; and the skill names every Baseline workflow and status and every top-level command.
- AC-027 (FR-035): Given an installed copy whose version marker is older, when any command runs, then the copy is rewritten with the current version and a notice reports it; and given no installed copy, then no copy is created.
- AC-028 (NFR-002, NFR-003): Given 8 processes each adding 25 entries at once in one workspace, when they finish, then every process exited 0, the workspace has 200 entries with distinct IDs, and each has exactly one version.
- AC-029 (NFR-001): Given the committed `Cargo.lock`, then it names no HTTP client crate.
- AC-030 (NFR-004): Given a release build and a workspace of 1,000 entries, when the benchmark script times 100 reads and 100 writes, then reads average under 50 ms and writes under 100 ms on the owner's Mac.
- AC-031 (NFR-008): Given the finished track, when `task check` runs, then formatting, clippy with warnings denied, and every test pass.
- AC-032 (dogfoodability, final): Given a clean checkout of the track's branch on the owner's Mac, when the orchestrator runs `cargo install --path crates/ornotes` and then `ornotes skills install`, then `~/.claude/skills/ornotes/SKILL.md` exists, and in this repository `ornotes init`, `ornotes session start <name> --harness claude-code`, adding entries, moving them through transitions, linking them, adding and promoting a fog item, reading `ornotes instructions`, building and showing a reference, and closing the session all succeed, so the orchestrator can track its own work in OR Notes.

## Dependencies

None. This is the first track.

## Additional Information

- **Libraries.** Inside the approved stack (Rust, rusqlite with bundled SQLite, clap, serde and serde_json), agents add small libraries that open no network connection, such as `similar` for line diffs, `dirs` for the app-data folder, `percent-encoding` for references, a time library, and `assert_cmd` and `tempfile` for tests.
- **Toolchain.** `rust-toolchain.toml` pins the stable toolchain installed today (1.100.1, with rustfmt and clippy), which becomes the minimum supported Rust version. `.cadre/tech-stack.md` still says the machine has rustc 1.86; the next Cadre refresh corrects it.
- **Cadre context to refresh.** `.cadre/guidelines.md`'s commands section must name `task check`, and `.cadre/` changes only through Cadre. The track drafts that change, and the numeric targets of NFR-004 for `.cadre/product.md`, as a handoff, and the Cadre refresh that follows the track applies them. `AGENTS.md`'s "Check your work" section is updated in the track itself.
- **ADRs.** The track records three choices that are hard to reverse: ADR 0002, the storage location and schema shape (including the app-data identifier, whole-version storage, and how workflows, transitions, and instructions are stored); ADR 0003, the reference format and the entry, fog, and instruction IDs; and ADR 0004, the CLI output contract (JSON envelope, error codes, exit codes, and how due instructions and notices are delivered).
- **Tests in Rust.** Rust's test harness has no `describe` blocks, so tests express Given/When/Then as nested modules (`given_…`, `when_…`) with `then_…` test functions; the track adds this convention to `docs/development/writing-tests.md`.
- **Known limitations, accepted for the proof of concept.** A workspace is keyed by its main worktree's path, so a repository that moves gets a new workspace. Session names can't be renamed.
- **Risks.** Agents depend on the CLI contract from the first dogfood run, so the pinned contract tests and semantic versioning start now. The app-data identifier is shared with the future Tauri app and is costly to change once real data exists.

## Dependent-track impact

- The desktop app track reads this database through the core crate, so it inherits ADR 0002's schema and identifier, ADR 0003's references (which its deep links open), and the core's read API.
- A later track adds Codex to `ornotes skills install` and the warning about an older copy installed inside a project.
- A later track adds update checks, `ornotes update`, and the settings file with the update-check switch, and replaces the offline test of NFR-001 with one that allows only the release endpoint.
- The release-bundling track ships the CLI and skill inside the app bundle at one version.

## Out of scope

- The desktop app, and anything Svelte or Tauri. `task check` gains the front-end checks when that track adds them.
- Update checks, the update-check setting, and `ornotes update`.
- Installing the skill for Codex, and warning when a copy installed inside a project is older.
- Release bundling, signing, and GitHub Releases.
- Moving a workspace when its repository moves, and renaming sessions.

## Approval

Pending the owner's single approval of this specification and its plan.
