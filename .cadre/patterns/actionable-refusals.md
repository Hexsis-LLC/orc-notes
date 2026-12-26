# Pattern: Give refusals advice an agent can follow exactly

## Use when

A CLI refusal tells the agent what to do next, especially when the way out passes through something reads hide (a deleted session or entry), something with a name that can repeat, or a second refusal. Agents follow advice literally, so advice that is ambiguous, leaves side effects, or leads into another refusal makes the agent loop. Use it for every new refusal, and for every change to one.

## Guidance

- Say what to do from where the agent stands, with the exact `orcnotes …` commands in backticks. When one refusal covers several items, list each in `error.details`.
- Name an exact handle the agent can pass back. When the advice restores something hidden, give the handle that picks it out even when names repeat: `details.deleted_sessions` items are `{session, deleted_at}`, and the advised `orcnotes session restore` adds `--deleted-at` when another deleted session shares the name.
- When no handle the CLI accepts tells some items apart, quote no command for them and say that they need the user, so the commands the advice gives and the items it counts agree. `session start`'s `SESSION_EXISTS` quotes one `orcnotes session restore <stored name> --deleted-at <time> --reason <text>` for each deleted session its time picks out, and names the sessions deleted at the same moment as needing the user. `session restore --deleted-at` refuses such a tie with `INVALID_INPUT` rather than picking one.
- When the advice brings back hidden data to reach something, end it by hiding that data again (`orcnotes session delete` after the restore, take over, and reopen or unlink), so following it leaves nothing the agent didn't ask for.
- Never let a refusal block the only command that clears it. List the exemptions with the rule, as ADR 0006 does: `skills ack` skips the acknowledgement check, `instructions ack` skips pending instructions and overdue entries, and the command that resolves an overdue entry skips the overdue check.
- When the agent must act before it can acknowledge, the order the advice gives must work: a close refused over close instructions says to do what each asks, acknowledge each, then close again, and acknowledging a close instruction before a close stored it is refused with a pointer to `orcnotes session close`.
- Prove the advice works without copying its wording: a test extracts the backticked commands from the refusal and runs them in order, then checks the original command now succeeds (`crates/orcnotes/tests/deleted_session_guards.rs`). Run it in temporary folders and a temporary `PATH`. Such tests also catch backticked words that aren't commands, such as a bare program name or a variable prefix. Split each command as a shell does (`support::shell_words`), never on whitespace, and turn off test helpers that fill in required flags, or wrong advice still passes.
- Quote names and text the agent gave, and keep the command valid when one starts with `-`: build it with `renamed::command` and `renamed::flag`, and wrap it with `renamed::code_span`, which copes with a backtick inside.
- A refusal that wraps another error carries the inner error's fix, and never prints empty details.
- When only the person can follow the advice, because it installs a system package or an app (`makepkg -si`, `pacman -S`, `brew install`), pin its exact text and `details.commands` instead, and say in the test's comment why it isn't run (`crates/orcnotes/tests/update_linux.rs`).
- Scripts refuse the same way: a release or setup script names the file, package, or command that fixes it, such as the `sudo pacman -S --needed <packages>` that installs what is missing, and installs nothing itself. The sync service's start-up refusals name the variable and a valid value, or the command that fixes the data folder, and change nothing themselves.
- Advice for a person who uses Orc Notes names how they install it on their platform, not how a contributor does: on macOS `orcnotes update`, or the cask (`brew install --cask hexsis-llc/tap/orc-notes`) where it isn't installed; on Linux the commands of the system's own package, `orc-notes-bin` on Arch or `orc-notes` on Debian, Ubuntu, Fedora, and RHEL; on Windows `orcnotes update`, or the installer. Keep `task install` to text about a build from a checkout. Build the advice from one place per delivery (`updates::install_advice` and `updates::newest_release_advice` in the core) so every refusal and the skill give the same commands, and pass the delivery or Linux family in, so one machine can test what the others say, and give the skill's row the message's own advice rather than a summary of it.

## Tradeoffs and limits

- Exact advice ties the refusal text to the CLI's commands. The skill text test and the advice-running tests catch a rename that leaves advice stale.
- Hiding restored data again is a separate step the agent can skip; the advice can only ask for it.
- This pattern covers the wording and the way out. Where and when to run the guard is in [core-invariant-guards](core-invariant-guards.md) and [scope-guards-to-the-change](scope-guards-to-the-change.md).

## Provenance

- Track: `strict-cli`
- Phase/task: `P17/T17.2`, `P18/T18.1`, `P18/T18.2`, `P20/T20.1`, `P20/T20.2` (review findings `deleted-session-advice-ambiguous-name` and `deleted-session-left-restored` in cycle 2, and PR #27 rounds 3 and 4)
- Commits: `c79b8cf`, `9278a1a`, `acfe8fb`, `ec6dfe3`, `6085b13`
- Archived at: 2026-11-29
- Refresh `20261130d`:
  - Ties: quick records `session-exists-deleted-at-advice`, `session-exists-advice-review`, and `session-exists-advice-review-2` (issue #36, PR #39 rounds 1 and 2; `2093f0e`, `2598705`, `9d6d109`).
  - Commands that aren't commands: track `rename-orc-notes` P3 (`b354dec`).
  - Advice only the person can follow, and scripts' refusals: tracks `release-homebrew` P2 and `release-arch-linux` P3 and P5 (`460a25a`, `f72c0cc`, `99876e9`).
  - The `orcnotes` names follow the rename to Orc Notes.
- Refresh `20261201`:
  - Install advice per platform: quick records `user-install-advice` and `user-install-advice-review` (PR #69; `ebf0598`, `11840e9`).
  - The sync service's start-up refusals: track `sync-service` P1 (`b742024`, `3fcb630`).
- Refresh `20261226`:
  - Splitting, quoting, and names that start with `-`: track `agent-friction` P2 (`d57a02dc`, and review rounds 1 and 2 of PR #223).
  - Helpers that fill in flags: track `tracking-health` P11 (`cecdf37`).
  - Wrapped errors: track `retro-findings` P13 (`5857263`).
  - Install advice for `.deb`, `.rpm`, and Windows: tracks `release-deb-rpm` (`d57efd40`), `windows-release` P1 (`039eb237`), and `windows-updater` (`e9d790df`).
