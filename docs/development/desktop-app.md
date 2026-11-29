# Work on the Desktop App

How to run, check, and build the OR Notes desktop app in `apps/desktop`. Read this before you change it, and read [design/desktop-app.md](../design/desktop-app.md) for how it's built.

## What you need first

- A machine set up as [setup.md](setup.md) says: asdf, then `scripts/bootstrap.sh` and `task setup`. They install Rust, Node.js, and pnpm at the versions `.tool-versions` pins.
- **Xcode's command line tools** (`xcode-select --install`). Tauri builds against macOS's WebKit and links through the system's compiler, which asdf can't provide.

Every front-end tool, including Tauri's CLI, comes from the app's pnpm devDependencies, installed from the committed `apps/desktop/pnpm-lock.yaml`. Don't install anything globally; run Tauri's CLI as `pnpm tauri` from `apps/desktop`.

## Run it

```sh
task app:dev
```

`task app:dev` installs the front end from the frozen lockfile and runs `pnpm tauri dev`, which starts the Vite dev server and opens the app. It doesn't set `ORNOTES_DATA_DIR`, so it opens **your real OR Notes database**. That's safe because the app opens the database read-only and never creates, migrates, or backs it up ([ADR 0007](../adr/0007-desktop-app-read-only-boundary.md)). Until the app's commands exist, it opens an empty window.

To run it against other data, set the data folder for the app and for the CLI that seeds it:

```sh
export ORNOTES_DATA_DIR="$(mktemp -d)" CLAUDE_CONFIG_DIR="$(mktemp -d)"
ornotes init   # then add sessions and entries with the same variables set
task app:dev
```

`CLAUDE_CONFIG_DIR` keeps Settings' skill install and removal away from your real skill copy, and `ORNOTES_DATA_DIR` keeps its update-check switch away from your real settings file.

## View the screens in a browser

From `apps/desktop`, `pnpm dev` serves the front end at `http://localhost:5173`. Outside Tauri, a dev-only fixture backend (`src/lib/api/fixtures/`) answers the commands with invented sample data, so you can look at a screen before its backend command exists; it's never in a build. The app follows the system's appearance; add `?theme=light` to the URL to see the light theme on a Mac set to dark.

## Check and format

`task check` runs the front end's checks before the Rust checks, because the `ornotes-desktop` crate embeds the built front end:

1. `pnpm install --frozen-lockfile`;
2. Prettier's check and ESLint, which bans `fetch`, `XMLHttpRequest`, `WebSocket`, `EventSource`, and `{@html}`;
3. `svelte-check`;
4. Vitest;
5. the front-end build;
6. `cargo fmt --check`, clippy with warnings denied, and every Rust test, including `ornotes-desktop`'s.

`task fmt` formats the Rust code and the front end. From `apps/desktop`, `pnpm test`, `pnpm lint`, and `pnpm check` run one step on its own.

When you write or change Svelte, use the `svelte` MCP server as `AGENTS.md` says, and run its `svelte-autofixer` on every component until it reports no issues or suggestions. [writing-tests.md](writing-tests.md#write-givenwhenthen-in-vitest) says how to write front-end and Tauri-command tests.

## Build a bundle

```sh
cd apps/desktop
pnpm tauri build --bundles app
```

The bundle lands in `target/release/bundle/macos/OR Notes.app`. It isn't signed or notarised; the release track adds that.

## Test deep links

macOS opens `ornotes://` references only for an installed bundle, because it reads the scheme from the bundle's `Info.plist` ([ADR 0009](../adr/0009-desktop-app-deep-links-and-routes.md)). `task app:dev` can't receive them. To test them by hand:

1. Build the bundle as above and copy `OR Notes.app` into `/Applications`.
2. Open it once, so macOS registers the scheme.
3. Run `open "ornotes://<workspace>/entry/<entry>"` and check that the app comes forward on that entry.

Routing itself has automated tests through the Open reference field, which uses the same router.
