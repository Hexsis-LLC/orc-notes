# Technology Stack

The owner approved this stack with the setup plan ([decision](../docs/product-decisions.md#build-or-notes-as-a-tauri-desktop-app-and-a-rust-cli-over-sqlite)). Ask the owner before adding a language, framework, or third-party service.

## Runtime and languages

- **Rust** (stable) for the core library, the `ornotes` CLI, and the desktop app's backend.
- **TypeScript** for the desktop app's front end, rendered by the system webview through Tauri.
- **Node.js** (current LTS) for front-end tooling only. Nothing ships or runs on Node.

## Frameworks and libraries

- **Tauri 2:** the desktop app shell. The front end calls Rust only through Tauri commands. Tauri's official updater plugin delivers updates from GitHub Releases, and its deep-link support opens `ornotes://` references.
- **React** with **Vite:** the desktop app's front end.
- **SQLite** through **rusqlite** with SQLite bundled, so no system SQLite is needed.
- **clap:** the CLI's argument parsing.
- **serde / serde_json:** the CLI's `--json` output and Tauri command payloads.

Agents choose other libraries inside this stack. Only the update check and download may use the network ([decision](../docs/product-decisions.md#keep-or-notes-offline-only-and-open-source)); any other library that opens network connections at runtime is off-limits.

## Data and infrastructure

- One SQLite database in the OS app-data folder holds every workspace (one per Git repository, or named for work outside any repository), in WAL mode with a busy timeout so several CLI calls can write at once.
- Every version of every entry is stored in the same database ([ADR 0001](../docs/adr/0001-sqlite-for-workspace-data-and-history.md)).
- Schema migrations are versioned and applied by the core library.
- No servers or cloud services. The only network traffic is the update check (at most once a day) and update downloads, both from GitHub Releases, and one setting turns them off.
- Distribution: one bundle per release, at one version: the desktop app, the `ornotes` CLI it puts on the user's PATH, and the skill. Releases are built and published to GitHub Releases, macOS first.

## Tooling

- **Task** (`Taskfile.yml`): the task runner. `task setup` installs the agent skills today; the first scaffold adds `check` and the tasks it runs.
- **Cargo** workspace, with **rustfmt** and **clippy** (warnings denied).
- **pnpm** for front-end packages.
- **tsc** (`--noEmit`) for type checks, and **Biome** for TypeScript lint and format.
- **cargo test** for Rust tests, and **Vitest** with Testing Library for the front end.

## Version constraints

- Tauri 2.x and React 19.x.
- The Rust toolchain is pinned in `rust-toolchain.toml` when the workspace is scaffolded, and that toolchain is the minimum supported Rust version. The machine today has rustc 1.86.
- Exact dependency versions are pinned through `Cargo.lock` and `pnpm-lock.yaml`, both committed.
- The CLI's commands, flags, and JSON output are a contract with agents: they follow semantic versioning, and a breaking change needs the owner's approval.
- The app, the CLI, and the skill always share one version number.
