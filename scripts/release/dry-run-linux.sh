#!/usr/bin/env bash
# Run a Linux release dry run on this Arch machine (docs/operations/release.md,
# release-arch-linux FR-013):
# 1. Build everything a release would, unmarked, with build-linux.sh, which
#    also installs the .deb and the .rpm in clean containers and checks them
#    (scripts/release/try-linux-packages.sh).
# 2. Build the AUR package from the local tarball with plain makepkg in a
#    temporary folder.
# 3. Check the package's files, its .SRCINFO, and its orcnotes --version, run
#    against temporary folders.
#
#   scripts/release/dry-run-linux.sh
#
# It installs nothing (never makepkg -i, -s, or --install, never pacman or
# sudo), so `pacman -Q` is the same before and after, and it checks that.
# makepkg's folders and HOME are all in one temporary folder. It never opens
# the app. On the way out, even after a failure or Ctrl-C, it deletes:
# - the binaries, including the copies build-linux.sh stages for the tarball;
# - the archive;
# - the packages: the Arch one and, unless RELEASE_KEEP_PACKAGES=1 keeps them
#   for a check by hand on a real desktop, the .deb and the .rpm;
# - the temporary folder.
# Only the release's text files, and any kept .deb and .rpm, stay in
# target/release-dry-run-linux. It needs no key, token, login, or root, and
# needs Docker, usable without sudo, for the containers.
set -euo pipefail
export LC_ALL=C

fail() {
  echo "dry-run-linux: $*" >&2
  exit 1
}

cd "$(git rev-parse --show-toplevel)"
command -v makepkg >/dev/null || fail "\`makepkg\` isn't on PATH; the dry run builds the AUR package with it (pacman's own package has it)"
command -v bsdtar >/dev/null || fail "\`bsdtar\` isn't on PATH; ask the owner to run \`sudo pacman -S --needed libarchive\`"
# makepkg checks that the package's runtime dependencies are installed, and
# packages under fakeroot. The dry run installs nothing, so each must already
# be there (`pacman -T` only asks).
depends=$(sed -n '/^depends=(/,/^)/p' packaging/aur/PKGBUILD.in | sed -n "s/^[[:space:]]*'\([^']*\)'.*/\1/p" | paste -sd ' ' -)
[ -n "$depends" ] || fail "packaging/aur/PKGBUILD.in lists no depends; the dry run checks them"
# shellcheck disable=SC2086
missing=$(pacman -T $depends fakeroot | paste -sd ' ' - || true)
[ -z "$missing" ] \
  || fail "makepkg needs $missing installed; ask the owner to run \`sudo pacman -S --needed $missing\`, then run this again"

out=target/release-dry-run-linux
scratch=$(mktemp -d)
case "${RELEASE_KEEP_PACKAGES:-}" in
  "" | 1) ;;
  *) fail "RELEASE_KEEP_PACKAGES is \"$RELEASE_KEEP_PACKAGES\"; set it to 1 to keep the .deb and the .rpm, or unset it" ;;
esac
cleanup() {
  rm -rf "$scratch" "$out/stage"
  rm -f "$out"/*.tar.gz target/release/orcnotes-desktop target/release/orcnotes
  if [ "${RELEASE_KEEP_PACKAGES:-}" != 1 ]; then
    rm -f "$out/orc-notes_amd64.deb" "$out/orc-notes.x86_64.rpm"
  fi
}
trap cleanup EXIT

pacman -Q >"$scratch/installed-before"

env -u ORCNOTES_RELEASE_BUILD RELEASE_DRY_RUN=1 RELEASE_OUT="$out" scripts/release/build-linux.sh

version=$(sed -n 's/^version=//p' "$out/build-info")
asset="Orc.Notes_${version}_linux_x86_64.tar.gz"
[ "$(sed -n 's/^dry_run=//p' "$out/build-info")" = true ] || fail "$out isn't a dry run's build"

# The .SRCINFO the AUR would read is what makepkg makes of the PKGBUILD.
mkdir -p "$scratch/printed" "$scratch/home"
cp "$out/aur/PKGBUILD" "$scratch/printed/PKGBUILD"
(cd "$scratch/printed" && env -i HOME="$scratch/home" PATH=/usr/bin:/bin makepkg --printsrcinfo) >"$scratch/printed/.SRCINFO"
cmp -s "$scratch/printed/.SRCINFO" "$out/aur/.SRCINFO" \
  || fail "the rendered .SRCINFO isn't what makepkg --printsrcinfo makes of the rendered PKGBUILD; \`diff\` them in $out/aur"

# The package, built from the local tarball, the sha256 check included.
build="$scratch/build"
mkdir -p "$build" "$scratch/pkg" "$scratch/src" "$scratch/log" "$scratch/srcpkg"
cp "$out/$asset" "$build/"
sed "s|^source_x86_64=.*|source_x86_64=(\"$asset\")|" "$out/aur/PKGBUILD" >"$build/PKGBUILD"
(cd "$build" && env -i HOME="$scratch/home" PATH=/usr/bin:/bin \
  BUILDDIR="$scratch/makepkg" PKGDEST="$scratch/pkg" SRCDEST="$scratch/src" \
  LOGDEST="$scratch/log" SRCPKGDEST="$scratch/srcpkg" \
  makepkg --noconfirm)
package=$(find "$scratch/pkg" -name 'orc-notes-bin-*.pkg.tar.*' | head -1)
[ -n "$package" ] || fail "makepkg made no package"

listed=$(bsdtar -tf "$package" | grep -v -e '^\.' -e '/$' | sort)
expected=$(printf '%s\n' \
  usr/bin/orc-notes usr/bin/orcnotes \
  usr/share/applications/com.hexsis.orcnotes.desktop \
  usr/share/icons/hicolor/32x32/apps/com.hexsis.orcnotes.png \
  usr/share/icons/hicolor/128x128/apps/com.hexsis.orcnotes.png \
  usr/share/icons/hicolor/256x256/apps/com.hexsis.orcnotes.png \
  usr/share/icons/hicolor/512x512/apps/com.hexsis.orcnotes.png \
  usr/share/licenses/orc-notes-bin/LICENSE | sort)
[ "$listed" = "$expected" ] \
  || fail "the package installs other files than expected: $(comm -3 <(echo "$expected") <(echo "$listed") | tr -s ' \t\n' ' ')"

# The packaged CLI runs, against temporary folders only.
mkdir -p "$scratch/root" "$scratch/data" "$scratch/home/claude"
bsdtar -xf "$package" -C "$scratch/root" usr/bin/orcnotes
reported=$(env -i HOME="$scratch/home" PATH=/usr/bin:/bin ORCNOTES_DATA_DIR="$scratch/data" \
  CLAUDE_CONFIG_DIR="$scratch/home/claude" "$scratch/root/usr/bin/orcnotes" --version)
[ "$reported" = "orcnotes $version" ] || fail "the packaged CLI reports \"$reported\", not \"orcnotes $version\""

pacman -Q >"$scratch/installed-after"
cmp -s "$scratch/installed-before" "$scratch/installed-after" \
  || fail "the installed packages changed during the dry run: $(diff "$scratch/installed-before" "$scratch/installed-after" | tr '\n' ' ')"

kept=""
[ "${RELEASE_KEEP_PACKAGES:-}" = 1 ] && kept=", with the unmarked .deb and .rpm kept for a check by hand"
echo "Dry run passed: nothing was installed or published on this machine; the packages hold exactly what they should, the .deb and the .rpm passed their container checks, and the release's text files are in $out$kept."
