# Incremental Learning: Update Orc Notes from the app on Windows

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":1,"planRevision":1,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"4800e090b4116ccb21e0422830a3fb237203c38ec528437347c90e99b952b9b9"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 1
- Plan revision: 1

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | `NOT_BUNDLED_CLI` gains Windows advice, the update advice changes, and the release scripts and the installer gain refusals. | Give the exact fix. Build install and update advice from the core's one place per delivery, and give the skill's row the message's own advice. Where only a person can follow it, pin its text and say why the test doesn't run it. Scripts name the fix and install nothing. |

`core-invariant-guards` and `scope-guards-to-the-change` govern rules over work, which this track doesn't touch.
<!-- cadre:pattern-seed:end -->

## Phase 1: Windows updates itself

### Inputs read

The Pattern Seed above, the approved specification and plan, `AGENTS.md`, and the code, tests, and docs each task names.

### Task observations

- **T1.1** (`e9d790df`): a process the CLI starts itself holds the caller's output pipe open until it ends. Windows' shell starts the app instead, and a test with captured output pins it.
- **T1.2** (`01f1c9ac`): Tauri serves the page from `http://tauri.localhost` on Windows, so a mock of the app's address has to differ by platform.
- **T1.3** (`a9cb2e07`): Windows lets a running program be renamed, but not deleted or overwritten. The installer moves both programs aside before it writes anything.

### Decisions and corrections

- `9d2f3a1b`: replacing a file on Windows can fail with "Access is denied" while another program holds it for a moment, most likely a virus scanner. `whole_file::replace` tries again for under a second.

### Reusable pattern candidates

None proposed.

### Phase completion

- Commit: `e60e288f493059422a23bbb586d6edba6a760c44`
- Human verification: none by hand. The building agent verified headless, as the orchestrator assigned.

## Phase 2: A release carries the update, and it is proven

### Task observations

- **T2.1** (`5c25c16b`): installed apps on both platforms read one `latest.json`, so one script signs both updates.
- **T2.2** (`c5539199`): the README change waits for the release that has the updater.
- **T2.3** (`e60e288f`): the proof is run 51750956609, with builds of `e60e288f` from run 51746501624.

### Decisions and corrections

- GitHub's Windows runner is elevated, and WebView2 ignores `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` in an elevated program. A machine policy on the runner opens its debugging port.
- UI Automation didn't find the installer's message box; plain Win32 window calls did.
- An agent's process that is running across an update can't write once the new app has refreshed the skill: the older CLI refuses under a newer skill. The same command works with the new CLI.
- Prove a trial script against builds an earlier run made, before the full run. It takes minutes, not half an hour.
- Once, a moved file was still there after a held install. The cause wasn't found, and it didn't happen again in two later runs. The next install deletes such a file.

### Reusable pattern candidates

None proposed.

### Phase completion

- Commit: `e60e288f493059422a23bbb586d6edba6a760c44`
- Human verification: none by hand, as in Phase 1.

## Phase 3: Track-level User Manual Verification

### Observations

- The review of pull request #360 at `e60e288f` found one Medium and two Lows. `8957a26c`, `37ec0864`, and `fdcd75bf` fix them, each with a test that fails without the fix.
- When one step decides files that two platforms attach, a refusal about either must name both platforms' files. Advice that replaces only one leads back to the same refusal.
- Windows won't delete or rename a folder a program runs in. A program the CLI starts and leaves running needs a working folder of its own.
- When a platform installs an update at another moment than the others, say so wherever an agent reads what to do next: the skill, the refusal's row, and the command's own text.
- `release-tools`' script tests don't run on Windows. A short trial run on Linux, against the old and the new script, showed that they fail first.

### Not checked

- The runner's proof ran at `e60e288f` and wasn't repeated after the review's fixes.
- The real `sign and attach` job, with the updater's own key, first signs a Windows build at the next release.

### Phase completion

- Commit: `fdcd75bf2d5bbe843f2bec9f236a98480a198efc`
- Human verification: none by hand, as in Phase 1.
