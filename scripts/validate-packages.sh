#!/bin/bash
# Install only in disposable containers, never on the runner/host.
set -euo pipefail
assets=$(realpath "${1:?release directory required}")
for image in ubuntu:22.04 ubuntu:24.04; do
  docker run --rm -v "$assets:/packages:ro" "$image" bash -ec '
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq
    apt-get install -y --no-install-recommends /packages/*.deb
    logilux --help
    test -f /usr/share/doc/logilux/Inter-OFL.txt
    test -f /usr/lib/systemd/user/logilux.service
    dpkg --remove logilux
    test ! -f /usr/bin/logilux
  '
done
docker run --rm -v "$assets:/packages:ro" fedora:latest bash -ec '
  dnf install -y /packages/*.rpm
  logilux --help
  rpm -V logilux
  dnf remove -y logilux
  test ! -f /usr/bin/logilux
'
docker run --rm -v "$assets:/packages:ro" archlinux:base bash -ec '
  pacman -Syu --noconfirm --needed base-devel
  useradd -m builder
  mkdir /work
  cp /packages/aur/PKGBUILD /packages/aur/.SRCINFO /packages/logilux-*-linux-x86_64.tar.gz /work/
  chown -R builder:builder /work
  cd /work
  su builder -c "makepkg --printsrcinfo" > actual.SRCINFO
  diff -u .SRCINFO actual.SRCINFO
  su builder -c "makepkg --nodeps --noconfirm"
  pacman -U --noconfirm ./*.pkg.tar.zst
  logilux --help
  pacman -R --noconfirm logilux-bin
  test ! -f /usr/bin/logilux
'
