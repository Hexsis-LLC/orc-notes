# Work on the CLI

How to build, check, and try the `ornotes` CLI and its skill. Read this before you change `crates/` or `skills/ornotes/`. To get the tools that build it, follow [setup.md](setup.md).

## Layout

- `crates/ornotes-core`: the domain and storage. Every rule lives here, so the CLI and the future desktop app share it.
- `crates/ornotes`: the `ornotes` binary, a thin adapter that parses commands, runs each one in one database transaction, and prints text or JSON ([ADR 0004](../adr/0004-cli-output-contract.md)).
- `skills/ornotes/SKILL.md`: the skill, embedded in the binary. When the CLI changes, change the skill in the same change.

## Check your work

- `task check` runs `cargo fmt --check`, clippy with warnings denied, and every test. Run it before you push.
- `task bench` builds a release binary and times reads and writes against a workspace of 1,000 entries. It fails when reads average 50 ms or more, or writes 100 ms or more.

## Try it without touching real data

Point the CLI at temporary folders:

```sh
export ORNOTES_DATA_DIR="$(mktemp -d)"   # the database
export CLAUDE_CONFIG_DIR="$(mktemp -d)"  # where `ornotes skills install` writes
cargo run -p ornotes -- init
```

Only the installed CLI, the `ornotes` on PATH, refreshes an out-of-date skill on its own; a build run from a checkout prints a notice instead, naming the `ornotes` that PATH finds. `skills install` writes the skill from any build, so point `CLAUDE_CONFIG_DIR` at a temporary folder before you run it from a branch build. `task install` puts the binary itself on PATH at `~/.local/bin/ornotes`, so it refreshes the skill whether you run it as `ornotes` or by that path.

Without `ORNOTES_DATA_DIR`, the database lives in the app-data folder ([ADR 0002](../adr/0002-storage-location-and-schema-shape.md)). `task install` installs the binary for real use into `~/.local/bin`, which must come before any other `ornotes` on your PATH ([setup.md](setup.md#install-the-cli)).

## Change the contract

The commands, flags, JSON fields, and error codes are pinned by `crates/ornotes/src/contract.rs` and `crates/ornotes/tests/contract.rs`. A failing contract test means the change alters what agents depend on: update the pinned list only when that's intended, update the skill, and get the owner's approval for a breaking change.

## References

`ornotes link` builds `ornotes://` references and `ornotes show` opens them, both through `ornotes-core`'s `reference` module, which every adapter shares ([ADR 0003](../adr/0003-references-and-ids.md)). An instruction's reference takes the form of its layer ([ADR 0009](../adr/0009-desktop-app-deep-links-and-routes.md)): a workspace instruction names its workspace, `ornotes://<workspace>/instruction/i6`, and a global or harness instruction has an empty host, `ornotes:///instruction/i3`. So `ornotes link instruction <instruction>` and `ornotes show` of an instruction reference don't need a current workspace, and `show` refuses a reference whose form doesn't match the instruction's layer with `INSTRUCTION_NOT_FOUND`.

## The skill

The skill's rules live in `ornotes-core`'s `skill` module, which the CLI and the desktop app share: the embedded `skills/ornotes/SKILL.md`, its path, the marker with the version and content hash, the status of a copy, and installing, refreshing, and removing it. Install refuses to downgrade a newer copy, and install and remove refuse a skill folder or file that's a symbolic link, the same way in both adapters. The CLI keeps its own write gate (`skills ack`, per-project copies, and the installed-CLI check). `ornotes skills remove` deletes the global copy and refuses with `NO_CHANGE` when there's none; after it, writes are refused until the skill is installed again.
