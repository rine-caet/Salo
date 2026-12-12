#!/usr/bin/env bash
set -euo pipefail

DB_PATH="${SALO_DB_PATH:-/var/lib/salo/salo.db}"
BACKUP_DIR="${SALO_BACKUP_DIR:-$(dirname "$DB_PATH")/backups}"
RETENTION_DAYS="${SALO_BACKUP_RETENTION_DAYS:-30}"

if [[ ! -f "$DB_PATH" ]]; then
  echo "Database not found at $DB_PATH" >&2
  exit 1
fi

mkdir -p "$BACKUP_DIR"
STAMP="$(date +%Y%m%d-%H%M%S)"
TMP_DB="$BACKUP_DIR/salo-$STAMP.db"
OUT_GZ="$TMP_DB.gz"

# Uses SQLite's online .backup API so it is 100% safe while salo-server is running in WAL mode.
sqlite3 "$DB_PATH" ".backup '$TMP_DB'"
gzip -f "$TMP_DB"

find "$BACKUP_DIR" -type f -name 'salo-*.db.gz' -mtime +"$RETENTION_DAYS" -delete
echo "Backup created: $OUT_GZ"
