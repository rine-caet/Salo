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
BACKUP_DIR="${DATA_DIR}/backups"

ensure_salo_owner() {
  local target="$1"
  if id -u salo >/dev/null 2>&1; then
    chown -R salo:salo "$target"
  fi
}

create_safety_backup() {
  local prefix="$1"
  local stamp bak_dir
  stamp="$(date +%Y%m%d-%H%M%S)"
  bak_dir="${BACKUP_DIR}/${prefix}-${stamp}"
  mkdir -p "$bak_dir"
  if [[ -f "$DB_PATH" ]]; then
    cp -a "${DB_PATH}"* "$bak_dir/" 2>/dev/null || true
  fi
  if [[ -f "${DATA_DIR}/.jwt_secret" ]]; then
    cp -a "${DATA_DIR}/.jwt_secret" "$bak_dir/" 2>/dev/null || true
  fi
  ensure_salo_owner "$bak_dir"
  echo "$bak_dir"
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
    mkdir -p "$BACKUP_DIR"
    if [[ -x /usr/local/bin/salo-backup ]]; then
      out="$(SALO_DB_PATH="$DB_PATH" SALO_BACKUP_DIR="$BACKUP_DIR" /usr/local/bin/salo-backup)"
      ensure_salo_owner "$BACKUP_DIR"
      echo "$out"
    else
      if ! command -v sqlite3 >/dev/null 2>&1; then
        echo "sqlite3 CLI is required for online snapshot backups." >&2
        exit 1
      fi
      stamp="$(date +%Y%m%d-%H%M%S)"
      tmp_db="${BACKUP_DIR}/salo-${stamp}.db"
      out_gz="${tmp_db}.gz"
      sqlite3 "$DB_PATH" ".backup '$tmp_db'"
      gzip -f "$tmp_db"
      ensure_salo_owner "$BACKUP_DIR"
      echo "Backup created: ${out_gz}"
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
    if [[ ! -e "$target" ]]; then
      echo "Backup not found: ${target}" >&2
      exit 1
    fi

    was_active=0
    if systemctl is-active --quiet salo.service 2>/dev/null; then
      was_active=1
    fi
    systemctl stop salo.service 2>/dev/null || true

    safety_dir="$(create_safety_backup "pre-restore")"

    if [[ -f "$target" && "$name" == *.db.gz ]]; then
      tmp_restore="${DATA_DIR}/.restore-tmp.db"
      gzip -dc "$target" >"$tmp_restore"
      mv -f "$tmp_restore" "$DB_PATH"
      rm -f "${DB_PATH}-wal" "${DB_PATH}-shm"
    elif [[ -d "$target" ]]; then
      if [[ ! -f "${target}/salo.db" ]]; then
        echo "Backup directory does not contain salo.db: ${target}" >&2
        [[ $was_active -eq 1 ]] && systemctl start salo.service 2>/dev/null || true
        exit 1
      fi
      rm -f "${DB_PATH}-wal" "${DB_PATH}-shm"
      cp -a "${target}/salo.db" "$DB_PATH"
      [[ -f "${target}/salo.db-wal" ]] && cp -a "${target}/salo.db-wal" "${DB_PATH}-wal" || true
      [[ -f "${target}/salo.db-shm" ]] && cp -a "${target}/salo.db-shm" "${DB_PATH}-shm" || true
      [[ -f "${target}/.jwt_secret" ]] && cp -a "${target}/.jwt_secret" "${DATA_DIR}/.jwt_secret" || true
    else
      echo "Unsupported backup format: ${name}" >&2
      [[ $was_active -eq 1 ]] && systemctl start salo.service 2>/dev/null || true
      exit 1
    fi

    ensure_salo_owner "$DATA_DIR"
    chmod 0750 "$DATA_DIR"
    systemctl start salo.service
    echo "Restored ${name} (safety backup at ${safety_dir}) and started salo.service."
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
      bak_dir="$(create_safety_backup "pre-reset")"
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
    echo "Usage: salo-admin {start|stop|restart|enable-boot|disable-boot|tailscale-up|tailscale-down|tailscale-mode <lan|serve|funnel>|backup|list-backups|restore <name>|update <bundle.tar.gz>|factory-reset|logs [lines]}" >&2
    exit 1
    ;;
esac
