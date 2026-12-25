#!/usr/bin/env bash
# Run scripts/release/build-linux.sh in an Arch Linux container, on any Linux
# x86_64 machine with Docker, such as GitHub's runner
# (docs/operations/release.md, ADR 0014).
#
#   scripts/release/build-linux-in-container.sh
#
# The container is Arch Linux, pinned by digest, with the packages
# docs/development/setup.md lists for a release build. The tools
# .tool-versions pins come from this machine's asdf (scripts/bootstrap.sh).
# The checkout, asdf's folder, and a temporary folder are mounted at their own
# paths, and Docker's socket with them, so the containers build-linux.sh
# starts to check the .deb and the .rpm mount the same paths it names. It runs
# as this user, so the files it writes belong to you.
#
# RELEASE_OUT, RELEASE_DRY_RUN, and TRY_LINUX_IMAGES reach the build when
# they're set, and nothing else from this shell does.
set -euo pipefail

# archlinux:base-devel of 2026-12-20. Its packages are updated below, as on an
# Arch machine; build-linux.sh and the containers it checks the packages in
# refuse a build that wouldn't run on every supported system.
image=archlinux@sha256:754e5935939a70ad97ee24578ecab61bd0d04575d9d6ad0a4063bda57c825d36

fail() {
  echo "build-linux-in-container: $*" >&2
  exit 1
}

cd "$(git rev-parse --show-toplevel)"
root=$(pwd)
command -v docker >/dev/null || fail "\`docker\` isn't on PATH; the build runs in a container (docs/development/setup.md#develop-on-linux)"
asdf=$(command -v asdf) || fail "\`asdf\` isn't on PATH; run scripts/bootstrap.sh (docs/development/setup.md)"
asdf_data=${ASDF_DATA_DIR:-$HOME/.asdf}
socket=${DOCKER_SOCKET:-/var/run/docker.sock}

docker build --tag orc-notes-linux-build - <<DOCKERFILE
FROM $image
RUN pacman -Syu --noconfirm --needed webkit2gtk-4.1 gtk3 libsoup3 librsvg openssl curl file \
  git desktop-file-utils xdg-utils hicolor-icon-theme docker && pacman -Scc --noconfirm
DOCKERFILE

work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT
mkdir "$work/home" "$work/tmp"

pass=()
for name in RELEASE_OUT RELEASE_DRY_RUN TRY_LINUX_IMAGES; do
  [ -z "${!name+set}" ] || pass+=(--env "$name")
done
# pnpm would put its store in the checkout, the mount it installs into, and
# the build would then be recorded as one of a changed tree.
docker run --rm --user "$(id -u):$(id -g)" --group-add "$(stat -c %g "$socket")" \
  --volume "$root:$root" --volume "$asdf_data:$asdf_data" --volume "$work:$work" \
  --volume "$socket:/var/run/docker.sock" --workdir "$root" \
  --env "HOME=$work/home" --env "TMPDIR=$work/tmp" --env "ASDF_DATA_DIR=$asdf_data" \
  --env "pnpm_config_store_dir=$work/pnpm-store" \
  --env "PATH=$asdf_data/shims:$(dirname "$asdf"):/usr/local/bin:/usr/bin" \
  ${pass[@]+"${pass[@]}"} \
  orc-notes-linux-build scripts/release/build-linux.sh
