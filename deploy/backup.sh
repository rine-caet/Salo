#!/usr/bin/env bash
set -euo pipefail

DB_PATH="${SALO_DB_PATH:-/var/lib/salo/salo.db}"
BACKUP_DIR="${SALO_BACKUP_DIR:-$(dirname "$DB_PATH")/backups}"
RETENTION_DAYS="${SALO_BACKUP_RETENTION_DAYS:-30}"

# Output of the last db_integrity_ok run, for error messages.
DB_INTEGRITY_RESULT=""

# Returns 0 iff the database file "$1" is non-empty and SQLite's integrity check of it
# prints exactly "ok". An empty file would pass the check as an empty database.
# -init /dev/null keeps a ~/.sqliterc from changing the output format.
db_integrity_ok() {
  if [[ ! -s "$1" ]]; then
    DB_INTEGRITY_RESULT="The database file is missing or empty."
    return 1
  fi
  DB_INTEGRITY_RESULT="$(sqlite3 -init /dev/null "$1" 'PRAGMA integrity_check;' 2>/dev/null)" || return 1
  [[ "$DB_INTEGRITY_RESULT" == "ok" ]]
}

if [[ ! -f "$DB_PATH" ]]; then
  echo "Database not found at $DB_PATH" >&2
  exit 1
fi

mkdir -p "$BACKUP_DIR"
STAMP="$(date +%Y%m%d-%H%M%S)"
TMP_DB="$BACKUP_DIR/salo-$STAMP.db"
OUT_GZ="$TMP_DB.gz"
# A failed .backup or gzip must not leave the uncompressed copy behind. After a successful
# gzip, which removes it, this does nothing.
trap 'rm -f -- "$TMP_DB" "$TMP_DB-journal" "$TMP_DB-wal" "$TMP_DB-shm"' EXIT

# Uses SQLite's online .backup API so it is 100% safe while salo-server is running in WAL mode.
sqlite3 "$DB_PATH" ".backup '$TMP_DB'"
if ! db_integrity_ok "$TMP_DB"; then
  rm -f "$TMP_DB" "$TMP_DB-wal" "$TMP_DB-shm"
  echo "Backup copy failed its integrity check; no backup was written." >&2
  first_line="$(grep -v -m1 '^\*\*\* in database ' <<<"$DB_INTEGRITY_RESULT" || true)"
  echo "${first_line:-sqlite3 could not read the copy.}" >&2
  exit 1
fi
gzip -f "$TMP_DB"

find "$BACKUP_DIR" -type f -name 'salo-*.db.gz' -mtime +"$RETENTION_DAYS" -delete
echo "Backup created: $OUT_GZ"
