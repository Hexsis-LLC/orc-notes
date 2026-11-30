# Revision 2: release-homebrew

- Source status: in_progress
- Target status: in_progress
- Base commit: cfda6782db6c6c2a85f3b9e0e2189b6f4d587552
- Previous track revision: 1
- New track revision: 2
- Previous spec revision: 1
- New spec revision: 2
- Previous plan revision: 1
- New plan revision: 2
- Revision commit: pending

## Requested change

Follow the owner's decisions of 2026-11-30, relayed by the orchestrator, in their words:

1. "Ignore GitHub CI... Upload the build from CLI releases." No GitHub Actions release workflow, no protected `release` environment, no GitHub secrets, no Actions billing. Releases are built on the owner's Mac with `scripts/release/build-macos.sh`, uploaded with `gh release create`, and the cask is pushed to the tap from that Mac with the owner's `gh` login, with no `HOMEBREW_TAP_TOKEN`.
2. The public tap `Hexsis-LLC/homebrew-tap`: "Yes, you create it". The orchestrator creates it at release time; the scripts refuse with a clear fix while it's missing.
3. The updater ships on, with the key the owner made at `~/.orcnotes-release/` (`updater.key`, `updater.key.password`, `updater.key.pub`). The build reads the key and password from those files by default, overridable by environment variables, and passes them to Tauri; nothing prints, logs, commits, or copies them. Only the `.pub` contents are committed, as `packaging/updater/update-key.pub`.

The orchestrator also asked to allow stacking on PR #44 instead of requiring it merged, to keep the gitleaks scan through asdf, and to delete `.github/workflows/release.yml` and the `.github/actions` it uses.

## Proposed artifact changes

- **spec.md (revision 2, status approved):**
  - Goal: the owner's 2026-11-30 decisions, quoted; CI, the environment, and secrets out of scope; outward steps run by the orchestrator.
  - FR-004 (was the workflow): the local build, its build record, the release mark kept, and the workflow and action deleted.
  - FR-005: the checks, minus the CI-only ones (tag in the workflow, missing secret), plus a missing key file, a clean tree and the committed public key for a real release.
  - FR-006 (was the CI dry run): `dry-run.sh` and `try-cask.sh` with a throwaway key, a throwaway tap, and a temporary `--appdir`, never `/Applications`, with cleanup and the already-installed refusal.
  - FR-007 (new): `publish-release.sh` uploads a draft and `--publish` makes it public after checking its files; build-record, tag, and private-repository refusals.
  - FR-008 (was FR-007): the tap update with `gh` as Git's credential helper, the missing-tap refusal.
  - FR-009 (was the secrets): the key read from the owner's files, overridable, a stray `TAURI_SIGNING_PRIVATE_KEY` refused, the public key committed.
  - FR-010, FR-011 (were FR-009, FR-010): unchanged in substance; `orcnotes update` opens the URL with the app bundle it's inside.
  - FR-012 to FR-014 (were FR-012, FR-011, FR-013): docs for the local release; the scan unchanged; the first release run by the orchestrator at the workspace version.
  - NFRs: NFR-001 names the outward steps; NFR-002 drops CI; NFR-005 (time on the runner) becomes real data untouched; NFR-007 (new) keeps the key private.
  - ACs: AC-003 is the local dry run; AC-004 is the deleted workflow and the command list; AC-005 drops the local-HTTP test build, which needs launching a built app, for tests of the check and the signature refusal.
- **plan.md (revision 2, status approved):**
  - Phase 1 unchanged, with `[x]` and full-SHA commit markers from the execution journal and its completion commit.
  - New Phase 2, "Release from the owner's Mac" (T2.1 to T2.5): the register notes, the scripts test-first, the dry-run scripts, deleting the workflow and rewriting the docs.
  - Old Phase 2 becomes Phase 3 (T3.1 to T3.6). Its first task no longer waits for the rename to complete or asks the owner for the public key: the branch stacks on PR #44 (now in T2.1), and the key is read from `~/.orcnotes-release/updater.key.pub`.
  - Old Phase 3 becomes Phase 4, "The local dry run and the secrets scan" (T4.1 to T4.3): the owner-setup task (billing, environment, secrets) is removed; the dry run runs locally.
  - Old Phase 4 becomes Phase 5, "The first release" (T5.1 to T5.4), run by the orchestrator with the owner's go; old Phase 5 becomes Phase 6.
  - Fresh commit groups for new work: `local-decision`, `local-scripts`, `local-docs`.
- **learning.md:** the memory block and seed raised to revision 2 (pattern hash unchanged); a Revision 2 section records what carries forward and the Homebrew `binary` link fact.
- **dependency-context.json:** spec and plan revision 2.
- **state.json:** track revision 2; status stays `in_progress`.

## Affected work and provenance

- Execution `2026-11-29T16-51-24-781Z` is at a quiescent boundary: no worker runs, Phase 1 is complete at `c33a07b`, and Phase 2 is blocked on its external prerequisites. It is superseded; a new execution starts for the revised plan with the inherited track approval mode and sequential scheduling.
- Phase 1's completed tasks keep their IDs, titles, commit groups, and commits. The workflow and environment work they recorded (T1.4, T1.5) is superseded by Phase 2, which deletes or rewrites it in additive commits; nothing is reverted.
- No pending task had started.

## Review and verification impact

- No Cadre review cycle exists. PR #44's reviews cover the rename, not this track's revision.
- Phase 1's manual verification stays as recorded. The new phases each end with their own User Manual Verification, and Phase 6 is the track-level one.

## Cascading dependency impact

- No Cadre track depends on `release-homebrew`, and it declares none.
- `rename-orc-notes`: none; its release mark (`ORCNOTES_RELEASE_BUILD`, set only by `scripts/release/build-macos.sh`) is kept.
- `agent-skills` (PR #41): none; its release later follows these scripts.

## Approval

The orchestrator approves this revision under the owner's decisions of 2026-11-30.
