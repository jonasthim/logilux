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
package_epoch() {
  awk '$1 == "epoch" && $2 == "=" {print $3; seen=1} END {if (!seen) print 0}' "$1"
}
published_version=''
if [[ -f "$work/repo/.SRCINFO" ]]; then
  published_version=$(awk '$1 == "pkgver" && $2 == "=" {print $3}' "$work/repo/.SRCINFO")
  if [[ ! "$published_version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    printf 'Could not verify the current AUR package version\n' >&2
    exit 1
  fi
  published_epoch=$(package_epoch "$work/repo/.SRCINFO")
  recipe_epoch=$(package_epoch "$recipe/.SRCINFO")
  if [[ ! "$published_epoch" =~ ^[0-9]+$ || ! "$recipe_epoch" =~ ^[0-9]+$ ]]; then
    printf 'Could not verify the AUR package epoch\n' >&2
    exit 1
  fi
  if ! printf '%s\n' "$published_epoch" "$recipe_epoch" | LC_ALL=C sort -Cn; then
    printf 'AUR already has a newer package epoch (%s, release recipe has %s)\n' "$published_epoch" "$recipe_epoch" >&2
    exit 1
  fi
  if ! printf '%s\n' "$published_version" "$RELEASE_VERSION" | LC_ALL=C sort -CV; then
    printf 'AUR already has %s, which is newer than %s\n' "$published_version" "$RELEASE_VERSION" >&2
    exit 1
  fi
fi
cp --remove-destination -- "$recipe/PKGBUILD" "$recipe/.SRCINFO" "$recipe/logilux.install" "$work/repo/"
git -C "$work/repo" add PKGBUILD .SRCINFO logilux.install
if git -C "$work/repo" diff --cached --quiet; then
  exit 0
fi
if [[ "$published_version" == "$RELEASE_VERSION" ]]; then
  printf 'AUR already has a different recipe for %s\n' "$RELEASE_VERSION" >&2
  exit 1
fi
git -C "$work/repo" config user.name "$AUR_USERNAME"
git -C "$work/repo" config user.email "$AUR_USERNAME@users.noreply.github.com"
git -C "$work/repo" commit -m "Release Logilux $RELEASE_VERSION"
git -C "$work/repo" push origin HEAD:master
