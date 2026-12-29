# Set Up a Machine

How to go from a fresh machine to a passing `task check`, what CI checks, and how to change the tools Orc Notes pins. asdf installs every tool the project needs ([decision](../product-decisions.md#manage-all-project-tooling-with-asdf)), except GitHub CLI, which each machine installs itself ([decision](../product-decisions.md#install-github-cli-outside-asdf)), and Docker, which the Linux release build and its dry run need, and which the machine that builds them installs itself ([decision](../product-decisions.md#require-docker-to-build-the-deb-and-rpm)). asdf doesn't run on Windows, where the pinned versions are installed by hand ([Build on Windows](#build-on-windows)). Read this before you set up a machine, or add, remove, or upgrade a tool.

## What you need first

- **asdf** 0.16 or later (tested with 0.20.2), with its shims folder **first** on your `PATH`, ahead of Homebrew, `~/.cargo/bin`, and any other folder that holds a pinned tool. [asdf's getting-started guide](https://asdf-vm.com/guide/getting-started.html) shows how to add it. The shims folder is `$ASDF_DATA_DIR/shims`, or `~/.asdf/shims` by default.
- **Git.**
- **GitHub CLI** (`gh`), which agents use for issues and pull requests ([issue-tracker.md](../agents/issue-tracker.md)). Install it outside asdf, from [cli.github.com](https://cli.github.com) or with your platform's package manager, such as `brew install gh`. asdf doesn't manage it, because asdf's `gh` shim comes first on `PATH` and, in every folder outside this repository, fails with "No version is set for command gh" instead of running the machine's own `gh` ([decision](../product-decisions.md#install-github-cli-outside-asdf)). A machine that ran an earlier `scripts/bootstrap.sh` has asdf's `github-cli` plugin; run `asdf plugin remove github-cli` to remove it and its shim.
- **Basic Unix tools:** bash, curl, tar, unzip, awk, and sed. asdf's plugins download each tool with curl.
- **A C compiler and linker.** Rust links through the system's `cc`, and rusqlite compiles SQLite from source. On macOS, install the Xcode Command Line Tools (`xcode-select --install`); on Arch Linux, `base-devel`, with the other packages in [Develop on Linux](#develop-on-linux). asdf doesn't provide them.

## Set up

```sh
git clone https://github.com/Hexsis-LLC/orc-notes.git
cd orc-notes
scripts/bootstrap.sh
task setup
task check
```

1. `scripts/bootstrap.sh` needs only asdf, Git, and GitHub CLI. It refuses when `gh` isn't on `PATH`, or when it resolves to asdf's shim. Then it adds each asdf plugin `.tool-versions` names from its pinned repository and commit, installs each pinned version, and adds Rust's rustfmt and clippy components. Then it checks that each tool's commands, such as `cargo`, `task`, and `node`, resolve to asdf's shims. It refuses, naming the problem, when a plugin comes from another repository, a version is missing, or another folder on `PATH` shadows a pinned tool. It's the only step before `task` exists, and it's safe to run again.
2. `task setup` runs `scripts/bootstrap.sh` again, which finds everything installed, then installs the agent skills ([manage-agent-skills.md](manage-agent-skills.md)), then downloads the headless Chromium the desktop app's layout tests run in (`pnpm exec playwright install chromium --only-shell`, into Playwright's own cache, never into the repository). Run it before you start work in any checkout.
3. `task check` checks formatting, runs clippy with warnings denied, and runs every test, the desktop app's layout tests included ([desktop-app.md](desktop-app.md#check-every-layout)).

## Develop on Linux

Orc Notes is developed and released on Arch Linux (x86_64) as well as macOS. The desktop app builds against the system's GTK and WebKitGTK, and the release scripts use a few system tools, none of which asdf provides. On Arch, install them once:

```sh
sudo pacman -S --needed base-devel webkit2gtk-4.1 gtk3 libsoup3 librsvg openssl curl file desktop-file-utils xdg-utils hicolor-icon-theme
```

`base-devel` brings the compiler, `pkgconf`, `binutils`, and `fakeroot`, which the Linux release build and its dry run use.

The Linux release build and its dry run also install the `.deb` and the `.rpm` in clean containers to check them, so the machine that builds a release needs Docker, run without `sudo` ([decision](../product-decisions.md#require-docker-to-build-the-deb-and-rpm)). `task check` doesn't need it, and GitHub's runners, which build releases, have it. On Arch, the owner installs it once, then logs in again so the group applies:

```sh
sudo pacman -S --needed docker
sudo systemctl enable --now docker.service
sudo usermod -aG docker "$USER"
```

`docker info` then works without `sudo`. The containers are removed when each check ends; `docker image prune` removes the images they leave.

The layout tests' headless Chromium also needs a few libraries GTK doesn't bring. Install them once:

```sh
sudo pacman -S --needed nss alsa-lib libcups mesa
```

If the browser still can't start, Playwright's error names the library it's missing. Playwright doesn't support its WebKit build on Arch, so `task check` runs the layout tests in Chromium only. `scripts/release/build-linux.sh` and `dry-run-linux.sh` name any package still missing with the `sudo pacman -S --needed` command that installs it, and install nothing themselves.

**Keep real data out of reach.** On Linux the app's data folder is `~/.local/share/com.hexsis.orcnotes`, which comes from `XDG_DATA_HOME`, and GTK and WebKit also read and write the other XDG folders. So a test, a build, or an app you start by hand to try something must not use your real ones:

- `task check` runs the desktop app's tests through `scripts/test-desktop.sh`, which points `HOME`, every `XDG_*` folder, `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `GROK_HOME`, `ORCNOTES_DATA_DIR`, and the session bus inside a file, and puts stand-ins that open nothing first on `PATH`.
- When you run the app or the CLI by hand against other data, set `ORCNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR` as [desktop-app.md](desktop-app.md#run-it) says, or `HOME` too for a CLI built from a checkout, as [cli.md](cli.md#try-it-without-touching-real-data) says, and `XDG_DATA_HOME`, `XDG_CONFIG_HOME`, `XDG_CACHE_HOME`, and `XDG_STATE_HOME` to temporary folders too.
- While you develop, never set `ORCNOTES_RELEASE_BUILD` yourself, and never install a build of your own, or a release build, to try a change: only a marked build running as `/usr/bin/orc-notes` may move real data ([ADR 0014](../adr/0014-linux-release.md#the-tarball)). Checking a published release is the last step of a release, run headless without installing it ([release.md](../operations/release.md#cut-a-release)), not part of development.

## Build on Windows

The Windows installer builds only on Windows 10 or 11 on x86_64, in Git Bash ([ADR 0032](../adr/0032-windows-release.md)). asdf doesn't run there, so install these by hand, at the versions `.tool-versions` pins ([decision](../product-decisions.md#release-orc-notes-for-windows-alongside-macos-and-linux)):

- [Git for Windows](https://git-scm.com/downloads/win), which brings Git Bash;
- the [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/), with **Desktop development with C++**, for the linker and the Windows SDK;
- Rust, with [rustup](https://rustup.rs): in the checkout it reads the version from `rust-toolchain.toml`;
- [Node.js](https://nodejs.org/en/download);
- pnpm, with `npm install --global pnpm@<version>`.

Then, in Git Bash, in the checkout:

```sh
RELEASE_DRY_RUN=1 scripts/release/build-windows.sh
```

It refuses any other version of Rust, Node.js, or pnpm, and writes the installer to `target/release-bundle-windows/`. [release.md](../operations/release.md) says what it checks.

**If Tauri can't download NSIS,** which makes the installer, the build says so. Run it again first. If the download keeps failing, place both parts by hand:

1. Download [nsis-3.13.zip](https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.13/nsis-3.13.zip) and check it: `sha1sum nsis-3.13.zip` must print `db14f8af2ea346b786c6ae19343f61aaf5e09b8e`. Unpack it so that `makensis.exe` is at `target/.tauri/NSIS-3.13/makensis.exe`.
2. Download [nsis_tauri_utils.zip](https://github.com/tauri-apps/nsis-tauri-utils/releases/download/nsis_tauri_utils-v0.6.1/nsis_tauri_utils.zip) and check it: `sha256sum nsis_tauri_utils.zip` must print `83aede92017ac290a7f2bd606b01950cab2c0e88093d5f2dc9d2ae83bd94db96`. Unpack it into `target/.tauri/NSIS-plugins/nsis_tauri_utils-0.6.1/`, which then holds a `Plugins` folder.

`task check` doesn't run on Windows. There, run the core's, the CLI's, and the sync client's Rust tests in Git Bash, as CI does:

```sh
scripts/test-windows.sh
```

It points `HOME`, `USERPROFILE`, `APPDATA`, `LOCALAPPDATA`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR` at temporary folders, and clears `CODEX_HOME` and `GROK_HOME`, so no test it runs reaches your own data. Give it the arguments of `cargo test` to run part of them, such as `scripts/test-windows.sh -p orcnotes --test linking`, rather than run `cargo test` yourself.

**Never run the tests in `not_installed_windows.rs` on your own PC.** They need `ORCNOTES_DATA_DIR` unset, so if the refusal they check ever broke, the CLI would open your real database. They're ignored, and refuse to run anywhere but on GitHub's runners, where a Windows job runs them by name.

**Temporary folders don't protect the registry,** which holds your PATH and the program that opens `orcnotes://` links, whatever those variables say. So a test whose real program could change something outside its temporary folder, if its stand-in were missed, is `#[cfg(not(windows))]`, with the reason beside it. A test's stand-ins can be missed on Windows: Git Bash finds only the first folder of a `PATH` joined with `:`. Older checkouts, from before pull request #375, hold a test that replaces your PATH, so never run the `release-tools` tests there.

The release workflow builds and installs the installer on Windows ([release.md](../operations/release.md#the-parts)).

On macOS or Linux, tests cover what Windows says and decides, because each such function takes the platform or the delivery as an argument. A test that needs Windows itself is marked `#[cfg(windows)]`, and only Windows runs it. A test that means nothing on Windows is `#[cfg(unix)]` or `#[cfg(not(windows))]`, and one that shows a fault there is ignored on Windows only, with the issue's number.

## Continuous integration

`.github/workflows/check.yml` runs `task check`, and the core's, the CLI's, and the sync client's Rust tests on Windows, on every pull request and on each push to `main` ([decision](../product-decisions.md#run-task-check-in-ci-on-every-pull-request)). It runs on GitHub's hosted runners (`ubuntu-24.04` and `windows-2025`, each with 4 vCPUs and 16 GB of RAM), which are free for public repositories. The owner's self-hosted runners (`egr-ubuntu-24.04`) take only private repositories, so a pull request from a fork of this public repository never reaches the owner's machines.

`task check` runs four tasks, one after another: `check:app`, `check:lint`, `check:rust`, and `check:desktop`. CI runs the same tasks as jobs side by side, so no job comes near its time limit and CI can't drift from a local `task check`, and adds the Windows jobs:

| Job                            | Runs                                                                                                                                                                                                                                                                                                    |
| ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `check:app`                    | `task setup`, as a new machine does, which can rewrite `skills-lock.json` when a skill has a newer version without failing the job, then `task check:app`: the front end's lint, the Markdown check of `docs/`, `svelte-check`, Vitest, the layout tests in headless Chromium, and the front-end build. |
| `check:lint and check:desktop` | `task check:lint check:desktop`: `scripts/check-names.sh`, `cargo fmt --check`, clippy with warnings denied, and the desktop app's Rust tests through `scripts/test-desktop.sh`. Both build the front end first, once, because the `orcnotes-desktop` crate embeds it.                                  |
| `check:rust (k/4)`             | `task check:rust SHARD=k/4`, four jobs: the Rust tests of every crate but the desktop app's, split into four shares.                                                                                                                                                                                    |
| `Windows (k/5)`                | `scripts/test-windows.sh k/5`, five jobs on Windows: the core's, the CLI's, and the sync client's Rust tests, split into five shares. One also runs the tests that run only on GitHub's runners.                                                                                                        |
| `task check`                   | Waits for the others, and passes only when every one of them passed.                                                                                                                                                                                                                                    |

"CI's `task check` is green at the head" means the job named `task check` is green there.

`scripts/test-rust.sh` splits the tests. Given `k/n`, it builds and lists every test, sorts their names, and runs every n-th name from the k-th through `cargo test`, each name matched exactly. So the shares together run each test once, each test runs as plain `cargo test` runs it, and a new test joins a share with nothing to update. To change the number of shares, change the `share` list in the workflow. With no argument, as in a local `task check`, the script runs every test.

`scripts/test-windows.sh` splits the Windows tests the same way, given `k/n`, but program by program: Cargo starts the script in place of each test program, and it runs every n-th of that program's tests. The names of a whole share are more than a Windows command line holds. A share fails on a line of a program's list it doesn't recognise, and when it runs no test. To change the number of shares, change the Windows job's `share` list.

Every job on Linux but `task check`, which only reads the others' results:

1. installs asdf, then runs `scripts/bootstrap.sh`, and caches asdf's tools and Cargo's downloads, keyed on `.tool-versions` and `Cargo.lock`, through the shared `.github/actions/setup-tools` action;
2. installs, with apt, what its checks need: the `check:lint and check:desktop` job the libraries the desktop app builds against on Linux (WebKitGTK 4.1, with GTK 3, libsoup 3, and JavaScriptCore, and D-Bus), and the `check:app` job, with Playwright's own `install-deps`, the system libraries of the headless Chromium `task setup` downloaded;
3. runs its tasks.

The `check:app` and `check:lint and check:desktop` jobs, which install the front end's packages, also cache the pnpm store, keyed on `apps/desktop/pnpm-lock.yaml`.

The Windows jobs install Rust with the runner's own rustup, at the version `.tool-versions` pins, since asdf doesn't run there, and keep temporary files on the drive the checkout is on.

The Rust jobs also cache `target/`, with only the dependencies in it: before it saves the cache, a job runs `scripts/trim-cargo-target.sh`, which removes the workspace's own crates and their test binaries, since every run builds those again. The `check:rust` shares build the same things, so they share one cache, which the first share saves; so do the Windows shares, and the `check:lint and check:desktop` job builds the desktop app's crate and keeps its own. Each key also names `.tool-versions`, `rust-toolchain.toml`, and the debug-info setting below, and a new `Cargo.lock` starts from the latest cache for the same toolchain. The Rust jobs build with `CARGO_PROFILE_DEV_DEBUG=line-tables-only`, so a panic's backtrace still names files and lines, while the test binaries link faster and the cache stays small.

A new push to a pull request cancels the run still going for it. The jobs use no secrets and can only read the repository, and their actions are pinned to commits.

This run is the full check: before you push, run only the checks your change affects, as `AGENTS.md` says, and a pull request merges only when this run is green at its head ([decision](../product-decisions.md#run-the-affected-checks-before-a-push-and-let-ci-run-task-check)). When the Mac is too busy for the tests, as `AGENTS.md` defines it, you may push without them and let this run cover them. The run checks nothing on macOS, so when you change code that builds only there, run its tests on a Mac before you push, or, when the Mac is too busy, before the pull request merges. On Windows it runs only the core's, the CLI's, and the sync client's tests, so build and test a Windows change they don't cover on a Windows machine before it merges, such as one to the desktop app, the installer and its `hooks.nsh`, or the release scripts. `task check` still runs everything locally when you want a full run. Releases are built by another workflow, `.github/workflows/release.yml`, which shares the `setup-tools` action with its caches turned off; [operations/release.md](../operations/release.md) says how.

To add a check, add it to one of the `check:*` tasks in `Taskfile.yml`, or add a task that `task check` runs and a job for it that the `task check` job needs, and change this section to match. When you add a system library the desktop app links, add its `-dev` package to the workflow's apt step.

## Install the CLI

`task install` builds the `orcnotes` CLI from the checkout with the pinned Rust and installs it into `~/.local/bin`, outside asdf's per-version folders, so `orcnotes` runs from any folder whatever Rust asdf selects there. Put `~/.local/bin` on your `PATH` ahead of any other `orcnotes`. `task install` refuses, naming the folder, when `~/.local/bin` isn't on `PATH` or another `orcnotes` comes first.

On a machine where the Orc Notes package is installed, `/usr/bin/orcnotes` is the CLI to use: a `task install` copy ahead of it on `PATH` makes `orcnotes` refuse with `NOT_INSTALLED_CLI`, naming the command that removes the copy ([install.md](../operations/install.md#arch-linux)). Use `cargo run -p orcnotes --` with your own data folders to try a change instead ([cli.md](cli.md#try-it-without-touching-real-data)).

A machine that installed the CLI from before the rename to Orc Notes, `ornotes`, under asdf's Rust (before `task install` existed, with `cargo install` and `asdf reshim rust`) has an `ornotes` shim in asdf's shims folder. Removing only the shim doesn't last: the next `task setup` runs `asdf reshim rust`, which makes it again from the binary still in asdf's install folder. `orcnotes` refuses writes while that shim is on `PATH` (`LEGACY_INSTALL_FOUND`), naming, for each asdf Rust whose `bin` holds an `ornotes`, the exact `asdf exec cargo uninstall --root <that folder> ornotes`, then `asdf reshim rust`. The binary sits in the install folder of the asdf Rust that was selected when it was installed, `$ASDF_DATA_DIR/installs/rust/<version>`, or `~/.asdf/installs/rust/<version>` by default, which can be a Rust other than the one this checkout pins, so the commands name the folder.

## The pinned tools

`.tool-versions` at the repository root pins each tool:

| Tool       | Why the project needs it                                                                                                                                                |
| ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `rust`     | Builds and tests the Cargo workspace.                                                                                                                                   |
| `task`     | Runs the tasks in `Taskfile.yml`.                                                                                                                                       |
| `nodejs`   | Runs `npx` for the `skills` CLI in `scripts/install-skills.sh` and for the Svelte MCP server, and the desktop app's front-end tooling. Pin an LTS release.              |
| `pnpm`     | Installs the desktop app's front-end packages.                                                                                                                          |
| `gitleaks` | Scans the repository's history for secrets before it goes public, and before each release ([operations/release.md](../operations/release.md#before-the-first-release)). |

`.tool-versions` is the source of truth for the Rust version. `rust-toolchain.toml` names the same version, because rustup reads it to pick the toolchain and its rustfmt and clippy components. `scripts/bootstrap.sh` stops when the two differ.

## Change a tool

- **Upgrade one:** change its version in `.tool-versions`; for Rust, change `channel` in `rust-toolchain.toml` to match. Run `scripts/bootstrap.sh` and `task check`.
- **Add one:** add it to `.tool-versions`, and to `scripts/bootstrap.sh`: its plugin repository to `plugin_url`, the plugin commit to `plugin_ref`, and the commands it puts on `PATH` to `tool_commands`. The script refuses a tool missing from any of them. Ask the owner first when the tool is a new language, framework, or service.
- **Upgrade a plugin:** change its commit in `plugin_ref`, after you read what changed in the plugin. The next run checks that commit out.
- **Remove one:** remove its line from `.tool-versions` and its entries from `plugin_url`, `plugin_ref`, and `tool_commands`.

In every case, update the table above.
