# Orc Notes Docs

Start with [AGENTS.md](../AGENTS.md), then [product-decisions.md](product-decisions.md) and [GLOSSARY.md](../GLOSSARY.md). Delivery itself runs through Cadre, whose project context, workflow, and tracks live in `.cadre/`.

The root [README.md](../README.md) is for people who use Orc Notes: what it is, how to install, update, and remove it, and an agent's first steps. Read it before you change anything a person sees while installing, and keep it in step with [operations/install.md](operations/install.md).

## Product

- [product/overview.md](product/overview.md): what Orc Notes is and what v1 does: workspaces, sessions, entries, workflows, instructions, maps, checkpoints and friction, the CLI, the desktop app, and distribution. Read before you design or build any part of it.

## Design

- [design/desktop-app.md](design/desktop-app.md): how the desktop app is built: its structure, routes, and the command contract between its backend and front end. Read before you change `apps/desktop`.
- [design/prototypes/quiet-neutral/](design/prototypes/quiet-neutral/README.md): the owner's chosen prototypes of the desktop app, treatment A. Read before you design a screen of the app.
- [design/prototypes/session-overview/](design/prototypes/session-overview/README.md): the approved prototype of a session's Overview tab, from 2026-12-12. Read before you change the Overview.
- [design/brand/](design/brand/README.md): the Orc Notes mascot, app icon, and wordmark masters, and how the app's icons are made from them. Read before you use the brand or change the app icon.

## Screenshots

- [screenshots/](screenshots/): the desktop app's screenshots in the root README, a light and a dark one of each view, captured in headless Chromium from the app's front end over a made-up demo project, `acme-shop`, served in place of the dev fixtures' data (`apps/desktop/src/lib/api/fixtures/data.ts`), never real data and never the fixtures themselves, 1440 px wide at 2x, and reduced to a palette. Read before you change one or add another.

## Decisions

- [product-decisions.md](product-decisions.md): the owner's decisions about Orc Notes, one entry each. Read before you rely on, record, or reverse one.
- [adr/](adr/README.md): architecture decision records, numbered. Read before you change a choice an ADR records, and add one for an engineering choice that is hard to reverse.

## Operations

- [operations/install.md](operations/install.md): how people install Orc Notes: on macOS with Homebrew, opening it the first time while releases are unsigned, with the menu bar item; on Arch Linux as `orc-notes-bin`, with the tray icon; on Debian and Ubuntu, and Fedora and RHEL, as the `.deb` and `.rpm` package `orc-notes`; on Windows with an installer; and how each updates and is removed. Read before you change the cask, the PKGBUILD, the `.deb` or the `.rpm`, the Windows installer, the release, or anything a person sees while installing.
- [operations/rename-from-or-notes.md](operations/rename-from-or-notes.md): how a machine that ran OR Notes moves to Orc Notes (the data folder's one-time move and its backup, removing old installs, renaming variables, updating stored instructions), and how to go back. Read before you upgrade such a machine.
- [operations/sync-service.md](operations/sync-service.md): how anyone who self-hosts the sync service deploys it for their own machines, on Coolify, Dokploy, or Docker Compose, behind Cloudflare or not, and backs it up, restores, upgrades, and changes its secret. Read before you deploy it or change `deploy/sync/` or `crates/orcnotes-sync-server/`.
- [operations/release.md](operations/release.md): how a release is built by the GitHub Actions workflow, approved by an owner, checked, and published; the updater's key, the Homebrew tap's deploy key, and the secrets that hold them; what to do when a step fails; the dry runs; the AUR account; and how to build and publish a release by hand. Read before you change `.github/workflows/release.yml`, `scripts/release/`, `crates/release-tools/`, or `packaging/`, or cut a release.

## Development

- [development/setup.md](development/setup.md): how to set up a fresh machine with asdf, the Arch Linux packages, Docker for the Linux release build, and the rule that keeps real data out of reach on Linux, how to build on Windows, what CI runs on each pull request, and how to add, remove, or upgrade a pinned tool. Read before you set up a machine, or change `.tool-versions` or `.github/workflows/`.
- [development/cli.md](development/cli.md): how to build, check, benchmark, and try the CLI and its skill without touching real data, upgrade an install, and run the 0.3.0 dogfood check. Read before you change `crates/` or `skills/orcnotes/`.
- [development/desktop-app.md](development/desktop-app.md): how to run the desktop app with `task app:dev`, check it, build a bundle, and test deep links, on macOS and on Linux. Read before you change `apps/desktop`.
- [development/writing-tests.md](development/writing-tests.md): what a test checks. Read before you write, change, or delete a test.
- [development/manage-agent-skills.md](development/manage-agent-skills.md): how to install, update, add, and remove agent skills. Read before you change a skill, or when `skills-lock.json` conflicts.

## Qualification

- [qualification/](qualification/): dated records of tests, audits, and scans, named `<topic>-YYYY-MM-DD.md`, such as the secrets scan before the repository goes public, and the Linux packages' container check. Read before you rely on what one found.

## Research

- [research/](research/): dated research notes, named `<topic>-YYYY-MM-DD.md`, each from primary sources, such as which instruction files and hooks each agent harness has and what survives compaction. Read before you rely on what one found.

## Agents

- [agents/review.md](agents/review.md): how a separate agent reviews a pull request, and how it merges. Read before you review or merge one.
- [agents/issue-tracker.md](agents/issue-tracker.md): where issues live and how agents file and update them. Read before you file, triage, or close an issue.
- [agents/triage-labels.md](agents/triage-labels.md): the label for each of the five triage roles. Read before you triage.
- [agents/domain.md](agents/domain.md): where the glossary and ADRs live and how the engineering skills use them. Read before you name a domain concept.
