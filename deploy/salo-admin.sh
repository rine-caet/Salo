#!/usr/bin/env bash
set -euo pipefail

# Hardened privileged admin helper for Salo Server Control (invoked via pkexec).
# Strict subcommand allowlist only — never evaluates arbitrary shell input.

if [[ ${EUID:-$(id -u)} -ne 0 ]]; then
  echo "salo-admin must be run as root (via pkexec or sudo)." >&2
  exit 1
fi

read_env_var() {
  local file="$1"
  local key="$2"
  local fallback="$3"
  if [[ -r "$file" ]]; then
    local val
    val="$(grep -E "^${key}=" "$file" | tail -n1 | cut -d= -f2- | tr -d '"' | tr -d "'" || true)"
    if [[ -n "$val" ]]; then
      printf '%s' "$val"
      return 0
    fi
  fi
  printf '%s' "$fallback"
}

ENV_FILE="/etc/salo/salo.env"
PORT="$(read_env_var "$ENV_FILE" "SALO_PORT" "8080")"
DB_PATH="$(read_env_var "$ENV_FILE" "SALO_DB_PATH" "/var/lib/salo/salo.db")"
DATA_DIR="$(dirname "$DB_PATH")"
# enter_new_dir compares physical paths, so DATA_DIR is resolved once, here. The salo account
# cannot replace DATA_DIR itself on a standard install (root owns /var/lib). Paths below it,
# backups/ included, are built by appending text and never resolved, so a link that salo
# makes there is refused instead of followed.
if DATA_DIR_PHYSICAL="$(cd -P -- "$DATA_DIR" 2>/dev/null && pwd -P)"; then
  DATA_DIR="$DATA_DIR_PHYSICAL"
  DB_PATH="${DATA_DIR}/$(basename -- "$DB_PATH")"
fi
BACKUP_DIR="${DATA_DIR}/backups"

ensure_salo_owner() {
  local target="$1"
  if id -u salo >/dev/null 2>&1; then
    chown -R salo:salo "$target"
  fi
}

# cd into a directory that mktemp -d has just made, and check that it is still that one: the
# physical working directory is the path mktemp printed, owned by root, mode 0700 and empty.
# Where the salo account owns the parent, it could swap the new directory for a symlink to,
# or a rename of, another empty root-only directory (such as /etc/credstore) before the cd;
# pwd -P then names that other directory. After the cd, names relative to the working
# directory cannot be redirected by renaming any path.
enter_new_dir() { # <dir>: a physical path that mktemp -d has just printed
  cd -- "$1" && [[ "$(pwd -P)" == "$1" && "$(stat -c '%u %a' .)" == "${EUID} 700" && -z "$(ls -A)" ]]
}

# Prints where restore makes its staging directory. That is the parent of DATA_DIR when only
# root can change it (root owns it, and nobody else can write to it, or it is sticky like
# /tmp) and it is on the same filesystem, so the final mv stays an atomic rename. On a
# standard install that is /var/lib. Otherwise it is DATA_DIR, which the salo account owns:
# enter_new_dir then checks the one step a rename could redirect.
restore_staging_parent() {
  local parent owner mode dev
  parent="$(dirname -- "$DATA_DIR")"
  if read -r owner mode dev < <(stat -L -c '%u %a %d' -- "$parent" 2>/dev/null) &&
    [[ "$owner" == 0 && "$dev" == "$(stat -L -c '%d' -- "$DATA_DIR")" ]] &&
    (((8#$mode & 8#1000) != 0 || (8#$mode & 8#022) == 0)); then
    printf '%s' "$parent"
  else
    printf '%s' "$DATA_DIR"
  fi
}

# Copies the database files and .jwt_secret into a new backup directory and prints its path.
# mktemp -d gives every call a directory of its own, even two calls in the same second.
# Returns 1, after removing only that directory, if any copy fails or differs from its
# source (for example on a full disk). Callers must check the status: it runs in $(...),
# which also keeps its cd local.
create_safety_backup() {
  local prefix="$1"
  local stamp bak_dir src
  local sources=()
  stamp="$(date +%Y%m%d-%H%M%S)"
  mkdir -p -- "$BACKUP_DIR" || return 1
  bak_dir="$(mktemp -d "${BACKUP_DIR}/${prefix}-${stamp}-XXXXXX")" || return 1
  if ! enter_new_dir "$bak_dir"; then
    rm -rf -- "$bak_dir"
    return 1
  fi
  if [[ -f "$DB_PATH" ]]; then
    sources+=("${DB_PATH}"*)
  fi
  if [[ -f "${DATA_DIR}/.jwt_secret" ]]; then
    sources+=("${DATA_DIR}/.jwt_secret")
  fi
  for src in "${sources[@]}"; do
    [[ -f "$src" ]] || continue
    if ! cp -a -- "$src" ./ || ! cmp -s -- "$src" "./$(basename -- "$src")"; then
      cd / && rm -rf -- "$bak_dir"
      return 1
    fi
  done
  # 0755 is the mode these directories had before mktemp.
  if ! chmod 0755 . || ! ensure_salo_owner .; then
    cd / && rm -rf -- "$bak_dir"
    return 1
  fi
  echo "$bak_dir"
}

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

# The inline snapshot that `backup` makes when salo-backup is not installed: the same steps
# as backup.sh, without its retention. It runs in a shell of its own (see `backup`).
snapshot_backup() { # <db path> <backup dir>
  local stamp first_line
  mkdir -p -- "$2"
  stamp="$(date +%Y%m%d-%H%M%S)"
  SNAPSHOT_DB="${2}/salo-${stamp}.db"
  # A failed .backup or gzip must not leave the uncompressed copy behind. After a successful
  # gzip, which removes it, this does nothing.
  trap 'rm -f -- "$SNAPSHOT_DB" "${SNAPSHOT_DB}-journal" "${SNAPSHOT_DB}-wal" "${SNAPSHOT_DB}-shm"' EXIT
  sqlite3 "$1" ".backup '$SNAPSHOT_DB'"
  if ! db_integrity_ok "$SNAPSHOT_DB"; then
    echo "Backup copy failed its integrity check; no backup was written." >&2
    first_line="$(grep -v -m1 '^\*\*\* in database ' <<<"$DB_INTEGRITY_RESULT" || true)"
    echo "${first_line:-sqlite3 could not read the copy.}" >&2
    exit 1
  fi
  gzip -f "$SNAPSHOT_DB"
  echo "Backup created: ${SNAPSHOT_DB}.gz"
}

cmd="${1:-}"
shift || true

case "$cmd" in
  start|stop|restart)
    systemctl "$cmd" salo.service
    echo "Service ${cmd} completed."
    ;;

  enable-boot)
    systemctl enable salo.service
    echo "Auto-start on boot enabled."
    ;;

  disable-boot)
    systemctl disable salo.service
    echo "Auto-start on boot disabled."
    ;;

  tailscale-up)
    if ! command -v tailscale >/dev/null 2>&1; then
      echo "Tailscale CLI is not installed on this machine." >&2
      exit 1
    fi
    if ! systemctl is-active --quiet tailscaled 2>/dev/null; then
      systemctl start tailscaled
    fi
    tailscale up --timeout=15s 2>&1 || true
    ;;

  tailscale-down)
    if ! command -v tailscale >/dev/null 2>&1; then
      echo "Tailscale CLI is not installed on this machine." >&2
      exit 1
    fi
    tailscale down
    echo "Tailscale disconnected."
    ;;

  tailscale-mode)
    mode="${1:-}"
    if ! command -v tailscale >/dev/null 2>&1; then
      echo "Tailscale CLI is not installed on this machine." >&2
      exit 1
    fi
    case "$mode" in
      lan)
        tailscale serve reset 2>/dev/null || true
        echo "Tailscale Serve/Funnel cleared (LAN / localhost only)."
        ;;
      serve)
        tailscale serve reset 2>/dev/null || true
        tailscale serve --bg "$PORT" 2>&1
        ;;
      funnel)
        tailscale serve reset 2>/dev/null || true
        tailscale funnel --bg "$PORT" 2>&1
        ;;
      *)
        echo "Invalid tailscale mode: '$mode'. Expected lan, serve, or funnel." >&2
        exit 1
        ;;
    esac
    ;;

  backup)
    if [[ ! -f "$DB_PATH" ]]; then
      echo "Database not found at $DB_PATH" >&2
      exit 1
    fi
    # The salo account owns backups/ and can plant a link at the name a backup is about to
    # write, or swap salo.db for a link to another database. So on a dedicated install the
    # backup runs as salo, as the timer does: it writes only where salo can write and reads
    # only what salo can read, and its files already belong to salo.
    as_salo=()
    if id -u salo >/dev/null 2>&1; then
      as_salo=(runuser -u salo --)
    fi
    if [[ -x /usr/local/bin/salo-backup ]]; then
      "${as_salo[@]}" env SALO_DB_PATH="$DB_PATH" SALO_BACKUP_DIR="$BACKUP_DIR" /usr/local/bin/salo-backup
    else
      if ! command -v sqlite3 >/dev/null 2>&1; then
        echo "sqlite3 CLI is required for online snapshot backups." >&2
        exit 1
      fi
      "${as_salo[@]}" bash -c "set -euo pipefail
$(declare -f db_integrity_ok snapshot_backup)
snapshot_backup \"\$@\"" _ "$DB_PATH" "$BACKUP_DIR"
    fi
    ;;

  list-backups)
    if [[ ! -d "$BACKUP_DIR" ]]; then
      exit 0
    fi
    while IFS= read -r entry; do
      [[ -n "$entry" ]] || continue
      name="$(basename "$entry")"
      if [[ -f "$entry" && "$name" == salo-*.db.gz ]]; then
        size="$(stat -c '%s' "$entry" 2>/dev/null || echo 0)"
        mtime="$(stat -c '%Y' "$entry" 2>/dev/null || echo 0)"
        printf '%s\tsnapshot\t%s\t%s\n' "$name" "$size" "$mtime"
      elif [[ -d "$entry" && "$name" == pre-* ]]; then
        size="$(du -sb "$entry" 2>/dev/null | awk '{print $1}' || echo 0)"
        mtime="$(stat -c '%Y' "$entry" 2>/dev/null || echo 0)"
        printf '%s\tdirectory\t%s\t%s\n' "$name" "$size" "$mtime"
      fi
    done < <(find "$BACKUP_DIR" -maxdepth 1 \( -name 'salo-*.db.gz' -o -name 'pre-*' \) 2>/dev/null) | sort -t$'\t' -k4,4nr
    ;;

  restore)
    name="${1:-}"
    if [[ ! "$name" =~ ^[A-Za-z0-9._-]+$ ]] || [[ "$name" == "." || "$name" == ".." ]]; then
      echo "Invalid backup name." >&2
      exit 1
    fi
    target="${BACKUP_DIR}/${name}"
    # The salo account owns backups/, so a link there could point root at any file.
    if [[ -L "$target" ]]; then
      echo "Backup ${name} is a symbolic link; nothing was changed." >&2
      exit 1
    fi
    if [[ ! -e "$target" ]]; then
      echo "Backup not found: ${target}" >&2
      exit 1
    fi
    if ! command -v sqlite3 >/dev/null 2>&1; then
      echo "sqlite3 is required to verify a backup before restoring." >&2
      exit 1
    fi
    if [[ -d "$target" ]]; then
      if [[ ! -f "${target}/salo.db" ]]; then
        echo "Backup directory does not contain salo.db: ${target}" >&2
        exit 1
      fi
    elif [[ ! -f "$target" || "$name" != *.db.gz ]]; then
      echo "Unsupported backup format: ${name}" >&2
      exit 1
    fi

    # Stage and verify the copy before the service or the live database is touched, in a
    # new root-only directory that is the working directory from here on. Every write uses
    # a name relative to it, so the salo account, which owns DATA_DIR and backups/, cannot
    # steer a write by renaming or replacing a path. Backup files are read only with cp -P,
    # which never follows a symlink, and a staged symlink is refused.
    if ! staging="$(mktemp -d "$(restore_staging_parent)/.salo-restore-staging.XXXXXX")"; then
      echo "Could not create a staging directory for ${name}; nothing was changed." >&2
      exit 1
    fi
    trap 'cd / && rm -rf -- "$staging"' EXIT
    restore_refused() { # <reason>; the EXIT trap removes the staging directory
      echo "Backup ${name} $1; nothing was changed." >&2
      exit 1
    }
    enter_new_dir "$staging" || restore_refused "could not be staged in a private directory"
    staged=1
    if [[ -d "$target" ]]; then
      for f in salo.db salo.db-wal .jwt_secret; do
        [[ -e "${target}/${f}" || -L "${target}/${f}" ]] || continue
        cp -P -- "${target}/${f}" "./${f}" || restore_refused "could not be copied"
        [[ ! -L "./${f}" ]] || restore_refused "contains a symbolic link (${f})"
      done
    else
      cp -P -- "$target" ./backup.db.gz || restore_refused "could not be copied"
      [[ ! -L ./backup.db.gz ]] || restore_refused "is a symbolic link"
      gzip -dc ./backup.db.gz >./salo.db || staged=0
      rm -f ./backup.db.gz
    fi
    # The integrity check reads the staged WAL; the checkpoint then folds the WAL's
    # committed rows into salo.db, which is the only database file moved into place.
    checkpoint=""
    tables=""
    if [[ $staged -eq 1 ]] && db_integrity_ok ./salo.db; then
      checkpoint="$(sqlite3 -init /dev/null ./salo.db 'PRAGMA wal_checkpoint(TRUNCATE);' 2>/dev/null)" ||
        checkpoint=""
      tables="$(sqlite3 -init /dev/null ./salo.db "SELECT count(*) FROM sqlite_master WHERE type = 'table';" 2>/dev/null)" ||
        tables=""
    fi
    if [[ "${checkpoint%%|*}" != "0" || ! "$tables" =~ ^[0-9]+$ ]]; then
      restore_refused "failed its integrity check"
    fi
    # A valid but table-less database would replace the live data with nothing.
    if [[ "$tables" -eq 0 ]]; then
      restore_refused "contains no tables"
    fi

    # Every step from here is checked. Until the live database is replaced, a failure
    # restarts the service if it was running and leaves the live files as they were.
    # The restart comes first, so nothing can skip it; the EXIT trap removes staging.
    was_active=0
    restore_aborted() { # <reason>
      if [[ $was_active -eq 1 ]]; then
        systemctl start salo.service || echo "Could not restart salo.service." >&2
      fi
      echo "Restore of ${name} failed: $1; nothing was changed." >&2
      exit 1
    }
    if systemctl is-active --quiet salo.service 2>/dev/null; then
      was_active=1
    fi
    systemctl stop salo.service || restore_aborted "could not stop salo.service"
    if ! safety_dir="$(create_safety_backup "pre-restore")"; then
      restore_aborted "could not make a complete safety backup (is the disk full?)"
    fi

    # Renames within one filesystem; a failure here is not expected, but is never ignored.
    # -T makes mv replace the name itself, never move into a directory planted there.
    replace_failed() {
      echo "Restore of ${name} failed while replacing the database; salo.service was left stopped." \
        "The previous files are in ${safety_dir}." >&2
      exit 1
    }
    rm -f -- "${DB_PATH}-wal" "${DB_PATH}-shm" || replace_failed
    mv -fT ./salo.db "$DB_PATH" || replace_failed
    if [[ -f ./.jwt_secret ]]; then
      mv -fT ./.jwt_secret "${DATA_DIR}/.jwt_secret" || replace_failed
    fi
    cd /
    rm -rf -- "$staging" || true

    # The live database is the restored one from here on, so a failure names the safety backup.
    restored_but() { # <what went wrong>
      echo "Restored ${name}, but $1. The previous files are in ${safety_dir}." >&2
      exit 1
    }
    ensure_salo_owner "$DATA_DIR" ||
      restored_but "could not give ${DATA_DIR} back to salo, so salo.service was not started"
    chmod 0750 "$DATA_DIR" || restored_but "could not set the mode of ${DATA_DIR}, so salo.service was not started"
    systemctl start salo.service || restored_but "salo.service did not start"
    echo "Restored ${name} (safety backup at ${safety_dir}) and started salo.service."
    ;;

  reset-password)
    username="${1:-}"
    if [[ $# -ne 1 || -z "$username" || "$username" == -* ]]; then
      echo "Usage: salo-admin reset-password <username>" >&2
      exit 1
    fi
    server_bin="/usr/local/bin/salo-server"
    if [[ ! -x "$server_bin" ]]; then
      echo "salo-server is not installed at ${server_bin}." >&2
      exit 1
    fi
    if [[ ! -f "$DB_PATH" ]]; then
      echo "Database not found at $DB_PATH" >&2
      exit 1
    fi
    # As salo, so no root-owned -wal or -shm file is left. A server older than 0.4.0-pre5
    # doesn't know reset-password and would start serving instead: it can never listen on
    # this host name, so it stops with an error. stdout carries only the new password.
    as_salo=()
    if id -u salo >/dev/null 2>&1; then
      as_salo=(runuser -u salo --)
    fi
    "${as_salo[@]}" env SALO_DB_PATH="$DB_PATH" SALO_HOST=reset-password.invalid \
      "$server_bin" reset-password "$username"
    ;;

  db-check)
    server_bin="/usr/local/bin/salo-server"
    if [[ ! -x "$server_bin" ]]; then
      echo "salo-server is not installed at ${server_bin}." >&2
      exit 1
    fi
    # On a dedicated install, read the database as salo so no root-owned -shm file is left.
    if id -u salo >/dev/null 2>&1; then
      runuser -u salo -- "$server_bin" db-check --db "$DB_PATH"
    else
      "$server_bin" db-check --db "$DB_PATH"
    fi
    ;;

  update)
    bundle="${1:-}"
    if [[ -z "$bundle" || ! -f "$bundle" || ! -r "$bundle" ]]; then
      echo "Bundle file not found or unreadable: '${bundle}'" >&2
      exit 1
    fi
    work_dir="$(mktemp -d)"
    trap 'rm -rf "$work_dir"' EXIT
    tar -xzf "$bundle" -C "$work_dir"
    installer=""
    if [[ -f "${work_dir}/salo/install.sh" ]]; then
      installer="${work_dir}/salo/install.sh"
    elif [[ -f "${work_dir}/install.sh" ]]; then
      installer="${work_dir}/install.sh"
    else
      echo "Archive does not contain salo/install.sh or install.sh." >&2
      exit 1
    fi
    NO_COLOR=1 bash "$installer" --update --mode system </dev/null
    ;;

  factory-reset)
    systemctl stop salo.service 2>/dev/null || true
    bak_dir=""
    if [[ -f "$DB_PATH" ]]; then
      if ! bak_dir="$(create_safety_backup "pre-reset")"; then
        systemctl start salo.service || echo "Could not restart salo.service." >&2
        echo "Factory reset failed: could not make a complete safety backup (is the disk full?); nothing was deleted." >&2
        exit 1
      fi
    fi
    rm -f "$DB_PATH" "${DB_PATH}-wal" "${DB_PATH}-shm" "${DATA_DIR}/.jwt_secret"
    ensure_salo_owner "$DATA_DIR"
    chmod 0750 "$DATA_DIR"
    systemctl start salo.service
    if [[ -n "$bak_dir" ]]; then
      echo "Factory reset complete (0 accounts). Backup saved to ${bak_dir}."
    else
      echo "Factory reset complete (0 accounts)."
    fi
    ;;

  logs)
    lines="${1:-250}"
    if [[ ! "$lines" =~ ^[0-9]+$ ]] || (( lines < 1 || lines > 2000 )); then
      lines=250
    fi
    journalctl -u salo.service -n "$lines" --no-pager --output=short-iso
    ;;

  *)
    echo "Usage: salo-admin {start|stop|restart|enable-boot|disable-boot|tailscale-up|tailscale-down|tailscale-mode <lan|serve|funnel>|backup|list-backups|restore <name>|db-check|reset-password <username>|update <bundle.tar.gz>|factory-reset|logs [lines]}" >&2
    exit 1
    ;;
esac
