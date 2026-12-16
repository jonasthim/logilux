FROM docker.io/library/ubuntu:22.04
ENV DEBIAN_FRONTEND=noninteractive
COPY ubuntu-qa-packages.sh /tmp/ubuntu-qa-packages.sh
RUN bash -ec 'source /tmp/ubuntu-qa-packages.sh; \
    refresh_ubuntu_package_index; \
    install_ubuntu_packages \
    build-essential cmake nasm pkg-config libudev-dev libpipewire-0.3-dev libclang-dev ca-certificates python3 dbus \
    pipewire pipewire-bin pipewire-pulse wireplumber pulseaudio-utils; \
    rm -rf /var/lib/apt/lists/*; \
    rm /tmp/ubuntu-qa-packages.sh'
