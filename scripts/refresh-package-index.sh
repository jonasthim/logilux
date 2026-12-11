#!/bin/bash
# Refresh the signed Ubuntu indexes inside a disposable package-test container.
set -euo pipefail

refresh() {
  apt-get -o APT::Update::Error-Mode=any -o Acquire::http::No-Cache=true update -qq
}

for delay in 5 15; do
  if refresh; then
    exit 0
  else
    status=$?
  fi
  if ((status != 100)); then
    exit "$status"
  fi
  printf 'APT index refresh failed. Retrying in %s seconds.\n' "$delay" >&2
  sleep "$delay"
done
refresh
