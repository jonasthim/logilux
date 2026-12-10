FROM docker.io/library/ubuntu:22.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential cmake nasm pkg-config libudev-dev libpipewire-0.3-dev libclang-dev ca-certificates python3 dbus \
    pipewire pipewire-bin pipewire-pulse wireplumber pulseaudio-utils \
    && rm -rf /var/lib/apt/lists/*
