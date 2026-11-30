# Secrets scan, 2026-11-30

A dated record of the scan of `Hexsis-LLC/orc-notes`'s history for secrets, before the repository goes public ([decision](../product-decisions.md#release-orc-notes-unsigned-through-our-own-homebrew-tap), release track FR-013). It holds counts and paths only, never a secret's value.

## How it ran

- **Tool:** gitleaks 8.30.1, through asdf as `.tool-versions` pins, with its default rules and `--redact`.
- **What it read:** a mirror clone of `git@github.com:Hexsis-LLC/orc-notes.git` (`git clone --mirror`, brought up to date with `git remote update --prune`), which holds every branch, tag, and pull-request ref: 9 branches (`main`, `chore/cadre-refresh`, `chore/remove-gh-from-asdf`, `feat/desktop-app`, `feat/release-local`, `feat/rename-and-release`, `feat/skills-install-project`, `fix/data-move-round3`, `release-dry-run/desktop-app`), 26 pull-request refs, and no tags.
- **Command:** `gitleaks git <mirror> --log-opts="--all --diff-merges=first-parent" --redact --report-format json --report-path <scratch>/report.json`. `--diff-merges=first-parent` makes each merge commit's changes part of the scan, which plain `--all` leaves out.
- **Coverage:** gitleaks reported 612 commits scanned, about 36.7 MB, of the 613 commits the refs reach, 68 of them merges. Every one of the 613 has changes against its first parent.

## Result

- **Findings: 0.** gitleaks reported no leaks.
- Nothing needs rotating.

## Correction

A first scan earlier the same day used `--log-opts="--all"`, which skips merge commits' changes, and reported 516 commits and 0 findings. This record replaces it.

## Before the repository goes public

Run the scan again on the day, since later commits aren't covered here:

```sh
git clone --mirror git@github.com:Hexsis-LLC/orc-notes.git <scratch folder>/orc-notes.git
gitleaks git <scratch folder>/orc-notes.git --log-opts="--all --diff-merges=first-parent" --redact
```

Any finding goes to the owner to rotate before the repository is made public; history isn't rewritten without the owner's decision.
