ARG BASE=24.04
FROM docker.io/library/ubuntu:${BASE}
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
    gnome-shell dbus-x11 dconf-cli libgl1-mesa-dri gir1.2-gtk-4.0 \
    python3-gi python3-xlib xterm xwayland x11-utils \
    && rm -rf /var/lib/apt/lists/*
