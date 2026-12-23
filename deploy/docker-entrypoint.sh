#!/bin/sh
# Runs salo-server as whoever owns the data, so that a bind mount such as ../data works
# without a chown by hand, and existing files keep their owner.
set -eu
data="${SALO_DATA_DIR:-/data}"

if [ "$(id -u)" = 0 ]; then
  ref="$data"
  [ -e "$data/salo.db" ] && ref="$data/salo.db"
  uid="$(stat -c %u "$ref")"
  gid="$(stat -c %g "$ref")"
  # Owned by root under rootful Docker: a folder Docker has just made. Give it to salo.
  # (Under rootless Docker, root in the container is the person running it: stay root.)
  if [ "$uid" = 0 ] && [ "$(awk 'NR == 1 { print $2 }' /proc/self/uid_map)" = 0 ]; then
    chown -R salo:salo "$data"
    uid="$(id -u salo)"
    gid="$(id -g salo)"
  fi
  if [ "$uid" != 0 ]; then
    exec setpriv --reuid="$uid" --regid="$gid" --clear-groups -- "$@"
  fi
fi
exec "$@"
