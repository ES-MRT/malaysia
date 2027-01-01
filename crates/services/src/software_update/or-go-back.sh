set -eu
trap : TERM

profile=$1
found=$(readlink "$profile")
before=${found#system-}
shift

"$@" && exit
[ "$(readlink "$profile")" = "$found" ] && exit 1

exec >/dev/null 2>&1
nix-env --profile "$profile" --switch-generation "${before%-link}"
"$profile/bin/switch-to-configuration" boot
exit 1
