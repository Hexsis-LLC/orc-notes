# Product Decisions

The owner's decisions about OR Notes, one entry each. A changed decision gets a dated note, not a rewrite. Questions the owner has not decided yet are under [Open](#open).

## Let the owner decide the tech stack and agents own the engineering

Accepted on 2026-11-26. exaby73 chooses languages, frameworks, hosting, and third-party services. Agents make every engineering decision inside that stack, including structure, libraries, interfaces, and tests, and record the ones that are hard to reverse as ADRs in `docs/adr/`.

## Keep OR Notes offline-only and open source

Accepted on 2026-11-26. OR Notes runs entirely on the user's machine: it makes no network calls at runtime, with no accounts, sync service, telemetry, or auto-update check. Its source is public under an open-source licence, chosen before the first public release (see [Open](#open)).

## Build OR Notes as a Tauri desktop app and a Rust CLI over SQLite

Accepted on 2026-11-26. One Rust core library owns the domain and storage, a local SQLite database. A Rust CLI, the interface agents call, and a Tauri 2 desktop app with a React and TypeScript front end, the board people and agents watch, both build on that core. exaby73 asked for the recommended stack and approved this one with the setup plan: it gives agents a single fast-starting CLI binary, keeps the desktop app small, and lets the CLI and the app share one implementation of every rule.

## Keep agent skills up to date in every pull request

Accepted on 2026-11-26. `skills-lock.json` lists the agent skills this repository uses, and `task setup` installs the latest version of each. When an update changes `skills-lock.json`, the agent commits it in the pull request it is working on, so skills never fall behind. [manage-agent-skills.md](development/manage-agent-skills.md) says how.

## Deliver work through Cadre

Accepted on 2026-11-26. Agents deliver every change through Cadre's workflow in `.cadre/`, which `.cadre/workflow.md` defines: a track, with its spec, plan, phases, and review, for a feature or a bug; quick for one bounded change; and Wisp for exploration that changes nothing. The issue tracker ([issue-tracker.md](agents/issue-tracker.md)) stays where work is asked for, triaged, and closed: a track names the issue it delivers, and the change that delivers it closes it. Cadre's approvals add to the repository's own rules and replace none of them. Only Cadre's commands change `.cadre/`.

## Review every pull request with a separate agent

Accepted on 2026-11-26. A pull request merges only after a separate agent reviews it, in rounds, until a round finds nothing High or Medium, and the head that merges is the head that was reviewed. [review.md](agents/review.md) says how.

## Let the orchestrator approve routine changes

Accepted on 2026-11-26. The orchestrator, the agent that coordinates delivery for the owner, approves these without asking:

1. **ID-only digest changes:** a re-prepared approval, such as a Cadre proposal, whose content is unchanged and whose digest, IDs, or hashes alone differ.
2. **Review remediation within spec:** fixes for review findings that stay inside the approved spec.
3. **Quick fixes with no visible change:** a quick change's approval for a bug, test, or tooling fix that changes nothing a person sees.
4. **Simple, obvious questions:** a safe answer, a choice that follows an existing decision, and copy that follows an approved pattern.

Everything else still goes to the owner: real trade-offs, new scope, money, privacy and data, notices, first looks at new visible behaviour, reversing a decision in this register, and the stack or services.

## Open

- **Licence:** which open-source licence OR Notes ships under. Recommended: MIT. Needed before the first public release.
- **Hosting the repository:** the repository has no remote yet, so issues live in local markdown and pull requests can't open. Creating the public GitHub repository moves the tracker to GitHub Issues on a second project-setup run.
