# Secrets scan, 2026-11-30

A dated record of the scan of `Hexsis-LLC/orc-notes`'s history for secrets, before the repository goes public ([decision](../product-decisions.md#release-orc-notes-unsigned-through-our-own-homebrew-tap), release track FR-013). It holds counts and paths only, never a secret's value.

## How it ran

- **Tool:** gitleaks 8.30.1, through asdf as `.tool-versions` pins, with its default rules and `--redact`.
- **What it read:** a mirror clone of `git@github.com:Hexsis-LLC/orc-notes.git` (`git clone --mirror`, brought up to date with `git remote update --prune`), which holds every branch, tag, and pull-request ref: 9 branches (`main`, `chore/cadre-refresh`, `chore/remove-gh-from-asdf`, `feat/desktop-app`, `feat/release-local`, `feat/rename-and-release`, `feat/skills-install-project`, `fix/data-move-round3`, `release-dry-run/desktop-app`), 25 pull-request refs, and no tags.
- **Command:** `gitleaks git <mirror> --log-opts="--all --diff-merges=first-parent" --redact --report-format json --report-path <scratch>/report.json`. `--diff-merges=first-parent` makes each merge commit's changes part of the scan, which plain `--all` leaves out.
- **Coverage:** gitleaks reported 645 commits scanned, about 37.2 MB, of the 646 commits the refs reach, 70 of them merges. The one it didn't count, `9b1db7d41b0241c410623f1b5334d1acef14e3b6` ("Merge remote-tracking branch 'origin/main' into feat/release-local"), changes nothing: its tree, `b907a0b971387355b4b56174384cb45a2f1bf95e`, is the same tree as its first parent's, the scanned commit `337aa751b6abc343a2eff26e1e8544ca7cd59afb`, so it holds no content that isn't in a scanned commit.
- Also scanned: the 7 commits of `feat/release-local` not yet pushed at the time, with `gitleaks git . --log-opts="origin/feat/release-local..HEAD"`.

## Result

- **Findings: 0.** gitleaks reported no leaks in either scan.
- Nothing needs rotating.

## Correction

Two scans earlier the same day were replaced by this one: the first used `--log-opts="--all"`, which skips merge commits' changes, and reported 516 commits and 0 findings; the second reported 612 of 613 commits and 0 findings without naming the one it didn't count.

## Before the repository goes public

Run the scan again on the day, since later commits aren't covered here:

```sh
git clone --mirror git@github.com:Hexsis-LLC/orc-notes.git <scratch folder>/orc-notes.git
gitleaks git <scratch folder>/orc-notes.git --log-opts="--all --diff-merges=first-parent" --redact
```

Any finding goes to the owner to rotate before the repository is made public; history isn't rewritten without the owner's decision.
