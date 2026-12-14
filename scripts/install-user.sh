#!/bin/sh
set -eu
prefix=${HOME:?HOME must be set}/.local
script_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
binary=$script_dir/../target/release/logilux
if [ -x "$script_dir/../bin/logilux" ]; then binary=$script_dir/../bin/logilux; fi
appstream=io.github.jonasthim.logilux.appdata.xml
uninstall=false
while [ "$#" -gt 0 ]; do
    case "$1" in
        --prefix) prefix=${2:?--prefix needs a directory}; shift 2 ;;
        --binary) binary=${2:?--binary needs a file}; shift 2 ;;
        --uninstall) uninstall=true; shift ;;
        *) printf 'Unknown option: %s\n' "$1" >&2; exit 2 ;;
    esac
done
case "$prefix" in
    /*) ;;
    *) printf 'Installation prefix must be absolute.\n' >&2; exit 2 ;;
esac
# Keep desktop Exec and systemd quoting exact; normal paths with spaces work.
case "$prefix" in
    *[![:print:]]*|*\"*|*\\*|*\$*|*\`*|*%*|*'
'*|*'	'*) printf 'Unsupported control or quoting character in prefix.\n' >&2; exit 2 ;;
esac
if [ "$uninstall" = true ]; then
    audio_status=0
    sh "$script_dir/install-user-audio.sh" remove "$prefix" || audio_status=$?
    # Stop an installed optional systemd unit manually before uninstalling.
    rm -f -- "$prefix/bin/logilux" "$prefix/bin/logilux-audio" "$prefix/share/applications/logilux.desktop" "$prefix/share/icons/hicolor/scalable/apps/logilux.svg" "$prefix/lib/systemd/user/logilux.service"
    rm -f -- "$prefix/share/doc/logilux/LICENSE" "$prefix/share/doc/logilux/THIRD_PARTY_NOTICES.md" "$prefix/share/doc/logilux/dependency-licenses.txt" "$prefix/share/doc/logilux/Fira-Sans-OFL.txt"
    rm -f -- "$prefix/share/metainfo/$appstream"
    rm -f -- "$prefix/share/doc/logilux/Inter-OFL.txt" "$prefix/share/doc/logilux/JetBrainsMono-OFL.txt"
    printf 'Removed application files. Profiles and user data were preserved.\n'
    exit "$audio_status"
fi
[ -x "$binary" ] || { printf 'Build first with: cargo build --release --all-features\n' >&2; exit 1; }
helper=$(dirname -- "$binary")/logilux-audio
[ -x "$helper" ] || { printf 'Matching logilux-audio is missing. Build/install both binaries together.\n' >&2; exit 1; }
install -D -m 755 -- "$binary" "$prefix/bin/logilux"
install -D -m 755 -- "$helper" "$prefix/bin/logilux-audio"
install -D -m 644 -- "$script_dir/../LICENSE" "$prefix/share/doc/logilux/LICENSE"
install -D -m 644 -- "$script_dir/../THIRD_PARTY_NOTICES.md" "$prefix/share/doc/logilux/THIRD_PARTY_NOTICES.md"
install -D -m 644 -- "$script_dir/../packaging/dependency-licenses.txt" "$prefix/share/doc/logilux/dependency-licenses.txt"
install -D -m 644 -- "$script_dir/../assets/fonts/OFL.txt" "$prefix/share/doc/logilux/Fira-Sans-OFL.txt"
install -D -m 644 -- "$script_dir/../assets/fonts/inter-OFL.txt" "$prefix/share/doc/logilux/Inter-OFL.txt"
install -D -m 644 -- "$script_dir/../assets/fonts/jetbrainsmono-OFL.txt" "$prefix/share/doc/logilux/JetBrainsMono-OFL.txt"
install -D -m 644 -- "$script_dir/../packaging/logilux.svg" "$prefix/share/icons/hicolor/scalable/apps/logilux.svg"
install -D -m 644 -- "$script_dir/../packaging/logilux.desktop" "$prefix/share/applications/logilux.desktop"
install -D -m 644 -- "$script_dir/../packaging/$appstream" "$prefix/share/metainfo/$appstream"
# Replace the stock Exec entry inside its desktop-entry group.
awk '!/^Exec=/' "$prefix/share/applications/logilux.desktop" > "$prefix/share/applications/logilux.desktop.tmp"
printf 'Exec="%s/bin/logilux" gui\n' "$prefix" >> "$prefix/share/applications/logilux.desktop.tmp"
mv -- "$prefix/share/applications/logilux.desktop.tmp" "$prefix/share/applications/logilux.desktop"
mkdir -p -- "$prefix/lib/systemd/user"
{ printf '[Unit]\nDescription=Logilux user device service\nAfter=graphical-session.target\n\n[Service]\nType=simple\nExecStart="%s/bin/logilux" daemon\nRestart=on-failure\nRestartSec=2\nTimeoutStopSec=30\n\n[Install]\nWantedBy=default.target\n' "$prefix"; } > "$prefix/lib/systemd/user/logilux.service"
printf 'Installed in %s. Launch %s/bin/logilux gui\n' "$prefix" "$prefix"
audio_module=$(dirname -- "$binary")/liblogilux_pipewire_dsp.so
if [ ! -f "$audio_module" ]; then
    audio_module=$script_dir/../lib/ladspa/liblogilux_pipewire_dsp.so
fi
audio_status=0
if [ -f "$audio_module" ]; then
    sh "$script_dir/install-user-audio.sh" install "$prefix" "$audio_module" || audio_status=$?
fi
printf 'No service was enabled. Setting up device access (administrator authentication may appear).\n'
if ! "$prefix/bin/logilux" device-access setup; then
    printf '%s\n' 'Application files installed; device setup is incomplete. Open Logilux and choose Set up device access to retry.' >&2
    exit 1
fi
[ "$audio_status" -eq 0 ] || exit "$audio_status"
