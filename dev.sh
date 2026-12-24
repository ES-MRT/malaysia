#!/bin/sh
set -eu
[ "$#" -ge 1 ] && [ "$#" -le 2 ] && [ "$1" = demo ] || { echo "Usage: dev.sh demo [wallpaper]" >&2; exit 2; }
[ -n "${DEMO_BUS:-}" ] || DEMO_BUS=1 XDG_DATA_DIRS="$XDG_RUNTIME_DIR/malaysia/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}" exec dbus-run-session -- "$0" "$@"
picture=${2:+$(realpath "$2")}
cd "$(dirname "$0")"
cargo build
bin=$(realpath "${CARGO_TARGET_DIR:-target}")/debug
fushi=$(sed -n 's/^Exec=\([^ ]*\).*/\1/p' "${XDG_DATA_HOME:-$HOME/.local/share}/dbus-1/services/org.malaysia.Fushi.service" /usr/share/dbus-1/services/org.malaysia.Fushi.service 2>/dev/null | head -n 1)
[ -z "$fushi" ] || ln -sf "$fushi" "$bin/fushi"
mkdir -p "$XDG_RUNTIME_DIR/malaysia"
share="$XDG_RUNTIME_DIR/malaysia/share"
mkdir -p "$share/applications" "$share/dbus-1/services"
for service in data/dbus-1/services/*; do sed "s|@bindir@|$bin|" "$service" >"$share/dbus-1/services/${service##*/}"; done
ln -sf "$PWD"/crates/*/*.desktop "$share/applications/"
ln -sfn "$PWD/data/icons" "$share/icons"
mkdir -p "$share/malaysia"
ln -sfn "$PWD/data/tool-providers" "$share/malaysia/tool-providers"
fushi_data=${fushi:+$(realpath -m "$(dirname "$fushi")/../../data")}
[ -f "$fushi_data/org.malaysia.Fushi.desktop" ] || fushi_data=
[ -z "$fushi_data" ] || ln -sf "$fushi_data/org.malaysia.Fushi.desktop" "$share/applications/"
export XDG_DATA_DIRS="${fushi_data:+$fushi_data:}$XDG_DATA_DIRS"
: "${XKB_DEFAULT_LAYOUT:=$(localectl status 2>/dev/null | sed -n 's/.*X11 Layout: \([^(].*\)/\1/p')}"
[ -z "$XKB_DEFAULT_LAYOUT" ] || export XKB_DEFAULT_LAYOUT
export XDG_CONFIG_DIRS="$PWD/data/session:${XDG_CONFIG_DIRS:-/etc/xdg}"
log="$XDG_RUNTIME_DIR/malaysia/demo.log"
"$bin/malaysia-compositor" >"$log" 2>&1 &
compositor=$!
"$bin/malaysia-sound" &
sound=$!
client=
trap 'kill "$compositor" "$sound" $client 2>/dev/null || true; wait "$compositor" 2>/dev/null || true' EXIT
trap exit INT TERM
socket=
while [ -z "$socket" ]; do
    kill -0 "$compositor" 2>/dev/null || { cat "$log" >&2; exit 1; }
    sleep 0.1
    socket=$(sed -n '/listening/s/.*\(wayland-[0-9]*\).*/\1/p' "$log")
done
dbus-update-activation-environment WAYLAND_DISPLAY="$socket" XDG_DATA_DIRS XDG_CONFIG_DIRS PATH="$bin:$PATH"
PATH=$bin:$PATH WAYLAND_DISPLAY=$socket sh -c '
    [ -z "$2" ] || "$1/malaysia-wallpaper" "$2" &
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
