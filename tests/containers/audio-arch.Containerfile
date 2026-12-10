# Runtime-only Arch compatibility for the same Ubuntu-built release clients.
FROM docker.io/library/archlinux:base@sha256:0324bd70c1c4b19f8fbaf4e3e288445ca85fda2b511567e8696e6c395e6c6917
RUN pacman -Syu --noconfirm --needed python dbus pipewire pipewire-audio pipewire-pulse wireplumber libpulse procps-ng util-linux
