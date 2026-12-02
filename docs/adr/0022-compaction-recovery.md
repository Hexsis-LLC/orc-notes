---
status: accepted
---

# Recover an agent's context after compaction with a context check, an instruction block, and harness hooks

When a harness compacts an agent's conversation, the agent loses the rules Orc Notes holds it to unless something puts them back. Before this, only the skill asked the agent to run `orcnotes session resume`, and on 2026-12-01 the orchestrator forgot to after a compaction and broke three start rules. The owner wants it fixed in every harness ([decision](../product-decisions.md#recover-an-agents-context-after-compaction-in-any-harness)). The Cadre track `retro-findings` builds three layers ([spec](../../.cadre/tracks/retro-findings/spec.md)), each catching what the one before can't, and [the research note](../research/agent-instruction-files-and-compaction-2026-12-01.md) records what each harness loads and keeps.

## The context check

- A session's context check comes due at its first session write once, since its latest start, resume, reopen, or hook re-arm, it has made at least 40 writes or 60 minutes have passed. That write and every session write after it is refused with `CONTEXT_CHECK`, in one line, until `orcnotes session resume`.
- **The defaults** come from the owner's database on 2026-12-01: the main session made 1,059 entry versions and log lines over 46 active hours (a median of 16 an hour, a mean of 23, a peak of 74), and was resumed only 4 times in 3 days although it was compacted more often. Sixty minutes bounds the work done at the usual pace before the agent re-reads where it stands; 40 writes caps a burst, about 30 minutes at the peak. They are workspace thresholds, `context_check_every` and `context_check_after_secs`, which change only on the user's word (`--user-said`), like the others.
- **Order:** after the skill gate and before `INSTRUCTIONS_PENDING`, so an agent that may have lost its context resumes first and then reads what else holds it. `instructions ack`, the settle commands, and `checkpoint run` aren't writes and aren't held; the `session` lifecycle commands never are.
- **Cadences:** `session resume` already makes the start instructions pending, so the check re-arms them only through it. It counts its own writes and time, never resets an `every:<N>` count, and a refused write isn't counted, so no checkpoint opens on one.

## The instruction block

- `orcnotes skills install` keeps a block in each harness's user-level instruction file: `<claude-config>/CLAUDE.md` (`CLAUDE_CONFIG_DIR`, else `~/.claude`) and Codex's `<codex-home>/AGENTS.md` (`CODEX_HOME`, else `~/.codex`), or `AGENTS.override.md` there when it isn't empty, since Codex reads that instead. T3 Code runs one of the two and loads its file.
- **Never in a repository.** The owner chose "User-level only". A block in a repository's committed `AGENTS.md` or `CLAUDE.md` would change every checkout whenever an instruction changed and carry this machine's session names into commits.
- **Markers:** `<!-- orcnotes:block:start v=<cli version> sha256=<hash> -->` and `<!-- orcnotes:block:end -->`, each on its own line, where the hash covers the lines between them. Orc Notes changes only those lines, writes through a temporary file renamed into place, keeps the file's permissions, and creates the file when it doesn't exist.
- **Content,** within 6,000 characters: the rule to resume after compaction before the next write; this machine's open sessions in the file's harnesses, grouped by workspace and its repository path; the global, harness, and listed workspaces' start instructions, one line of at most 200 characters each; and, when something is left out, how many and the command that prints the rest. No entry titles, bodies, next steps, or log text.
- **Refresh:** the installed CLI rewrites it whenever its content would change, after a session starts, resumes, reopens, closes, is deleted or restored, or changes harness, and after any instruction changes, and only when it differs. A refresh that can't be written refuses writes with `SKILL_REFRESH_FAILED`.
- **Hand edits:** lines between the markers that no longer match the hash, a start marker with no end, or two blocks are refused with `INSTRUCTION_BLOCK_EDITED`, writing nothing to that file, with advice to move the person's text out and delete the block.
- **Removal:** `orcnotes skills remove` takes the block out byte for byte, and deletes a file Orc Notes created that held only the block. A block is added at the end of a file, after a line break when the file doesn't end in one; its first line, `<!-- orcnotes:block:added created=yes|no newline=yes|no -->`, inside the hash, records whether Orc Notes created the file and added that line break, so removal undoes exactly that with no database, which `skills install` never creates.
- **Symbolic links:** a `CLAUDE.md` or `AGENTS.md` that is a symbolic link may point into a repository, such as a dotfiles checkout, so `skills install` refuses to write through it, as it refuses for the skill copy, and the refresh and the skill gate skip it.

## Harness hooks

- **Claude Code:** `skills install` merges a `SessionStart` hook (matcher `startup|resume|compact`) and a `PreCompact` hook into `<claude-config>/settings.json`, beside every other key and hook, found again by their command. `PostCompact` can't add context, so it isn't used.
- **Codex:** a `SessionStart` hook (matcher `startup|resume|compact`) in `<codex-home>/hooks.json`. Codex ignores `PreCompact`'s output, and runs a hook only once the user trusts it in `/hooks`, so `skills install` says so. The owner approved hooks for other harnesses "as they gain hooks".
- Settings that aren't valid JSON are refused with `HARNESS_SETTINGS_INVALID`, writing nothing. `skills remove` takes out exactly Orc Notes' hooks.
- **`orcnotes session context --harness <harness> [--pre-compact]`** reads the hook's input (`session_id`, `source`, `cwd`) and prints at most 10,000 characters, Claude Code's limit. For a bound session on `compact` or `resume`, it prints the session's summary, shortened to fit, records a `context_reloaded` session event, makes the start instructions pending, and restarts the context check. Otherwise it lists the workspace's open sessions on this machine and says to resume. With `--pre-compact` it prints what the summary must keep, and records nothing. It always exits 0, so a hook never blocks the harness.
- **The binding:** a harness hook knows its conversation's ID, but not the Orc Notes session. Claude Code's `SessionStart` hook appends `export ORCNOTES_HARNESS_SESSION=<id>` to `CLAUDE_ENV_FILE`, and `session start` and `session resume` record `(harness, harness session ID) → session` in the machine-local `harness_sessions` table when that variable is set ([ADR 0021](0021-schema-version-7-checklists-retros-and-refusal-log.md)). The binding only tells the hook which session to re-arm: no write's session ever comes from it, and every write still names `--session` ([decision](../product-decisions.md#make-every-write-explicit)).

## Isolation

A build that isn't the installed CLI now needs `CODEX_HOME` set as well as `ORCNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR` ([ADR 0006](0006-acknowledgement-model.md)), so no test or branch build writes into the person's real `~/.codex`.

## Considered Options

- **The context check as a pending instruction** that re-arms the start instructions itself. Rejected: it would make them pending without the agent reading where it stands, which is what a lost context needs; resume does both.
- **Counting the context check from the last checkpoint or acknowledgement.** Rejected: neither shows that the agent re-read its session.
- **The block in the repository's `AGENTS.md` and `CLAUDE.md`, or a gitignored local file it includes.** Rejected: the first changes committed files and leaks session names; the second needs the committed file edited once and works only where the harness has an include syntax. The owner chose "User-level only".
- **Choosing the session after compaction by guessing**, such as the most recently resumed open session. Rejected as lenient: the hook re-arms a session only through the binding its own conversation recorded.
- **Taking a write's session from `ORCNOTES_HARNESS_SESSION`.** Rejected: every write names its session explicitly.

Accepted on 2026-12-02, by the implementation agent under the owner's approval of the `retro-findings` track, relayed by the orchestrator. Numbered 0022 for now: renumber it to the next free number when it merges.
