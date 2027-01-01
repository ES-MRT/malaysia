#!/bin/sh
set -eu
[ "$#" -ge 1 ] && [ "$#" -le 2 ] && [ "$1" = demo ] || { echo "Usage: dev.sh demo [wallpaper]" >&2; exit 2; }
share="$XDG_RUNTIME_DIR/malaysia/share"
demo="$XDG_RUNTIME_DIR/malaysia/demo"
copied() {
    [ ! -d "$1" ] || { rm -rf "$2" && cp -r "$1" "$2"; }
    mkdir -p "$2"
    echo "$2"
}
if [ -z "${DEMO_BUS:-}" ]; then
    mkdir -p "$share/dbus-1/services"
    mkdir -p -m 700 "$demo"
    export MALAYSIA_RUNTIME_DIR="$demo"
    export MALAYSIA_CONFIG_DIR="${MALAYSIA_CONFIG_DIR:-$(copied "${XDG_CONFIG_HOME:-$HOME/.config}/malaysia" "$demo/config")}"
    export MALAYSIA_DATA_DIR="${MALAYSIA_DATA_DIR:-$(copied "${XDG_DATA_HOME:-$HOME/.local/share}/malaysia" "$demo/data")}"
    (cd "$(dirname "$0")" && bin=$(realpath "${CARGO_TARGET_DIR:-target}")/debug && for service in data/dbus-1/services/*; do sed "s|@bindir@|$bin|" "$service" >"$share/dbus-1/services/${service##*/}"; done)
    documents=$(sed -n 's/^Exec=//p' $(IFS=:; printf '%s/dbus-1/services/org.freedesktop.portal.Documents.service ' ${XDG_DATA_DIRS:-/usr/local/share:/usr/share}) 2>/dev/null | head -n 1)
    printf '[D-BUS Service]\nName=org.freedesktop.portal.Documents\nExec=/usr/bin/env XDG_RUNTIME_DIR=%s %s\n' "$demo" "${documents:-false}" >"$share/dbus-1/services/org.freedesktop.portal.Documents.service"
    DEMO_BUS=1 HOST_WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-}" XDG_DATA_DIRS="$share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}" exec env -u WAYLAND_DISPLAY -u DISPLAY dbus-run-session -- "$0" "$@"
fi
picture=${2:+$(realpath "$2")}
cd "$(dirname "$0")"
cargo build
drivers=/run/opengl-driver
if [ -d "$drivers/share/glvnd/egl_vendor.d" ]; then
    export VK_DRIVER_FILES="$drivers/share/vulkan/icd.d"
    export LIBVA_DRIVERS_PATH="$drivers/lib/dri"
    export __EGL_VENDOR_LIBRARY_DIRS="$drivers/share/glvnd/egl_vendor.d"
    export GBM_BACKENDS_PATH="$drivers/lib/gbm"
fi
bin=$(realpath "${CARGO_TARGET_DIR:-target}")/debug
fushi=$(sed -n 's/^Exec=\([^ ]*\).*/\1/p' "${XDG_DATA_HOME:-$HOME/.local/share}/dbus-1/services/org.malaysia.Fushi.service" $(IFS=:; printf '%s/dbus-1/services/org.malaysia.Fushi.service ' ${XDG_DATA_DIRS:-/usr/local/share:/usr/share}) 2>/dev/null | head -n 1)
[ -z "$fushi" ] || ln -sf "$fushi" "$bin/fushi"
mkdir -p "$share/applications"
ln -sf "$PWD"/crates/*/*.desktop "$share/applications/"
ln -sfn "$PWD/data/icons" "$share/icons"
ln -sfn "$PWD/data/pixmaps" "$share/pixmaps"
ln -sfn "$PWD/data/wallpapers" "$share/wallpapers"
mkdir -p "$share/malaysia"
ln -sfn "$PWD/data/tool-providers" "$share/malaysia/tool-providers"
ln -sfn "$PWD/data/characters" "$share/malaysia/characters"
fushi_data=${fushi:+$(realpath -m "$(dirname "$fushi")/../../data")}
[ -f "$fushi_data/org.malaysia.Fushi.desktop" ] || fushi_data=
[ -z "$fushi_data" ] || ln -sf "$fushi_data/org.malaysia.Fushi.desktop" "$share/applications/"
export XDG_DATA_DIRS="${fushi_data:+$fushi_data:}$XDG_DATA_DIRS"
: "${XKB_DEFAULT_LAYOUT:=$(localectl status 2>/dev/null | sed -n 's/.*X11 Layout: \([^(].*\)/\1/p')}"
[ -z "$XKB_DEFAULT_LAYOUT" ] || export XKB_DEFAULT_LAYOUT
export XDG_CONFIG_DIRS="$PWD/data/session:${XDG_CONFIG_DIRS:-/etc/xdg}"
log="$XDG_RUNTIME_DIR/malaysia/demo.log"
demo_bus() { busctl --address="$DBUS_SESSION_BUS_ADDRESS" "$@"; }
demo_peers() { demo_bus --no-legend list | awk '$2 ~ /^[0-9]+$/ { print $2 }' | sort -u; }
${HOST_WAYLAND_DISPLAY:+env "WAYLAND_DISPLAY=$HOST_WAYLAND_DISPLAY"} "$bin/malaysia-compositor" >"$log" 2>&1 &
compositor=$!
"$bin/malaysia-sound" &
sound=$!
client=
trap 'kill "$compositor" "$sound" $client $(demo_peers) 2>/dev/null || true; wait "$compositor" 2>/dev/null || true' EXIT
trap exit INT TERM
socket=
while [ -z "$socket" ]; do
    kill -0 "$compositor" 2>/dev/null || { cat "$log" >&2; exit 1; }
    sleep 0.1
    socket=$(sed -n '/listening/s/.*\(wayland-[0-9]*\).*/\1/p' "$log")
done
display=$(sed -n '/X11 display ready/s/.*\(:[0-9][0-9]*\).*/\1/p' "$log")
[ -z "$display" ] || export DISPLAY="$display"
dbus-update-activation-environment WAYLAND_DISPLAY="$socket" ${display:+DISPLAY} XDG_DATA_DIRS XDG_CONFIG_DIRS PATH="$bin:$PATH"
demo_bus call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus StartServiceByName su org.malaysia.Preferences1 0 >/dev/null
kill "$(demo_bus call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus GetConnectionUnixProcessID s org.malaysia.Preferences1 | cut -d' ' -f2)"
PATH=$bin:$PATH WAYLAND_DISPLAY=$socket sh -c '
    "$1/malaysia-wallpaper" ${2:+"$2"} &
    {
        "$1/malaysia-shell" greetings
        "$1/malaysia-shell" dock &
        "$1/malaysia-shell" haibara &
        "$1/malaysia-shell" media-keys &
        "$1/malaysia-shell" screenshot &
        "$1/malaysia-shell" notifications &
        "$1/malaysia-shell" switcher &
        "$1/malaysia-shell" widgets &
    } &
    foot &
    exec "$1/malaysia-shell" menubar
' sh "$bin" "$picture" &
client=$!
echo "$socket  (more clients: WAYLAND_DISPLAY=$socket <program>)"
echo "log: $log  (close the window or press Ctrl-C to end)"
wait "$compositor"
