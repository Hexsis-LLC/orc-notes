# Incremental Learning: Release Orc Notes as .deb and .rpm packages

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":3,"planRevision":3,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"4800e090b4116ccb21e0422830a3fb237203c38ec528437347c90e99b952b9b9"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 3
- Plan revision: 3

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | The track changes the advice of `UPDATES_FROM_PACKAGE_MANAGER`, `NOT_INSTALLED_CLI`, `SKILL_NEWER_THAN_CLI`, the skill gate, and the setup prompt per Linux family, and adds refusals to `build-linux.sh` (including a missing or unreachable Docker), `publish-linux.sh`, `publish-release.sh --publish`, and the new `try-linux-packages.sh`. | Build every advice from one place per delivery and family in the core (`updates::install_advice`, `updates::newest_release_advice`), so the refusals, Settings, the setup prompt, and the skill give the same commands. Give exact backticked commands: `apt install ./…` and `dnf install <url>` install a system package, which only the user can do, so tests pin their exact text and `details.commands`, and their comments say why they aren't run. Scripts refuse naming the file, soname, or command that fixes it, and install nothing. Keep `task install` to text about a checkout build. |

The core-invariant and scope-guard patterns don't apply: this track adds no core rule over sessions, entries, fog, or workflows, and no bulk or derived-property guard. Its changes are to how the Linux advice is chosen, the release build, and the release scripts.

Revision 2 (review round 1 of PR #88) reassessed this seed: `actionable-refusals.md` is unchanged (`4800e090…`) and still applies to the new refusals (an unplaced strong `GLIBC_*` name, `TRY_LINUX_IMAGES` in a release) and to the RHEL-like message's added sentence; the other patterns still don't apply.
<!-- cadre:pattern-seed:end -->

## Phase 1: The decisions and the ADR

### Inputs read

- The Pattern Seed above; the approved spec and plan; `docs/product-decisions.md`, `docs/product/overview.md`, `AGENTS.md`, ADRs 0014, 0017, and 0019; the `docs-governance` skill; the owner's answers of 2026-12-01, relayed by the orchestrator; Tauri's Debian and RPM guides, `tauri-bundler`'s `freedesktop/mod.rs`, cargo-deb's README, and the `rpm` crate's crates.io record.

### Task observations

- T1.1 and T1.2 (`c694f6b`): two register entries, "Release .deb and .rpm packages as downloads from each GitHub Release" (2026-11-30, with the 2026-12-01 maintainer as a Changed note) and "Require Docker to build the .deb and .rpm" (2026-12-01). Changed notes on the stack decision, whose title keeps the name of its day (Docker was "for the server only"), "Manage all project tooling with asdf" (Docker comes from outside asdf, like GitHub CLI), "Release Orc Notes for Arch Linux through the AUR", and "Ship one bundle from GitHub Releases, macOS first".
- The agreement search, over `docs/`, `README.md`, `GLOSSARY.md`, `AGENTS.md`, and `skills/`:
  - amended: `docs/product/overview.md` (Distribution) and `AGENTS.md` (the asdf rule's exceptions);
  - noted: ADR 0014 (dated amendment linking ADR 0020);
  - wait for later tasks: `docs/development/setup.md` ("asdf installs every tool"), `docs/operations/install.md`, and `docs/operations/release.md` (T6.1); `skills/orcnotes/SKILL.md`'s Linux install text and rows (T2.3);
  - left as they are: `README.md` ("your Mac or your Arch Linux machine"), which goes to `main` after the release under the owner's README rule; ADR 0017, `docs/operations/sync-service.md`, and the README's sync section, which describe Docker for the sync service and stay true; the glossary, which has no platform terms;
  - for a later Cadre refresh: `.cadre/product.md` (Arch-only Linux) and `.cadre/tech-stack.md` (Docker for the server only, Linux builds target Arch, asdf's one exception).
- ADR 0020's rejected options were checked against their sources: Tauri's bundler names the desktop file after `productName` and the icons and `Icon=` after the main binary; its `.deb` adds `libappindicator3-1` for a tray; cargo-deb is installed with `cargo install`.

### Decisions and corrections

- Quoting a register title that keeps the old product name in this track's files fails `scripts/check-names.sh`; describe it instead.
- Running `task check` with another phase's edits in the tree fails `cargo fmt`. Set them aside (a tagged stash, restored by SHA) before each phase's check.
- On this machine `task check` fails one test, `install_cli`'s `given_local_bin_off_path`, because the owner's installed `/usr/bin/orcnotes` is on that test's `PATH`. The orchestrator said another pull request fixes it and not to fix it here; local phase commits may go ahead with it, each phase's evidence says so, and a push needs a fully passing check after `main` brings the fix. `cargo test` stops at that test binary, so each phase also runs the remaining Rust tests with `--no-fail-fast` and `scripts/test-desktop.sh`.

### Reusable pattern candidates

- None.

### Phase completion

- Commit: `c694f6b`
- Verification: `task check` passes but for the known `install_cli` failure: front end (Vitest 719 and the layout tests), names, fmt, clippy; Rust 4,009 passed, 1 failed (the known one); desktop tests pass.
- Human verification: track approval mode; evidence reported to the orchestrator.

## Phase 2: Which package the binaries are in

### Inputs read

- The Pattern Seed (this phase is a root phase); `crates/orcnotes-core/src/{updates,setup_prompt,skill}.rs`; `crates/orcnotes/src/{skill.rs,commands/update.rs,commands/skills.rs}`; `crates/orcnotes/tests/{update_linux,skills,skill_gate,support/mod}.rs`; `crates/orcnotes-core/tests/setup_prompt.rs`; `apps/desktop/src-tauri/src/{updater,commands,ipc}.rs` and `tests/{ipc,updates}.rs`; `skills/orcnotes/SKILL.md`; the front end's Linux fixtures; the `gwt-tester` skill.

### Task observations

- T2.1 (`a40b6dd`): `updates::LinuxFamily` (Arch, Debian, Fedora, Other) comes from os-release: `linux_family_from` matches `ID`, then each word of `ID_LIKE`, with either quote; `linux_family_in` reads the first file that exists; `linux_family` caches it per process and, in a debug build, reads the file `ORCNOTES_TEST_OS_RELEASE` names. Each family has its commands (`LinuxFamily::update_commands`), and `PACKAGE_UPDATE_COMMANDS` became `update_commands()`. The download URLs come from one `latest_download!` macro.
- T2.2 and T2.3 (`d57efd4`): `UPDATES_FROM_PACKAGE_MANAGER`'s message and details, the app's refusal (`updater::from_package_manager_on`), `updates::status_on`, and `setup_prompt::install_cli_on` and `setup_prompt_on` take the family; the Arch text is unchanged. `SKILL.md`'s Linux text names the three families. The front end needed no change: Settings shows whatever commands the backend sends, and its fixtures stay Arch's.

### Decisions and corrections

- A CLI test that runs the binary must pin the family with `ORCNOTES_TEST_OS_RELEASE`: CI runs on Ubuntu, so the real os-release file gives the Debian commands there and Arch's here. Tests that compare the subprocess's advice with the core's in-process advice stay consistent without it, since both read the same file.
- Functions that take a family (`linux_install_advice`, `status_on`, `from_package_manager_on`, `setup_prompt_on`) let in-process tests pin Debian and Fedora without the process-wide cache.

### Reusable pattern candidates

- Advice that depends on the system it runs on: read the system's own description (os-release) at run time through one cached function with a debug-only test override, and give each consumer a variant that takes the answer as a parameter for tests.

### Phase completion

- Commits: `a40b6dd`, `d57efd4`
- Verification: `task check` at `d57efd4` passes but for the known `install_cli` failure: front end (Vitest 719, layout), names, fmt, clippy; Rust 3,819 passed, 1 failed (the known one); desktop tests pass.
- Human verification: track approval mode; evidence reported to the orchestrator.

## Phase 3: Building and checking the packages

### Inputs read

- The Pattern Seed (a root phase); ADRs 0014 and 0020; `scripts/release/{build-linux,dry-run-linux}.sh`; `crates/release-tools/src/{lib,main,aur}.rs` and `tests/{aur,cli,build_linux,support/mod}.rs` with the Linux build stand-ins; the `rpm` crate 0.30.2's builder, `BuildConfig`, `FileOptionsBuilder`, and read API; the installed 0.3.1 binaries' `NEEDED` and version needs (read only).

### Task observations

- T3.1 (`3853e31`): `release-tools` reads ELF by hand (`elf.rs`): `NEEDED`, and `.gnu.version_r` with each entry's weak flag. `dependencies.rs` holds the glibc floor (2.35), the `.rpm`'s requirements, and the `.deb`'s `Depends` from `packaging/deb/shlibs`, refusing an unmapped soname and a stale entry.
- T3.2 (`55dca75`): `release-tools deb` and `package-files`. The tar crate writes member paths as `usr/...`, not `./usr/...`; `dpkg-deb` reads both.
- T3.3 (`04abbe7`): `release-tools rpm`, with the `rpm` crate's default features off (payload and gzip only, no pgp, zstd, or xz), a fixed build host, and the commit's time as `source_date`.
- T3.4 (`359fc2f`): `try-linux-packages.sh` and `linux-package-check.sh`, run by hand on all seven images with trial packages (0.3.1's app, this branch's CLI): every step passed.
- T3.5 (`6c8960f`): `build-linux.sh` builds, checks, sums, and container-checks both packages; `dry-run-linux.sh` gains `RELEASE_KEEP_PACKAGES=1`.
- `origin/main` was merged at `4b33b38`, bringing PR #85's `install_cli` fix, so Phase 3's `task check` passed in full.

### Decisions and corrections

- In the containers: `ldd -r` on Debian 12 prints "weak version `GLIBC_2.39' not found" for the app, which is only a note; `apt-get purge` after `apt-get remove` fails for a package with no configuration files, so `dpkg --purge` follows the removal; AlmaLinux's image has no `cmp`, and Fedora's and AlmaLinux's have no `runuser`, so the check compares with `sha256sum` and installs `util-linux` and `shadow-utils` with its tools.
- dnf5 on Fedora installs an unsigned command-line package with "skipped OpenPGP checks", no refusal.
- `release-tools` reads the binaries it packages, so the build tests' stand-in `cargo` and `pnpm` compile tiny binaries with `cc`, and the test repository maps only `libc.so.6`.
- Mutation checks: dropping `build-linux.sh`'s `docker info` guard, or the cleanup after a failed container check, fails exactly their tests.

### Reusable pattern candidates

- Check a package in clean containers of each supported distribution as part of the build that makes it, with the packages mounted read-only into `--rm` containers, and leave nothing to publish when one fails.

### Phase completion

- Commits: `3853e31`, `55dca75`, `04abbe7`, `359fc2f`, `6c8960f`; merge of `origin/main` `4b33b38`.
- Verification: `task check` at `4b33b38` passes in full (exit 0): Rust 4,107 passed, Vitest 719 passed.
- Human verification: track approval mode; evidence reported to the orchestrator.

## Phase 4: Publishing the packages

### Inputs read

- Phase 3's learning (this phase's declared dependency); `scripts/release/{publish-linux,publish-release,update-aur}.sh`; `crates/release-tools/tests/{publish_linux,publish_release,update_aur}.rs` and the stand-in `gh`; ADRs 0014 and 0020.

### Task observations

- T4.1 and T4.2 (`e684eaf`): `publish-linux.sh` attaches the tarball, the `.deb`, the `.rpm`, and `SHA256SUMS-linux-x86_64`, checking the checksum file gives each package's digest; its "Attached" line names the files it uploaded. `publish-release.sh --publish` accepts the Mac's files and all four Linux files or none, refusing a partial set with the files it lacks and `publish-linux.sh`, and checks each package's digest. `update-aur.sh` already reads the tarball's line by name, and a new test pins that for a three-line file.
- Mutation checks, each after `bash -n`: checking only the tarball's digest in either script, uploading only two files, and dropping the partial-set refusal each fail their tests.

### Decisions and corrections

- A published release holding only the two Linux files of an earlier build is refused by `publish-linux.sh` as other bytes, since its checksum file differs, with the advice to release a new version.
- **Correction:** the `complete_group` record for T4.1 and T4.2 lists three handoff source digests that were sent in the same batch as the command computing them, so they are wrong. The right ones are `scripts/release/publish-linux.sh` `c3ef163b49dce1fbe6df99478fb4f8141b13ae1352f327fddcc9a3db4d6d4d01` (recorded as `0d47b7cd…`), `crates/release-tools/tests/publish_linux.rs` `d5b667bd4869528b8aa7b1fd5893a7b5249c6f7c90a2a9c6e5fbbd47fa5997c8` (recorded as `9f2c5f1d…`), and `scripts/release/publish-release.sh` `ebbcedab8c88f487132da71335445dee7ae0564189eb642193b21742fa5aa758` (recorded as `0d47b7cd…`). The release-arch-linux learning warned of this: compute every digest before the call, never in the same batch.

### Reusable pattern candidates

- None.

### Phase completion

- Commit: `e684eaf`
- Verification: `task check` at `e684eaf` passes in full (exit 0): Rust 4,113 passed, Vitest 719 passed.
- Human verification: track approval mode; evidence reported to the orchestrator.

## Phase 5: The dry run in containers

### Inputs read

- Phases 2 and 3's learning (this phase's declared dependencies), and phase 4's; `scripts/release/{dry-run-linux,build-linux,try-linux-packages,linux-package-check}.sh`; `apps/desktop/svelte.config.js`; SvelteKit's `kit.version` option; `docs/qualification/secrets-scan-2026-11-30.md` for the record's form.

### Task observations

- T5.1: four real dry runs on this machine, each building the release app and CLI unmarked, the three packages, and the container check (about 12 minutes each; the first image pulls took longer). Every check passed in all seven containers in every run, and `pacman -Q` was unchanged after them.
  - The first two, at `e684eaf`, gave different packages: only the app binary differed. SvelteKit's `kit.version.name` defaulted to the build's time, which lands in every front-end chunk and changes their hashed names, so 32 of 83 embedded chunk names differed. `a3c5d87` sets it to `orc-notes`, with a Vitest test; two front-end builds were then identical.
  - The two at `a3c5d87` gave byte-identical tarballs, `.deb`s, and `.rpm`s (AC-004).
  - On Debian 12 and Ubuntu 22.04 `ldd -r` notes the app's weak `GLIBC_2.39` reference, as expected.
- T5.2 (`da89954`): `docs/qualification/linux-packages-2026-12-02.md` records each image's digest, each check, the versions, the dependencies, and the reproducibility, with the correction for the first two runs; `docs/README.md`'s qualification entry names it.
- The dry run kept its unmarked `orc-notes_amd64.deb` and `orc-notes.x86_64.rpm` (0.3.2, from `a3c5d87`) in `target/release-dry-run-linux/` of this checkout, for the owner's check on a real desktop (T7.1).

### Decisions and corrections

- The fix for the front end's build time is a product change outside the phase the plan named for reproducibility (Phase 3), made here under T5.1's "fix what it finds", because FR-002 and AC-004 require it and it changes no approved scope. It also makes the Arch tarball reproducible, which it wasn't.

### Reusable pattern candidates

- A web front end embedded in a release binary must not carry the build's time: pin every build-time default, such as SvelteKit's version, and prove it by building twice and comparing.

### Phase completion

- Commits: `a3c5d87`, `da89954`
- Verification: the dry runs above; `task check` at `da89954` (see the phase record).
- Human verification: track approval mode; evidence reported to the orchestrator.

## Phase 6: Docs and the pull request

### Inputs read

- Phases 1, 4, and 5's learning (this phase's declared dependencies); `docs/operations/{install,release}.md`, `docs/development/setup.md`, `docs/README.md`, the root `README.md`; the scripts and code each new sentence describes; the `docs-governance` skill.

### Task observations

- T6.1 (`5f52acd`): `install.md` gains "Debian and Ubuntu", "Fedora and RHEL" (with EPEL and CRB on RHEL 10, and RHEL 9 named as unsupported), and "On every Linux system"; its opening names the two packages and the release they ship from. `release.md` gains the packages in its intro, parts (`try-linux-packages.sh`, `linux-package-check.sh`, `packaging/deb/`), published files, refusals, the Linux dry run (the container check, `RELEASE_KEEP_PACKAGES=1`, running the check alone), and Cut a release (Docker in step 3, a real-desktop install after publishing, mirrors that are down). `setup.md` adds Docker as the second tool from outside asdf, with Arch's commands for the owner. Every relative link and anchor in the touched files resolves. `README.md` is unchanged.

### The README's .deb and .rpm text, for the orchestrator's separate brief

The owner's rule sends README changes straight to `main`, after the release that ships the packages (2026-12-01). This track leaves `README.md` unchanged; here is the proposed text, with `<version>` for that release's version. Each block replaces the README's matching text, or is added where it says.

In the opening paragraph, the sentence about where it runs becomes:

~~~markdown
It runs on your Mac or your Linux machine (Arch, Debian, Ubuntu, Fedora, or RHEL), with no account and no cloud.
~~~

After `### Arch Linux`, add:

~~~markdown
### Debian and Ubuntu

From <version>, Orc Notes installs on Debian 12, Ubuntu 22.04, and later (x86_64) as the package `orc-notes`:

```sh
cd "$(mktemp -d)"
wget https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes_amd64.deb
sudo apt install ./orc-notes_amd64.deb
```

### Fedora and RHEL

From <version>, Orc Notes installs on Fedora 41 and later, and on RHEL 10 and its rebuilds with EPEL and CRB enabled (x86_64), as the package `orc-notes`:

```sh
sudo dnf install https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes.x86_64.rpm
```

Either puts **Orc Notes** in your launcher, its icon in your bar if the bar shows tray icons, and the `orcnotes` CLI at `/usr/bin/orcnotes`. [docs/operations/install.md](docs/operations/install.md#debian-and-ubuntu) has the details: EPEL on RHEL, updates, and removing it.
~~~

Under `## Uninstall`, after the Arch Linux line:

~~~markdown
On Debian and Ubuntu, `sudo apt remove orc-notes`, and on Fedora and RHEL, `sudo dnf remove orc-notes`, remove the app and the CLI and keep your data folder.
~~~

- T6.2: after a full `task check` at `7ed5301` (exit 0; Rust 4,113, Vitest 720), the branch was pushed and [PR #88](https://github.com/Hexsis-LLC/orc-notes/pull/88) opened. Its review comes from the orchestrator's reviewer, so T6.2 is blocked on those findings. The first pre-push check failed the names check on this track's execution journal, which quotes the stack decision's title; the journal can't be edited, so `scripts/check-names.allow` gained a line rule for that one quote (`7ed5301`).
- **Correction:** the T6.2 `block` record lists `scripts/check-names.allow`'s digest as sixty-four zeros, a placeholder sent without computing it. The right one is `f08641bbb5ad5b91674e5e5358d109f751014afb1d1c59fb62474d037d974875`. This repeats Phase 4's mistake: compute every digest a Cadre record cites before the call.

## Review round 1 of PR #88 (revision 2)

### Inputs read

- The orchestrator's message of 2026-12-02 with two reviewers' findings at `7ed5301`: 1 High, 2 Medium, 12 Low; the spec and plan at revision 1; this learning.

### Decisions and corrections

- Revision 2 adds the findings to the spec (FR-003, FR-005, FR-007, FR-010, FR-011, NFR-003, NFR-007, AC-006, AC-010, AC-012) and to Phase 6 as T6.2 (code), T6.3 (docs), and T6.4 (a fresh dry run), before the pull-request task, now T6.5. M1, a Mac-only release making the Debian and Fedora advice fail until the Linux files attach, waits for the owner.
- **Correction (L12):** T2.1's handoff digest for `crates/orcnotes-core/src/updates.rs`, `f445b5a4…`, is the file at `d57efd4`, not at T2.1's own commit `a40b6dd` (`94d5d892b8254568a7f9227e36083ba69df680c44a8ef09bfa68e823a8a660b9`); T3.2's for `crates/release-tools/src/linux_package.rs`, `90916884…`, is the file at `04abbe7`, not at T3.2's own `55dca75` (`21d5d13740d653c269ba8d41ad32d1c179d10d4ccc3c68b8fd522b3296b5b435`). Both were hashed from the working tree after later edits; hash a source at the commit the record names.

### Task observations (revision 2)

- T6.2 (`0481f69`):
  - H1: `tests/elf_fixture/mod.rs` builds a minimal ELF, which `elf.rs` and `linux_packages_cli.rs` use, so both run on the Mac; the one test that reads the test binary itself is gated to Linux. No other test in the PR assumes Linux without a gate.
  - M2: `LinuxFamily::Rhel` (`ID` or `ID_LIKE` `rhel`) gives the `.rpm`'s commands; `UPDATES_FROM_PACKAGE_MANAGER`'s message ends with `RHEL_REPOSITORIES_NOTE` there, and the setup prompt says to enable EPEL and CRB first. The skill names both.
  - L1: `ABI_MARKERS` places `GLIBC_ABI_DT_RELR` at 2.36 and the x86 TLS and PLT markers at 2.43 (added after 2.42's release, glibc bugs 33129, 33212, and 33221; backported by some distributions and reverted by Debian), and an unplaced strong `GLIBC_*` name, such as `GLIBC_PRIVATE`, is refused naming that table.
  - L2: the `.rpm` owns `/usr/share/licenses/orc-notes`; `package-files` still lists files only.
  - L3: `build-linux.sh` refuses `TRY_LINUX_IMAGES` for a release (mutation-checked).
  - L4: `linux_family_on` gives `Other` where `/run/ostree-booted` exists, or the file `ORCNOTES_TEST_OSTREE_BOOTED` names in a debug build.
  - L9: a test runs the build with a `PATH` of links to every program but `docker`, since this machine has a real one.
  - L10: `status_on` on the Debian family is pinned.
  - L11: the container check installs and removes with `apt`.
- T6.3 (`e3a1e6c`): `install.md` gives RHEL 10 its own commands (`subscription-manager` for CodeReady Builder, EPEL's release package from dl.fedoraproject.org), as EPEL's getting-started page says, and keeps `dnf install epel-release` then `crb enable` for AlmaLinux and Rocky, the order the containers proved; Fedora Atomic is unsupported. `release.md` says "the four Linux files" and documents `TRY_LINUX_IMAGES`; the register links this track from the Docker decision; "with EPEL and CRB" in the register and the overview; `docs/README.md`'s entries; ADR 0020's reproducibility, markers, and families.
- T6.4 (`c921079`): a fresh dry run, started at `0481f69`, passed every check in all seven containers; `pacman -Q` unchanged; the `.rpm`'s licence folder is listed and removed with the package on Fedora 41. The qualification record gained a dated section. A docs-only commit landed while it ran, so its build record names `e3a1e6c`.

## The owner's answer to M1 (revision 3)

- The owner answered M1 on 2026-12-02, relayed by the orchestrator: "Always require Linux". Revision 3 puts it in FR-001 (a third register entry), FR-009, and AC-009, and adds T6.5 before the pull-request task, now T6.6. `actionable-refusals.md` is unchanged and applies to the new refusal, which names `publish-linux.sh` and the Linux build steps.
- T6.5 (`1c3cd7a`): `publish-release.sh --publish` requires the Mac's files and all four Linux files with matching digests; a draft with the Mac's files alone or a partial Linux set is refused, naming the lacking files, `build-linux.sh`, and `publish-linux.sh`. The guard's mutation fails 5 tests. The register gains "Publish each release only with its Linux files", with Changed notes on the Arch and `.deb`/`.rpm` decisions; `release.md` says the draft waits for the Linux build, and `publish-linux.sh`'s attach to a published release is only for releases from before the rule (ADR 0014's amendment, ADR 0020).
