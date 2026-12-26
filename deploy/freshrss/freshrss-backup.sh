#!/bin/bash
# Archive the FreshRSS data folder, with the container stopped.
set -eu
umask 077

DATA_DIR=${DATA_DIR:-/srv/freshrss/data}
BACKUP_DIR=${BACKUP_DIR:-/srv/freshrss/backups}
SERVICE=${SERVICE:-freshrss.service}
KEEP=14

archive=$BACKUP_DIR/freshrss-data-$(date -u +%Y%m%d-%H%M%S).tar.gz
partial=$archive.partial

mkdir -p "$BACKUP_DIR"
chmod 700 "$BACKUP_DIR"
# A power loss can leave a partial archive.
rm -f "${BACKUP_DIR:?}"/freshrss-data-*.tar.gz.partial

# A service that the owner stopped stays stopped.
# "activating" is a restart that systemd has planned.
case $(systemctl is-active "$SERVICE" || true) in
    active | activating | reloading) was_running=yes ;;
    *) was_running=no ;;
esac

finish() {
    rm -f "${partial:?}"
    if [ "$was_running" = yes ]; then
        systemctl start "$SERVICE"
    fi
}
trap finish EXIT

# A copy of a live SQLite file can be damaged.
systemctl stop "$SERVICE"
tar -czf "$partial" -C "$(dirname "$DATA_DIR")" "$(basename "$DATA_DIR")"
mv "$partial" "$archive"

# The names sort by time.
archives=("$BACKUP_DIR"/freshrss-data-[0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9]-[0-9][0-9][0-9][0-9][0-9][0-9].tar.gz)
for ((i = 0; i < ${#archives[@]} - KEEP; i++)); do
    rm -f "${archives[i]:?}"
done
