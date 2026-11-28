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

Without `ORNOTES_DATA_DIR`, the database lives in the app-data folder ([ADR 0002](../adr/0002-storage-location-and-schema-shape.md)). `task install` installs the binary for real use: it runs `cargo install --locked --path crates/ornotes`, then `asdf reshim rust`, without which `ornotes` isn't on your PATH. Run `asdf reshim rust` yourself after any other `cargo install`.

## Change the contract

The commands, flags, JSON fields, and error codes are pinned by `crates/ornotes/src/contract.rs` and `crates/ornotes/tests/contract.rs`. A failing contract test means the change alters what agents depend on: update the pinned list only when that's intended, update the skill, and get the owner's approval for a breaking change.
