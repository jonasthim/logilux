#!/bin/bash
set -euo pipefail

cd "${1:?Release artifact directory required}"
: "${GH_REPO:?GitHub repository required}"
: "${VERSION:?Release version required}"
: "${SOURCE_SHA:?Tested source SHA required}"

fail() {
    printf '%s\n' "$*" >&2
    exit 1
}

[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "Invalid release version: $VERSION"
[[ "$SOURCE_SHA" =~ ^[0-9a-f]{40}$ ]] || fail "Invalid tested source SHA"
tag="v$VERSION"
tag_ref="refs/tags/$tag"

payloads=(
    APPIMAGE_TOOLS.json
    BUILD_INFO.txt
    "Logilux-$VERSION-x86_64.AppImage"
    RELEASE_NOTES.md
    "logilux-$VERSION-1.x86_64.rpm"
    "logilux-$VERSION-linux-x86_64.tar.gz"
    "logilux-bin-$VERSION-aur.tar.gz"
    "logilux_${VERSION}_amd64.deb"
)
actual_manifest=$(sha256sum -- "${payloads[@]}" | LC_ALL=C sort)
declared_manifest=$(LC_ALL=C sort SHA256SUMS)
[[ "$actual_manifest" == "$declared_manifest" ]] || fail "Release assets do not match SHA256SUMS"
[[ $(sed -n 's/^Commit: //p' BUILD_INFO.txt) == "$SOURCE_SHA" ]] ||
    fail "Release artifact was built from a different source commit"

remote_tag_commit() {
    local refs sha ref tag_sha='' peeled_sha=''
    refs=$(git -c credential.helper= -c 'credential.helper=!gh auth git-credential' \
        ls-remote "https://github.com/$GH_REPO.git" "$tag_ref" "$tag_ref^{}") ||
        fail "Could not read the remote tag $tag"
    while IFS=$'\t' read -r sha ref; do
        case "$ref" in
            "$tag_ref") tag_sha=$sha ;;
            "$tag_ref^{}") peeled_sha=$sha ;;
        esac
    done <<< "$refs"
    printf '%s\n' "${peeled_sha:-$tag_sha}"
}

check_tag() {
    [[ -z "$1" || "$1" == "$SOURCE_SHA" ]] ||
        fail "Remote tag $tag points to $1, expected $SOURCE_SHA"
}

observed=$(remote_tag_commit)
check_tag "$observed"
args=(--draft --title "Logilux $VERSION" --notes-file RELEASE_NOTES.md)
if [[ -n "$observed" ]]; then
    args+=(--verify-tag)
else
    args+=(--target "$SOURCE_SHA")
fi
if [[ "${PRERELEASE:-false}" == true ]]; then
    args+=(--prerelease)
fi

gh release create "$tag" "${payloads[@]}" SHA256SUMS "${args[@]}"
before_publish=$(remote_tag_commit)
check_tag "$before_publish"
if [[ -n "$observed" && -z "$before_publish" ]]; then
    fail "Remote tag $tag disappeared before publication"
fi
gh release edit "$tag" --draft=false
published=$(remote_tag_commit)
[[ "$published" == "$SOURCE_SHA" ]] ||
    fail "Published tag $tag could not be verified against $SOURCE_SHA"
