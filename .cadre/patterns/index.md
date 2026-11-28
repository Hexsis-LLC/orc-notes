# Pattern Catalog

Patterns are created only by distilling completed, cleanly reviewed tracks during archival.

| Pattern | Summary and applicability | Provenance | Supersedes |
| --- | --- | --- | --- |
| [core-invariant-guards](core-invariant-guards.md) | Enforce a core rule that several commands can break: check inside the command's transaction after the change and before its versions, on every path that changes the guarded fields (including workflow-level and bulk changes), with refusal advice the agent can act on. Applies to any new core rule or any command touching guarded fields. | `cli-proof-of-concept` P10, P12, P14 (`b515187`, `099302e`, `2e72859`) | None |

Keep applicability and supersession explicit. Missing or ambiguous summaries require inspecting the full pattern; a keyword mismatch never proves irrelevance.
