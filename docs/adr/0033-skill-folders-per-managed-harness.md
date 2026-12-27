---
status: accepted
---

# Skill folders per managed harness

On 2026-12-14 the owner decided that Orc Notes installs its skill for four managed harnesses, Claude Code, Codex, Antigravity, and Grok Build, instead of Claude Code alone ([decision](../product-decisions.md#install-the-orc-notes-skill-for-each-managed-harness)). Each harness looks in several folders, the folders differ per system, and the vendors move them. Copies already installed on people's machines depend on where Orc Notes writes, so the choice is hard to change later. The Cadre track [`harness-agent-skills`](../../.cadre/tracks/harness-agent-skills/spec.md) builds it in phases: its first gives the core the table below, and its second the commands and the gate, while Settings still manages Claude Code's copy only.

## One table in the core

`crates/orcnotes-core/src/skill/folders.rs` holds every folder with the harnesses that read it. The CLI and the app both read that table, so a vendor's move is a change to one entry and its test.

| Kind               | Folders                                                                                                                                                                                                                                                                                                                      | Orc Notes                                          |
| ------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------- |
| Skill folder       | Claude Code's, `$CLAUDE_CONFIG_DIR/skills/` or `<home>/.claude/skills/`; the shared one, `<home>/.agents/skills/`, for Codex, Antigravity, and Grok Build                                                                                                                                                                    | Writes its copy there, `orcnotes/SKILL.md`         |
| Other skill folder | `$CODEX_HOME/skills/` or `<home>/.codex/skills/` (Codex, Grok Build); `<home>/.gemini/config/skills/`, `<home>/.gemini/antigravity-cli/skills/`, `<home>/.gemini/skills/`, and `<home>/.gemini/antigravity/skills/` (Antigravity); `$GROK_HOME/skills/` or `<home>/.grok/skills/`, and `<home>/.cursor/skills/` (Grok Build) | Only reads, since a stale copy there would mislead |
| Per-project folder | In a repository: `.claude/skills/` (Claude Code, Grok Build), `.agents/skills/` (Codex, Antigravity, Grok Build), `.agent/skills/` (Antigravity), `.codex/skills/` (Codex, Grok Build), `.grok/skills/` and `.cursor/skills/` (Grok Build)                                                                                   | Only reads: it writes no file into a repository    |

An empty variable counts as unset. An other skill folder with the same path as a skill folder is that skill folder.

- **The shared folder.** `~/.agents/skills/` is the one folder that Codex, Antigravity, and both of Grok Build's surfaces read, so one copy serves all three. Both copies hold the same bytes, so one acknowledgement covers both.
- **The home folder.** `<home>` is `HOME` on macOS and Linux. On Windows it is `USERPROFILE`, and `HOME` only when that is missing or empty: every managed harness finds its folders in the person's profile there, and none is documented to read `HOME`, which Git Bash and others set to other places. Orc Notes read `HOME` first there until now, so its copy could be where Claude Code never looks ([issue #351](https://github.com/Hexsis-LLC/orc-notes/issues/351)). A copy an older version wrote under such a `HOME` stays there; no harness reads it.

## Files Orc Notes didn't write

A copy of Orc Notes' carries its marker, whatever its version. A file in its place without the marker is someone else's, such as one from `npx skills add`, and Orc Notes never overwrites, refreshes, or removes it: install, remove, and every write are refused with `SKILL_FOREIGN_COPY`, naming the file ([ADR 0006](0006-acknowledgement-model.md)). Until now it was rewritten as an out-of-date copy. Nor does Orc Notes write or remove through a link at the `skills` folder, the `orcnotes` folder, or the file, which may lead into a repository. A junction on Windows counts as a link.

## Builds that aren't the installed CLI

The shared folder has no variable of its own, so `ORCNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR` alone no longer keep a build from a checkout away from the person's folders. Such a build also needs a home folder that isn't the account's and doesn't hold it, with every harness folder a variable names inside it ([ADR 0006](0006-acknowledgement-model.md), [cli.md](../development/cli.md#try-it-without-touching-real-data)). The account's home comes from the system's own record, never from a variable, since the variables are what is being checked.

## Considered Options

- **A copy in each harness's own folder.** Rejected: Codex calls its own folder deprecated, Antigravity has four, and three more copies would each need a refresh, a check, and a removal.
- **Only the shared folder.** Rejected: Claude Code doesn't read it.
- **A link from one folder to the other.** Rejected: Antigravity and Grok Build don't say whether they follow one, and Orc Notes never writes through a link itself.
- **`HOME` first on Windows, as Git Bash users may expect.** Rejected: the harnesses don't look there.
- **The account's home from `HOME` or `USERPROFILE`.** Rejected: a build that trusted either would take whatever the shell says as safe.

Accepted on 2026-12-14 ([decision](../product-decisions.md#install-the-orc-notes-skill-for-each-managed-harness)), and for Windows as its note of 2026-12-27 reads.
