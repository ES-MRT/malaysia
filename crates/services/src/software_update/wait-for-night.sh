set -eu

hour=$(date +%H)
[ "$hour" -ge 2 ] && [ "$hour" -lt 4 ] || exit 1

loginctl list-sessions --no-legend | while read -r session _; do
    case $(loginctl show-session "$session") in
        *Class=user*LockedHint=no* | *LockedHint=no*Class=user*) exit 1 ;;
    esac
done
