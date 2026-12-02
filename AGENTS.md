# Orc Notes

Orc Notes is a local desktop app and CLI where orchestrator agents keep track of everything they have committed to, so nothing slips: entries in sessions, following workflows whose statuses and transitions the agents define and evolve. The app is a read-only view for people. It is open source.

Read these before changing anything:

- docs/README.md: the docs index
- docs/product-decisions.md: owner decisions; don't reverse one without asking
- GLOSSARY.md: the glossary; use its terms in code, issues, and docs

Load the docs-governance skill before you add, move, or remove a doc, write a note, plan, or spec, or record or rely on an owner decision.

## Who decides

- exaby73 owns the product and decides it and the tech stack. Ask before you add a language, framework, hosting provider, or third-party service.
- Agents own engineering inside that stack: structure, libraries, interfaces, and tests. Record a choice that is hard to reverse as an ADR in `docs/adr/`.

## Deliver through Cadre

Deliver every change through Cadre: read `.cadre/workflow.md`, then run Cadre's track, quick, or Wisp command ([decision](docs/product-decisions.md#deliver-work-through-cadre)). Change files in `.cadre/` only through Cadre's commands.

## Set up tools and skills

Before you start work, run `task setup`. It installs the tools `.tool-versions` pins through asdf, then the latest version of each agent skill in `skills-lock.json` into `.agents/skills/` and `.claude/skills/`, which Git ignores. Where `task` isn't installed yet, run `scripts/bootstrap.sh` first. Get every tool the project needs through asdf, pinned in `.tool-versions` ([decision](docs/product-decisions.md#manage-all-project-tooling-with-asdf)), except GitHub CLI, which each machine installs outside asdf ([decision](docs/product-decisions.md#install-github-cli-outside-asdf)), and Docker, which the Linux release build needs ([decision](docs/product-decisions.md#require-docker-to-build-the-deb-and-rpm)); read `docs/development/setup.md` before you set up a machine or change a tool. If `skills-lock.json` changes, commit it in the pull request you're working on. Read `docs/development/manage-agent-skills.md` before you add or remove a skill, or when `skills-lock.json` conflicts.

## Tests

Structure every test as Given/When/Then with the `gwt-tester` skill. Before you write, change, or delete a test, read `docs/development/writing-tests.md`: each test asserts only what its name says.

## Check your work

Before you push, run `task check`, and report its result when you report work as done. It runs the desktop app's front-end checks (Prettier, ESLint, `svelte-check`, Vitest, and the build), then checks Rust formatting, runs clippy with warnings denied, and runs every Rust test. `task fmt` formats both. `docs/development/desktop-app.md` covers the app. CI runs `task check` again on Linux for every pull request; a green run doesn't replace yours on a Mac ([setup.md](docs/development/setup.md#continuous-integration)).

## Write Svelte

When you write or change Svelte, use the `svelte` MCP server: read the docs through `list-sections` and `get-documentation`, and run `svelte-autofixer` on every component until it reports no issues or suggestions.

## Review pull requests

When you review a pull request, or before you merge one, follow `docs/agents/review.md`.

## Agent skills

### Issue tracker

Issues live in GitHub Issues at `Hexsis-LLC/orc-notes`, worked with the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

The five default triage roles, each label equal to its name: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: one root `GLOSSARY.md` and `docs/adr/`. See `docs/agents/domain.md`.
