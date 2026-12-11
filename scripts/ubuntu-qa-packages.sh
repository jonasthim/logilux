#!/bin/bash
# Sourced by the Ubuntu package checks inside disposable containers.

retry_apt_acquisition() {
  local description=$1 delay status
  shift
  for delay in 5 15; do
    if "$@"; then
      return 0
    else
      status=$?
    fi
    if ((status != 100)); then
      return "$status"
    fi
    printf '%s failed. Retrying in %s seconds.\n' "$description" "$delay" >&2
    sleep "$delay"
  done
  "$@"
}

refresh_ubuntu_package_index() {
  retry_apt_acquisition 'APT index refresh' \
    apt-get -o APT::Update::Error-Mode=any -o Acquire::http::No-Cache=true update -qq
}

install_ubuntu_packages() {
  retry_apt_acquisition 'APT package download' \
    apt-get --download-only install -y --no-install-recommends "$@" || return
  # APT can reuse the cached dependencies and resolve the local .deb normally.
  apt-get install -y --no-install-recommends "$@"
}
