#!/bin/bash
set -euo pipefail

verify_only=false
if [[ "${1:-}" == --verify-public ]]; then
    verify_only=true
    shift
fi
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
    local git_config=(-c credential.helper=)
    if [[ "$verify_only" != true ]]; then
        git_config+=(-c 'credential.helper=!gh auth git-credential')
    fi
    refs=$(GIT_TERMINAL_PROMPT=0 git "${git_config[@]}" \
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

verify_public_downloads() (
    [[ $(remote_tag_commit) == "$SOURCE_SHA" ]] ||
        fail "Public tag $tag does not point to the tested source $SOURCE_SHA"
    download=$(mktemp)
    trap 'unlink -- "$download"' EXIT
    for asset in SHA256SUMS "${payloads[@]}"; do
        curl -q --fail --silent --show-error --location \
            --proto '=https' --proto-redir '=https' \
            --retry 3 --retry-all-errors --retry-delay 3 --retry-max-time 180 \
            --connect-timeout 10 --max-time 120 --output "$download" \
            "https://github.com/$GH_REPO/releases/download/$tag/$asset" ||
            fail "Could not download public asset $asset"
        cmp -s -- "$download" "$asset" ||
            fail "Public download $asset differs from the tested artifact"
        printf 'Verified public download %s\n' "$asset"
    done
    [[ $(remote_tag_commit) == "$SOURCE_SHA" ]] ||
        fail "Public tag $tag changed during download verification"
)

if [[ "$verify_only" == true ]]; then
    verify_public_downloads
    exit 0
fi

releases_for_tag() {
    gh api --paginate "repos/$GH_REPO/releases" \
        --jq ".[] | select(.tag_name==\"$tag\") | [.id, .draft, .html_url, .target_commitish] | @tsv" ||
        fail "Could not read the GitHub releases for $tag"
}

observed=$(remote_tag_commit)
check_tag "$observed"
existing=$(releases_for_tag)
if [[ -n "$existing" ]]; then
    if [[ "${SKIP_PUBLISHED:-false}" == true ]] &&
        awk -F '\t' '$2 == "false" { published = 1 } END { exit !published }' <<< "$existing"; then
        printf 'Release %s is already published\n' "$tag"
        exit 0
    fi
    fail "GitHub already has a release or draft for $tag"
fi
args=(--target "$SOURCE_SHA" --draft --title "Logilux $VERSION" --notes-file RELEASE_NOTES.md)
if [[ -n "$observed" ]]; then
    args+=(--verify-tag)
fi
if [[ "${PRERELEASE:-false}" == true ]]; then
    args+=(--prerelease)
fi

draft_url=$(gh release create "$tag" "${payloads[@]}" SHA256SUMS "${args[@]}")
created=$(releases_for_tag)
IFS=$'\t' read -r draft_id is_draft current_url target <<< "$created"
if [[ "$created" == *$'\n'* || ! "$draft_id" =~ ^[0-9]+$ || "$is_draft" != true ||
    "$current_url" != "$draft_url" || "$target" != "$SOURCE_SHA" ]]; then
    fail "Could not identify the unique draft just created for $tag"
fi
expected_assets=$(sha256sum -- "${payloads[@]}" SHA256SUMS |
    awk '{print "sha256:" $1 "  uploaded  " $2}' | LC_ALL=C sort)
uploaded_assets=$(gh api --paginate "repos/$GH_REPO/releases/$draft_id/assets" \
    --jq '.[] | [(.digest // ""), .state, .name] | join("  ")' | LC_ALL=C sort) ||
    fail "Could not read the uploaded assets for draft $draft_id"
[[ "$uploaded_assets" == "$expected_assets" ]] ||
    fail "Uploaded assets for draft $draft_id do not match the tested artifact"

before_publish=$(remote_tag_commit)
check_tag "$before_publish"
if [[ -n "$observed" && -z "$before_publish" ]]; then
    fail "Remote tag $tag disappeared before publication"
fi
release=$(gh api --method PATCH "repos/$GH_REPO/releases/$draft_id" -F draft=false \
    --jq '[.id, .draft, .tag_name, .html_url] | @tsv')
IFS=$'\t' read -r release_id is_draft released_tag release_url <<< "$release"
[[ "$release_id" == "$draft_id" && "$is_draft" == false && "$released_tag" == "$tag" ]] ||
    fail "Could not verify that GitHub published release $draft_id for $tag"
published=$(remote_tag_commit)
[[ "$published" == "$SOURCE_SHA" ]] ||
    fail "Published tag $tag could not be verified against $SOURCE_SHA"
printf '%s\n' "$release_url"
