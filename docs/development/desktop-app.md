# Work on the Desktop App

How to run, check, and build the Orc Notes desktop app in `apps/desktop`. Read this before you change it, and read [design/desktop-app.md](../design/desktop-app.md) for how it's built.

## What you need first

- A machine set up as [setup.md](setup.md) says: asdf, then `scripts/bootstrap.sh` and `task setup`. They install Rust, Node.js, and pnpm at the versions `.tool-versions` pins.
- On macOS, **Xcode's command line tools** (`xcode-select --install`). Tauri builds against macOS's WebKit and links through the system's compiler, which asdf can't provide.
- On macOS, **Xcode 26 or later**, only to [build a bundle](#build-a-bundle). The bundle's icon includes `Icon.icon`, which Tauri's bundler compiles with Xcode's `actool`; the command line tools don't include it. Running and checking the app need only the command line tools.

- On Arch Linux, the system packages in [setup.md](setup.md#develop-on-linux): GTK, WebKitGTK, and the build tools.

Every front-end tool, including Tauri's CLI, comes from the app's pnpm devDependencies, installed from the committed `apps/desktop/pnpm-lock.yaml`. Don't install anything globally; run Tauri's CLI as `pnpm tauri` from `apps/desktop`.

## Run it

Run it with a temporary home and data folder, set for the app and for the CLI that seeds it. Moving `HOME` also moves where Rust, asdf, and pnpm look, so name their real folders first:

```sh
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
export ASDF_DATA_DIR="${ASDF_DATA_DIR:-$HOME/.asdf}"
export pnpm_config_store_dir="$(cd apps/desktop && pnpm store path)"
export HOME="$(mktemp -d)"
export CLAUDE_CONFIG_DIR="$HOME/claude" ORCNOTES_DATA_DIR="$HOME/data"
mkdir "$CLAUDE_CONFIG_DIR"
unset CODEX_HOME GROK_HOME
orcnotes skills install --all
orcnotes skills ack
orcnotes init   # then add sessions and entries with the same variables set
task app:dev
```

On Windows, use Git Bash, leave out `ASDF_DATA_DIR`, and name the temporary home in `USERPROFILE` too, right after the line that sets `HOME`, since the harnesses look there:

```sh
export USERPROFILE="$(cygpath -w "$HOME")"
```

`task app:dev` installs the front end from the frozen lockfile and runs `pnpm tauri dev`, which starts the Vite dev server and opens the app. It refuses to start unless `ORCNOTES_DATA_DIR` is set, so a development build never reaches **your real Orc Notes database**: the app can delete a workspace in Settings › Workspaces ([workspace-delete](../../.cadre/archive/workspace-delete/spec.md) FR-024). It still opens the database read-only for every view and never creates, migrates, or backs it up ([ADR 0007](../adr/0007-desktop-app-read-only-boundary.md)), and a development build never moves the data folder from before the rename to Orc Notes: when that folder still holds a database, it says so and asks you to run any `orcnotes` command, which moves it. Only an installed release build marked by `scripts/release/build-macos.sh` moves it itself ([ADR 0012](../adr/0012-rename-to-orc-notes.md)).

`HOME` and `CLAUDE_CONFIG_DIR` keep Settings' Install, Update, and Remove away from your real copies of the skill. A development build refuses all three, saying what to set, unless `HOME`, and `USERPROFILE` on Windows, names an existing folder that neither is your account's home nor holds it, and `CLAUDE_CONFIG_DIR`, and `CODEX_HOME` and `GROK_HOME` when they're set, name existing folders inside it, the same check as a CLI build that isn't the installed one ([ADR 0033](../adr/0033-skill-folders-per-managed-harness.md)). Everything else in it works without them. `ORCNOTES_DATA_DIR` keeps the update-check switch away from your real settings file.

On Linux, also point the XDG folders at temporary ones, since GTK and WebKit use them ([setup.md](setup.md#develop-on-linux)):

```sh
export XDG_DATA_HOME="$(mktemp -d)" XDG_CONFIG_HOME="$(mktemp -d)" XDG_CACHE_HOME="$(mktemp -d)" XDG_STATE_HOME="$(mktemp -d)"
```

Leave `XDG_RUNTIME_DIR` alone: the session bus lives there, and the tray icon and the single instance need it. On Linux the app keeps WebKit's own data in `webview/` inside the data folder, so a run against your real data adds that folder beside `orcnotes.db` ([ADR 0014](../adr/0014-linux-release.md#the-app-on-linux)).

## View the screens in a browser

From `apps/desktop`, `pnpm dev` serves the front end at `http://localhost:5173`. Outside Tauri, a dev-only fixture backend (`src/lib/api/fixtures/`) answers the commands with invented sample data, so you can look at every screen without a database; it's never in a build. Its workspace cards are a connected MacBook Pro's: `orc-notes` is on two other machines, one of which hasn't sent its path, `reading-list` is a workspace outside any repository with its folder, and `security-pack` one with no folder recorded yet. The view tests render every screen over the same sample data. The app follows the system's appearance; add `?theme=light` to the URL to see the light theme on a Mac set to dark. Add `?platform=linux` to see the app as Linux reports it (no traffic-light band, Ctrl shortcuts, Settings' package rows), and `?database=missing`, `older`, or `newer` to see the screen that stands in for every view that reads work; Add a project and Settings still open. With `missing`, the fixtures refuse every command that reads the database, as an empty data folder does. Add `?linked=2` or `?linked=3` to see `orc-notes` linked on that many machines; with three, one machine's copy has stopped and has a status the others lack. Add `?old-changes=behind`, `several`, `never`, `mixed`, `service`, or `refused` to see what Settings › Sync says while old changes stay on the sync service. Add `?skills=foreign` to see Settings › Versions when a file Orc Notes didn't write is where the shared copy goes. Each is read once, when the page loads.

## Check and format

`task check` runs the front end's checks before the Rust checks, because the `orcnotes-desktop` crate embeds the built front end. `task check:app` runs steps 1 to 6 on their own, and `task check:lint`, `task check:rust`, and `task check:desktop` the Rust steps, each building the front end first when it needs it ([setup.md](setup.md#continuous-integration)):

1. `pnpm install --frozen-lockfile`;
2. Prettier's check and ESLint, which bans `fetch`, `XMLHttpRequest`, `WebSocket`, `EventSource`, and `{@html}`, then Prettier's check of the Markdown in `docs/` (`pnpm lint:docs`);
3. `svelte-check`;
4. Vitest;
5. the layout tests, in headless Chromium ([Check every layout](#check-every-layout));
6. the front-end build;
7. `scripts/check-names.sh`, `cargo fmt --check`, then clippy with warnings denied and every Rust test, both with `--locked` so a stale `Cargo.lock` fails rather than being rewritten. `orcnotes-desktop`'s tests run through `scripts/test-desktop.sh`, with `HOME`, `CLAUDE_CONFIG_DIR`, `ORCNOTES_DATA_DIR`, and `SHELL` pointing inside a file, so a test that still reaches the real machine fails.

`task fmt` formats the Rust code, the front end, and the Markdown in `docs/`. From `apps/desktop`, `pnpm test`, `pnpm lint`, `pnpm lint:docs`, and `pnpm check` run one step on its own.

The docs use Prettier's defaults, with the app's pinned Prettier, except that `docs/.prettierrc.json` turns off formatting of the code inside code blocks, so an example stays exactly as written. Markdown outside `docs/`, such as the root `README.md`, `AGENTS.md`, `GLOSSARY.md`, and `skills/`, isn't checked.

### What the tests check across every view

`src/routes/views.svelte.test.ts` renders each view inside the app's own layouts over the fixture backend (the list of views is `src/lib/testing/views.ts`; add a new route there). For each view it checks:

- axe-core reports no violations, and no element carries an ARIA attribute its role prohibits;
- Tab reaches every control, and every control but the map's canvas is a native link, button, or field, so Enter or Space works on it;
- pressing every button, and every button in a menu one opens, calls no command outside the read-only set, and no button is named for changing work (AC-006).

`src/lib/boundary.test.ts` lints planted `fetch`, `WebSocket`, `XMLHttpRequest`, `EventSource`, and `{@html}` with the project's ESLint config and expects each to fail (AC-026). The Rust side pins the commands, the capability's permissions, and the CSP in `src-tauri/tests/boundary.rs`.

jsdom doesn't lay out or paint, so colour contrast is checked two ways: a unit test checks every declared text and surface token pair, and by hand, axe-core's full rule set runs in a browser against `pnpm dev` on every route in both themes. Check focus visibility and reduced motion by hand too: Tab through a view in both themes, and turn on Reduce motion in System Settings › Accessibility › Display.

When you write or change Svelte, use the `svelte` MCP server as `AGENTS.md` says, and run its `svelte-autofixer` on every component until it reports no issues or suggestions. [writing-tests.md](writing-tests.md#write-givenwhenthen-in-vitest) says how to write front-end and Tauri-command tests.

### Check every layout

The app works from a 360 px window up ([decision](../product-decisions.md#make-the-desktop-app-responsive-down-to-phone-width)), and `pnpm test:layout` checks it in headless Chromium with Playwright, over the dev fixtures. It starts its own `vite dev`, on a port of its own per run, so it never meets `task app:dev`'s 5173 or a run in another worktree. Don't run it while `task check` runs in the same checkout: each run's SvelteKit sync rewrites `.svelte-kit/`, which reloads the other run's pages mid-test.

- `tests/layout/views.spec.ts` opens every view in `src/lib/testing/views.ts`, each database screen, and Add a project and Settings with no database, on macOS and on Linux, and resizes it through 360, 480, 640, 720, 756, 768, 1000, 1024, 1200, 1280, and 1512 px. At each width `support/checks.ts` reads the page's geometry, never pixels: nothing scrolls the window; nothing a person reads or presses sticks out of the window or a box that clips it, apart from the boxes meant to scroll (Kanban's board, code and command blocks, Markdown tables, diffs, and the map's canvas) and text an ellipsis truncates; no two of them overlap, line by line; and an empty field's placeholder fits. A new view in `views.ts` is checked with no other change.
- `support/baseline.ts` lists views known to break, which the suite expects to fail; a listed view that passes fails the run, so the list can only shrink. It's empty: keep it so.
- `shell.spec.ts`, `sidebar.spec.ts`, `home.spec.ts`, `workspace.spec.ts`, `settings.spec.ts`, `overlays.spec.ts`, and `settle.spec.ts` check what one width or one action shows: the top band on each platform, the drawer and its keys, the sidebar's width handle and the main column's 480 px beside the widest and the narrowest sidebar, the toolbar, home's columns, the workspace header, Settings' rows and commands, the map's key and toasts, and that nothing keeps moving after a view switch.

Playwright's WebKit is closer to the app's webviews but doesn't run on Arch, so `task check` uses Chromium, whose grid, flex, and container-query geometry agree. On a Mac, run the suite in WebKit too after changing layout: `pnpm exec playwright install webkit` once, then `LAYOUT_WEBKIT=1 pnpm test:layout`. Nobody checks the app by hand in WKWebView or WebKitGTK themselves: agents run every check headless ([decision](../product-decisions.md#let-agents-run-every-check-headless-never-the-owner)), and on a Mac the WebKit run is the closest to the app's webview.

Screenshots for review come from the same headless browser, offscreen, never from the screen of the machine it runs on. They show times as the owner reads them, in the time zone of the machine that takes them: leave the browser's zone at the machine's own, never set Playwright's `timezoneId` or `TZ` to UTC, and say which zone the screenshots use when you share them ([decision](../product-decisions.md#show-every-time-in-the-persons-local-time-zone)).

The front end's Vitest run pins its time zone to Asia/Kolkata, UTC+5:30 (`test.env` in `vite.config.ts`), so a time shown in UTC fails a test on every machine, CI's UTC runners included. Test a time on screen by its local wall-clock time and offset there, such as `01:30:00` and `GMT+5:30` for `2026-12-08T20:00:00.000Z`.

## Measure performance

```sh
task bench
```

After the CLI's benchmark, `task bench` runs `scripts/bench-desktop.sh`: it builds the front end, then runs the `orcnotes-desktop` example `bench_reads` with a release build. That seeds NFR-005's reference workspace in a temporary folder (1,000 entries, 10,000 versions, and 20 sessions, one holding 200 top-level entries) and times each read command 20 times. Each must average under 50 ms, or it exits 1 (AC-027).

The interaction targets are checked by hand on the same workspace. Seed it into a folder of your own, then open the app on it:

```sh
scripts/bench-desktop.sh --seed /tmp/orcnotes-reference
ORCNOTES_DATA_DIR=/tmp/orcnotes-reference CLAUDE_CONFIG_DIR="$(mktemp -d)" task app:dev
```

Opening `bench` should show its list within 1 second, a filter change should update it within 200 ms, and session `s01`'s map should render and highlight chains without visible lag. Only one `task app:dev` runs at a time, since Vite's port is fixed.

## Build a bundle

```sh
cd apps/desktop
pnpm tauri build --bundles app
```

It needs Xcode 26 or later, whose `actool` compiles the icon from `Icon.icon` ([brand README](../design/brand/README.md)). The bundle lands in `target/release/bundle/macos/Orc Notes.app`. It isn't signed or notarised; the release track adds that.

On Linux, build the app's binary with no bundle, as the release does: `pnpm tauri build --no-bundle` writes `target/release/orcnotes-desktop`. The Linux package comes only from `scripts/release/build-linux.sh` ([release.md](../operations/release.md#the-linux-dry-run)).

**A bundle from `pnpm tauri build` never moves the data folder from before the rename.** Only a release build marked by `scripts/release/build-macos.sh` may, wherever the script runs, because the script sets `ORCNOTES_RELEASE_BUILD=1` at build time ([ADR 0012](../adr/0012-rename-to-orc-notes.md#the-data-folder-move)). On a machine whose old data folder still holds a database, your bundle shows "hasn't moved yet" (`DATA_NOT_MOVED`) instead of moving it. Leave it so: don't set `ORCNOTES_RELEASE_BUILD` yourself, and don't run `orcnotes` against your real data to clear it, unless you mean to move that machine to Orc Notes with the [runbook](../operations/rename-from-or-notes.md).

## Test deep links

macOS opens `orcnotes://` references only for an installed bundle, because it reads the scheme from the bundle's `Info.plist` ([ADR 0009](../adr/0009-desktop-app-deep-links-and-routes.md)). `task app:dev` can't receive them. To test them by hand:

1. Build the bundle as above and copy `Orc Notes.app` into `/Applications`. It won't move the data folder from before the rename (see the warning above).
2. Open it once, so macOS registers the scheme.
3. Run `open "orcnotes://<workspace>/entry/<entry>"` and check that the app comes forward on that entry.

On Linux, the desktop file the package installs registers the scheme, so `xdg-open` reaches only an installed app. Don't register the scheme for a development build: don't copy the desktop file into `~/.local/share/applications`, and don't run `xdg-mime default` or `xdg-settings`. A second launch passes its link to the running app instead, as an `orcnotes://` link does for the installed app:

1. Run the app with your temporary data folders, as [Run it](#run-it) says.
2. In another terminal, with the same variables set, run the debug build again with the reference:

   ```sh
   target/debug/orcnotes-desktop "orcnotes://<workspace>/entry/<entry>"
   ```

3. Check that the second launch exits at once, and the running app shows its window on that entry, even when it was hidden to the tray.

Routing itself has automated tests through the Open reference field, which uses the same router. A second launch needs a session bus and a second process, so `src-tauri/tests/single_instance.rs` pins only how it's wired; the steps above run it.
