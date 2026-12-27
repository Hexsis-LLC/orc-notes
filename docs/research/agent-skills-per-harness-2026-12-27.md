# Agent skills in each harness, checked again on 2026-12-27

What changed since [agent-skills-per-harness-2026-12-14.md](agent-skills-per-harness-2026-12-14.md), and where each harness reads skills on Windows, which that note leaves out. It informs the Cadre track `harness-agent-skills` ([spec](../../.cadre/tracks/harness-agent-skills/spec.md)). What this note doesn't mention still reads as that one says.

Every claim comes from the vendor's own docs or source code, read on 2026-12-27. **Unconfirmed** marks what no page or source settles. Nothing was run on a Windows PC.

## What changed

- **Codex no longer shows the model a skill's description.** "Codex CLI 0.175.0 included each skill's name, location, and description in the model's initial list by default. Starting in 0.176.0, the default list includes only names and locations." The model can pick a skill "when its `name` matches your task", so "If the task appears only in a skill's description, mention the skill explicitly". `omit_skill_descriptions = false` under `[features]` in `~/.codex/config.toml` brings descriptions back ([build skills](https://learn.chatgpt.com/docs/build-skills)). 0.176.0 is from 2026-12-10 ([release](https://github.com/openai/codex/releases/tag/rust-v0.176.0), pull request #65812 there), so the note of 2026-12-14 missed it. An agent in Codex therefore doesn't start the Orc Notes skill from its description: someone names it, with `$orcnotes` or in words.
- **The list's budget covers names and locations:** 2% of the context window, or 8,000 characters when the window's size is unknown. Over it, Codex omits some skills and shows a warning (same page).
- **Antigravity's folders are the same three groups.** The page now says that the app reads only `~/.gemini/config/skills/` and `~/.agents/skills/`, that the CLI also reads `~/.gemini/antigravity-cli/skills/` and `~/.gemini/skills/`, and that the standalone IDE lists `~/.gemini/config/skills/` and the legacy `~/.gemini/antigravity/skills/`, not `~/.agents/skills/` ([skills](https://antigravity.google/docs/skills/)). Whether the IDE reads the shared folder is **Unconfirmed**. In a project it also recognises `.agent/`, `_agents/`, and `_agent/` ([customization discovery](https://antigravity.google/docs/customization-discovery/)).
- **Grok Build's TUI sends the list of skills again after compacting,** under "Available Skills", and nothing there sends a skill's whole text ([`compaction_context.rs`](https://github.com/xai-org/grok-build/blob/2bdd1d6a6369de0e8c68132ea4539e9abd9e14a8/crates/codegen/xai-grok-shell/src/session/helpers/compaction_context.rs)). The public source is older than the releases: its last commit is from 2026-09-29, and the newest release, 1.6.4, from 2026-12-24.
- **Grok Build's TUI finds Claude Code's skills under the home folder only,** as `<home>/.claude`, and doesn't follow `CLAUDE_CONFIG_DIR` or read `~/.codex/skills/` ([`skills.rs`](https://github.com/xai-org/grok-build/blob/2bdd1d6a6369de0e8c68132ea4539e9abd9e14a8/crates/codegen/xai-grok-agent/src/prompt/skills.rs)).

These are unchanged: Claude Code's folders, its 5,000 tokens of each skill after compaction within 25,000 in all, and its 1,536-character description ([skills](https://code.claude.com/docs/en/skills)); Codex's `~/.agents/skills/` and deprecated `$CODEX_HOME/skills/` ([`host_roots.rs`](https://github.com/openai/codex/blob/9e3eebc427355eade47c0e085b0c0362dde83010/codex-rs/ext/skills/src/host_roots.rs)); Antigravity's 24,000 bytes, 800 lines, and 45 KiB; Grok Build's folders, "`~/.agents/skills/` is the only directory both surfaces read" ([desktop app skills](https://docs.grok.com/build/agents-window/skills)), and its TUI's 25,000 tokens. The name stands too: Cursor became the Grok Build desktop app on 30 November 2026 ([announcement](https://grok.com/news/cursor-is-now-grok-build)).

## Windows

| Harness     | User-level folder for Orc Notes' copy | How it finds the home folder                                                                                                                                                                                                                                                                                                                                                             |
| ----------- | ------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Claude Code | `%USERPROFILE%\.claude\skills\`       | "On Windows, the path is `%USERPROFILE%\.claude`" ([the `.claude` folder](https://code.claude.com/docs/en/claude-directory)); `CLAUDE_CONFIG_DIR` replaces it ([settings](https://code.claude.com/docs/en/settings))                                                                                                                                                                     |
| Codex       | `%USERPROFILE%\.agents\skills\`       | The docs write `$HOME/.agents/skills` and give no Windows form of it; they do give `%USERPROFILE%\.codex` for Codex's own folder ([Windows app](https://learn.chatgpt.com/docs/windows/windows-app)). The source asks Windows for the profile folder and reads neither `HOME` nor `USERPROFILE` (`dirs::home_dir`, [`win.rs`](https://github.com/dirs-dev/dirs-rs/blob/main/src/win.rs)) |
| Antigravity | `%USERPROFILE%\.agents\skills\`       | "On Windows, `~` is your user profile folder, so `~/.gemini/config/` is `%USERPROFILE%\.gemini\config\`" ([customization discovery](https://antigravity.google/docs/customization-discovery/))                                                                                                                                                                                           |
| Grok Build  | `%USERPROFILE%\.agents\skills\`       | The TUI's source: "`HOME` on Unix, `USERPROFILE` on Windows" ([`xai-dirs`](https://github.com/xai-org/grok-build/blob/2bdd1d6a6369de0e8c68132ea4539e9abd9e14a8/crates/codegen/xai-dirs/src/lib.rs)). The desktop app's docs write `~` only, so its Windows form is **Unconfirmed**                                                                                                       |

- **`HOME` moves none of them on Windows,** as far as their docs and source say. Orc Notes reads `HOME` first there today ([#351](https://github.com/Hexsis-LLC/orc-notes/issues/351)). No Claude Code page says in so many words that it ignores `HOME`; its docs name only `%USERPROFILE%`.
- **Junctions.** Claude Code and Codex follow a linked skill folder. Antigravity's and Grok Build's behaviour is **Unconfirmed**. Orc Notes writes real folders, so none of this matters for its own copies.

## Still unconfirmed

- Whether `CLAUDE_CONFIG_DIR` moves Claude Code's `skills/`: the docs name "settings, session history, and plugins", and its changelog says only "Respect CLAUDE_CONFIG_DIR everywhere". Orc Notes already installs under it.
- What Codex, Antigravity, and Grok Build's desktop app keep of a skill's whole text after compaction.
- Whether anything moves Antigravity's folders: no variable is documented.

## What Orc Notes takes from this

- The two folders stand on all three systems: Claude Code's, and the shared `.agents/skills` in the home folder.
- On Windows the home folder is `%USERPROFILE%`, with `HOME` only when that is missing.
- In Codex, the person or their instructions must name Orc Notes, because its description no longer reaches the model.
