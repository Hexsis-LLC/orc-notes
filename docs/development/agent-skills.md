# Agent Skill Folders

Where each coding agent OR Notes supports reads Agent Skills, and what each needs from a skill. The supported agents are Claude Code, Codex, Antigravity, and Cursor. Read this before you change where OR Notes installs its skill, or add an agent.

Every fact here comes from the vendor's own docs or source code, read on 2026-11-29, and cites the page. **Unconfirmed** marks what those sources don't settle. Vendors change these paths, so check the cited page again before you rely on a fact that has changed nothing in OR Notes for a while.

## Summary

| Agent | Skills since | Global folder on macOS | Override | Project folder | Reads `.agents/skills/` | Reloads |
| --- | --- | --- | --- | --- | --- | --- |
| Claude Code | Unconfirmed | `~/.claude/skills/` | `CLAUDE_CONFIG_DIR` (likely; see below) | `.claude/skills/` | No | Live |
| Codex | Unconfirmed | `~/.agents/skills/` | None documented | `.agents/skills/` | Yes, its only project folder | Live |
| Antigravity | May 2026 | `~/.gemini/config/skills/` | None documented | `.agents/skills/` | Yes, its default | Each turn; CLI `/skills reload` |
| Cursor | Unconfirmed, by 2.4 | `~/.cursor/skills/` or `~/.agents/skills/` | None documented | `.cursor/skills/` or `.agents/skills/` | Yes | At start |

Each skill is a folder named after the skill holding a `SKILL.md` file with YAML front matter. All four read the same format, so one `SKILL.md` serves every agent; no agent needs another mechanism, such as Cursor rules or `AGENTS.md`, instead.

## The shared format

The open [Agent Skills specification](https://agentskills.io/specification) defines the format all four follow:

- A skill is "a directory containing, at minimum, a `SKILL.md` file", with optional `scripts/`, `references/`, and `assets/` folders.
- `name` (required): 1 to 64 characters, "Lowercase letters, numbers, and hyphens only", no leading, trailing, or doubled hyphen, and it "Must match the parent directory name."
- `description` (required): 1 to 1,024 characters, saying what the skill does and when to use it.
- Optional: `license`, `compatibility` (1 to 500 characters), `metadata` (string keys to string values), and the experimental `allowed-tools`.
- The body has no format rules. The spec recommends keeping `SKILL.md` "under 500 lines" and its instructions under 5,000 tokens.

OR Notes' skill, `skills/ornotes/SKILL.md`, has `name: ornotes`, matching its folder, and a description of about 300 characters, so it meets every agent's rules below. At 250 lines and about 37 KB it is under the 500-line advice but over the 5,000-token advice. The marker OR Notes appends is an HTML comment after the body, which no agent reads as front matter.

## Claude Code

Source: [Extend Claude with skills](https://code.claude.com/docs/en/skills) and [Environment variables](https://code.claude.com/docs/en/env-vars).

- **Since:** the skills page doesn't say when skills arrived. It says custom commands "have been merged into skills" and `.claude/commands/` files still work. **Unconfirmed.**
- **Global folder:** personal skills are at `~/.claude/skills/<skill-name>/SKILL.md`.
- **Override:** `CLAUDE_CONFIG_DIR` will "Override the configuration directory (default: `~/.claude`)", and "All settings, session history, and plugins are stored under this path." Neither page names skills in that sentence. Because personal skills live under `~/.claude`, the variable most likely moves them too, and OR Notes has relied on that since the proof of concept. **Unconfirmed by the docs.**
- **Project folder:** `.claude/skills/<skill-name>/SKILL.md`; "Commit it so your team gets it too." Claude Code loads `.claude/skills/` "in the directory where you start it and in every parent directory up to the repository root", stopping at a linked worktree's root. Skills in a subfolder's `.claude/skills/` load the first time Claude reads or edits a file there.
- **`.agents/skills/`:** not mentioned. Claude Code doesn't read it.
- **Format:** `name` is optional and "Defaults to the directory name"; `description` is recommended. "The combined `description` and `when_to_use` text is truncated at 1,536 characters in the skill listing." Unknown front-matter fields are ignored. The page advises "Keep `SKILL.md` under 500 lines."
- **Discovery and reload:** descriptions load at start and full content on use. "Claude Code watches skill directories for file changes", so adding, editing, or removing a skill in `~/.claude/skills/` or `.claude/skills/` takes effect in the current session; `/reload-skills` picks up one that doesn't appear.
- **Same name in several places:** "Enterprise over personal, and personal over project." A global copy of `ornotes` therefore hides a project copy in Claude Code.

## Codex

Source: [Build skills](https://learn.chatgpt.com/docs/build-skills) (where `https://developers.openai.com/codex/skills` now redirects), [Advanced configuration](https://learn.chatgpt.com/docs/config-file/config-advanced), and the [`openai/codex` skills crate](https://github.com/openai/codex/tree/main/codex-rs/skills/src).

- **Since:** **Unconfirmed.** The changelog and the GitHub releases pages read don't reach back to the first skills entry.
- **Global folder:** the USER scope is `$HOME/.agents/skills`. Codex also reads an ADMIN scope, `/etc/codex/skills`, and SYSTEM skills it bundles.
- **Override:** "Codex stores its local state under `CODEX_HOME` (defaults to `~/.codex`)", but the docs name no variable that moves the user skill folder. In the source, `CODEX_HOME` holds only the bundled system skills, at `CODEX_HOME/skills/.system` (`lib.rs`).
- **`~/.codex/skills`:** the docs don't mention it, and the source read doesn't show whether it's still scanned. Cursor still reads `~/.codex/skills` "For compatibility", which suggests it was Codex's earlier folder. **Unconfirmed.** OR Notes shouldn't write there.
- **Project folder:** `.agents/skills` in the current folder, each parent up to the repository root, and the repository root ("root skills available to any subfolder"). Codex has no `.codex/skills` project folder.
- **Format:** "The `SKILL.md` file must include `name` and `description`." The parser caps `name` at 64 characters (`MAX_NAME_LEN`) and requires a non-empty `description` with no maximum (`parser.rs`). An optional `agents/openai.yaml` sets the app's display, invocation policy, and tool dependencies; OR Notes' skill needs none of it.
- **Discovery and reload:** "Codex detects skill changes automatically. If an update doesn't appear, restart Codex." It follows symbolic links to skill folders.
- **Same name in several places:** "If two skills share the same `name`, Codex doesn't merge them; both can appear in skill selectors." No precedence between scopes is documented.

## Antigravity

Source: [Antigravity skills](https://antigravity.google/docs/skills) (the App, CLI, and IDE tabs), [Workflows to skills migration](https://antigravity.google/docs/migration/workflows-to-skills/), and Google's codelab [Authoring Google Antigravity Skills](https://codelabs.developers.google.com/getting-started-with-antigravity-skills).

Antigravity has replaced Gemini CLI, which OR Notes doesn't support. Antigravity comes as an App, an IDE, and the Antigravity CLI, which share one global folder.

- **Since:** "In May 2026, Antigravity adopted the open industry standard for Agent Skills." No version is given; `/migrate-workflows` needs "the Antigravity App 2.12.0 or later."
- **Global folder:** `~/.gemini/config/skills/<skill-folder>/` on all three surfaces. The IDE also reads the "legacy `~/.gemini/antigravity/skills/`". The CLI also reads `~/.gemini/antigravity-cli/skills/` and `~/.gemini/skills/`, "which the Antigravity App doesn't read." The codelab still gives `~/.gemini/antigravity-cli/skills/` as the CLI's global folder; the docs page, which lists both, is newer and wins.
- **`~/.agents/skills`:** the codelab says skills there are picked up by Antigravity "but Antigravity CLI does not". The docs page doesn't list it. **Unconfirmed**; OR Notes shouldn't rely on it for Antigravity.
- **Override:** none documented.
- **Project folder:** `<workspace-root>/.agents/skills/<skill-folder>/`, and "Antigravity also reads `.agents/skills/` in each parent folder up to the repository root." It "still maintains backward compatibility for `.agent/skills`."
- **Other agents' folders:** no page mentions `.claude/skills`.
- **Format:** `SKILL.md` is required. `name` is optional and "Defaults to the folder name"; `description` is required. No length or size limit is documented; the migration page calls a skill an "Unrestricted bundle", unlike the old workflows' 12,000-character limit.
- **Discovery and reload:** "On every turn, the agent sees a list of available skills with their names and descriptions." In the CLI, "If you add a skill while the CLI is running, run `/skills reload` or start a new conversation." Whether the App and IDE watch the folders isn't documented.
- **Same name in several places:** not documented.

## Cursor

Source: [Agent Skills](https://cursor.com/docs/skills), [Rules](https://cursor.com/docs/context/rules), and the [changelog](https://cursor.com/changelog).

- **Since:** the docs say "Cursor includes a built-in `/migrate-to-skills` skill in 2.4", so skills shipped by 2.4. The changelog pages read (June to November 2026, versions 3.7 to 3.9 and later) don't reach the first skills entry; the earliest mention read is 22 June 2026. **Unconfirmed.**
- **Global folders:** `~/.agents/skills/` and `~/.cursor/skills/`, "User-level (global) on the local machine".
- **Other agents' folders:** "For compatibility, Cursor also loads skills from Claude and Codex directories: `.claude/skills/`, `.codex/skills/`, `~/.claude/skills/`, and `~/.codex/skills/`."
- **Override:** none documented.
- **Project folders:** `.agents/skills/` and `.cursor/skills/`. "A `.cursor/skills/` (or `.agents/skills/`) folder anywhere inside your repository is picked up", scoped to files under it.
- **Format:** `name` is required: "Lowercase letters, numbers, and hyphens only. Must match the parent folder name." `description` is required. Optional: `paths` (globs; the older `globs` still works), `disable-model-invocation`, `icon`, `color`, and `metadata`. No length limits are documented.
- **Discovery and reload:** "When Cursor starts, it automatically discovers skills from skill directories." Whether it picks up later edits without a restart isn't documented.
- **Same name in several places:** not documented, including whether one skill in both `.claude/skills/` and `.agents/skills/` shows twice.
- **Rules:** project rules are `.mdc` files in `.cursor/rules` with `description`, `globs`, and `alwaysApply` front matter, and Cursor also reads `AGENTS.md`. Cursor's skills cover what OR Notes needs, so it needs no rule.

## What this means for OR Notes

These follow from the facts above; the decisions about them belong to the track that implements them.

- **One file serves several agents.** `~/.agents/skills/` is Codex's global folder and one of Cursor's, and `.agents/skills/` is the project folder of Codex, Antigravity, and Cursor. Installing for one of them there installs for the others too, and removing it removes it for all of them.
- **Cursor may see two copies.** Cursor reads `~/.claude/skills/` and `.claude/skills/` as well as its own and the shared folders, so a machine with OR Notes installed for Claude Code and for Codex shows Cursor two `ornotes` skills. What Cursor does with two skills of one name isn't documented.
- **Claude Code reads only `.claude/`.** A project install for Claude Code needs `.claude/skills/ornotes/`, separate from the `.agents/skills/ornotes/` the other three share.
- **Only Claude Code's folder has an override.** The other three global folders sit under `$HOME`, so tests that install for them must set `HOME` to a temporary folder, and a build that isn't the installed CLI can't be isolated by `CLAUDE_CONFIG_DIR` alone.
- **Global copies hide project copies in Claude Code.** Claude Code prefers a personal skill over a project one of the same name, so where both exist, Claude Code reads the global copy.
- **Live reload differs.** Claude Code and Codex pick up a refreshed copy in a running session; Cursor discovers skills at start, and the Antigravity CLI needs `/skills reload` or a new conversation. A refresh notice should say so.
