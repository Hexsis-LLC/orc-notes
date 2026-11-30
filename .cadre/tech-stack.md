# Technology Stack

The owner approved this stack with the setup plan, and on 2026-11-29 chose Svelte 5 with SvelteKit over React for the front end ([decision](../docs/product-decisions.md#build-or-notes-as-a-tauri-desktop-app-and-a-rust-cli-over-sqlite)). Ask the owner before adding a language, framework, or third-party service.

## Runtime and languages

- **Rust** (stable, edition 2024, pinned in `.tool-versions` and `rust-toolchain.toml`) for the core library, the `orcnotes` CLI, and the desktop app's backend.
- **TypeScript** for the desktop app's front end, rendered by the system webview through Tauri.
- **Node.js** (an LTS release) for front-end tooling and agent tooling only: `npx` runs the `skills` CLI and the Svelte MCP server. Nothing ships or runs on Node.

## Frameworks and libraries

- **Tauri 2:** the desktop app shell. The front end calls Rust only through Tauri commands. Tauri's official updater plugin delivers updates from GitHub Releases, and its deep-link support opens `orcnotes://` references, and the old scheme's links from before the rename.
- **Svelte 5** with **SvelteKit** and **Vite:** the desktop app's front end. SvelteKit uses `@sveltejs/adapter-static` in SPA mode: `fallback: 'index.html'`, `ssr = false` in the root layout, and no prerendering, so Tauri serves a static build and `load` functions can call Tauri's API. This is the setup [Tauri's SvelteKit guide](https://v2.tauri.app/start/frontend/sveltekit/) documents.
- **SQLite** through **rusqlite** with SQLite bundled, so no system SQLite is needed.
- **clap:** the CLI's argument parsing.
- **serde / serde_json:** the CLI's `--json` output and Tauri command payloads.
- **similar** (version comparisons), **dirs** (the app-data folder), **percent-encoding** (`orcnotes://` references), **time** (timestamps and `--since` durations), and **pulldown-cmark** (a CommonMark parser, without its default features, that checks a human note's shape in `note_shape.rs`): the core's other libraries. **nix** and **libc** read SQLite's file locks on the data folder from before the rename, without opening its database, on Unix only.
- **assert_cmd:** test-only, for running the built CLI.
- **tempfile:** a dependency of the core, which writes files whole through a temporary file renamed into place, and of every crate's tests, which isolate each test's data folder in a temporary one.

Agents choose other libraries inside this stack. Only the update check and download may use the network ([decision](../docs/product-decisions.md#keep-or-notes-offline-only-and-open-source)); any other library that opens network connections at runtime is off-limits.

## Data and infrastructure

- One SQLite database in the OS app-data folder holds every workspace (one per Git repository, or named for work outside any repository), in WAL mode with a busy timeout so several CLI calls can write at once.
- Every version of every entry is stored in the same database ([ADR 0001](../docs/adr/0001-sqlite-for-workspace-data-and-history.md)).
- Schema migrations are versioned and applied by the core library.
- No servers or cloud services. The only network traffic is the update check (at most once a day) and update downloads, both from GitHub Releases, and one setting turns them off.
- Distribution: one bundle per release, at one version: the desktop app, the `orcnotes` CLI it puts on the user's PATH, and the skill. Releases are published to GitHub Releases, macOS first, and installed through the Homebrew cask `orc-notes` in `Hexsis-LLC/homebrew-tap` ([decision](../docs/product-decisions.md#release-orc-notes-unsigned-through-our-own-homebrew-tap)). `scripts/release/build-macos.sh` builds a release; how and where releases are built and published is the `release-homebrew` track's.

## Tooling

- **asdf:** the one way to get every tool the project needs but one, pinned in `.tool-versions`: Rust, Task, Node.js, and pnpm ([decision](../docs/product-decisions.md#manage-all-project-tooling-with-asdf)).
- **GitHub CLI** (`gh`, for issues, pull requests, and releases): a machine prerequisite each machine installs outside asdf, since 2026-11-30, because asdf's `gh` shim shadowed the owner's own `gh` outside this repository ([decision](../docs/product-decisions.md#install-github-cli-outside-asdf)). `scripts/bootstrap.sh` refuses when `gh` isn't on PATH or still resolves to an asdf shim, which it recognises by the `# asdf-plugin:` marker line asdf writes into every shim.
- `scripts/bootstrap.sh` needs only asdf, Git, and GitHub CLI: it adds each plugin from the repository and commit it pins, installs each pinned version, adds rustfmt and clippy, and refuses when a pinned tool's command doesn't resolve to asdf's shims. A fresh machine also needs a C compiler and linker (Xcode Command Line Tools on macOS), which Rust and the bundled SQLite use and asdf doesn't provide. [docs/development/setup.md](../docs/development/setup.md) gives the steps.
- **Task** (`Taskfile.yml`): the task runner. `task setup` installs the pinned tools and the agent skills, `task install` installs the `orcnotes` CLI into `~/.local/bin`, `task fmt` formats the Rust code and the front end, `task check` runs the front end's checks and build, the names check (`scripts/check-names.sh`, which fails on a name from before the rename outside its allowlist), the format check, clippy, and every test, the desktop crate's through `scripts/test-desktop.sh`, and `task bench` checks the CLI's and the desktop app's response-time targets. [guidelines.md](guidelines.md) says what each runs; always run them through `task`.
- **Cargo** workspace, with **rustfmt** and **clippy** (warnings denied).
- **pnpm** for front-end packages.
- **svelte-check** for type checks of Svelte and TypeScript files.
- **ESLint** with `eslint-plugin-svelte` for lint, and **Prettier** with `prettier-plugin-svelte` for format. Biome's Svelte support is incomplete, so the front end doesn't use Biome.
- **cargo test** for Rust tests, and **Vitest** with `@testing-library/svelte` for the front end.
- **Svelte MCP server** (`@sveltejs/mcp`), agent tooling for writing Svelte: run locally over stdio with `npx -y @sveltejs/mcp`, configured for Claude Code in `.mcp.json` and for Codex in `.codex/config.toml`. It is developer tooling only; the product never uses it.

## Version constraints

- Tauri 2.x, Svelte 5.x, and SvelteKit 2.x.
- `.tool-versions` pins the exact version of every tool and is the source of truth; Node.js stays on an LTS release. `rust-toolchain.toml` pins the same Rust, 1.100.1, with rustfmt and clippy, because rustup reads it; `scripts/bootstrap.sh` refuses to run when the two differ. The workspace's `rust-version` is 1.100: the minimum supported Rust version.
- Exact dependency versions are pinned through `Cargo.lock` and `pnpm-lock.yaml`, both committed.
- The CLI's commands, flags, and JSON output are a contract with agents: they follow semantic versioning, and a breaking change needs the owner's approval.
- The app, the CLI, and the skill always share one version number.
