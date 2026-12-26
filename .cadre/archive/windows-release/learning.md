# Incremental Learning: Release Orc Notes for Windows

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":2,"planRevision":2,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"4800e090b4116ccb21e0422830a3fb237203c38ec528437347c90e99b952b9b9"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 2
- Plan revision: 2

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | The CLI gains `UPDATES_FROM_INSTALLER` and Windows text for `NOT_INSTALLED_CLI`, and the release scripts gain refusals. | Give the exact fix. Build install and update advice from the core's one place per delivery. Keep `task install` out of text for people who use Orc Notes. Where only a person can follow the advice, pin its text and details and say why the test doesn't run it. Scripts name the fix and install nothing. |

`core-invariant-guards` and `scope-guards-to-the-change` govern rules over work, which this track doesn't touch.
<!-- cadre:pattern-seed:end -->

## Phase 1: Windows as a released platform

### Inputs read

The Pattern Seed above, the approved specification and plan, `AGENTS.md`, and the code, tests, and docs each task names.

### Task observations

- **T1.1** (`9b800899`): the preview's source, reviewed file by file. Windows paths lose the `\\?\` prefix in one place, `detect::canonical`, so every stored path has one form.
- **T1.4** (`be4ff55e`): `publish-windows.sh` and `publish-linux.sh` share `attach-files.sh`, and `publish_linux.rs` passed unchanged.
- **T1.2** (`039eb237`): install and update advice is a function of the delivery passed in, so CI on Linux tests what Windows says.
- **T1.3** (`bca83619`, then `32bb14f4` after review): WebView2 reloads the page on Ctrl+F5, Shift+F5, and Ctrl+Shift+R as well as F5 and Ctrl+R.
- **T1.5** (`45f94389`): the README change waits for 0.8.0 to be published, since its download link doesn't work before then.

### Decisions and corrections

- The orchestrator moved AC-007 from the owner's PC to GitHub's Windows runner. T2.1's record says what that left unchecked.
- Two tests that weren't limited to one platform still expect the old behaviour on Windows, in `sync_local.rs` and core's `setup_prompt.rs`. `cargo check` for Windows can't show that. When a platform's behaviour changes, search the tests for `cfg!(target_os` and for the old text, not only for tests that fail on the Mac.
- `File::sync_all` on a file opened read-only fails on Windows with "Access is denied". `data_move.rs` does that twice.

### Reusable pattern candidates

None proposed.

### Phase completion

- Commit: `5dd4a8894819d7430b67679a0813b0b6735b9a1e`
- Human verification: none by hand. Agents verified, and the orchestrator approved under the owner's standing rules.

## Phase 2: Track-level User Manual Verification

### Observations

- An install check in CI proves files, versions, registered links, and kept data. It doesn't show that the app's window works.
- Word a run by what it ran: which commit, which build it updated from, and whether it is red.

### Phase completion

- Commit: `5dd4a8894819d7430b67679a0813b0b6735b9a1e`
- Human verification: none by hand, as in Phase 1.
