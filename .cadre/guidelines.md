# Engineering Guidelines

Start from `AGENTS.md` and the docs it routes to (`docs/README.md`). This file adds the engineering rules specific to OR Notes; it doesn't restate those docs.

## Architecture

- A Cargo workspace with one **core** crate that owns the domain (entries, statuses, transitions, notes) and storage. The **CLI** and the **Tauri app** are thin adapters over it, so every rule lives once, in the core.
- The core enforces the rules agents define. For example, it refuses a move between two statuses that no transition allows, and the CLI and the app both report that refusal the same way.
- The front end reaches data only through Tauri commands backed by the core. It never opens the database itself.
- Every CLI command has a machine-readable output mode (JSON) for agents, alongside readable text for people. Treat that output as a public interface.
- Writes run in SQLite transactions. The desktop app picks up changes other processes make, such as an agent's CLI call, without a manual refresh.
- No code path makes a network request. Tauri's content security policy and capabilities allow only the app's own assets, and the updater plugin isn't installed.
- Rust follows rustfmt's defaults, clippy with warnings denied, and the Rust API Guidelines; Cadre has no Rust styleguide, so these stand in for one.
- Record an engineering choice that is hard to reverse, such as the database schema's shape or the board-scoping model, as an ADR in `docs/adr/`.

## Testing strategy

- Every test is Given/When/Then, written with the `gwt-tester` skill, and asserts only what its name says: follow `docs/development/writing-tests.md`.
- **Core:** unit and integration tests against a temporary SQLite database, covering every status, transition, and note rule.
- **CLI:** integration tests that run the built binary and check its exit codes and JSON output. Pin the CLI's commands, flags, and JSON fields exactly, since agents depend on them.
- **Front end:** component tests with Vitest and Testing Library.
- **Offline:** a test that fails if the Tauri capabilities or CSP allow a remote origin.

## Security and privacy

- Everything stays on the user's machine. No telemetry, analytics, crash reporting, or update checks.
- The database lives where only the user's account can read it.
- Entry text and notes come from agents and can hold anything: render them as text in the webview, never as HTML.
- OR Notes stores no secrets and asks for none.

## Reliability and observability

- A failed write leaves the database as it was: one transaction per command.
- Migrations only move forward, and the core backs the database up before it applies one.
- Concurrent writers wait on SQLite's busy timeout rather than failing at once, and a command that still can't write exits with a clear error and a non-zero code.
- Logging is local only: a `--verbose` flag on the CLI and a log file in the app-data folder for the desktop app.

## Documentation and compatibility

- Docs follow docs-governance: lasting docs in `docs/`, listed in `docs/README.md`; owner decisions in `docs/product-decisions.md`; terms in `GLOSSARY.md`.
- The CLI's commands, flags, and JSON output follow semantic versioning. A breaking change needs the owner's approval and a major version.
- Pull requests are reviewed by a separate agent: follow `docs/agents/review.md`.
- The issue tracker is described in `docs/agents/issue-tracker.md`.

## Repository-specific commands

- `task setup`: install the agent skills in `skills-lock.json`. Run it before you start work.
- Until the scaffold adds them, check your work with the lint, typecheck, and tests for what you changed. The first track that scaffolds the workspace adds `task check`, running rustfmt, clippy, tsc, Biome, `cargo test`, and Vitest, and updates this section and `AGENTS.md`.

## Delivering through Cadre

- Start a phase that runs in the project's own checkout with no `worktreePath` or `branch`. Cadre reads a checkout named that way as a worktree the phase owns, and refuses every quick and revise in the repository until the track completes.
- Record a track's clean review in Cadre in the pull request that merges it. A track merged while still `ready_for_review` keeps its journal holding the checkout, blocks quicks, and can't be archived.
- After a track or quick merges, delete its local branch with `git branch -d`, which refuses a branch that isn't merged. Cadre treats a node whose recorded branch still exists locally as live work, and refuses quicks while it does.
- Compute each handoff source's SHA-256 from the file before you checkpoint, and never record a placeholder hash. A placeholder poisons the learning that later tracks inherit.
- Keep `.cadre/` out of every formatter and pre-commit hook, such as `.prettierignore` or Biome's ignore list: Cadre's receipts check the bytes of its files.
- Before you merge a stacked pull request, check its base. Once the pull request under it has merged, retarget it at the branch that ships, or it merges into a branch nothing ships.
