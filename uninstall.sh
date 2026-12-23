#!/usr/bin/env bash
set -Eeuo pipefail

# ==============================================================================
#  Salo Server Uninstaller & Factory Reset Tool
# ==============================================================================

if [[ -t 1 && -z "${NO_COLOR:-}" ]]; then
  BOLD=$'\033[1m'
  DIM=$'\033[2m'
  RESET=$'\033[0m'
  CYAN=$'\033[38;5;39m'
  GREEN=$'\033[38;5;42m'
  AMBER=$'\033[38;5;214m'
  ROSE=$'\033[38;5;204m'
  WHITE=$'\033[97m'
else
  BOLD="" DIM="" RESET="" CYAN="" GREEN="" AMBER="" ROSE="" WHITE=""
fi

ok()   { echo "  ${GREEN}✓${RESET}  $*"; }
warn() { echo "  ${AMBER}!${RESET}  $*"; }
info() { echo "  ${CYAN}ℹ${RESET}  $*"; }
fail() { echo "  ${ROSE}✗${RESET}  $*" >&2; }

prompt_yn() {
  local question="$1"
  local default_yn="$2"
  local hint="[y/N]"
  [[ "$default_yn" == "y" ]] && hint="[Y/n]"
  local reply=""
  read -r -p "  ${CYAN}?${RESET}  ${question} ${DIM}${hint}${RESET}: " reply
  reply="${reply:-$default_yn}"
  [[ "$reply" =~ ^[Yy]$ ]]
}

if [[ "${1:-}" == "-h" || "${1:-}" == "--help" ]]; then
  cat <<EOF
${BOLD}${CYAN}Salo Server Uninstaller & Factory Reset${RESET}

Usage: ./uninstall.sh
Interactive menu to:
  1) Perform a Factory Reset (wipe accounts & database, keep Salo installed)
  2) Uninstall Dedicated System Server (/etc/systemd/system/salo.service)
  3) Uninstall Portable User Install (~/.local/share/salo)
EOF
  exit 0
fi

TARGET_USER="${SUDO_USER:-$USER}"
TARGET_HOME="$(getent passwd "$TARGET_USER" 2>/dev/null | cut -d: -f6 || echo "$HOME")"
USER_DIR="${TARGET_HOME}/.local/share/salo"

HAS_SYSTEM=0
[[ -f /etc/systemd/system/salo.service || -x /usr/local/bin/salo-server ]] && HAS_SYSTEM=1
HAS_LOCAL=0
[[ -d "$USER_DIR" ]] && HAS_LOCAL=1

echo ""
echo "${AMBER}${BOLD}  ╭────────────────────────────────────────────────────────────╮${RESET}"
echo "${AMBER}${BOLD}  │${RESET}   ${WHITE}${BOLD}SALO SERVER MAINTENANCE & UNINSTALL${RESET}                      ${AMBER}${BOLD}│${RESET}"
echo "${AMBER}${BOLD}  ╰────────────────────────────────────────────────────────────╯${RESET}"
echo ""
echo "  ${DIM}Detected Dedicated Install (/var/lib/salo) :${RESET} $([[ $HAS_SYSTEM -eq 1 ]] && echo "${GREEN}Yes${RESET}" || echo "${DIM}No${RESET}")"
echo "  ${DIM}Detected Portable Install (~/.local/share) :${RESET} $([[ $HAS_LOCAL -eq 1 ]] && echo "${GREEN}Yes${RESET}" || echo "${DIM}No${RESET}")"
echo ""
echo "  ${BOLD}1)${RESET} ${WHITE}Factory Reset Only${RESET} ${DIM}(wipe accounts & DB, keep server installed)${RESET}"
echo "  ${BOLD}2)${RESET} ${WHITE}Uninstall Dedicated System Server${RESET} ${DIM}(requires sudo)${RESET}"
echo "  ${BOLD}3)${RESET} ${WHITE}Uninstall Portable User Install${RESET}"
echo "  ${BOLD}4)${RESET} Cancel"
echo ""
read -r -p "  ${CYAN}?${RESET}  Choose an action [1-4]: " ACTION

ensure_root() {
  if [[ ${EUID:-$(id -u)} -ne 0 ]]; then
    exec sudo -E bash "${BASH_SOURCE[0]}" "$@"
  fi
}

# Copies the database, its -wal and .jwt_secret into a new directory under backups/, and
# only then deletes them. Returns 1, having deleted nothing, if the copy isn't complete.
# In system mode the salo account owns the data directory, so a fixed name there could be a
# link that salo planted: mktemp makes an unpredictable one, which is checked from inside
# before anything is copied (as make_safety_backup in install.sh does).
backup_and_wipe_dir() { # <data dir>
  local data_dir bak f
  if [[ ! -d "$1" ]]; then
    info "No data directory at $1; nothing to wipe."
    return 0
  fi
  data_dir="$(cd -P -- "$1" && pwd -P)" || return 1
  if [[ -f "${data_dir}/salo.db" ]]; then
    mkdir -p -- "${data_dir}/backups" || return 1
    bak="$(mktemp -d "${data_dir}/backups/pre-reset-$(date +%Y%m%d-%H%M%S)-XXXXXX")" || return 1
    if ! (
      cd -- "$bak" || exit 1
      [[ "$(pwd -P)" == "$bak" && "$(stat -c '%u %a' .)" == "${EUID} 700" && -z "$(ls -A)" ]] || exit 1
      for f in salo.db salo.db-wal .jwt_secret; do
        if [[ -f "${data_dir}/${f}" ]]; then
          cp -a -- "${data_dir}/${f}" "./${f}" || exit 1
        fi
      done
      chmod 0755 .
    ); then
      rm -rf -- "$bak"
      return 1
    fi
    ok "Safety backup saved to ${bak}"
  fi
  rm -f "${data_dir}/salo.db" "${data_dir}/salo.db-wal" "${data_dir}/salo.db-shm" "${data_dir}/.jwt_secret"
  ok "Database and JWT secret cleared (0 accounts)"
}

# A portable install put `salo` in ~/.local/bin. It stays while a user service still needs it.
remove_portable_cli() { # <home>
  [[ -f "$1/.local/bin/salo" ]] || return 0
  if [[ -f "$1/.config/systemd/user/salo-server.service" ]]; then
    info "Kept $1/.local/bin/salo: the salo-server user service still uses it."
  else
    rm -f -- "$1/.local/bin/salo"
    ok "Removed the salo command ($1/.local/bin/salo)"
  fi
}

NO_BACKUP="Could not make a complete safety backup (is the disk full?); nothing was deleted."

case "$ACTION" in
  1)
    if [[ $HAS_SYSTEM -eq 1 ]]; then
      ensure_root
      if prompt_yn "Factory reset Dedicated Server (/var/lib/salo)?" "n"; then
        systemctl stop salo.service 2>/dev/null || true
        if ! backup_and_wipe_dir "/var/lib/salo"; then
          systemctl start salo.service 2>/dev/null || true
          fail "$NO_BACKUP"
          exit 1
        fi
        chown -R salo:salo /var/lib/salo 2>/dev/null || true
        systemctl start salo.service 2>/dev/null || true
        ok "Dedicated Salo server restarted factory-fresh!"
      fi
    elif [[ $HAS_LOCAL -eq 1 ]]; then
      if prompt_yn "Factory reset Portable Install (${USER_DIR})?" "n"; then
        "${USER_DIR}/bin/salo-stop" 2>/dev/null || true
        if ! backup_and_wipe_dir "${USER_DIR}/data"; then
          "${USER_DIR}/bin/salo-start" 2>/dev/null || true
          fail "$NO_BACKUP"
          exit 1
        fi
        "${USER_DIR}/bin/salo-start" 2>/dev/null || true
        ok "Portable Salo server restarted factory-fresh!"
      fi
    else
      warn "No Salo server installation detected."
    fi
    ;;

  2)
    ensure_root
    systemctl disable --now salo.service 2>/dev/null || true
    systemctl disable --now salo-backup.timer 2>/dev/null || true
    rm -f /etc/systemd/system/salo.service /etc/systemd/system/salo-backup.service /etc/systemd/system/salo-backup.timer
    systemctl daemon-reload 2>/dev/null || true
    rm -f /usr/local/bin/salo-server /usr/local/bin/salo-backup /usr/local/bin/salo-control /usr/local/bin/salo-admin /usr/local/bin/salo
    rm -f /usr/share/polkit-1/actions/org.salo.server.policy /usr/share/applications/salo-control.desktop /usr/share/icons/hicolor/scalable/apps/salo-control.svg
    rm -rf /etc/salo
    ok "Removed systemd units, binaries, desktop GUI assets, and /etc/salo"

    if [[ -d /var/lib/salo ]] && prompt_yn "Also delete all data & backups in /var/lib/salo?" "n"; then
      rm -rf /var/lib/salo
      userdel salo 2>/dev/null || true
      ok "Deleted /var/lib/salo and system user 'salo'"
    else
      info "Preserved /var/lib/salo"
    fi

    if command -v tailscale >/dev/null 2>&1 && prompt_yn "Reset Tailscale Serve / Funnel config?" "n"; then
      tailscale serve reset 2>/dev/null || true
      ok "Tailscale Serve/Funnel rules cleared"
    fi
    ;;

  3)
    if [[ ! -d "$USER_DIR" ]]; then
      warn "No portable install found at ${USER_DIR}."
      exit 0
    fi
    "${USER_DIR}/bin/salo-stop" 2>/dev/null || true
    if prompt_yn "Also delete your database & backups in ${USER_DIR}/data?" "n"; then
      rm -rf "$USER_DIR"
      ok "Removed ${USER_DIR} completely"
    else
      rm -rf "${USER_DIR}/bin" "${USER_DIR}/salo.env" "${USER_DIR}/salo.log" "${USER_DIR}/salo.pid"
      ok "Removed binaries/config; preserved ${USER_DIR}/data"
    fi
    remove_portable_cli "$TARGET_HOME"
    ;;

  *)
    info "Cancelled."
    ;;
esac
echo ""
