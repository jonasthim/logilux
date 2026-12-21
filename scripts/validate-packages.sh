#!/bin/bash
# Install only in disposable containers, never on the runner/host.
set -euo pipefail
engine=${CONTAINER_ENGINE:-docker}
check=${LOGILUX_PACKAGE_QA_TARGET:-all}
case "$check" in
  all|ubuntu:22.04|ubuntu:24.04|ubuntu:26.04|fedora:latest|archlinux:base|appimage-admin) ;;
  *) printf 'Unknown package QA target: %s\n' "$check" >&2; exit 2 ;;
esac
source_root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
assets=$(realpath "${1:?release directory required}")
baseline_mount=()
if [[ $# -gt 1 ]]; then
  baseline=$(realpath -- "$2")
  if [[ ! -f "$baseline/version" && ! -f "$baseline/unavailable" ]]; then
    printf 'Release upgrade baseline result is missing: %s\n' "$baseline" >&2
    exit 1
  fi
  baseline_mount=(-v "$baseline:/release-upgrade-baseline:ro")
fi

extract_appimage_reference() {
  local images=(/packages/Logilux-*-x86_64.AppImage)
  if [[ ${#images[@]} != 1 || ! -x ${images[0]} ]]; then
    printf 'Expected one executable Logilux AppImage in the release directory.\n' >&2
    return 1
  fi
  local reference_dir
  reference_dir=$(mktemp -d)
  chmod 0755 "$reference_dir"
  appimage=${images[0]}
  (cd "$reference_dir" && "$appimage" --appimage-extract >/dev/null)
  appdir_reference="$reference_dir/squashfs-root"
  # The runtime extracts private directories. Let the test user traverse
  # this root-owned copy without changing the extracted files.
  find "$appdir_reference" -type d -exec chmod a+x {} +
  test -x "$appdir_reference/usr/bin/logilux"
}

run_check() {
  local image=$1 delay
  if ! "$engine" image inspect "$image" </dev/null >/dev/null 2>&1; then
    for delay in 2 5; do
      if "$engine" pull "$image" </dev/null; then
        break
      fi
      printf 'Could not pull %s. Retrying in %s seconds.\n' "$image" "$delay" >&2
      sleep "$delay"
    done
    if ! "$engine" image inspect "$image" </dev/null >/dev/null 2>&1; then
      "$engine" pull "$image" </dev/null
    fi
  fi
  {
    declare -f extract_appimage_reference
    cat
  } | "$engine" run --pull=never --rm -i -v "$assets:/packages:ro" -v "$source_root:/source:ro" \
    "${baseline_mount[@]}" "$image" bash -exs
}

for image in ubuntu:22.04 ubuntu:24.04; do
  [[ "$check" == all || "$check" == "$image" ]] || continue
  run_check "$image" <<'LOGILUX_UBUNTU_QA'
    extract_appimage_reference
    export DEBIAN_FRONTEND=noninteractive
    # Ubuntu container images exclude docs globally; retain our license notices.
    echo "path-include=/usr/share/doc/logilux/*" > /etc/dpkg/dpkg.cfg.d/zz-logilux-docs
    source /source/scripts/ubuntu-qa-packages.sh
    refresh_ubuntu_package_index
    install_ubuntu_packages /packages/*.deb
    logilux --help
    logilux --version
    logilux-audio --version
    logilux device-access status
    test -s /usr/share/doc/logilux/appimage-runtime/upstream/LICENSE
    test -s /usr/share/doc/logilux/AppImage-runtime-dependency-licenses.txt
    test -f /usr/lib/udev/rules.d/60-logilux.rules
    test -f /usr/lib/modules-load.d/logilux.conf
    cmp /usr/share/metainfo/io.github.jonasthim.logilux.appdata.xml /source/packaging/io.github.jonasthim.logilux.appdata.xml
    cmp /usr/lib/ladspa/liblogilux_pipewire_dsp.so "$appdir_reference/usr/lib/ladspa/liblogilux_pipewire_dsp.so"
    install_ubuntu_packages python3-xlib imagemagick tesseract-ocr tesseract-ocr-eng libxtst6 xvfb libgl1-mesa-dri
    python3 /source/tests/device_access_policy.py
    useradd -m qa
    runuser -u qa -- python3 -c 'import ctypes, sys; ctypes.CDLL(sys.argv[1]).ladspa_descriptor' /usr/lib/ladspa/liblogilux_pipewire_dsp.so
    python3 -c "import ctypes; ctypes.CDLL(\"libxkbcommon-x11.so.0\")"
    runuser -u qa -- env LOGILUX_UI_BINARY=/usr/bin/logilux LOGILUX_UI_OUT=/tmp/logilux-ui-native python3 /source/tests/native_ui.py < /source/tests/release_ui.jsonl
    runuser -u qa -- env APPIMAGE_EXTRACT_AND_RUN=1 LOGILUX_UI_BINARY="$appimage" LOGILUX_UI_OUT=/tmp/logilux-ui-appimage python3 /source/tests/native_ui.py < /source/tests/release_ui.jsonl
    audio_home=$(runuser -u qa -- mktemp -d)
    runuser -u qa -- env APPIMAGE_EXTRACT_AND_RUN=1 HOME="$audio_home" XDG_CONFIG_HOME="$audio_home/config" "$appimage" audio-setup install | python3 -c 'import json, sys; data = json.load(sys.stdin); assert data["installed"] and data["setup"] == "current"'
    cmp "$audio_home/.local/share/logilux/audio/current/ladspa/liblogilux_pipewire_dsp.so" "$appdir_reference/usr/lib/ladspa/liblogilux_pipewire_dsp.so"
    policy="$audio_home/.local/share/logilux/audio/current/share/wireplumber/scripts/logilux/eq-leases.lua"
    runuser -u qa -- sh -c 'printf "%s\n" "-- stale policy fixture" > "$1"' sh "$policy"
    runuser -u qa -- env APPIMAGE_EXTRACT_AND_RUN=1 HOME="$audio_home" XDG_CONFIG_HOME="$audio_home/config" "$appimage" audio-setup status | python3 -c 'import json, sys; data = json.load(sys.stdin); assert data["installed"] and data["setup"] == "needs_update"'
    runuser -u qa -- env APPIMAGE_EXTRACT_AND_RUN=1 HOME="$audio_home" XDG_CONFIG_HOME="$audio_home/config" "$appimage" audio-setup remove | python3 -c 'import json, sys; data = json.load(sys.stdin); assert not data["installed"] and data["setup"] == "not_installed"'
    test ! -L "$audio_home/config/environment.d/70-logilux-portable-audio.conf"
    runuser -u qa -- env APPIMAGE_EXTRACT_AND_RUN=1 QA_MODE=appimage_audio LOGILUX_UI_BINARY="$appimage" LOGILUX_UI_OUT=/tmp/logilux-ui-appimage-audio python3 /source/tests/native_ui.py < /source/tests/appimage_audio_ui.jsonl
    if { test -x /usr/bin/systemctl || test -x /bin/systemctl; } &&
       { test -x /usr/bin/busctl || test -x /bin/busctl; }; then
      runuser -u qa -- env APPIMAGE_EXTRACT_AND_RUN=1 QA_MODE=appimage_audio LOGILUX_UI_BINARY="$appimage" LOGILUX_UI_OUT=/tmp/logilux-ui-appimage-audio-reload python3 /source/tests/native_ui.py < /source/tests/appimage_audio_reload_ui.jsonl
    fi
    # Existing policy must offer activation repair; reject auth with inert helper.
    printf "#!/bin/sh\n# LOGILUX_INERT_AUTH_CANCELLATION\nexit 126\n" > /usr/bin/pkexec
    chmod 755 /usr/bin/pkexec
    runuser -u qa -- env LOGILUX_DEVICE_POLICY_READY=1 python3 /source/tests/device_access_ui.py > /tmp/device-access-repair-commands.jsonl
    runuser -u qa -- env LOGILUX_UI_BINARY=/usr/bin/logilux LOGILUX_UI_OUT=/tmp/logilux-access-repair python3 /source/tests/native_ui.py < /tmp/device-access-repair-commands.jsonl
    runuser -u qa -- python3 /source/tests/appimage_lifetime.py "$appimage"
    runuser -u qa -- python3 /source/tests/appimage_runtime.py \
      "$appimage" \
      --out /tmp/logilux-runtime-acceptance --fixture-image /source/target/appimage-runtime-fixtures/fixture.AppImage
    test -f /usr/share/doc/logilux/Inter-OFL.txt
    test -f /usr/lib/systemd/user/logilux.service
    dpkg --remove logilux
    test ! -f /usr/bin/logilux
    test ! -f /usr/bin/logilux-audio
    test ! -f /usr/lib/udev/rules.d/60-logilux.rules
    test ! -f /usr/lib/modules-load.d/logilux.conf
    test ! -e /usr/lib/systemd/system/logilux-hidpp.service
    test ! -e /usr/lib/systemd/system/logilux-hidpp.socket
    test ! -L /usr/lib/systemd/system/sockets.target.wants/logilux-hidpp.socket
    test ! -L /usr/libexec/logilux-hidpp-claim
    test ! -e /usr/lib/ladspa/liblogilux_pipewire_dsp.so
    test ! -e /usr/share/metainfo/io.github.jonasthim.logilux.appdata.xml
    # Inert auth cancellation only inside this disposable container, as user qa.
    printf "#!/bin/sh\n# LOGILUX_INERT_AUTH_CANCELLATION\nexit 126\n" > /usr/bin/pkexec
    chmod 755 /usr/bin/pkexec
    runuser -u qa -- python3 /source/tests/device_access_ui.py > /tmp/device-access-commands.jsonl
    runuser -u qa -- env APPIMAGE_EXTRACT_AND_RUN=1 LOGILUX_UI_BINARY="$appimage" LOGILUX_UI_OUT=/tmp/logilux-setup-cancel python3 /source/tests/native_ui.py < /tmp/device-access-commands.jsonl
    python3 /source/tests/device_access_portable.py "$appdir_reference/usr/bin/logilux"
LOGILUX_UBUNTU_QA
done
if [[ "$check" == all || "$check" == ubuntu:26.04 ]]; then
  run_check ubuntu:26.04 <<'LOGILUX_UBUNTU_MICROPHONE_QA'
    export DEBIAN_FRONTEND=noninteractive
    source /source/scripts/ubuntu-qa-packages.sh
    refresh_ubuntu_package_index
    install_ubuntu_packages /packages/*.deb dbus pipewire pipewire-bin pipewire-pulse wireplumber pulseaudio-utils python3
    pipewire --version
    wireplumber --version
    useradd -m qa
    audio_qa=$(runuser -u qa -- mktemp -d)
    graph_status=0
    runuser -u qa -- python3 /source/tests/private_audio.py --out "$audio_qa" \
      --installed-wireplumber-eq-leases --expect-wireplumber-restart -- \
      python3 /source/tests/microphone_graph_recovery.py /usr/bin/logilux --expect-dsp-readback || graph_status=$?
    find "$audio_qa" -maxdepth 1 -name tests.log -exec cat {} \;
    if ((graph_status)); then
      find "$audio_qa" -maxdepth 1 \( \
        -name pipewire.log -o -name wireplumber.log -o -name wireplumber-restarted.log \) \
        -exec tail -v -n 40 {} +
      exit "$graph_status"
    fi
    dpkg --remove logilux
    test ! -e /usr/bin/logilux-audio
    test ! -e /usr/lib/ladspa/liblogilux_pipewire_dsp.so
    test ! -e /usr/share/wireplumber/scripts/logilux/eq-leases.lua
LOGILUX_UBUNTU_MICROPHONE_QA
fi
if [[ "$check" == all || "$check" == fedora:latest ]]; then
  run_check fedora:latest <<'LOGILUX_FEDORA_QA'
  extract_appimage_reference
  # The minimal Fedora image excludes %doc by default; exercise our full payload.
  dnf --setopt=tsflags= install -y /packages/*.rpm
  logilux --help
  logilux --version
  logilux-audio --version
  logilux device-access status
  test -s /usr/share/doc/logilux/appimage-runtime/upstream/LICENSE
  test -s /usr/share/doc/logilux/AppImage-runtime-dependency-licenses.txt
  test -f /usr/lib/udev/rules.d/60-logilux.rules
  test -f /usr/lib/modules-load.d/logilux.conf
  cmp /usr/share/metainfo/io.github.jonasthim.logilux.appdata.xml /source/packaging/io.github.jonasthim.logilux.appdata.xml
  cmp /usr/lib64/ladspa/liblogilux_pipewire_dsp.so "$appdir_reference/usr/lib/ladspa/liblogilux_pipewire_dsp.so"
  dnf install -y python3-xlib ImageMagick tesseract tesseract-langpack-eng libXtst xorg-x11-server-Xvfb mesa-dri-drivers
  python3 /source/tests/device_access_policy.py
  useradd -m qa
  runuser -u qa -- python3 -c 'import ctypes, sys; ctypes.CDLL(sys.argv[1]).ladspa_descriptor' /usr/lib64/ladspa/liblogilux_pipewire_dsp.so
  runuser -u qa -- env LOGILUX_UI_BINARY=/usr/bin/logilux LOGILUX_UI_OUT=/tmp/logilux-ui-native python3 /source/tests/native_ui.py < /source/tests/release_ui.jsonl
  rpm -V logilux
  dnf remove -y logilux
  test ! -f /usr/bin/logilux
  test ! -f /usr/bin/logilux-audio
  test ! -f /usr/lib/udev/rules.d/60-logilux.rules
  test ! -f /usr/lib/modules-load.d/logilux.conf
  test ! -e /usr/lib/systemd/system/logilux-hidpp.service
  test ! -e /usr/lib/systemd/system/logilux-hidpp.socket
  test ! -L /usr/lib/systemd/system/sockets.target.wants/logilux-hidpp.socket
  test ! -L /usr/libexec/logilux-hidpp-claim
  test ! -e /usr/lib64/ladspa/liblogilux_pipewire_dsp.so
  test ! -e /usr/share/metainfo/io.github.jonasthim.logilux.appdata.xml
LOGILUX_FEDORA_QA
fi
if [[ "$check" == all || "$check" == archlinux:base ]]; then
  run_check archlinux:base <<'LOGILUX_ARCH_QA'
  extract_appimage_reference
  pacman -Syu --noconfirm --needed base-devel
  useradd -m builder
  mkdir /work
  cp /packages/aur/PKGBUILD /packages/aur/.SRCINFO /packages/aur/logilux.install /packages/logilux-*-linux-x86_64.tar.gz /work/
  chown -R builder:builder /work
  cd /work
  su builder -c "makepkg --printsrcinfo" > actual.SRCINFO
  diff -u .SRCINFO actual.SRCINFO
  su builder -c "makepkg --nodeps --noconfirm"
  # The minimal Arch image excludes docs; include this package's source/notices.
  printf '\n[options]\nNoExtract = !usr/share/doc/logilux/*\n' >> /etc/pacman.conf
  pacman -U --noconfirm ./*.pkg.tar.zst
  logilux --help
  logilux --version
  logilux-audio --version
  logilux device-access status
  test -s /usr/share/doc/logilux/appimage-runtime/upstream/LICENSE
  test -s /usr/share/doc/logilux/AppImage-runtime-dependency-licenses.txt
  test -f /usr/lib/udev/rules.d/60-logilux.rules
  test -f /usr/lib/modules-load.d/logilux.conf
  cmp /usr/share/metainfo/io.github.jonasthim.logilux.appdata.xml /source/packaging/io.github.jonasthim.logilux.appdata.xml
  cmp /usr/lib/ladspa/liblogilux_pipewire_dsp.so "$appdir_reference/usr/lib/ladspa/liblogilux_pipewire_dsp.so"
  cmp /usr/share/wireplumber/wireplumber.conf.d/51-logilux-eq.conf /source/packaging/wireplumber/51-logilux-eq.conf
  cmp /usr/share/wireplumber/scripts/logilux/eq-leases.lua /source/packaging/wireplumber/eq-leases.lua
  pacman -S --noconfirm --needed python-xlib imagemagick tesseract tesseract-data-eng libxtst xorg-server-xvfb mesa \
    pipewire pipewire-pulse pipewire-alsa alsa-utils wireplumber libpulse dbus kwin konsole qt6-tools
  python3 /source/tests/device_access_policy.py
  useradd -m qa
  # The private virtual compositor does not need the package's scheduling file capability.
  install -Dm755 "$(command -v kwin_wayland)" /tmp/logilux-kwin-bin/kwin_wayland
  if ! runuser -u qa -- env PATH="/tmp/logilux-kwin-bin:$PATH" \
      python3 /source/tests/application_profiles_kwin.py --binary /usr/bin/logilux --out /tmp/logilux-kwin-qa; then
    find /tmp/logilux-kwin-qa -maxdepth 1 -name '*.log' -type f -print -exec tail -n 40 {} \;
    exit 1
  fi
  runuser -u qa -- python3 -c 'import ctypes, sys; ctypes.CDLL(sys.argv[1]).ladspa_descriptor' /usr/lib/ladspa/liblogilux_pipewire_dsp.so
  audio_qa=$(mktemp -d)
  chown qa "$audio_qa"
  qa_examples=/source/target/release/examples
  runuser -u qa -- "$qa_examples/verification_graphs" /usr/lib/ladspa/liblogilux_pipewire_dsp.so > "$audio_qa/graphs.jsonl"
  runuser -u qa -- python3 /source/tests/in_place_audio.py "$audio_qa/graphs.jsonl" \
    --write-policy "$audio_qa/rules.json" --eq-leases
  audio_status=0
  runuser -u qa -- env -u LADSPA_PATH python3 /source/tests/private_audio.py --out "$audio_qa/results" \
    --wireplumber-filter-rules "$audio_qa/rules.json" --installed-wireplumber-eq-leases -- python3 /source/tests/in_place_audio.py \
    "$audio_qa/graphs.jsonl" --policy-client "$qa_examples/pipewire_policy_client" \
    --eq-helper /usr/bin/logilux-audio --eq-leases || audio_status=$?
  find "$audio_qa/results" -maxdepth 1 -name tests.log -exec cat {} \;
  test "$audio_status" -eq 0
  for recovery_mode in playing idle suspended; do
    recovery_status=0
    recovery_args=()
    if [[ "$recovery_mode" != playing ]]; then
      recovery_args=("--$recovery_mode")
    fi
    recovery_out="$audio_qa/recovery-$recovery_mode"
    runuser -u qa -- env -u LADSPA_PATH python3 /source/tests/private_audio.py --out "$recovery_out" \
      --installed-wireplumber-eq-leases --expect-wireplumber-restart --single-cpu -- \
      python3 /source/tests/wireplumber_eq_recovery.py /usr/bin/logilux-audio --inspector "$qa_examples/pipewire_policy_client" "${recovery_args[@]}" || recovery_status=$?
    find "$recovery_out" -maxdepth 1 -name tests.log -exec cat {} \;
    if test "$recovery_status" -ne 0; then
      find "$recovery_out" -maxdepth 1 \( -name '*.log' -o -name receipt.json \) ! -name tests.log -type f -print -exec tail -n 100 {} \;
      exit "$recovery_status"
    fi
  done
  microphone_status=0
  runuser -u qa -- env -u LADSPA_PATH python3 /source/tests/private_audio.py --out "$audio_qa/microphone" \
    --installed-wireplumber-eq-leases --expect-wireplumber-restart -- \
    python3 /source/tests/microphone_leases.py /usr/bin/logilux-audio || microphone_status=$?
  find "$audio_qa/microphone" -maxdepth 1 -name tests.log -exec cat {} \;
  test "$microphone_status" -eq 0
  runuser -u qa -- env -u LADSPA_PATH python3 /source/tests/private_audio.py --out "$audio_qa/microphone-aux" \
    --installed-wireplumber-eq-leases -- python3 /source/tests/microphone_leases.py /usr/bin/logilux-audio --aux || microphone_status=$?
  find "$audio_qa/microphone-aux" -maxdepth 1 -name tests.log -exec cat {} \;
  test "$microphone_status" -eq 0
  runuser -u qa -- env -u LADSPA_PATH python3 /source/tests/private_audio.py --out "$audio_qa/policy-activation" \
    -- python3 /source/tests/microphone_policy_late_activation.py /usr/bin/logilux-audio || microphone_status=$?
  find "$audio_qa/policy-activation" -maxdepth 1 -name tests.log -exec cat {} \;
  test "$microphone_status" -eq 0
  for graph_rate in 48000 32000 44100 88200 96000 176400 192000; do
    runuser -u qa -- env -u LADSPA_PATH python3 /source/tests/private_audio.py --out "$audio_qa/microphone-alsa-$graph_rate" \
      --installed-wireplumber-eq-leases -- python3 /source/tests/microphone_leases.py /usr/bin/logilux-audio \
      --aux --alsa --graph-rate "$graph_rate" || microphone_status=$?
    find "$audio_qa/microphone-alsa-$graph_rate" -maxdepth 1 -name tests.log -exec cat {} \;
    test "$microphone_status" -eq 0
  done
  runuser -u qa -- env -u LADSPA_PATH python3 /source/tests/private_audio.py --out "$audio_qa/microphone-graph" \
    --installed-wireplumber-eq-leases --expect-wireplumber-restart -- python3 /source/tests/microphone_graph_recovery.py \
    /usr/bin/logilux --delay-stop-retirement || microphone_status=$?
  find "$audio_qa/microphone-graph" -maxdepth 1 -name tests.log -exec cat {} \;
  test "$microphone_status" -eq 0
  previous=/release-upgrade-baseline
  if [[ -f "$previous/version" ]]; then
    test "$(runuser -u qa -- "$previous/logilux" --version)" = "logilux $(cat "$previous/version")"
    profile_schema=$(sed -n 's/^pub const PROFILE_SCHEMA: u32 = \([0-9][0-9]*\);$/\1/p' /source/src/model.rs)
    [[ "$profile_schema" =~ ^[0-9]+$ ]]
    upgrade_status=0
    runuser -u qa -- env -u LADSPA_PATH python3 /source/tests/private_audio.py --out "$audio_qa/upgrade" \
      --installed-wireplumber-eq-leases -- python3 /source/tests/microphone_release_handoff.py \
      "$previous/logilux" /usr/bin/logilux --expected-profile-schema "$profile_schema" --check-idle-upgrade || upgrade_status=$?
    find "$audio_qa/upgrade" -maxdepth 1 -name tests.log -exec cat {} \;
    test "$upgrade_status" -eq 0
  fi
  runuser -u qa -- env LOGILUX_UI_BINARY=/usr/bin/logilux LOGILUX_UI_OUT=/tmp/logilux-ui-native python3 /source/tests/native_ui.py < /source/tests/release_ui.jsonl
  handoff_dir=$(mktemp -d)
  chown qa "$handoff_dir"
  appimage=$(find /packages -maxdepth 1 -name "Logilux-*-x86_64.AppImage" -print -quit)
  runuser -u qa -- env APPIMAGE_EXTRACT_AND_RUN=1 python3 /source/tests/arch_package_appimage_handoff.py \
    before-remove "$handoff_dir/state" /usr/bin/logilux "$appimage"
  pacman -R --noconfirm logilux-bin
  runuser -u qa -- env APPIMAGE_EXTRACT_AND_RUN=1 python3 /source/tests/arch_package_appimage_handoff.py \
    after-remove "$handoff_dir/state" /usr/bin/logilux "$appimage"
  test ! -f /usr/bin/logilux
  test ! -f /usr/bin/logilux-audio
  test ! -f /usr/lib/udev/rules.d/60-logilux.rules
  test ! -f /usr/lib/modules-load.d/logilux.conf
  test ! -e /usr/lib/systemd/system/logilux-hidpp.service
  test ! -e /usr/lib/systemd/system/logilux-hidpp.socket
  test ! -L /usr/lib/systemd/system/sockets.target.wants/logilux-hidpp.socket
  test ! -L /usr/libexec/logilux-hidpp-claim
  test ! -e /usr/lib/ladspa/liblogilux_pipewire_dsp.so
  test ! -e /usr/share/metainfo/io.github.jonasthim.logilux.appdata.xml
  test ! -e /usr/share/wireplumber/wireplumber.conf.d/51-logilux-eq.conf
  test ! -e /usr/share/wireplumber/scripts/logilux/eq-leases.lua
LOGILUX_ARCH_QA
fi
# Successful administrator path uses an inert authenticator only in this fresh
# container; no setuid fixture is installed on the runner or in release packages.
if [[ "$check" == all || "$check" == appimage-admin ]]; then
  run_check ubuntu:24.04 <<'LOGILUX_ADMIN_QA'
  extract_appimage_reference
  export DEBIAN_FRONTEND=noninteractive
  source /source/scripts/ubuntu-qa-packages.sh
  refresh_ubuntu_package_index
  install_ubuntu_packages python3 util-linux libgcc-s1 libx11-6 libxcursor1 libxi6 libxrandr2 libxcb1 libx11-xcb1 libxkbcommon0 libxkbcommon-x11-0 libwayland-client0 libegl1 libgl1 libudev1
  useradd -m qa
  python3 /source/tests/device_access_appimage_admin.py "$appimage" "$appdir_reference" /source/target/namespace-adminexec
LOGILUX_ADMIN_QA
fi
