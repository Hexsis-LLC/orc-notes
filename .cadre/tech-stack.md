# Technology Stack

The owner approved this stack with the setup plan, and on 2026-11-29 chose Svelte 5 with SvelteKit over React for the front end ([decision](../docs/product-decisions.md#build-or-notes-as-a-tauri-desktop-app-and-a-rust-cli-over-sqlite)). Ask the owner before adding a language, framework, or third-party service.

## Runtime and languages

- **Rust** (stable, edition 2024, pinned in `.tool-versions` and `rust-toolchain.toml`) for the core library, the `orcnotes` CLI, and the desktop app's backend.
- **TypeScript** for the desktop app's front end, rendered by the system webview through Tauri.
- **Node.js** (an LTS release) for front-end tooling and agent tooling only: `npx` runs the `skills` CLI and the Svelte MCP server. Nothing ships or runs on Node.

## Frameworks and libraries

- **Tauri 2** (the 2.13 line: `tauri ~2.13.0`, `tauri-build ~2.8.0`, `@tauri-apps/api` and `@tauri-apps/cli` 2.13.0): the desktop app shell. The front end calls Rust only through Tauri commands. Its deep-link plugin opens `orcnotes://` references, and the old scheme's links from before the rename. The Tauri crates use tilde requirements, so Cargo can't pick a minor version that no longer matches `@tauri-apps/api`.
  - **macOS only:** Tauri's official updater plugin, `tauri-plugin-updater`, delivers updates from GitHub Releases. It is a macOS-only dependency: the Linux app has no updater ([ADR 0014](../docs/adr/0014-linux-release.md)). `objc2` and its AppKit and Foundation crates draw the window's unified title bar and toolbar.
  - **Linux only:** Tauri's `tray-icon` feature with `linux-ksni`, so the tray speaks StatusNotifierItem over the session bus itself (through ksni) and a click on the icon reaches the app; `tauri-plugin-single-instance` with its `deep-link` feature, so a second launch or a link reaches the running app; `zbus`, which asks the session bus whether a bar hosts tray icons; and `glib`, which sets the program name GTK takes the window's Wayland app ID from (`com.hexsis.orcnotes`). The app also sets `WEBKIT_DISABLE_DMABUF_RENDERER=1` first thing in `main` unless the person set it, whatever its value, because WebKitGTK's DMABUF renderer crashes the window where NVIDIA drives the display ([decision](../docs/product-decisions.md#release-orc-notes-for-arch-linux-through-the-aur)).
- **Svelte 5** with **SvelteKit** and **Vite:** the desktop app's front end. SvelteKit uses `@sveltejs/adapter-static` in SPA mode: `fallback: 'index.html'`, `ssr = false` in the root layout, and no prerendering, so Tauri serves a static build and `load` functions can call Tauri's API. This is the setup [Tauri's SvelteKit guide](https://v2.tauri.app/start/frontend/sveltekit/) documents.
- **SQLite** through **rusqlite** with SQLite bundled, so no system SQLite is needed.
- **clap:** the CLI's argument parsing.
- **serde / serde_json:** the CLI's `--json` output and Tauri command payloads.
- **similar** (version comparisons), **dirs** (the app-data folder), **percent-encoding** (`orcnotes://` references), **time** (timestamps and `--since` durations), and **pulldown-cmark** (a CommonMark parser, without its default features, that checks a human note's shape in `note_shape.rs`): the core's other libraries. **nix** and **libc** read SQLite's file locks on the data folder from before the rename, without opening its database, on Unix only.
- **assert_cmd:** test-only, for running the built CLI.
- **tempfile:** a dependency of the core, which writes files whole through a temporary file renamed into place, and of every crate's tests, which isolate each test's data folder in a temporary one.

Agents choose other libraries inside this stack. Only the macOS app's update check and download may use the network ([decision](../docs/product-decisions.md#keep-or-notes-offline-only-and-open-source)); any other library that opens network connections at runtime is off-limits. The Linux tray's session-bus calls are local, not network traffic. ksni is under the Unlicense, so a licence allow-list (issue #47) must allow `Unlicense`.

## Data and infrastructure

- One SQLite database in the OS app-data folder holds every workspace (one per Git repository, or named for work outside any repository), in WAL mode with a busy timeout so several CLI calls can write at once.
- Every version of every entry is stored in the same database ([ADR 0001](../docs/adr/0001-sqlite-for-workspace-data-and-history.md)).
- Schema migrations are versioned and applied by the core library.
- No servers or cloud services. The only network traffic is the macOS app's update check (at most once a day) and update downloads, both from GitHub Releases, and one setting turns them off. The Linux app makes none.
- Distribution: one bundle per release, at one version: the desktop app, the `orcnotes` CLI, and the skill, which both binaries carry. Each version is one GitHub Release on the public repository, holding the macOS build and, from the next version after 0.3.0, the Linux build. Releases are unsigned, built on the owner's own machines with the scripts in `scripts/release/`, and uploaded with the owner's own `gh` login, with no GitHub Actions ([docs/operations/release.md](../docs/operations/release.md)).
  - **macOS:** `build-macos.sh` builds the universal app with the CLI inside it, ad-hoc signed, signs the update archive with the updater key the owner keeps in `~/.orcnotes-release/` (only `packaging/updater/update-key.pub` is committed), and writes `latest.json`, `SHA256SUMS`, and the cask rendered from `packaging/homebrew/orc-notes.rb.in`. `publish-release.sh` uploads a draft release, then publishes it, and `update-tap.sh` pushes the cask `orc-notes` to `Hexsis-LLC/homebrew-tap` ([decision](../docs/product-decisions.md#release-orc-notes-unsigned-through-our-own-homebrew-tap), [ADR 0013](../docs/adr/0013-release-pipeline.md)). `dry-run.sh` and `try-cask.sh` try it all without publishing. The first release, 0.3.0, was published on 2026-11-30.
  - **Arch Linux (x86_64):** `build-linux.sh` builds the app with `tauri build --no-bundle` and the CLI with Cargo, archives the files the package installs as `Orc.Notes_<version>_linux_x86_64.tar.gz` with `SHA256SUMS-linux-x86_64`, renders the PKGBUILD and `.SRCINFO` from `packaging/aur/`, and checks the PKGBUILD's `depends` against the libraries both binaries link. `publish-linux.sh` attaches the two files to the release the Mac build made, never replacing one. `update-aur.sh` copies the rendered PKGBUILD and `.SRCINFO` into `packaging/aur/orc-notes-bin/` to commit, and pushes them to the AUR once the owner has an account. `dry-run-linux.sh` builds the package with plain `makepkg` and installs nothing. The package `orc-notes-bin` installs `/usr/bin/orc-notes`, `/usr/bin/orcnotes`, the desktop file `com.hexsis.orcnotes.desktop`, and the icons ([ADR 0014](../docs/adr/0014-linux-release.md)). `latest.json` stays macOS-only.

## Tooling

- **asdf:** the one way to get every tool the project needs but one, pinned in `.tool-versions`: Rust, Task, Node.js, pnpm, and gitleaks, which scans the repository's history for secrets before each release ([decision](../docs/product-decisions.md#manage-all-project-tooling-with-asdf)).
- **GitHub CLI** (`gh`, for issues, pull requests, and releases): a machine prerequisite each machine installs outside asdf, since 2026-11-30, because asdf's `gh` shim shadowed the owner's own `gh` outside this repository ([decision](../docs/product-decisions.md#install-github-cli-outside-asdf)). `scripts/bootstrap.sh` refuses when `gh` isn't on PATH or still resolves to an asdf shim, which it recognises by the `# asdf-plugin:` marker line asdf writes into every shim.
- `scripts/bootstrap.sh` needs only asdf, Git, and GitHub CLI: it adds each plugin from the repository and commit it pins, installs each pinned version, adds rustfmt and clippy, and refuses when a pinned tool's command doesn't resolve to asdf's shims. A fresh machine also needs a C compiler and linker (Xcode Command Line Tools on macOS, `base-devel` on Arch Linux), which Rust and the bundled SQLite use and asdf doesn't provide. On Arch Linux the desktop app also builds against the system's GTK 3 and WebKitGTK (`webkit2gtk-4.1`), and the release scripts use a few system tools; `build-linux.sh` and `dry-run-linux.sh` name any missing package with the `sudo pacman -S --needed` command that installs it. [docs/development/setup.md](../docs/development/setup.md) gives the steps for both.
- **Task** (`Taskfile.yml`): the task runner. `task setup` installs the pinned tools and the agent skills, `task install` installs the `orcnotes` CLI into `~/.local/bin`, `task fmt` formats the Rust code and the front end, `task check` runs the front end's checks and build, the names check (`scripts/check-names.sh`, which fails on a name from before the rename outside its allowlist), the format check, clippy, and every test, the desktop crate's through `scripts/test-desktop.sh`, and `task bench` checks the CLI's and the desktop app's response-time targets. [guidelines.md](guidelines.md) says what each runs; always run them through `task`.
- **Cargo** workspace, with **rustfmt** and **clippy** (warnings denied).
- **pnpm** for front-end packages.
- **svelte-check** for type checks of Svelte and TypeScript files.
- **ESLint** with `eslint-plugin-svelte` for lint, and **Prettier** with `prettier-plugin-svelte` for format. Biome's Svelte support is incomplete, so the front end doesn't use Biome.
- **cargo test** for Rust tests, and **Vitest** with `@testing-library/svelte` for the front end.
- **Svelte MCP server** (`@sveltejs/mcp`), agent tooling for writing Svelte: run locally over stdio with `npx -y @sveltejs/mcp`, configured for Claude Code in `.mcp.json` and for Codex in `.codex/config.toml`. It is developer tooling only; the product never uses it.

## Version constraints

- Tauri 2.x (2.13 today), Svelte 5.x, and SvelteKit 2.x.
- Linux x86_64 builds target Arch Linux, whose packages the PKGBUILD's `depends` names; other distributions and Windows come later.
- `.tool-versions` pins the exact version of every tool and is the source of truth; Node.js stays on an LTS release. `rust-toolchain.toml` pins the same Rust, 1.100.1, with rustfmt and clippy, because rustup reads it; `scripts/bootstrap.sh` refuses to run when the two differ. The workspace's `rust-version` is 1.100: the minimum supported Rust version.
- Exact dependency versions are pinned through `Cargo.lock` and `pnpm-lock.yaml`, both committed. pnpm refuses a package published within its minimum release age: pin the newest version old enough, and never keep the `minimumReleaseAgeExclude` entries pnpm writes when you pin a newer one.
- The CLI's commands, flags, and JSON output are a contract with agents: they follow semantic versioning, and a breaking change needs the owner's approval.
- The app, the CLI, and the skill always share one version number.
