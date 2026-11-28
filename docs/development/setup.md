# Set Up a Machine

How to go from a fresh machine to a passing `task check`, and how to change the tools OR Notes pins. asdf installs every tool the project needs ([decision](../product-decisions.md#manage-all-project-tooling-with-asdf)). Read this before you set up a machine, or add, remove, or upgrade a tool.

## What you need first

- **asdf,** with its shims folder on your `PATH`, as [asdf's getting-started guide](https://asdf-vm.com/guide/getting-started.html) describes. The shims folder is `$ASDF_DATA_DIR/shims`, or `~/.asdf/shims` by default.
- **Git.**
- **Basic Unix tools:** bash, curl, tar, unzip, awk, and sed. asdf's plugins download each tool with curl.
- **A C compiler and linker.** Rust links through the system's `cc`, and rusqlite compiles SQLite from source. On macOS, install the Xcode Command Line Tools (`xcode-select --install`); on Linux, your distribution's build tools, such as `build-essential`. asdf doesn't provide them.

## Set up

```sh
git clone https://github.com/exaby73/or-notes.git
cd or-notes
scripts/bootstrap.sh
task setup
task check
```

1. `scripts/bootstrap.sh` needs only asdf and Git. It adds each asdf plugin `.tool-versions` names, installs each pinned version, and adds Rust's rustfmt and clippy components. It's the only step before `task` exists, and it's safe to run again.
2. `task setup` runs `scripts/bootstrap.sh` again, which finds everything installed, then installs the agent skills ([manage-agent-skills.md](manage-agent-skills.md)). Run it before you start work in any checkout.
3. `task check` checks formatting, runs clippy with warnings denied, and runs every test.

To put the `ornotes` CLI on your `PATH`, run `task install`. It runs `cargo install` and then `asdf reshim rust`, without which asdf makes no shim for the new binary.

## The pinned tools

`.tool-versions` at the repository root pins each tool:

| Tool | Why the project needs it |
| --- | --- |
| `rust` | Builds and tests the Cargo workspace. |
| `task` | Runs the tasks in `Taskfile.yml`. |
| `nodejs` | Runs `npx` for the `skills` CLI in `scripts/install-skills.sh` and for the Svelte MCP server, and the desktop app's front-end tooling. Pin an LTS release. |
| `pnpm` | Installs the desktop app's front-end packages. |
| `github-cli` | Gives agents `gh`, for issues and pull requests ([issue-tracker.md](../agents/issue-tracker.md)). |

`.tool-versions` is the source of truth for the Rust version. `rust-toolchain.toml` names the same version, because rustup reads it to pick the toolchain and its rustfmt and clippy components. `scripts/bootstrap.sh` stops when the two differ.

## Change a tool

- **Upgrade one:** change its version in `.tool-versions`; for Rust, change `channel` in `rust-toolchain.toml` to match. Run `scripts/bootstrap.sh` and `task check`.
- **Add one:** add it to `.tool-versions`, and its plugin repository to `plugin_url` in `scripts/bootstrap.sh`, which refuses a plugin it has no repository for. Ask the owner first when the tool is a new language, framework, or service.
- **Remove one:** remove its line from `.tool-versions` and its entry from `plugin_url`.

In every case, update the table above.
