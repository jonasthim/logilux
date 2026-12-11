#!/bin/sh
# Register the portable audio component for the next user audio session.
set -eu
mode=$1
prefix=$2
case "$prefix" in
    /*) ;;
    *) printf '%s\n' 'Audio installation prefix must be absolute.' >&2; exit 1 ;;
esac
case "$prefix" in
    *[![:print:]]*|*:*|*\"*|*\\*|*\$*)
        printf '%s\n' 'Audio installation prefix contains an unsupported character.' >&2; exit 1 ;;
esac
config_home=${XDG_CONFIG_HOME:-}
case "$config_home" in
    /*) ;;
    *) config_home=${HOME:?HOME must be set}/.config ;;
esac
audio_root=$prefix/share/logilux/audio
current=$audio_root/current
environment=$config_home/environment.d/70-logilux-portable-audio.conf
env_target=$current/environment.conf

owns_environment() {
    [ -L "$environment" ] && [ "$(readlink -- "$environment")" = "$env_target" ]
}
if [ "$mode" = remove ] && [ ! -e "$audio_root" ] && [ ! -L "$audio_root" ] && ! owns_environment; then
    exit 0
fi
mkdir -p -- "$config_home/environment.d"
# Lock the configuration directory across installs with different prefixes.
exec 9<"$config_home/environment.d"
if ! flock -x -w 8 9; then
    printf '%s\n' 'Audio setup is busy. Wait for the other installation and retry.' >&2
    exit 1
fi
if [ -L "$audio_root" ]; then
    printf '%s\n' 'Audio installation directory is a symbolic link.' >&2
    exit 1
fi
previous=
if [ -L "$current" ]; then
    previous=$(readlink -- "$current")
    case "$previous" in
        generation.*/*) previous= ;;
        generation.????????)
            if [ -L "$audio_root/$previous" ] || [ ! -f "$audio_root/$previous/.logilux-audio" ]; then
                previous=
            fi ;;
        *) previous= ;;
    esac
fi
if { [ -e "$current" ] || [ -L "$current" ]; } && [ -z "$previous" ]; then
    printf '%s\n' 'Audio installation was changed outside Logilux.' >&2
    exit 1
fi
if [ "$mode" = remove ]; then
    if owns_environment; then rm -- "$environment"; fi
    if [ -n "$previous" ]; then
        rm -- "$current"
        rm -rf -- "${audio_root:?}/${previous:?}"
    fi
    rmdir -- "$audio_root" 2>/dev/null || :
    exit 0
fi
[ "$mode" = install ] || exit 2
module=$3
if [ "$#" -eq 4 ]; then
    fragment=$4/wireplumber.conf.d/51-logilux-eq.conf
    policy=$4/scripts/logilux/eq-leases.lua
else
    source=$(CDPATH='' cd -- "$(dirname -- "$0")/../packaging/wireplumber" && pwd)
    fragment=$source/51-logilux-eq.conf
    policy=$source/eq-leases.lua
fi
if { [ -e "$environment" ] || [ -L "$environment" ]; } && ! owns_environment; then
    printf '%s\n' 'A different portable audio installation or configuration already uses this file.' >&2
    exit 1
fi
mkdir -p -- "$audio_root"
stage=$(mktemp -d "$audio_root/generation.XXXXXXXX")
added_environment=false
cleanup() {
    # A signal after the active pointer changes must leave the new setup intact.
    if [ -n "$stage" ] && [ "$(readlink -- "$current" || :)" != "${stage##*/}" ]; then
        if [ "$added_environment" = true ] && owns_environment; then rm -- "$environment"; fi
        rm -rf -- "$stage"
    fi
}
trap cleanup 0
trap 'exit 1' HUP INT TERM
install -D -m 644 -- "$module" "$stage/ladspa/liblogilux_pipewire_dsp.so"
install -D -m 644 -- "$fragment" "$stage/share/wireplumber/wireplumber.conf.d/51-logilux-eq.conf"
install -D -m 644 -- "$policy" "$stage/share/wireplumber/scripts/logilux/eq-leases.lua"
# Append the portable assets so native policy and existing libraries take precedence.
{
    printf '%s\n' "XDG_DATA_DIRS=\"\${XDG_DATA_DIRS:-/usr/local/share:/usr/share}:$current/share\""
    printf '%s\n' "LADSPA_PATH=\"\${LADSPA_PATH:-/usr/lib64/ladspa:/usr/lib/ladspa:/usr/lib/x86_64-linux-gnu:/usr/lib64:/usr/lib}:$current/ladspa\""
} > "$stage/environment.conf"
touch "$stage/.logilux-audio"
if ! owns_environment; then
    ln -s -- "$env_target" "$environment"
    added_environment=true
fi
ln -s -- "${stage##*/}" "$stage/current-link"
mv -Tf -- "$stage/current-link" "$current"
stage=
if [ -n "$previous" ]; then rm -rf -- "${audio_root:?}/${previous:?}"; fi
printf '%s\n' 'Direct audio component installed for the next compatible PipeWire and WirePlumber session.'
