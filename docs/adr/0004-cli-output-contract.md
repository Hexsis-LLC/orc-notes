---
status: accepted
---

# Print text by default and one JSON envelope with `--json`

> Amended on 2026-11-29: `FOG_PARENT_HAS_NO_CHILDREN` is no longer a code, because any entry can now hold fog items ([decision](../product-decisions.md#borrow-wayfinders-map-and-fog-without-its-workflow)).

> Amended on 2026-11-29: `ENTRY_HOLDS_FOG` is a new code, for a change that would finish an entry holding fog items or attach fog to a finished entry ([decision](../product-decisions.md#refuse-to-finish-an-entry-that-holds-fog)).

Agents parse the `ornotes` CLI's output and branch on its exit codes, so its output is a contract that follows semantic versioning. A breaking change needs the owner's approval and a major version.

## Text

Without `--json`, a command prints short, readable text on standard output. Errors print to standard error as `error: <message>`, followed by any details. Notices, such as a refreshed skill, print to standard error as `notice: <text>`. Due instructions follow the command's output on standard output, after a blank line, under the heading `Instructions due:`, one per line as `- [<layer>, <cadence>] <text> (<id>)`, where the layer is `global`, `harness <name>`, or `workspace`.

## JSON

With the global `--json` flag, standard output is exactly one JSON object, and nothing else is printed:

```json
{"ok": true, "data": {}, "instructions": [], "notices": []}
{"ok": false, "error": {"code": "TRANSITION_NOT_ALLOWED", "message": "...", "details": {}}, "instructions": [], "notices": []}
```

- `data` is the command's result object; each command's fields are pinned by tests.
- `instructions` lists the due instructions as `{"id", "layer", "harness", "cadence", "text"}`, with `harness` null outside the harness layer.
- `notices` lists notice strings.
- `error.code` is a stable upper-snake-case code, `error.message` a readable sentence, and `error.details` an object or null.
- Field names are snake_case. Times are RFC 3339 in UTC with milliseconds. Entry and fog IDs are strings such as `"e12"`.

A usage error that clap reports, such as an unknown flag, prints clap's message to standard error and exits 2. When `--json` is among the arguments, it instead prints the error envelope with code `USAGE`.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Success. |
| 1 | A rule refused the command, what it names doesn't exist, or the database couldn't be read or written. `error.code` says which. |
| 2 | A usage error: an unknown command or flag, or an invalid value such as a malformed cadence. |

## Error codes

The initial codes are `USAGE`, `NOT_IN_WORKSPACE`, `WORKSPACE_NOT_FOUND`, `WORKSPACE_NOT_INITIALISED`, `WORKSPACE_EXISTS`, `INVALID_NAME`, `SESSION_REQUIRED`, `SESSION_NOT_FOUND`, `SESSION_EXISTS`, `SESSION_CLOSED`, `SESSION_OPEN`, `SESSION_NOT_EMPTY`, `WORKFLOW_NOT_FOUND`, `WORKFLOW_EXISTS`, `STATUS_NOT_FOUND`, `STATUS_EXISTS`, `TRANSITION_NOT_ALLOWED`, `TRANSITION_EXISTS`, `TRANSITION_NOT_FOUND`, `ENTRY_NOT_FOUND`, `ENTRY_DELETED`, `ENTRY_NOT_DELETED`, `VERSION_NOT_FOUND`, `LINK_SELF`, `LINK_LOOP`, `LINK_EXISTS`, `LINK_NOT_FOUND`, `FOG_NOT_FOUND`, `FOG_PARENT_HAS_NO_CHILDREN`, `INSTRUCTION_NOT_FOUND`, `INVALID_INPUT`, `INVALID_REFERENCE`, `DATABASE_BUSY`, `DATABASE_TOO_NEW`, `STORAGE`, and `IO`. The CLI's contract test pins the list, so adding a code is reviewed.

## Considered Options

- **JSON lines, one object per item.** Rejected: one envelope carries instructions and notices beside the result, so an agent never misses them.
- **A distinct exit code per kind of refusal.** Rejected: agents branch on `error.code`, which says more than a number.

Accepted on 2026-11-29 ([decision](../product-decisions.md#give-agents-a-cli-and-nothing-else), [track](https://github.com/exaby73/or-notes/issues/3)).
