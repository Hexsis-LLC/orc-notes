# Pattern Catalog

Patterns are created only by distilling completed, cleanly reviewed tracks during archival.

| Pattern | Summary and applicability | Provenance | Supersedes |
| --- | --- | --- | --- |
| [core-invariant-guards](core-invariant-guards.md) | Enforce a core rule that several commands can break: check inside the command's transaction after the change and before its versions, on every path that changes the guarded fields (including workflow-level and bulk changes), with refusal advice the agent can act on. Applies to any new core rule or any command touching guarded fields. | `cli-proof-of-concept` P10, P12, P14 (`b515187`, `099302e`, `2e72859`) | None |
| [scope-guards-to-the-change](scope-guards-to-the-change.md) | Extends core-invariant-guards for rules over many rows or a derived property: compare before and after, check only rows the change moved, let the command that resolves a blocker skip it, and scope any rows a refusal persists. Applies to bulk and workflow-level guards, staleness checks, and refusals that store state. | `strict-cli` P9, P10, P14 to P16, P12 (`e008df9`, `ced82f2`, `79e504b`, `4485deb`, `d93c2ca`, `fe6d2ed`) | None |
| [actionable-refusals](actionable-refusals.md) | Refusal advice an agent can follow literally: exact backticked commands, handles that survive repeated names (`deleted_at`), no command where no handle tells items apart (say they need the user), hiding restored data again, no refusal blocking the command that clears it, and a test that runs the advice, or pins it when only the person can follow it. Applies to every new or changed CLI refusal, and to the refusals of release and setup scripts. | `strict-cli` P17, P18, P20 (`c79b8cf`, `9278a1a`, `acfe8fb`, `ec6dfe3`, `6085b13`); quick records from PR #39 (`2093f0e`, `2598705`, `9d6d109`); `rename-orc-notes` P3, `release-homebrew` P2, `release-arch-linux` P3 and P5 (`b354dec`, `460a25a`, `f72c0cc`, `99876e9`) | None |

Keep applicability and supersession explicit. Missing or ambiguous summaries require inspecting the full pattern; a keyword mismatch never proves irrelevance.
