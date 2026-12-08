#!/bin/bash
# Install only in disposable containers, never on the runner/host.
set -euo pipefail
engine=${CONTAINER_ENGINE:-docker}
source_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
assets=$(realpath "${1:?release directory required}")
for image in ubuntu:22.04 ubuntu:24.04; do
  "$engine" run --rm -v "$assets:/packages:ro" -v "$source_root:/source:ro" "$image" bash -exc '
    export DEBIAN_FRONTEND=noninteractive
    # Ubuntu container images exclude docs globally; retain our license notices.
    echo "path-include=/usr/share/doc/logilux/*" > /etc/dpkg/dpkg.cfg.d/zz-logilux-docs
    apt-get update -qq
    apt-get install -y --no-install-recommends /packages/*.deb
    logilux --help
    apt-get install -y --no-install-recommends python3-xlib imagemagick tesseract-ocr tesseract-ocr-eng libxtst6 xvfb libgl1-mesa-dri
    python3 -c "import ctypes; ctypes.CDLL(\"libxkbcommon-x11.so.0\")"
    LOGILUX_UI_BINARY=/usr/bin/logilux LOGILUX_UI_OUT=/tmp/logilux-ui-native python3 /source/tests/native_ui.py < /source/tests/release_ui.jsonl
    APPIMAGE_EXTRACT_AND_RUN=1 LOGILUX_UI_BINARY=$(find /packages -maxdepth 1 -name "Logilux-*-x86_64.AppImage" -print -quit) LOGILUX_UI_OUT=/tmp/logilux-ui-appimage python3 /source/tests/native_ui.py < /source/tests/release_ui.jsonl
    test -f /usr/share/doc/logilux/Inter-OFL.txt
    test -f /usr/lib/systemd/user/logilux.service
    dpkg --remove logilux
    test ! -f /usr/bin/logilux
  '
done
"$engine" run --rm -v "$assets:/packages:ro" -v "$source_root:/source:ro" fedora:latest bash -exc '
  dnf install -y /packages/*.rpm
  logilux --help
  dnf install -y python3-xlib ImageMagick tesseract tesseract-langpack-eng libXtst xorg-x11-server-Xvfb mesa-dri-drivers
  LOGILUX_UI_BINARY=/usr/bin/logilux LOGILUX_UI_OUT=/tmp/logilux-ui-native python3 /source/tests/native_ui.py < /source/tests/release_ui.jsonl
  rpm -V logilux
  dnf remove -y logilux
  test ! -f /usr/bin/logilux
'
"$engine" run --rm -v "$assets:/packages:ro" -v "$source_root:/source:ro" archlinux:base bash -exc '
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
  pacman -S --noconfirm --needed python-xlib imagemagick tesseract tesseract-data-eng libxtst xorg-server-xvfb mesa
  LOGILUX_UI_BINARY=/usr/bin/logilux LOGILUX_UI_OUT=/tmp/logilux-ui-native python3 /source/tests/native_ui.py < /source/tests/release_ui.jsonl
  pacman -R --noconfirm logilux-bin
  test ! -f /usr/bin/logilux
'
