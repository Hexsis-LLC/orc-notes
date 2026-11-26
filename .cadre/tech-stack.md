# Technology Stack

The owner approved this stack with the setup plan ([decision](../docs/product-decisions.md#build-or-notes-as-a-tauri-desktop-app-and-a-rust-cli-over-sqlite)). Ask the owner before adding a language, framework, or third-party service.

## Runtime and languages

- **Rust** (stable) for the core library, the CLI, and the desktop app's backend.
- **TypeScript** for the desktop app's front end, rendered by the system webview through Tauri.
- **Node.js** (current LTS) for front-end tooling only. Nothing ships or runs on Node.

## Frameworks and libraries

- **Tauri 2:** the desktop app shell. The front end calls Rust only through Tauri commands.
- **React** with **Vite:** the desktop app's front end.
- **SQLite** through **rusqlite** with SQLite bundled, so no system SQLite is needed.
- **clap:** the CLI's argument parsing.
- **serde / serde_json:** the CLI's machine-readable output and Tauri command payloads.

Agents choose other libraries inside this stack. Any library that opens network connections at runtime is off-limits ([decision](../docs/product-decisions.md#keep-or-notes-offline-only-and-open-source)).

## Data and infrastructure

- One local SQLite database, in WAL mode, with a busy timeout, so several agents can write at once. Where it lives, and whether it holds one board per repository, are open questions in `product.md`; the recommendation is one database in the OS app-data folder holding a board per repository.
- Schema migrations are versioned and applied by the core library.
- No servers, no cloud services, no network calls at runtime.
- Distribution: release binaries for the CLI and installers for the desktop app, built locally or in CI once the repository has a remote. Tauri's updater plugin stays off.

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
