# Engineering Guidelines

Start from `AGENTS.md` and the docs it routes to (`docs/README.md`), especially [docs/product/overview.md](../docs/product/overview.md) and [GLOSSARY.md](../GLOSSARY.md). This file adds the engineering rules specific to Orc Notes; it doesn't restate those docs. Name code after the glossary's terms.

## Architecture

- A Cargo workspace with one **core** crate that owns the domain (workspaces, sessions and their harnesses, entries, versions, workflows, statuses, transitions, links, fog items, and global, harness, and workspace instructions with their cadences) and storage. The **CLI** and the **Tauri app** are thin adapters over it, so every rule lives once, in the core.
- The core enforces the rules agents define. For example, it refuses a status change that no transition allows, a "blocked by" link that would make a loop, finishing an entry that holds open fog, is blocked by an unfinished entry, or has unfinished children (by any path, workflow-level changes included), closing a session that holds open fog items or unfinished entries (those in a status outside the done group), a write to another session's entry or fog item, and a command that would change nothing (`NO_CHANGE`). The CLI and the app report a refusal the same way.
- Every change to an entry writes a new version in the same transaction ([ADR 0001](../docs/adr/0001-sqlite-for-workspace-data-and-history.md)). Workflow migrations update every affected entry all at once or not at all, and moving an entry to another session moves the fog items attached to it in the same transaction. An entry can be deleted only once it is finished and holds no open fog, no live child, and no unfinished dependent. Fog items are never deleted: each ends by promotion into an entry or by dismissal with a reason, and every fog change is kept as an event. A fog item moved to another session on its own goes to that session's top level or to an entry there that the agent names.
- The CLI keeps no state between calls. Its settings, including the update-check switch it shares with the desktop app, and its last update-check time live in the app-data folder, and the skill files it installs live in the agent tools' global skill folders. It finds the workspace from the Git repository it runs in (the main worktree's root, so all worktrees share one), or from the workspace name given for work outside any repository, and every session write names its session with `--session`; no environment variable stands in for it.
- Every session write runs through the core's `session_work::session_write` ([ADR 0006](../docs/adr/0006-acknowledgement-model.md)): it refuses while a start or write instruction is pending in the acting session, then while that session holds an overdue entry, then does the work and counts the write. `entry status`, `entry workflow`, `entry move`, and `entry touch` skip the overdue check for the entry they act on, so they can resolve it, and `instructions ack` skips the protocol entirely. A refusal must never block the only command that clears it; ADR 0006's "Exemptions that prevent a deadlock" lists every exemption.
- Every CLI command prints readable text by default and JSON with `--json`. Treat both, and `orcnotes://` references, as public interfaces. Describe a version's changes in text only through `render::describe_changes`, which `changes`, `entry history`, and `session resume` share, so the wording is the same everywhere. Notices print on standard output as `notice:` lines before the output, and a failed write to standard output exits 1.
- Classify every new subcommand in `Command::kind()` in `crates/orcnotes/src/cli.rs` (read, write, or skills). The match has no wildcard, so no command can skip the skill gate.
- Only the installed CLI, the first `orcnotes` on PATH compared by canonical path, refreshes an out-of-date installed skill on its own. Any other build, such as one from a branch, refuses every command with `NOT_INSTALLED_CLI` unless `ORCNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR` are both set, so it never touches the real data or skill. Writes wait for a current skill that `orcnotes skills ack` has acknowledged, and `skills install` refuses to overwrite a newer copy.
- The desktop app's Tauri commands for sessions and entries only read. Its only writing commands manage Orc Notes itself: the skill, versions, and updates. The front end never opens the database itself.
- The desktop app picks up changes other processes make, such as an agent's CLI call, without a manual refresh.
- The front end is a SvelteKit single-page app built with `@sveltejs/adapter-static`: no server-side rendering and no prerendering, so every route runs in the webview and can call Tauri's API.
- The only network traffic is the update check and download from GitHub Releases. Tauri's content security policy and capabilities allow only the app's own assets plus the release endpoint, and the setting that turns updates off stops all of it.
- Rust follows rustfmt's defaults, clippy with warnings denied, and the Rust API Guidelines; Cadre has no Rust styleguide, so these stand in for one.
- Svelte follows Svelte 5's runes and the official [Svelte](https://svelte.dev/docs/svelte) and [SvelteKit](https://svelte.dev/docs/kit) docs, beside `typescript.md`, `javascript.md`, and `html-css.md`; Cadre has no Svelte styleguide, so these stand in for one. `svelte-check` takes the place of `tsc --noEmit` in `typescript.md`.
- `styleguides/react.md` doesn't apply: the stack has no React. It stays only because a Cadre refresh can't remove a styleguide file.
- When you write or change Svelte, use the `svelte` MCP server: read the docs through `list-sections` and `get-documentation`, and run `svelte-autofixer` on every component until it reports no issues or suggestions. Codex loads the server from `.codex/config.toml` only in a trusted project.
- Names come from `orcnotes_core::names`, and the names from before the rename from `names::legacy` only; `scripts/check-names.sh` in `task check` fails on an old name outside `scripts/check-names.allow`, whose every line says why ([ADR 0012](../docs/adr/0012-rename-to-orc-notes.md)).
- The one-time move of the data folder from before the rename is a state machine with one commit point ([ADR 0012](../docs/adr/0012-rename-to-orc-notes.md#the-data-folder-move)): before it, only temporary names, which a successor deletes; after it, nothing is deleted. The CLI runs it after `NOT_INSTALLED_CLI`, and the app only in a release build `scripts/release/build-macos.sh` marked. Its tests kill it at each point and run it again in temporary folders; keep both rules for any change to it.
- Record an engineering choice that is hard to reverse, such as the database schema's shape or the reference format, as an ADR in `docs/adr/`.

## Testing strategy

- Every test is Given/When/Then, written with the `gwt-tester` skill, and asserts only what its name says: follow `docs/development/writing-tests.md`.
- **Core:** unit and integration tests against a temporary SQLite database, covering every workflow, transition, link, session, and versioning rule.
- **CLI:** integration tests that run the built binary and check its exit codes, text, and JSON output. Each runs with `ORCNOTES_DATA_DIR`, `CLAUDE_CONFIG_DIR`, `HOME`, and `PATH` set to temporary folders, with `PATH` holding only an `orcnotes` linked to the built binary. Pin the CLI's commands, flags, and JSON fields exactly, since agents depend on them. Read the lists the skill must cover from the binary, so a new one fails the skill test by itself: `crates/orcnotes/tests/skill_text.rs` reads the top-level commands from `--help`, and the error codes from `ErrorCode::ALL`, but only those from `NOT_INSTALLED_CLI` to `STALE_SESSIONS`. Add a new error code inside that range, or the test won't catch a skill that leaves it out.
- **Front end:** component tests with Vitest and `@testing-library/svelte`, including that no view offers an action on a session or entry.
- **Network:** a test that fails if the Tauri capabilities or CSP allow any remote origin other than the release endpoint.

## Security and privacy

- Workspace data stays on the user's machine. No telemetry, analytics, or crash reporting; update checks send nothing about the user's workspaces.
- The database lives where only the user's account can read it.
- Entry bodies come from agents and can hold anything: render Markdown in the webview without raw HTML, never injected as HTML.
- Orc Notes writes no files into repositories. The skill files it installs live in the agent tools' global skill folders.
- Orc Notes stores no secrets and asks for none.

## Reliability and observability

- A failed write leaves the database as it was: one transaction per command. A refused command leaves no version, event, write count, pending instruction, or acknowledgement. The one exception, a `session close` refused over its close instructions, commits only the pending rows it stores (ADR 0006).
- Migrations only move forward. The core backs the database up to a new file inside the migration's write lock before it applies one, and a failed backup leaves no file.
- Concurrent writers wait on SQLite's busy timeout rather than failing at once, and a command that still can't write exits with a clear error and a non-zero code.
- No check reads the network, so no refusal blocks offline use (ADR 0006). An unavailable network never fails a command: the future update check is skipped, and a newer release it finds needs one acknowledgement per version, not a notice.
- Logging is local only: a `--verbose` flag on the CLI and a log file in the app-data folder for the desktop app.

## Documentation and compatibility

- Docs follow docs-governance: lasting docs in `docs/`, listed in `docs/README.md`; owner decisions in `docs/product-decisions.md`; terms in `GLOSSARY.md`.
- The CLI's commands, flags, JSON output, and references follow semantic versioning. A breaking change needs the owner's approval and a major version; before 1.0, a minor version, as 0.2.0 was for the strict CLI.
- The skill describes the baseline and how to use the CLI. When the CLI changes, update the skill in the same change.
- Pull requests are reviewed by a separate agent: follow `docs/agents/review.md`.
- The issue tracker is described in `docs/agents/issue-tracker.md`.

## Repository-specific commands

- `scripts/bootstrap.sh`: installs every tool `.tool-versions` pins through asdf, each plugin from its pinned repository and commit, needing only asdf, Git, and GitHub CLI. It refuses when `gh` isn't on PATH or still resolves to an asdf shim, since GitHub CLI is a machine prerequisite installed outside asdf ([decision](../docs/product-decisions.md#install-github-cli-outside-asdf)). It refuses, never falling back, when a version is missing or malformed, a plugin comes from another repository, or a pinned tool's command doesn't resolve to asdf's shims, which must come first on PATH. Run it once on a machine before `task` exists; it's safe to run again.
- `task setup`: runs `scripts/bootstrap.sh`, then installs the agent skills in `skills-lock.json`. Run it before you start work.
- `task check`: checks formatting (`cargo fmt --all --check`), runs clippy with warnings denied (`cargo clippy --workspace --all-targets -- -D warnings`), and runs every test (`cargo test --workspace`). Run it before you push. The desktop-app track adds svelte-check, ESLint, Prettier, and Vitest to it.
- `task fmt`: formats the Rust code (`cargo fmt --all`). Run it before you commit, since `task check` stops at the format check.
- `task bench`: builds a release binary and times reads and writes against a workspace of 1,000 entries, failing when reads average 50 ms or more or writes 100 ms or more, or when a timed write didn't take effect. It builds into `CARGO_TARGET_DIR` when that is set. Run it when a change could slow the CLI.
- `task install`: runs `scripts/install-cli.sh`, which installs the `orcnotes` CLI from the checkout into `~/.local/bin` (`cargo install --locked --root ~/.local --path crates/orcnotes`), outside asdf's per-version folders, so it runs from any folder whatever Rust asdf selects there. It refuses unless `~/.local/bin` is on PATH ahead of any other `orcnotes`, naming the one that comes first and the exact steps to remove it, including one installed under any asdf Rust before `task install` existed ([docs/development/setup.md](../docs/development/setup.md)). It also refuses while the CLI from before the rename is in `~/.local/bin`, with the removal command the CLI's own `LEGACY_INSTALL_FOUND` would give.
- Get every tool through asdf, except GitHub CLI, which each machine installs itself ([decision](../docs/product-decisions.md#install-github-cli-outside-asdf)). To add, remove, or upgrade one, change `.tool-versions`, and `plugin_url`, `plugin_ref`, and `tool_commands` in `scripts/bootstrap.sh`, as `docs/development/setup.md` says. Keep `rust-toolchain.toml`'s channel equal to the Rust version in `.tool-versions`. A check that a command comes from asdf accepts its shim and the pinned version's install folder, because asdf puts a tool's install folder first on PATH for the processes that tool starts, as `task` does for `task setup`.
- Read `docs/development/cli.md` before you change `crates/` or `skills/orcnotes/`: it covers trying the CLI against temporary folders and changing its pinned contract.

## Delivering through Cadre

- Start a phase that runs in the project's own checkout with no `worktreePath` or `branch`. Cadre reads a checkout named that way as a worktree the phase owns, and refuses every quick and revise in the repository until the track completes.
- Bring `main` into a track branch by merging it, never by rebasing, so every commit Cadre recorded stays reachable.
- Record a track's clean review in Cadre in the pull request that merges it. A track merged while still `ready_for_review` keeps its journal holding the checkout, blocks quicks, and can't be archived.
- After a track or quick merges, delete its local branch with `git branch -d`, which refuses a branch that isn't merged. Cadre treats a node whose recorded branch still exists locally as live work, and refuses quicks while it does.
- Compute each handoff source's SHA-256 from the file before you checkpoint, and never record a placeholder hash. A placeholder poisons the learning that later tracks inherit.
- Keep `.cadre/` out of every formatter and pre-commit hook, such as `.prettierignore` or ESLint's ignores: Cadre's receipts check the bytes of its files.
- After you integrate parallel work, run `task check` on the merged tree before you push, and chain the push on it (`task check && git push`). Each side passing alone doesn't make the merge pass.
- Give each commit group in a plan its own product commit. A group that only checks or hands off still needs one, because Cadre can't reuse another group's commit as its evidence.
- Before you merge a stacked pull request, check its base. Once the pull request under it has merged, retarget it at the branch that ships, or it merges into a branch nothing ships.
