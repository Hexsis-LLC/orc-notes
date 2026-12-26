# Agent instruction files and compaction, 2026-12-01

> Amended on 2026-12-14: [agent-skills-per-harness-2026-12-14.md](agent-skills-per-harness-2026-12-14.md) confirms both renames from the vendors' own pages, and finds that at `openai/codex` commit `4a0dc51` Codex builds its `AGENTS.md` chain once per run and reruns discovery only when the environment, trust, or `project_doc_max_bytes` changes, so this note's finding that Codex rereads the file from disk after compaction is unconfirmed there. The track that note informs installs the skill for each harness ([decision](../product-decisions.md#install-the-orc-notes-skill-for-each-managed-harness)).

> Amended on 2026-12-12: the harness set is no longer closed; agents register other harnesses with `orcnotes harness add` ([decision](../product-decisions.md#show-each-sessions-overview-in-the-app-and-let-agents-register-harnesses)).

> Amended on 2026-12-02: the owner removed the instruction block and the harness hooks before any release, so these findings no longer drive a design. Orc Notes recovers an agent's context through the CLI's context check alone, which works the same in every harness ([decision](../product-decisions.md#recover-an-agents-context-after-compaction-in-any-harness), [ADR 0022](../adr/0022-compaction-recovery.md)). The findings stand as observed on 2026-12-01.

Which instruction files each agent harness loads, whether it keeps them after it compacts a conversation, and which hooks can put text back into the context. This research informed where Orc Notes keeps its instruction block and which hooks it installs ([decision](../product-decisions.md#recover-an-agents-context-after-compaction-in-any-harness), [spec](../../.cadre/archive/retro-findings/spec.md), FR-089).

Every claim comes from the vendor's own docs or source code, read on 2026-12-01. Pages showed no date unless one is given. **Unconfirmed** marks anything those sources don't settle.

Two harnesses changed name before this research:

- Cursor is now **Grok Build**. Every `cursor.com/docs/*` page redirects to `docs.grok.com/build/*`, and the CLI is `grok`.
- Gemini CLI "was replaced by Antigravity CLI on June 18th, 2026", as its docs' banner says.

Orc Notes' harness set is `claude-code`, `codex`, and `t3-code`. T3 Code runs Claude Code or Codex underneath, so it loads their files and runs their hooks.

## Summary

| Harness             | User-level file                                                           | Re-read after compaction                       | Hook that can re-inject after compaction                  |
| ------------------- | ------------------------------------------------------------------------- | ---------------------------------------------- | --------------------------------------------------------- |
| Claude Code         | `~/.claude/CLAUDE.md`                                                     | Promised for the project-root `CLAUDE.md` only | `SessionStart`, matcher `compact`                         |
| Codex               | First non-empty of `~/.codex/AGENTS.override.md` and `~/.codex/AGENTS.md` | Yes, from disk, in its source                  | `SessionStart`, source `compact`, once the user trusts it |
| Grok Build (Cursor) | TUI: `~/.grok/`; desktop: in the app's settings                           | Not documented                                 | Not documented                                            |
| Gemini CLI          | `~/.gemini/GEMINI.md`                                                     | Kept from the copy read at startup             | None                                                      |
| Antigravity         | `~/.gemini/AGENTS.md`, `~/.gemini/GEMINI.md`, and others                  | Docs say rules "remain active"                 | None                                                      |

## Claude Code

Sources: [memory](https://code.claude.com/docs/en/memory), [context window](https://code.claude.com/docs/en/context-window), [hooks](https://code.claude.com/docs/en/hooks), [environment variables](https://code.claude.com/docs/en/env-vars).

- **User level:** `~/.claude/CLAUDE.md` and `~/.claude/rules/*.md`. `CLAUDE_CONFIG_DIR` overrides the configuration folder (default `~/.claude`). **Unconfirmed:** the environment-variable page doesn't say that `CLAUDE.md` moves with it; Orc Notes already installs its skill under `CLAUDE_CONFIG_DIR`.
- **Project level:** `./CLAUDE.md` or `./.claude/CLAUDE.md`, and `.claude/rules/`; `AGENTS.md` only when there is no `CLAUDE.md`. Files in parent folders load at launch, those in subfolders on demand. A file over 4 MiB is skipped, and the docs suggest staying under 200 lines. `@path` imports a file, up to four hops deep; an import outside the working folder asks for approval once.
- **Local-only file:** `./CLAUDE.local.md` is supported, and the docs say to add it to `.gitignore`.
- **Compaction:** "Project-root CLAUDE.md survives compaction: after `/compact`, Claude re-reads it from disk and re-injects it into the session." Context that hooks added earlier is summarised with the rest, and `SessionStart` hooks matching `compact` run again, with their output added to the compacted context.
- **Hooks:** in `~/.claude/settings.json`, `.claude/settings.json`, or `.claude/settings.local.json`.
  - `SessionStart` matchers: `startup`, `resume`, `clear`, `compact`, `fork`. Plain standard output, or `hookSpecificOutput.additionalContext`, is added to the context, up to 10,000 characters.
  - `PreCompact` (matchers `manual` and `auto`): its standard output becomes instructions for the compaction summary, up to 10,000 characters, and it can block compaction.
  - `PostCompact` receives the summary and can't add context.
  - A `SessionStart` hook can append `export` lines to the file `CLAUDE_ENV_FILE` names, so later Bash commands in that session see them.

## Codex

Sources: [AGENTS.md](https://learn.chatgpt.com/docs/agent-configuration/agents-md) (the old `developers.openai.com/codex/guides/agents-md` redirects there), [hooks](https://learn.chatgpt.com/docs/hooks), and the `openai/codex` source at `b608736` (2026-12-01).

- **User level:** the first non-empty of `~/.codex/AGENTS.override.md` and `~/.codex/AGENTS.md`. The folder is `~/.codex` "unless you set `CODEX_HOME`".
- **Project level:** from the project root (usually the Git root) down to the working folder, at most one file per folder: `AGENTS.override.md`, then `AGENTS.md`, then the names in `project_doc_fallback_filenames`. Files are joined root first, up to `project_doc_max_bytes`, "32 KiB by default". The docs give no include syntax.
- **Local-only file:** not documented.
- **Compaction:** not documented, but the source re-injects it. `codex-rs/core/src/compact.rs` says "Re-inject canonical context from the current session since we stripped it from the pre-compaction history", and the test `manual_compaction_refreshes_global_instructions_for_next_turn` in `core/tests/suite/compact.rs` rewrites `AGENTS.md` before `/compact` and finds the new text on the next turn, so the file is read from disk again. [Issue #46186](https://github.com/openai/codex/issues/46186) (open) asks for this to be documented.
- **Hooks:** "Hooks are enabled by default." They live in `$CODEX_HOME/hooks.json`, `.codex/hooks.json` (trusted projects only), `/etc/codex/hooks.json`, or `[hooks]` in `config.toml`.
  - `SessionStart` sources: `startup`, `resume`, `clear`, `compact`, `fork`. Its standard output, or `additionalContext`, "is added as extra developer context". After a compaction, matching hooks run before the next model request.
  - `PreCompact` and `PostCompact` ignore standard output; they can only stop the run.
  - The user must review and trust every hook that isn't managed (in `/hooks`) before it runs.

## Grok Build, formerly Cursor

Sources: [rules](https://docs.grok.com/build/agents-window/rules), [project rules](https://docs.grok.com/build/features/project-rules), [settings](https://docs.grok.com/build/settings/reference), [hooks](https://docs.grok.com/build/features/hooks), [agent window hooks](https://docs.grok.com/build/agents-window/hooks).

- **User level:** the desktop app keeps User Rules in its settings, with no documented file. The TUI reads "global rules in `~/.grok/`", where `GROK_HOME` defaults to `~/.grok`.
- **Project level:** the desktop app reads `.cursor/rules` (`.mdc` files) and `AGENTS.md` in the root and subfolders. The TUI reads, in each folder from the repository root to the working folder, `AGENTS.md`, `AGENT.md`, `CLAUDE.md`, `CLAUDE.local.md`, `.grok/rules/*.md`, `.claude/rules/*.md`, and `.cursor/rules/*.md`, "in full, with no size cap".
- **Local-only file:** the TUI skips ignored files, so a gitignored `CLAUDE.local.md` may never load. **Unconfirmed.**
- **Compaction:** not documented. The TUI compacts at `auto_compact_threshold_percent` (85 by default).
- **Hooks:** the desktop app reads `~/.cursor/hooks.json` and `.cursor/hooks.json`; `sessionStart` returns `additional_context`, and `preCompact` only observes. The TUI reads `~/.grok/hooks/*.json` and `.grok/hooks/*.json` and has `SessionStart`, `PreCompact`, and `PostCompact`, but documents no `compact` source and no way its output reaches the context.

## Gemini CLI, replaced by Antigravity CLI

Sources: [GEMINI.md](https://geminicli.com/docs/cli/gemini-md/) (updated 2026-06-18), [hooks reference](https://geminicli.com/docs/hooks/reference/) (updated 2026-04-10), and the `google-gemini/gemini-cli` source at `4b17d50`.

- **User level:** `~/.gemini/GEMINI.md`. `GEMINI_CLI_HOME` moves the folder `.gemini` is created in.
- **Project level:** `GEMINI.md` in the workspace's folders and their parents; files further down load when a tool touches that folder. `context.fileName` can add `AGENTS.md`. `@file.md` imports a file, up to five deep, from inside the project root only.
- **Local-only file:** not documented.
- **Compaction:** not documented. In the source, `startChat()` in `client.ts` rebuilds the system prompt after compression from the memory read at startup, so the files stay in context, as they were when the session began.
- **Hooks:** in `~/.gemini/settings.json` or `.gemini/settings.json`. `SessionStart` sources are `startup`, `resume`, and `clear`, with no compression source; `PreCompress` can't change the compression.

## Antigravity

Sources: [rules](https://antigravity.google/docs/rules), [customization discovery](https://antigravity.google/docs/customization-discovery), [compact](https://antigravity.google/docs/commands/compact), [hooks](https://antigravity.google/docs/hooks).

- **User level:** `~/.gemini/AGENTS.md`, `~/.gemini/GEMINI.md`, `~/.gemini/config/AGENTS.md`, `~/.gemini/config/GEMINI.md`, and `~/.gemini/config/rules/*.md`. No variable to move them is documented.
- **Project level:** `AGENTS.md`, `GEMINI.md`, and `.agents/rules/*.md` (formerly `.agent/rules`), from the workspace folder up to the repository root, not in subfolders. A file over 24,000 bytes is cut off, and always-on rules share 20,000 tokens. `@[label](path)` inlines a file; the CLI doesn't support it in rules.
- **Local-only file:** not documented.
- **Compaction:** "your loaded rules, skills, tools, and MCP servers remain active as usual"; whether they are read from disk again isn't said.
- **Hooks:** `~/.gemini/config/hooks.json` and `.agents/hooks.json`, with `SessionStart`, `PreToolUse`, `PostToolUse`, `PreInvocation`, `PostInvocation`, and `Stop`, and no compaction event.

## What Orc Notes takes from this

- The instruction block goes into `~/.claude/CLAUDE.md` and Codex's user-level file, the one Codex reads (`AGENTS.override.md` when it isn't empty), and into no repository. Codex reads its file again after compaction. Claude Code promises that only for the project-root `CLAUDE.md`, so in Claude Code the `SessionStart` hook matching `compact` is what brings the session back.
- Claude Code and Codex both re-run `SessionStart` hooks after compaction, so both get one. Only Claude Code's `PreCompact` output shapes the summary, so only Claude Code gets that hook.
- The block's limit of 6,000 characters fits Codex's 32 KiB, Antigravity's 24,000 bytes, and Claude Code's guidance.
- Grok Build, Gemini CLI, and Antigravity are outside the harness set. The `agent-skills` track can extend the block and hooks to them as they gain what they need.
