# OR Notes Docs

Start with [AGENTS.md](../AGENTS.md), then [product-decisions.md](product-decisions.md) and [GLOSSARY.md](../GLOSSARY.md). Delivery itself runs through Cadre, whose project context, workflow, and tracks live in `.cadre/`.

## Product

- [product/overview.md](product/overview.md): what OR Notes is and what v1 does: workspaces, sessions, entries, workflows, instructions, maps, the CLI, the desktop app, and distribution. Read before you design or build any part of it.

## Decisions

- [product-decisions.md](product-decisions.md): the owner's decisions about OR Notes, one entry each. Read before you rely on, record, or reverse one.
- [adr/](adr/README.md): architecture decision records, numbered. Read before you change a choice an ADR records, and add one for an engineering choice that is hard to reverse.

## Operations

- [operations/install.md](operations/install.md): how people install Orc Notes with Homebrew, open it the first time while releases are unsigned, update it, and remove it. Read before you change the cask, the release, or anything a person sees while installing.
- [operations/release.md](operations/release.md): how a release is built, checked, and published, its secrets and how to create each one, and what must be true before the first release. Read before you change the release workflow, `scripts/release/`, `crates/release-tools/`, or `packaging/`, or cut a release.

## Development

- [development/setup.md](development/setup.md): how to set up a fresh machine with asdf, and how to add, remove, or upgrade a pinned tool. Read before you set up a machine or change `.tool-versions`.
- [development/cli.md](development/cli.md): how to build, check, benchmark, and try the CLI and its skill without touching real data. Read before you change `crates/` or `skills/ornotes/`.
- [development/writing-tests.md](development/writing-tests.md): what a test checks. Read before you write, change, or delete a test.
- [development/manage-agent-skills.md](development/manage-agent-skills.md): how to install, update, add, and remove agent skills. Read before you change a skill, or when `skills-lock.json` conflicts.

## Agents

- [agents/review.md](agents/review.md): how a separate agent reviews a pull request, and how it merges. Read before you review or merge one.
- [agents/issue-tracker.md](agents/issue-tracker.md): where issues live and how agents file and update them. Read before you file, triage, or close an issue.
- [agents/triage-labels.md](agents/triage-labels.md): the label for each of the five triage roles. Read before you triage.
- [agents/domain.md](agents/domain.md): where the glossary and ADRs live and how the engineering skills use them. Read before you name a domain concept.
