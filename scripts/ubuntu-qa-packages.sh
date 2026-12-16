#!/bin/bash
# Sourced by the Ubuntu package checks inside disposable containers.

retry_apt_acquisition() {
  local description=$1 before_retry=$2 delay status
  shift 2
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
    "$before_retry" || return
  done
  "$@"
}

refresh_ubuntu_package_index() {
  retry_apt_acquisition 'APT index refresh' : \
    apt-get -o APT::Update::Error-Mode=any -o Acquire::http::No-Cache=true update -qq
}

install_ubuntu_packages() {
  # A mirror may have replaced a package since the previous index refresh.
  retry_apt_acquisition 'APT package download' refresh_ubuntu_package_index \
    apt-get --download-only install -y --no-install-recommends "$@" || return
  # APT can reuse the cached dependencies and resolve the local .deb normally.
  apt-get install -y --no-install-recommends "$@"
}
