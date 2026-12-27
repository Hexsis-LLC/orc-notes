#!/usr/bin/env bash
# Install the built Windows installer on a GitHub Actions runner, install it
# again over itself while its CLI runs, as the app's updater does, and once
# more by hand, and uninstall it, checking each step
# (docs/operations/release.md, ADR 0032). The release workflow's Windows job
# runs it after build-windows.sh.
#
#   scripts/release/try-windows-installer.sh [<build folder>]
#
# The build folder defaults to target/release-bundle-windows. It checks:
#   - after each install: the app, the CLI, and the uninstaller are in
#     %LOCALAPPDATA%\Orc Notes, the CLI reports the version in Cargo.toml, and
#     Windows opens orcnotes:// links with the installed app;
#   - after the second install: the workspace and the entry the installed CLI
#     made after the first are still there, and an orcnotes.exe that was
#     running all along carries on and finishes its work;
#   - after each install by hand: the person's PATH, set here to a value longer
#     than an NSIS string holds, has the folder once, a program started with it
#     finds orcnotes, and the rest of the value and its type are as they were;
#   - after an install as the updater's: PATH without the folder is unchanged;
#   - after the uninstall: PATH is what it was before, the program's files are
#     gone, with the one the running orcnotes.exe was moved to, and the data
#     stays.
#
# It installs for the user who runs it, replaces their PATH, and writes to
# their real data folder, so it refuses to run anywhere but on one of GitHub's
# own Actions runners, which is thrown away afterwards. It asks Windows which
# account runs it, since a variable such as GITHUB_ACTIONS can be set on any
# machine. It reads no secret and nothing from the network.
set -euo pipefail

fail() {
  echo "try-windows-installer: $*" >&2
  exit 1
}

only_there="this installs Orc Notes, replaces PATH, and writes to the real data folder, so it runs only on one of GitHub's own Actions runners; start the release workflow's dry run instead: \`gh workflow run release.yml --repo Hexsis-LLC/orc-notes --ref <branch> -f dry_run=true\`"
[ "${GITHUB_ACTIONS:-}" = true ] || fail "$only_there"
case "$(uname -s)" in
  MINGW* | MSYS*) ;;
  *) fail "the installer runs only on Windows, not $(uname -s)" ;;
esac
# The account of every Windows runner GitHub hosts. .NET asks Windows for it,
# not a variable, and it comes from the same pwsh that would replace PATH: a
# test that reaches the real one on a person's PC stops here, and one that
# reaches a stand-in changes nothing.
account=$(pwsh -NoProfile -Command '[Environment]::UserName' | tr -d '\r') \
  || fail "can't ask Windows which account this is; $only_there"
[ "$account" = runneradmin ] \
  || fail "the account here is \"$account\", not a GitHub runner's \"runneradmin\"; $only_there"

cd "$(git rev-parse --show-toplevel)"
build=${1:-target/release-bundle-windows}
installer=$build/orc-notes_x64-setup.exe
[ -f "$installer" ] || fail "$installer isn't there; run scripts/release/build-windows.sh first"
version=$(awk -F '"' '/^version = / { print $2; exit }' Cargo.toml)

# The installed CLI must find its own data and skill folders, as a person's
# would.
unset ORCNOTES_DATA_DIR CLAUDE_CONFIG_DIR
# Git Bash would turn an argument such as /S into a path.
export MSYS2_ARG_CONV_EXCL='*'

installed=$(cygpath -u "$LOCALAPPDATA")/"Orc Notes"
data=$(cygpath -u "$APPDATA")/com.hexsis.orcnotes
programs="orcnotes.exe orcnotes-desktop.exe uninstall.exe"
workspace="installer-check"
title="Kept across an update"
body="Written by a command that ran across the update"

for folder in "$installed" "$data"; do
  [ ! -e "$folder" ] || fail "$folder is there before the first install, so this check could pass on what an earlier one left"
done

# The person's own PATH as the registry holds it: its type, then its text with
# nothing expanded.
user_path() {
  pwsh -NoProfile -Command '
    [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Environment")
    $key.GetValueKind("Path").ToString()
    $key.GetValue("Path", $null, "DoNotExpandEnvironmentNames")' | tr -d '\r'
}

# Makes PATH the text $2, of the type $1, as the person could have it.
set_user_path() {
  TRY_KIND=$1 TRY_PATH=$2 pwsh -NoProfile -Command '
    [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Environment", $true).SetValue(
      "Path", $env:TRY_PATH, $env:TRY_KIND)'
  path_is "being set" "$1" "$2"
}

# Fails unless PATH is exactly the text $3, of the type $2.
path_is() {
  local now
  now=$(user_path)
  [ "$now" = "$2"$'\n'"$3" ] || fail "after $1 PATH should be $2 of ${#3} characters:
$3
but is, type first:
$now"
  echo "PATH after $1: $2, ${#3} characters, as it should be"
}

# What an edit could spoil: unexpanded variables, quotes, letters outside
# ASCII, and far more text than the 1,024 characters an NSIS string holds.
long_path='%USERPROFILE%\bin;"C:\Program Files\Some Tool\";%NOT_SET%\bin'
for number in $(seq 1 400); do
  long_path="$long_path;C:\\Tools\\Größe $number\\bin\\x64"
done
folder=$(cygpath -w "$installed")

lower() {
  printf '%s' "$1" | tr '[:upper:]' '[:lower:]'
}

# Run the installer silently, with any other arguments given, then check what
# it put on the machine.
install() {
  local program reported command
  echo "== $1 install =="
  "$installer" /S "${@:2}" || fail "the $1 install failed with exit code $?"
  for program in $programs; do
    [ -f "$installed/$program" ] || fail "the $1 install left no $program in $installed"
  done
  echo "installed: $programs"
  reported=$("$installed/orcnotes.exe" --version | tr -d '\r')
  [ "$reported" = "orcnotes $version" ] \
    || fail "after the $1 install the CLI reports \"$reported\", not \"orcnotes $version\""
  echo "version: $reported"
  command=$(reg query 'HKCU\Software\Classes\orcnotes\shell\open\command' /ve | tr -d '\r') \
    || fail "after the $1 install Windows has no orcnotes:// link scheme"
  case "$command" in
    *'\Orc Notes\orcnotes-desktop.exe'*) ;;
    *) fail "after the $1 install orcnotes:// links open something else: $command" ;;
  esac
  echo "orcnotes:// links: $(printf '%s\n' "$command" | sed -n 's/^.*REG_SZ *//p')"
}

# Fails unless a program started with the PATH that Windows holds now finds
# the installed CLI.
new_terminal_finds_it() {
  local found
  found=$(pwsh -NoProfile -Command '
    $env:Path = "Machine", "User" | ForEach-Object { [Environment]::GetEnvironmentVariable("Path", $_) } |
      Join-String -Separator ";"
    (Get-Command orcnotes.exe).Source' | tr -d '\r')
  # Windows finds a folder in any letter case, as the person may write it.
  [ "$(lower "$found")" = "$(lower "$folder")\\orcnotes.exe" ] \
    || fail "after the $1 install a new terminal finds \"$found\" as orcnotes, not the one in $folder"
  echo "a new terminal runs: $found"
}

# The installed CLI, first on PATH as it must be for a person, and in a folder
# outside any repository, where --workspace names the workspace.
outside=$(mktemp -d)
# Lets the command that runs across the second install end with this script.
trap 'touch "$outside/carry-on"' EXIT
orcnotes() {
  (cd "$outside" && PATH="$installed:$PATH" "$installed/orcnotes.exe" "$@")
}

set_user_path String "$long_path"
install first
new_terminal_finds_it first
path_is "the first install" String "$long_path;$folder"

echo "== a workspace and an entry =="
# Claude Code, Codex, Antigravity, and Grok Build look for their skills in the
# person's profile on Windows, whatever HOME says, as Git Bash and others set
# it (issue #351).
elsewhere="$outside/elsewhere"
mkdir "$elsewhere"
(
  unset CLAUDE_CONFIG_DIR CODEX_HOME GROK_HOME
  HOME="$elsewhere" orcnotes skills install --all
)
for folder_of in .claude .agents; do
  copy="$(cygpath -u "$USERPROFILE")/$folder_of/skills/orcnotes/SKILL.md"
  [ -f "$copy" ] || fail "skills install --all left no copy at $copy"
  echo "the skill: $copy"
done
strays=$(find "$elsewhere" -mindepth 1)
[ -z "$strays" ] || fail "skills install --all wrote into HOME, where no harness looks: $strays"
orcnotes skills ack
orcnotes init --workspace "$workspace"
orcnotes session start check --harness claude-code --workspace "$workspace" >/dev/null
orcnotes instructions ack i1 --session check --workspace "$workspace" >/dev/null
orcnotes entry add "$title" --workflow work --status todo --next-step "Look for it" \
  --next-by agent --session check --workspace "$workspace" >/dev/null
# The first write opens a checkpoint, which holds the next one until it's
# settled.
orcnotes checkpoint settle c1.1 --outcome none --session check --workspace "$workspace" >/dev/null

# Fails unless the data folder and what it holds are there.
entry_is_kept() {
  local entries
  [ -f "$data/orcnotes.db" ] || fail "after the $1 there is no $data/orcnotes.db"
  entries=$(orcnotes entry list --workspace "$workspace") \
    || fail "after the $1 the CLI can't read the workspace $workspace"
  case "$entries" in
    *"$title"*) printf '%s\n' "$entries" ;;
    *) fail "after the $1 the entry \"$title\" is gone; the workspace holds: $entries" ;;
  esac
}
entry_is_kept "first install"

# Agents run the CLI at any moment, and Windows won't overwrite a running
# program, so the installer moves it aside. This one waits for its text.
{
  while [ ! -e "$outside/carry-on" ]; do sleep 1; done
  printf '%s\n' "$body"
} | orcnotes entry edit e1 --body-file - --session check --workspace "$workspace" >/dev/null &
running=$!
sleep "${TRY_START_SECONDS:-5}"
kill -0 "$running" 2>/dev/null \
  || fail "the orcnotes.exe that was to run during the second install ended before it"

install second
new_terminal_finds_it second
path_is "the second install" String "$long_path;$folder"
entry_is_kept "second install"
moved=$(find "$installed" -name '*.old*')
[ -n "$moved" ] \
  || fail "the second install moved no orcnotes.exe aside, so none was running and this checked nothing"
kill -0 "$running" 2>/dev/null \
  || fail "the second install ended the orcnotes.exe that was running"
touch "$outside/carry-on"
wait "$running" \
  || fail "the orcnotes.exe that ran during the second install failed with exit code $?"
case "$(orcnotes entry show e1 --workspace "$workspace")" in
  *"$body"*) echo "a running orcnotes.exe carried on: $body" ;;
  *) fail "the orcnotes.exe that ran during the second install didn't write its text" ;;
esac

# The person took the folder out, and the app updates itself: its updater
# passes /UPDATE.
set_user_path ExpandString "%USERPROFILE%\first;$long_path"
install updating /UPDATE
path_is "the update" ExpandString "%USERPROFILE%\first;$long_path"
entry_is_kept "update"

# The person wrote the folder themselves, in their own way and place, and
# installs by hand.
by_hand='%localappdata%\ORC NOTES\'
set_user_path ExpandString "%USERPROFILE%\first;$by_hand;$long_path"
install third
new_terminal_finds_it third
path_is "the third install" ExpandString "%USERPROFILE%\first;$by_hand;$long_path"

echo "== uninstall =="
before=$(sha256sum "$data/orcnotes.db" | awk '{ print $1 }')
"$installed/uninstall.exe" /S || fail "the uninstaller failed with exit code $?"
# It goes on in a copy of itself after this one returns.
left=$programs
waited=0
while [ -n "$left" ] && [ "$waited" -lt "${TRY_UNINSTALL_SECONDS:-60}" ]; do
  sleep 1
  waited=$((waited + 1))
  left=
  for program in $programs; do
    [ ! -e "$installed/$program" ] || left="$left $program"
  done
  for program in "$installed"/*.old*; do
    [ ! -e "$program" ] || left="$left ${program##*/}"
  done
done
[ -z "$left" ] || fail "$waited s after the uninstall these are still in $installed:$left"
echo "removed: $programs"
path_is "the uninstall" ExpandString "%USERPROFILE%\first;$long_path"
[ -f "$data/orcnotes.db" ] || fail "the uninstall deleted the data: there is no $data/orcnotes.db"
[ "$(sha256sum "$data/orcnotes.db" | awk '{ print $1 }')" = "$before" ] \
  || fail "the uninstall changed $data/orcnotes.db"
echo "kept: $data/orcnotes.db"
echo "The installer for Orc Notes $version installs, updates over itself while its CLI runs, uninstalls, and changes only its own entry in PATH."
