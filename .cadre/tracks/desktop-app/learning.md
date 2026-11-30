# Incremental Learning: Desktop app (read-only)

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":14,"planRevision":17,"patterns":[{"path":"patterns/core-invariant-guards.md","sha256":"7a71457e731df41da27d66271132227620b0f542b8c36d2a9527618e0ead79e2"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 14
- Plan revision: 17

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/core-invariant-guards.md` | T2.6 moves the skill's rules into the core, on top of track `strict-cli`'s skill gate, so the CLI and the app refuse a symbolic-link folder, or a write outside an install, the same way. T2.2 adds the read-only open, which guards the read-only rule for the app below every command. T2.5 adds a reference form and reads only. The app adds no write path to sessions, entries, fog items, or instructions, so the pattern's in-transaction checks for entry writes don't apply. | Put each skill rule (symbolic-link refusal, never creating a copy except by an install, removal) in `ornotes_core::skill` and have both adapters call it. Phrase each refusal so the person or agent knows what to do from where they stand. Test every path that can change the skill copy (install, update or refresh, remove) with a Given/When/Then test that the refusal leaves the files as they were. Enforce read-only in the core's connection, not only in the adapter's command list. |

The archived `cli-proof-of-concept` learning (`.cadre/archive/cli-proof-of-concept/learning.md`) is historical evidence, not a dependency. These of its lessons still apply, and `.cadre/guidelines.md` already carries them:

- run `task check` on the merged tree after integrating parallel phases, and chain pushes on it;
- give each commit group its own product commit;
- keep `.cadre/` out of formatters, now including Prettier and ESLint;
- compute real SHA-256 handoff hashes.
<!-- cadre:pattern-seed:end -->

## Phase 1: Scaffold, checks, architecture records, and product docs

- Execution `2026-11-29T00-07-38-351Z`; completed at `e71555c`.
- **Pin versions that pass pnpm's minimum release age.** pnpm 12 refuses packages published within its release-age window and, when you pin one exactly, writes `minimumReleaseAgeExclude` entries into a new `pnpm-workspace.yaml`. Don't keep those: pick the newest version old enough instead. Tauri is pinned to the 2.12 line (`tauri ~2.12.7`, `tauri-build ~2.7.6`, `@tauri-apps/api 2.12.5`, `@tauri-apps/cli 2.12.6`). Use tilde requirements on the Tauri crates, because a caret requirement lets Cargo pick 2.13, whose minor no longer matches `@tauri-apps/api`.
- **Stay on SvelteKit 2 and TypeScript 6.** The spec names SvelteKit 2, though SvelteKit 3 exists; the Svelte MCP docs now describe SvelteKit 3, where the adapter goes in `vite.config.ts`, so keep the adapter in `svelte.config.js`. `svelte-check` and `typescript-eslint` don't support TypeScript 7.
- **The front end builds before cargo.** `tauri::generate_context!` needs `apps/desktop/build`, so `task check` runs the internal `app:check` task first. A fresh checkout that runs cargo directly fails until `pnpm build` has run.
- **An HTTP library in `Cargo.lock` is allowed.** Tauri depends on `reqwest` for Android and iOS. The owner decided on 2026-11-29 that only network requests are forbidden, and the CLI's `Cargo.lock` test was removed (revision 3). Don't add a dependency-graph check; the CSP, capabilities, and ESLint guard against requests.
- **Vitest uses Svelte's browser build through `mode === 'test'`** in `vite.config.ts`, not `process.env.VITEST`, which `svelte-check` rejects without Node types.
- **Commit markers in a revised plan use the short SHA the journal recorded.** A full SHA was rejected as not preserving the completed task's commit.
- **The instruction reference is decided** (ADR 0009): `ornotes:///instruction/<i>` for a global or harness instruction and `ornotes://<workspace>/instruction/<i>` for a workspace one. Phase 2 T2.5 makes the core's `Reference.workspace` optional.
- **The command contract follows `strict-cli`'s approved spec,** not merged code. Phase 2 T2.1 reconciles it first.

## Phase 10: Track-level User Manual Verification

- Execution `2026-11-29T18-32-13-212Z`; verified on the first Homebrew release, Orc Notes 0.3.0, built from `74ae0df` (tag `v0.3.0`, published 2026-11-30T09:35:57Z).
- **The owner accepted the installed 0.3.0 (AC-030).** They installed it with `brew install --cask hexsis-llc/tap/orc-notes` on 2026-11-30, and their data moved to `com.hexsis.orcnotes`. The orchestrator checked, read-only, that both workspaces are in the new folder, `orcnotes --version` prints 0.3.0, the `orcnotes` skill is acknowledged, and `ornotes` is gone from `PATH`. Asked for the remaining checks, the owner answered: "You can resolve orcnotes://or-notes/entry/e83 now as well."
- **NFR-005's interaction targets were accepted, not measured.** The owner accepted the release without hand timings, so nothing records the list (1 s), filter (200 ms), or chain-highlight times on a release build. Only `task bench`'s read-command averages (AC-027) and T9.7's debug-build launch times exist, and the latter don't count. Issue [#46](https://github.com/Hexsis-LLC/orc-notes/issues/46) tracked this check. If a later change could slow these interactions, time them on a release build then.
- **The track's steps still name `ornotes`**, as written before the rename: the app now opens `orcnotes://` references and still opens old ones.
