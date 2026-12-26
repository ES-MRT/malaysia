set -eu
export PATH=/run/current-system/sw/bin
profiles=/nix/var/nix/profiles

chosen=$(readlink "$profiles/system")
chosen=${chosen#system-}
chosen=${chosen%-link}
running=$(readlink -f /run/current-system)
booted=$(readlink -f /run/booted-system)

previous=0
for link in "$profiles"/system-*-link; do
    number=${link#"$profiles/system-"}
    number=${number%-link}
    if [ "$number" -lt "$chosen" ] && [ "$number" -gt "$previous" ]; then
        previous=$number
    fi
done

[ "$#" -gt 0 ]
for number; do
    case $number in
        '' | *[!0-9]*) exit 64 ;;
    esac
    if [ "$number" -eq "$chosen" ] || [ "$number" -eq "$previous" ]; then
        exit 65
    fi
    for system in "$profiles/system-$number-link" "$profiles/system-$number-link"/specialisation/*; do
        [ -e "$system" ] || continue
        system=$(readlink -f "$system")
        if [ "$system" = "$running" ] || [ "$system" = "$booted" ]; then
            exit 65
        fi
    done
done

nix-env --profile "$profiles/system" --delete-generations "$@"
"$profiles/system/bin/switch-to-configuration" boot
nix-collect-garbage
