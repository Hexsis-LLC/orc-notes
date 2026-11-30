# Secrets scan, 2026-11-30

A dated record of the scan of `Hexsis-LLC/orc-notes`'s history for secrets, before the repository goes public ([decision](../product-decisions.md#release-orc-notes-unsigned-through-our-own-homebrew-tap), release track FR-013). It holds counts and paths only, never a secret's value.

## How it ran

- **Tool:** gitleaks 8.30.1, through asdf as `.tool-versions` pins, with its default rules and `--redact`.
- **What it read:** a mirror clone of `git@github.com:Hexsis-LLC/orc-notes.git` (`git clone --mirror`), which holds every branch, tag, and pull-request ref: 7 branches (`main`, `chore/remove-gh-from-asdf`, `feat/desktop-app`, `feat/release-local`, `feat/rename-and-release`, `feat/skills-install-project`, `release-dry-run/desktop-app`), 24 pull-request refs, and no tags.
- **Command:** `gitleaks git <mirror> --log-opts="--all" --redact --report-format json --report-path <scratch>/report.json`.
- **Coverage:** 516 commits, every commit reachable from those refs except the 64 merge commits, which add no content of their own; about 11.9 MB.
- Also scanned: the 9 commits of `feat/release-local` not yet pushed at the time, with `gitleaks git . --log-opts="origin/feat/release-local..HEAD"`.

## Result

- **Findings: 0.** gitleaks reported no leaks in either scan.
- Nothing needs rotating.

## Before the repository goes public

Run the scan again on the day, since later commits aren't covered here:

```sh
git clone --mirror git@github.com:Hexsis-LLC/orc-notes.git <scratch folder>/orc-notes.git
gitleaks git <scratch folder>/orc-notes.git --log-opts="--all" --redact
```

Any finding goes to the owner to rotate before the repository is made public; history isn't rewritten without the owner's decision.
