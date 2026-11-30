# Incremental Learning: Release Orc Notes through Homebrew

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":3,"planRevision":3,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"25492e7b8588c3941d78d1c30646b131978fecbd1fcced38839bb3e045f5b6e6"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 3
- Plan revision: 3

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | `orcnotes update` adds `UPDATES_OFF`, `NOT_BUNDLED_CLI`, and `NO_CHANGE` refusals; the release scripts refuse with messages a person or agent acts on. | Quote exact backticked commands (`brew install --cask hexsis-llc/tap/orc-notes`, the command that turns update checks on) an agent can run from where it stands; never let a refusal block the command that clears it; prove each CLI refusal's advice with a test that runs it and retries `orcnotes update`. The release scripts' messages name the file, secret, or command to fix. |

The core-invariant and scope-guard patterns don't apply: this track adds no core rule over sessions, entries, or workflows, and no bulk guard.
<!-- cadre:pattern-seed:end -->

## Phase 1: Release scaffolding, docs, and the decision

### Inputs read

- The Pattern Seed above; the approved spec and plan; `docs/product-decisions.md`, `docs/product/overview.md`, `docs/operations/`, `docs/adr/`; the scaffolding built ahead of approval (`6eaffc7`, `7f03c3a`, `c4aaa0d`, `d63c109`, `e88509c`, `97df4ed`); the owner's answers of 2026-11-29 relayed by the orchestrator.

### Task observations

- T1.1 (`3670828`): the owner's answers are a Changed note on the release decision; "Give agents a CLI and nothing else" gained a note that the CLI no longer checks for updates itself. The agreement search found the overview's CLI section still saying the CLI checks once a day; amended. `.cadre/product.md`, `tech-stack.md`, and `guidelines.md` still describe GitHub Releases without Homebrew or the app-only check, for the Cadre refresh before Phase 4.
- T1.2 and T1.3 (`cab156f`): `release-tools` matched the spec; its CLI's file-reading paths (`manifest`, `cask`) were untested and now have tests. The cask passes `brew style` and `brew audit --cask --strict`, but only inside a tap: outside one, `brew style` applies Homebrew's own Sorbet rules. Homebrew 6+ loads casks only from trusted taps, so a local tap needs `brew trust --cask` before `audit`.
- T1.4 (`dde405e`): three fixes. A manual run on a tag would have released; now every manual run is a dry run. `RELEASE_OUT` was deleted unchecked; now it must be under `target/`. `notes.md` leaked into the release output; now a temp file.
- T1.5 (`c33a07b`): ADR 0013. The ADR numbers 0007 to 0012 belong to work still on other branches.
- Dry run: GitHub refused to start any job (billing). The local build of PR #22 merged with this branch passed end to end. It found two facts only a real build shows: a universal build needs each architecture's sidecar as well as the universal one, and making update artifacts needs `plugins.updater` in the config. `try-cask.sh` and `publish-release.sh` haven't run anywhere yet.

### Decisions and corrections

- Two approvals per release (`build`, then `publish`), because environment secrets reach only jobs that name the environment and each such job asks for approval; publishing from the build job would give write access to the job that runs third-party build code.
- `publish-release.sh` treats a published release with identical `SHA256SUMS` as done, so the publish job can be rerun after the tap push fails.

### Reusable pattern candidates

- Run release packaging once locally against the real app before trusting CI: two of the build's requirements showed only in a real universal build.

### Phase completion

- Commit: c33a07bf1c05a797f6850021e116ac2e2dfdd0e9
- Human verification: not claimed; Track mode, agent-verified

## Revision 2: release from the owner's Mac

- The owner's decisions of 2026-11-30 remove CI: no workflow, no `release` environment, no GitHub secret, no Actions billing. Phase 1's workflow, environment, and secret steps are superseded, not reverted: Phase 2 deletes the workflow and its action and rewrites the scripts and docs for a local release. Phase 1's other work (`release-tools`, the cask template, `build-macos.sh`'s checks, ADR 0013) carries forward.
- The updater's key exists on the owner's Mac under `~/.orcnotes-release/`; only `updater.key.pub` is ever read by a builder. The build passes the private key and password to Tauri through its environment only.
- `brew install --cask` has `--appdir` but no folder option for `binary` links, so a dry run's CLI link lands in `$(brew --prefix)/bin` until it uninstalls; `try-cask.sh` refuses when that link already exists.

## Phase 2: Release from the owner's Mac

### Inputs read

- Phase 1's learning and Revision 2's notes above; the owner's decisions of 2026-11-30 and the orchestrator's five rulings; the scripts, `release-tools`, the register, ADR 0013, and both operations docs.

### Task observations

- T2.1 (`580ffa9`): the register's release entry gained a 2026-11-30 note quoting the owner; "Build OR Notes as a Tauri desktop app" gained one that releases are built on the owner's Mac. The CI deletion, staged at the time, landed in this commit too.
- T2.2 and T2.3 (`460a25a`): the scripts are tested through stand-in `gh` and `brew` on `PATH` and a local bare repository for the tap (`TAP_REMOTE`), so no test reaches GitHub or Homebrew. The key tests run with `PATH=/usr/bin:/bin`: if a refusal didn't come, the tools check would stop the script before any build.
- T2.4 (`201f7c9`): `release.md` rewritten around the command list; a short "The `release` environment" section keeps the anchor the register's 2026-11-29 note links.

### Decisions and corrections

- Tauri gets the key as its file's absolute path, and the password only in the `tauri build` subshell's environment.
- `publish-release.sh` finds the tag's commit with `gh api repos/<repo>/commits/<tag>`, which resolves annotated and lightweight tags alike.
- Until the updater has delivered a real update (AC-009, at the release after the first), `brew upgrade --cask --greedy orc-notes` is the fallback, documented in `install.md` (orchestrator's ruling 4).

### Phase completion

- Commit: 201f7c9
- Human verification: not claimed; Track mode, agent-verified

## Phase 3: Switch the updater on and add `orcnotes update`

### Inputs read

- Phase 2's learning; ADR 0011; `orcnotes_core::updates`; the app's `updater.rs`, `commands.rs`, `ipc.rs`, `lib.rs`, and Settings; `tauri-plugin-updater` 2.14.1's source (`Builder`, `Config`, `UpdaterExt`).

### Task observations

- T3.1 and T3.2 (`c9af41a`): the plugin deserialises `plugins.updater` from `tauri.conf.json` when it loads, and `pubkey` is required there, so the committed key and the endpoint live in the config as well as in the core; `config.rs` tests that they agree. `AppReleaseSource` blocks on the plugin's async check, so `check_for_updates` runs it with `spawn_blocking`, and the automatic check runs on its own thread once an hour, which `is_due` limits to once a day. A mock app has no plugin, so the app manages `updater::Loaded` beside the plugin and the update commands refuse without it instead of panicking. The IPC test skips `restart_app`, which would restart the test process. `check_for_updates` left the read-only boundary test: it writes `settings.json` and may reach the network.
- T3.3 and T3.4 (`bf17d18`, formatted in `4893c08` and `753d83a`): the front end routes `orcnotes://update` to Settings at Updates with `{update: true}`, and Settings starts the install from `onMount`, not an `$effect` (the autofixer's advice). `orcnotes update` reuses `NO_CHANGE` and adds `UPDATES_OFF` and `NOT_BUNDLED_CLI`; `orcnotes update checks on|off` is the runnable advice for `UPDATES_OFF`. Its tests hard-link the built CLI into a temporary `Orc Notes.app` and stand in `open` on `PATH`.
- T3.5 (`2b10456`): the register's note on "Show every update setting", and notes on ADRs 0004, 0007, and 0011; the desktop design's Settings and command table.

### Decisions and corrections

- A real update is verified only at the release after the first (AC-009); until then `brew upgrade --cask --greedy orc-notes` is the fallback, in `install.md` (the orchestrator's ruling 4 of 2026-11-30, recorded here because the plan can change only through a revise).
- The overview still says the agent acknowledges each newer release once; the CLI doesn't do that yet, and revision 2's FR-011 no longer asks for it. Raised with the orchestrator.
- A workspace named `update` would have the reference `orcnotes://update`, which the app now reads as the update hand-off. Raised with the orchestrator.

### Phase completion

- Commit: 753d83a
- Human verification: not claimed; Track mode, agent-verified

## Phase 4: The local dry run and the secrets scan

### Inputs read

- Phase 3's learning; `scripts/release/`; Homebrew 7.0.17's `install`, `trust`, and `untrust` help; the rename's release mark in `build-macos.sh`.

### Task observations

- T4.1 (`337aa75`): the first dry run built everything and failed at `brew audit --cask --strict`, which reads a `file://` URL as unversioned ("Use `sha256 :no_check` when URL is unversioned"). `try-cask.sh` now styles and audits the cask with its release URL, then swaps in the archive on disk to install. Its uninstall then autoremoved three orphaned formulae of the owner's (`icu4c@78`, `libgit2`, `llhttp`, and with it the `git2` link); `HOMEBREW_NO_AUTOREMOVE=1` stops that, with a test. The second dry run passed end to end: a universal app and CLI (`x86_64 arm64`), `codesign --verify --deep --strict`, the update signature verified, `latest.json` with all four platform keys, `SHA256SUMS` verified, `brew style` clean, `brew audit --cask --strict` clean, an install into a temporary `--appdir` with the CLI linked from inside the bundle, and a clean uninstall. Afterwards Homebrew's taps, `bin`, Caskroom, Cellar, and `~/.homebrew/trust.json` matched snapshots taken before, and nothing was in `/Applications`. `dry-run.sh` now deletes the marked bundle it built.
- Gatekeeper rejected the installed app (expected while unsigned). The quarantined CLI from Homebrew's link didn't run: once killed (`Killed: 9`), once waiting until the 30-second alarm, presumably behind macOS's message. `install.md` says so.
- T4.2 (`2ce4bca`): gitleaks 8.30.1 through asdf; 0 findings over every branch and pull-request ref.

### Decisions and corrections

- The dry run's install is real Homebrew; the only lasting changes it may make are now disabled (no update, cleanup, or autoremove), and every Homebrew directory it touches is compared before and after.

### Phase completion

- Commit: 9b1db7d
- Human verification: not claimed; Track mode, agent-verified

## Revision 3: the orchestrator's rulings after the first dry run

- The hand-off is `orcnotes://app/update` (`3ef7013`): `orcnotes://update` is the reference of a workspace named `update`, and a workspace reference never has an `update` segment.
- `try-cask.sh` fails, naming them, if any formula installed before it is gone afterwards (`3ab34ce`).
- The agent's once-per-version acknowledgement of a newer release is out of scope for 0.3.0 and comes with the agent-skills track; the overview says so (`998c3c3`). The agent-skills spec on its branch keeps skill acknowledgements per version, but doesn't yet list this one.
- T2.1's handoff named `docs/product-decisions.md` with a placeholder hash of zeros, which a revise can't change in the journal; the correct value, the file's hash at `580ffa9`, is 94997bf7b86d8ec6297949f2420d311b58218a1d18c9dc6c11ed7669056c23cf.
- The dry run's `--version` run of the quarantined CLI put macOS's block message on the owner's screen, and with the bundle deleted, Privacy & Security had no Open Anyway. The dry run now runs nothing from the quarantined install.
- Review round 1 of PR #50 changed the build: only a real release is marked, Tauri makes no updater artifacts and the script signs the archive with `tauri signer sign --app-version`, and `crates/release-tools/tests/build_macos.rs` runs `build-macos.sh` with stand-in `cargo`, `rustup`, `pnpm`, `lipo`, and `codesign` in a temporary repository, which needs the real `.tool-versions` for asdf's `node`. The app keeps the install's state (`updater::Installs` in `AppState`).
- Correction, review round 2: the dry runs' reports said Homebrew's download cache matched before and after, but the check listed only the cache's top level. Earlier dry runs had left two archives in `downloads/` and a `Cask/orc-notes--0.3.0.tar.gz` symlink, which the orchestrator removed by hand. `try-cask.sh` now sets `HOMEBREW_CACHE` to its own temporary folder (`1fad319`), so the real cache is never written; a dry run's check compares the whole cache tree.

## Phase 5: The first release, and Phase 6: Track-level User Manual Verification

### Inputs read

- Phase 4's learning and revision 3's rulings; `docs/operations/install.md`; `docs/qualification/secrets-scan-2026-11-30.md`; the release `v0.3.0` and the tap's `Casks/orc-notes.rb` through `gh`; the orchestrator's report of the owner's install on 2026-11-30.

### Task observations

- T5.1: `Hexsis-LLC/orc-notes` and `Hexsis-LLC/homebrew-tap` are both public (`gh repo view --json visibility`). The dated scan record covers every ref as of PR #50's review rounds with 0 findings. On 2026-11-30, after the release, an agent ran the same command on a fresh mirror clone of the public repository (main at `d06c566`): gitleaks 8.30.1 scanned 674 commits, about 37.6 MB, and found no leaks.
- T5.2: `v0.3.0` points at `74ae0df` and was published 2026-11-30T09:35:57Z with `Orc.Notes_0.3.0_universal.app.tar.gz`, its `.sig`, `latest.json`, and `SHA256SUMS`. The tap's commit `131cefb` ("orc-notes 0.3.0") holds `Casks/orc-notes.rb` at version 0.3.0 with sha256 `6aa4e2347676f5f7a236881f990d4331fb0632d5f5211fe2dea495871f78132d`, which equals the archive's line in the release's `SHA256SUMS` (AC-008).
- T5.3: the owner installed 0.3.0 with `brew install --cask hexsis-llc/tap/orc-notes` on their Mac. The orchestrator checked, read-only, that `orcnotes --version` prints 0.3.0 and the skill is acknowledged, and the owner accepted the install ("You can resolve orcnotes://or-notes/entry/e83 now as well."). The Mac had run OR Notes before, so it wasn't a clean one; its data moved as the rename's runbook says. The owner gave no details of how they allowed the unsigned app, so `install.md`'s line that `orcnotes` might still be blocked after Open Anyway is accepted, not measured, and its `xattr` fallback stays. PR #57 (merged as `2888104`) brought `install.md` up to date after the release and keeps that line's "which nothing has confirmed yet"; this track changes no doc.
- AC-009's follow-up: the updater is verified at the next release after 0.3.0, when it updates the installed app and the CLI inside it. T5.3 asks for an Orc Notes follow-up entry for it; the orchestrator keeps that entry, since the agent recording this phase doesn't touch the owner's Orc Notes data.

### Phase completion

- Human verification: the owner's acceptance of the installed 0.3.0, relayed by the orchestrator on 2026-11-30.
