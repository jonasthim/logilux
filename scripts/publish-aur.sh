#!/bin/bash
set -euo pipefail
recipe=$(realpath "${1:?AUR recipe directory required}")
: "${AUR_USERNAME:?Set repository variable AUR_USERNAME}"
: "${AUR_SSH_PRIVATE_KEY:?Set secret AUR_SSH_PRIVATE_KEY}"
: "${AUR_KNOWN_HOSTS:?Set secret AUR_KNOWN_HOSTS from verified AUR host keys}"
if [[ ! "${RELEASE_VERSION:?Set the stable release version}" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  printf 'Invalid release version: %s\n' "$RELEASE_VERSION" >&2
  exit 1
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
umask 077
printf '%s\n' "$AUR_SSH_PRIVATE_KEY" > "$work/key"
printf '%s\n' "$AUR_KNOWN_HOSTS" > "$work/known_hosts"
export GIT_SSH_COMMAND="ssh -i $work/key -o IdentitiesOnly=yes -o StrictHostKeyChecking=yes -o UserKnownHostsFile=$work/known_hosts"
git clone ssh://aur@aur.archlinux.org/logilux-bin.git "$work/repo"
if [[ -f "$work/repo/.SRCINFO" ]]; then
  published_version=$(awk '$1 == "pkgver" && $2 == "=" {print $3}' "$work/repo/.SRCINFO")
  if [[ ! "$published_version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    printf 'Could not verify the current AUR package version\n' >&2
    exit 1
  fi
  if ! printf '%s\n' "$published_version" "$RELEASE_VERSION" | LC_ALL=C sort -CV; then
    printf 'AUR already has %s, which is newer than %s\n' "$published_version" "$RELEASE_VERSION" >&2
    exit 1
  fi
fi
cp "$recipe/PKGBUILD" "$recipe/.SRCINFO" "$recipe/logilux.install" "$work/repo/"
git -C "$work/repo" config user.name "$AUR_USERNAME"
git -C "$work/repo" config user.email "$AUR_USERNAME@users.noreply.github.com"
git -C "$work/repo" add PKGBUILD .SRCINFO logilux.install
if ! git -C "$work/repo" diff --cached --quiet; then
  git -C "$work/repo" commit -m "Release Logilux $RELEASE_VERSION"
  git -C "$work/repo" push origin HEAD:master
fi
