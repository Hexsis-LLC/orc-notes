#!/usr/bin/env bash
# The check scripts/release/try-linux-packages.sh runs inside each clean
# container, as root (docs/adr/0020-deb-and-rpm-packages.md, release-deb-rpm
# FR-010). It installs the package the way the update advice does, checks it,
# installs a copy one release higher over it, then removes it, and prints one
# `PASS <step>` line per check, or `FAIL <step>: <why>` and exits 1.
#
#   linux-package-check.sh <family> <version>
#
# <family> is debian or fedora, or almalinux for RHEL 10's rebuild, which
# needs EPEL and CRB first. /try, mounted read-only, holds the release's
# package, the tarball's desktop file, and upgrade/, the same package one
# release higher. It never starts the app's window.
set -uo pipefail

family=${1:?usage: linux-package-check.sh <family> <version>}
version=${2:?usage: linux-package-check.sh <family> <version>}
deb=orc-notes_amd64.deb
rpm=orc-notes.x86_64.rpm
user=tester
data=/home/$user/.local/share/com.hexsis.orcnotes

pass() { echo "PASS $1"; }
fail() {
  echo "FAIL $1: $2"
  exit 1
}
as_user() { runuser -u "$user" -- env HOME="/home/$user" "$@"; }

# The commands `orcnotes update` gives on each family, pinned as the CLI's
# tests pin them (crates/orcnotes/tests/update_linux.rs).
case "$family" in
  debian)
    expected='["cd \"$(mktemp -d)\"","wget https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes_amd64.deb","sudo apt install ./orc-notes_amd64.deb"]'
    ;;
  fedora | almalinux)
    expected='["sudo dnf install https://github.com/Hexsis-LLC/orc-notes/releases/latest/download/orc-notes.x86_64.rpm"]'
    ;;
  *) fail setup "unknown family $family; use debian, fedora, or almalinux" ;;
esac

install_package() {
  # $1: the package file, installed with the advice's own command, as root,
  # so without sudo: `apt install ./…` or `dnf install …`.
  case "$family" in
    debian) DEBIAN_FRONTEND=noninteractive apt install -y -q "$1" ;;
    *) dnf install -y -q "$1" ;;
  esac
}

install_tools() {
  case "$family" in
    debian) DEBIAN_FRONTEND=noninteractive apt-get install -y -q desktop-file-utils jq ;;
    *) dnf install -y -q desktop-file-utils jq util-linux shadow-utils ;;
  esac
}

# --- Install: the package manager pulls in every dependency itself. ---

case "$family" in
  debian) apt-get update -q >/dev/null || fail install "apt-get update failed" ;;
  almalinux)
    { dnf install -y -q epel-release && crb enable; } >/dev/null 2>&1 \
      || fail install "can't enable EPEL and CRB"
    ;;
esac
cd /try || fail install "/try isn't mounted"
case "$family" in
  debian) install_package "./$deb" >/tmp/install.log 2>&1 ;;
  *) install_package "/try/$rpm" >/tmp/install.log 2>&1 ;;
esac || fail install "the package manager couldn't install it: $(tail -5 /tmp/install.log | tr '\n' ' ')"
[ -x /usr/bin/orc-notes ] && [ -x /usr/bin/orcnotes ] || fail install "/usr/bin/orc-notes or /usr/bin/orcnotes is missing"
pass install

# --- Every library and symbol resolves, before anything else is installed. ---

for binary in /usr/bin/orc-notes /usr/bin/orcnotes; do
  out=$(ldd -r "$binary" 2>&1) || fail ldd "ldd -r $binary failed: $out"
  # A weak version an older glibc lacks is only noted: the binary still
  # loads, as the build's glibc floor check allows (ADR 0020).
  missing=$(grep -E "not found|undefined symbol" <<<"$out" | grep -v "weak version" || true)
  [ -z "$missing" ] || fail ldd "$binary: $(head -5 <<<"$missing" | tr '\n' ' ')"
  grep "weak version" <<<"$out" | sed "s|^|NOTE $binary: |" || true
done
pass ldd

install_tools >/tmp/tools.log 2>&1 || fail tools "can't install the tools the checks use (desktop-file-utils, jq, and on RPM systems util-linux and shadow-utils): $(tail -3 /tmp/tools.log | tr '\n' ' ')"
useradd -m "$user" >/dev/null 2>&1 || fail tools "can't add the user $user"

# --- The CLI. ---

reported=$(as_user orcnotes --version 2>&1)
[ "$reported" = "orcnotes $version" ] || fail version "orcnotes --version printed \"$reported\", not \"orcnotes $version\""
pass version

# --- The desktop file: valid, and the reviewed file byte for byte. ---

desktop=/usr/share/applications/com.hexsis.orcnotes.desktop
out=$(desktop-file-validate "$desktop" 2>&1) || fail desktop-file "desktop-file-validate refuses it: $out"
# sha256sum, from coreutils, which every image has; cmp isn't in all.
[ "$(sha256sum <"$desktop")" = "$(sha256sum </try/com.hexsis.orcnotes.desktop)" ] \
  || fail desktop-file "it isn't the release's reviewed desktop file"
grep -qx 'Exec=orc-notes %u' "$desktop" || fail desktop-file "its Exec isn't 'orc-notes %u'"
grep -q '^MimeType=x-scheme-handler/orcnotes;' "$desktop" || fail desktop-file "it doesn't register x-scheme-handler/orcnotes"
pass desktop-file

# --- orcnotes update refuses with this family's commands. ---

envelope=$(as_user orcnotes --json update 2>/dev/null)
code=$?
[ "$code" -eq 1 ] || fail update "orcnotes update exited $code, not 1"
got_code=$(jq -r .error.code <<<"$envelope")
[ "$got_code" = UPDATES_FROM_PACKAGE_MANAGER ] || fail update "the error code is $got_code"
got=$(jq -c .error.details.commands <<<"$envelope")
[ "$got" = "$(jq -c . <<<"$expected")" ] || fail update "details.commands is $got, not $expected"
pass update

# --- A newer package installs over it with the advice's command. ---

case "$family" in
  debian)
    (cd /try/upgrade && install_package "./$deb") >/tmp/upgrade.log 2>&1
    installed=$(dpkg-query -W -f '${Version}' orc-notes)
    want="$version-2"
    ;;
  *)
    install_package "/try/upgrade/$rpm" >/tmp/upgrade.log 2>&1
    installed=$(rpm -q --qf '%{VERSION}-%{RELEASE}' orc-notes)
    want="$version-2"
    ;;
esac
[ "$installed" = "$want" ] || fail upgrade "after installing the newer package, $installed is installed, not $want: $(tail -5 /tmp/upgrade.log | tr '\n' ' ')"
pass upgrade

# --- Removing the package keeps the data folder. ---

(cd "/home/$user" && as_user orcnotes --json workspace list >/tmp/data.log 2>&1) || true
[ -d "$data" ] || fail remove "no command made the data folder $data to check: $(tail -3 /tmp/data.log | tr '\n' ' ')"
case "$family" in
  debian)
    # The removal install.md gives, then dpkg's purge: a package with no
    # configuration files is gone once it's removed, which apt's purge
    # refuses and dpkg's accepts.
    DEBIAN_FRONTEND=noninteractive apt remove -y -q orc-notes >/dev/null 2>&1 \
      && dpkg --purge orc-notes >/dev/null 2>&1
    ;;
  *) dnf remove -y -q orc-notes >/dev/null 2>&1 ;;
esac || fail remove "the package manager couldn't remove it"
[ ! -e /usr/bin/orcnotes ] && [ ! -e /usr/bin/orc-notes ] || fail remove "a binary is still installed"
[ -d "$data" ] || fail remove "removing the package deleted $data"
pass remove
