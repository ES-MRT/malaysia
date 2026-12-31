set -eu
export PATH=/run/current-system/sw/bin:/usr/bin:/bin
umask 022

user=$1
limits=$2
folder=/var/lib/malaysia/time-limits

case $user in
    '' | *[!0-9]*) exit 64 ;;
esac

if [ -z "$limits" ]; then
    rm -f "$folder/$user.toml"
    exit
fi
mkdir -p "$folder"
printf '%s' "$limits" >"$folder/.$user"
sync "$folder/.$user"
mv "$folder/.$user" "$folder/$user.toml"
