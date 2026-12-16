# Runtime-only current-stack QA; execute the Ubuntu 22.04-built test/app pair.
FROM docker.io/library/ubuntu:26.04@sha256:c098726dd9b9733f3e885f8de0ef375206a311b0a317eadc40d347b1115fb944
ENV DEBIAN_FRONTEND=noninteractive
COPY ubuntu-qa-packages.sh /tmp/ubuntu-qa-packages.sh
RUN bash -ec 'source /tmp/ubuntu-qa-packages.sh; \
    refresh_ubuntu_package_index; \
    install_ubuntu_packages \
    python3 dbus pipewire pipewire-bin pipewire-pulse wireplumber \
    pulseaudio-utils libudev1 libstdc++6; \
    rm -rf /var/lib/apt/lists/*; \
    rm /tmp/ubuntu-qa-packages.sh'
