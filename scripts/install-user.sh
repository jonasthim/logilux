#!/bin/sh
set -eu
prefix=${HOME:?HOME must be set}/.local
script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
binary=$script_dir/../target/release/ghub-linux
if [ -x "$script_dir/../bin/ghub-linux" ]; then binary=$script_dir/../bin/ghub-linux; fi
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
    *[![:print:]]*|*'"'*|*'\'*|*'$'*|*'`'*|*'%'*|*'
'*|*'	'*) printf 'Unsupported control or quoting character in prefix.\n' >&2; exit 2 ;;
esac
if [ "$uninstall" = true ]; then
    # Stop an installed optional systemd unit manually before uninstalling.
    rm -f -- "$prefix/bin/ghub-linux" "$prefix/share/applications/ghub-linux.desktop" "$prefix/share/icons/hicolor/scalable/apps/ghub-linux.svg" "$prefix/lib/systemd/user/ghub-linux.service"
    rm -f -- "$prefix/share/doc/ghub-linux/LICENSE" "$prefix/share/doc/ghub-linux/THIRD_PARTY_NOTICES.md" "$prefix/share/doc/ghub-linux/dependency-licenses.txt"
    printf 'Removed application files. Profiles and user data were preserved.\n'
    exit 0
fi
[ -x "$binary" ] || { printf 'Build first with: cargo build --release --all-features\n' >&2; exit 1; }
install -D -m 755 -- "$binary" "$prefix/bin/ghub-linux"
install -D -m 644 -- "$script_dir/../LICENSE" "$prefix/share/doc/ghub-linux/LICENSE"
install -D -m 644 -- "$script_dir/../THIRD_PARTY_NOTICES.md" "$prefix/share/doc/ghub-linux/THIRD_PARTY_NOTICES.md"
install -D -m 644 -- "$script_dir/../packaging/dependency-licenses.txt" "$prefix/share/doc/ghub-linux/dependency-licenses.txt"
install -D -m 644 -- "$script_dir/../packaging/ghub-linux.svg" "$prefix/share/icons/hicolor/scalable/apps/ghub-linux.svg"
install -D -m 644 -- "$script_dir/../packaging/ghub-linux.desktop" "$prefix/share/applications/ghub-linux.desktop"
# Replace the stock Exec entry inside its desktop-entry group.
awk '!/^Exec=/' "$prefix/share/applications/ghub-linux.desktop" > "$prefix/share/applications/ghub-linux.desktop.tmp"
printf 'Exec="%s/bin/ghub-linux" gui\n' "$prefix" >> "$prefix/share/applications/ghub-linux.desktop.tmp"
mv -- "$prefix/share/applications/ghub-linux.desktop.tmp" "$prefix/share/applications/ghub-linux.desktop"
mkdir -p -- "$prefix/lib/systemd/user"
{ printf '[Unit]\nDescription=G HUB Linux user device service\nAfter=graphical-session.target\n\n[Service]\nType=simple\nExecStart="%s/bin/ghub-linux" daemon\nRestart=on-failure\nRestartSec=2\nTimeoutStopSec=5\n\n[Install]\nWantedBy=default.target\n' "$prefix"; } > "$prefix/lib/systemd/user/ghub-linux.service"
printf 'Installed in %s. Launch %s/bin/ghub-linux gui\n' "$prefix" "$prefix"
printf 'No service was enabled and no device permissions were changed.\n'
