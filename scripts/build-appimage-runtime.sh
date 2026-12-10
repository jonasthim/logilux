#!/bin/sh
# Compile only in a disposable container; no host packages or privileged mounts.
set -eu
engine=${CONTAINER_ENGINE:-docker}
source_root=$(CDPATH='' cd -- "$(dirname -- "$0")/../packaging/appimage-runtime" && pwd)
mkdir -p "${1:?output directory required}"
output_root=$(CDPATH='' cd -- "$1" && pwd)
"$engine" build --iidfile "$output_root/builder-image-id" -f "$source_root/Containerfile" "$source_root"
builder_image=$(cat "$output_root/builder-image-id")
set --
case $("$engine" --version) in
  *podman*) set -- --userns=keep-id ;;
esac
"$engine" run --rm --network=none "$@" --user "$(id -u):$(id -g)" \
    -e "LOGILUX_RUNTIME_BUILDER_IMAGE_ID=$builder_image" \
    -v "$source_root:/source:ro" -v "$output_root:/out" \
    "$builder_image" sh /source/build-runtime.sh
