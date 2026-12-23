#!/usr/bin/env bash
set -Eeuo pipefail

# ==============================================================================
#  Salo Server Installer
#  Supports Dedicated System Servers (Pi 5 / Orange Pi 5 / Rock 5C / Linux PC)
#  and Portable User Installs (~/.local/share/salo).
# ==============================================================================

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
ORIG_ARGS=("$@")

MODE=""
FACTORY_RESET=0
UPDATE_MODE=0
LOG_FILE="/tmp/salo-install-$$.log"

# --- Styling & Colors ---------------------------------------------------------
if [[ -t 1 && -z "${NO_COLOR:-}" ]]; then
  BOLD=$'\033[1m'
  DIM=$'\033[2m'
  RESET=$'\033[0m'
  CYAN=$'\033[38;5;39m'
  GREEN=$'\033[38;5;42m'
  AMBER=$'\033[38;5;214m'
  ROSE=$'\033[38;5;204m'
  PURPLE=$'\033[38;5;141m'
  WHITE=$'\033[97m'
else
  BOLD="" DIM="" RESET="" CYAN="" GREEN="" AMBER="" ROSE="" PURPLE="" WHITE=""
fi

cleanup() {
  tput cnorm 2>/dev/null || true
}
trap cleanup EXIT

print_help() {
  cat <<EOF
${BOLD}${CYAN}Salo Server Installer${RESET}
Self-hosted nutrition, habits, tasks, zooming calendar & pixel hero server.

${BOLD}Usage:${RESET}
  ./install.sh [OPTIONS]

${BOLD}Options:${RESET}
  --mode system|local   Preselect install mode:
                          system = /usr/local/bin + systemd service (Raspberry Pi / SBC / server PC)
                          local  = ~/.local/share/salo portable user install (no root needed)
  --update              Update an existing Salo installation in-place (preserves accounts, DB,
                        config & Tailscale rules; saves a pre-update backup first)
  --factory-reset       Wipe any existing target database & JWT secret so the server
                        starts factory-fresh with 0 accounts (saves a timestamped backup first)
  -h, --help            Show this help message and exit

${BOLD}Examples:${RESET}
  ./install.sh                           # Guided interactive install (or update)
  ./install.sh --update                  # Update existing server in-place
  ./install.sh --factory-reset           # Ensure 0 accounts at install time
  ./install.sh --mode system             # Install directly as systemd dedicated server
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --mode)
      if [[ $# -lt 2 ]] || [[ "$2" != "system" && "$2" != "local" ]]; then
        echo "${ROSE}Error:${RESET} --mode must be 'system' or 'local'" >&2
        exit 1
      fi
      MODE="$2"
      shift 2
      ;;
    --update)
      UPDATE_MODE=1
      shift
      ;;
    --factory-reset)
      FACTORY_RESET=1
      shift
      ;;
    -h|--help)
      print_help
      exit 0
      ;;
    *)
      echo "${ROSE}Unknown option:${RESET} $1" >&2
      print_help
      exit 1
      ;;
  esac
done

# --- UI Helpers ---------------------------------------------------------------
info()    { echo "  ${CYAN}ℹ${RESET}  $*"; }
ok()      { echo "  ${GREEN}✓${RESET}  $*"; }
warn()    { echo "  ${AMBER}!${RESET}  $*"; }
fail()    { echo "  ${ROSE}✗${RESET}  $*" >&2; }
step()    { echo ""; echo "${BOLD}${PURPLE}[$1]${RESET} ${BOLD}${WHITE}$2${RESET}"; echo "${DIM}  ────────────────────────────────────────────────────────${RESET}"; }

prompt_default() {
  local question="$1"
  local default_val="$2"
  local reply=""
  read -r -p "  ${CYAN}?${RESET}  ${question} ${DIM}[${default_val}]${RESET}: " reply
  printf '%s' "${reply:-$default_val}"
}

prompt_yn() {
  local question="$1"
  local default_yn="$2" # y or n
  local hint="[y/N]"
  [[ "$default_yn" == "y" ]] && hint="[Y/n]"
  local reply=""
  read -r -p "  ${CYAN}?${RESET}  ${question} ${DIM}${hint}${RESET}: " reply
  reply="${reply:-$default_yn}"
  [[ "$reply" =~ ^[Yy]$ ]]
}

run_with_spinner() {
  local label="$1"
  shift
  local frames=('⠋' '⠙' '⠹' '⠸' '⠼' '⠴' '⠦' '⠧' '⠇' '⠏')
  local i=0

  : >"$LOG_FILE"
  "$@" >>"$LOG_FILE" 2>&1 &
  local pid=$!

  tput civis 2>/dev/null || true
  while kill -0 "$pid" 2>/dev/null; do
    printf "\r  ${CYAN}%s${RESET}  %s..." "${frames[i % 10]}" "$label"
    i=$((i + 1))
    sleep 0.1
  done

  if wait "$pid"; then
    tput cnorm 2>/dev/null || true
    printf "\r  ${GREEN}✓${RESET}  %s   \n" "$label"
    return 0
  else
    tput cnorm 2>/dev/null || true
    printf "\r  ${ROSE}✗${RESET}  %s (failed)   \n" "$label"
    echo "${DIM}--- Last 25 lines of $LOG_FILE ---${RESET}" >&2
    tail -n 25 "$LOG_FILE" >&2 || true
    return 1
  fi
}

binary_matches_arch() {
  local bin="$1"
  local host_arch="$2"
  [[ -f "$bin" ]] || return 1

  local desc=""
  if command -v file >/dev/null 2>&1; then
    desc="$(file -b "$bin" 2>/dev/null || true)"
  elif command -v readelf >/dev/null 2>&1; then
    desc="$(readelf -h "$bin" 2>/dev/null | grep -i 'Machine:' || true)"
  else
    return 0
  fi

  case "$host_arch" in
    x86_64)
      [[ "$desc" == *"x86-64"* || "$desc" == *"x86_64"* || "$desc" == *"X86-64"* ]]
      ;;
    aarch64|arm64)
      [[ "$desc" == *"aarch64"* || "$desc" == *"AArch64"* || "$desc" == *"ARM aarch64"* || "$desc" == *"ARM64"* ]]
      ;;
    *)
      return 1
      ;;
  esac
}

detect_distro() {
  if [[ -r /etc/os-release ]]; then
    # shellcheck disable=SC1091
    . /etc/os-release
    echo "${PRETTY_NAME:-Linux}"
  else
    uname -s
  fi
}

detect_ram() {
  if [[ -r /proc/meminfo ]]; then
    awk '/MemTotal/ { printf "%.1f GB", $2 / 1024 / 1024 }' /proc/meminfo
  else
    echo "unknown"
  fi
}

find_cargo() {
  local candidates=(
    "$(command -v cargo 2>/dev/null || true)"
    "${HOME}/.cargo/bin/cargo"
  )
  if [[ -n "${SUDO_USER:-}" ]]; then
    local sudo_home
    sudo_home="$(getent passwd "$SUDO_USER" 2>/dev/null | cut -d: -f6 || true)"
    [[ -n "$sudo_home" ]] && candidates+=("${sudo_home}/.cargo/bin/cargo")
  fi
  local owner owner_home
  owner="$(stat -c '%U' "$SCRIPT_DIR" 2>/dev/null || true)"
  # Under sudo, the checkout owner's toolchain too: build_as builds as them.
  if [[ ${EUID:-$(id -u)} -eq 0 && -n "$owner" && "$owner" != root && "$owner" != UNKNOWN ]]; then
    owner_home="$(getent passwd "$owner" 2>/dev/null | cut -d: -f6 || true)"
    [[ -n "$owner_home" ]] && candidates+=("${owner_home}/.cargo/bin/cargo")
  fi
  for c in "${candidates[@]}"; do
    if [[ -n "$c" && -x "$c" ]]; then
      echo "$c"
      return 0
    fi
  done
  return 1
}

get_tailscale_dns() {
  tailscale status --self --json 2>/dev/null \
    | sed -n 's/.*"DNSName":[[:space:]]*"\([^"]*\)".*/\1/p' \
    | head -n1 \
    | sed 's/\.$//' || true
}

get_lan_ip() {
  ip -4 route get 1.1.1.1 2>/dev/null \
    | awk '{for(i=1;i<=NF;i++) if($i=="src") {print $(i+1); exit}}' || true
}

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

# Copies the database, its -wal and .jwt_secret from DATA_DIR into a new directory under
# backups/ and prints its path. In system mode the salo account owns DATA_DIR and backups/,
# so a fixed name there could be a link that salo planted in advance. mktemp -d makes a name
# nobody can predict, and the directory is checked from inside before anything is copied:
# its physical path is the one mktemp printed, it belongs to us, its mode is 0700 and it is
# empty. Returns 1, after removing only that directory, if a check or a copy fails.
make_safety_backup() { # <prefix>
  local data_dir db_name stamp bak_dir
  data_dir="$(cd -P -- "$DATA_DIR" && pwd -P)" || return 1
  db_name="$(basename -- "$DB_PATH")"
  stamp="$(date +%Y%m%d-%H%M%S)"
  mkdir -p -- "${data_dir}/backups" || return 1
  bak_dir="$(mktemp -d "${data_dir}/backups/${1}-${stamp}-XXXXXX")" || return 1
  if ! (
    cd -- "$bak_dir" || exit 1
    [[ "$(pwd -P)" == "$bak_dir" && "$(stat -c '%u %a' .)" == "${EUID} 700" && -z "$(ls -A)" ]] || exit 1
    for f in "$db_name" "${db_name}-wal" .jwt_secret; do
      if [[ -f "${data_dir}/${f}" ]]; then
        cp -a -- "${data_dir}/${f}" "./${f}" || exit 1
      fi
    done
    chmod 0755 .
  ); then
    rm -rf -- "$bak_dir"
    return 1
  fi
  printf '%s' "$bak_dir"
}

# Backups and restores need the sqlite3 command: install it, or stop before changing anything.
ensure_sqlite3() {
  command -v sqlite3 >/dev/null 2>&1 && return 0
  warn "The sqlite3 command is missing. Salo's backups and restores need it."
  local cmd=()
  if command -v apt-get >/dev/null 2>&1; then
    cmd=(apt-get install -y sqlite3)
  elif command -v dnf >/dev/null 2>&1; then
    cmd=(dnf install -y sqlite)
  elif command -v pacman >/dev/null 2>&1; then
    cmd=(pacman -S --needed --noconfirm sqlite)
  elif command -v zypper >/dev/null 2>&1; then
    cmd=(zypper --non-interactive install sqlite3)
  elif command -v apk >/dev/null 2>&1; then
    cmd=(apk add sqlite)
  fi
  if [[ ${#cmd[@]} -gt 0 ]]; then
    [[ ${EUID:-$(id -u)} -eq 0 ]] || cmd=(sudo "${cmd[@]}")
    if prompt_yn "Install it now (${cmd[*]})?" "y"; then
      "${cmd[@]}" || true
    fi
  fi
  command -v sqlite3 >/dev/null 2>&1 && return 0
  fail "sqlite3 is still missing. Install it (package 'sqlite3' or 'sqlite') and run the installer again."
  exit 1
}

# Under sudo, a checkout that belongs to a normal user is built as that user, so that
# target/ and web/ don't fill up with root's files. Prints that user, or nothing.
build_owner() {
  local owner
  [[ ${EUID:-$(id -u)} -eq 0 ]] && command -v runuser >/dev/null 2>&1 || return 0
  owner="$(stat -c '%U' "$SCRIPT_DIR" 2>/dev/null || true)"
  [[ -n "$owner" && "$owner" != root && "$owner" != UNKNOWN ]] || return 0
  # A toolchain only root can run has to build as root.
  [[ -z "$CARGO_BIN" ]] || runuser -u "$owner" -- test -x "$CARGO_BIN" || return 0
  printf '%s' "$owner"
}

build_as() { # <command...>
  local owner home dir
  owner="$(build_owner)"
  if [[ -z "$owner" ]]; then
    "$@"
    return
  fi
  home="$(getent passwd "$owner" | cut -d: -f6)"
  # Earlier installs built as root; hand those outputs back to the checkout's owner.
  for dir in target web/node_modules web/dist crates/salo-control/target; do
    if [[ -d "${SCRIPT_DIR}/${dir}" && ! -L "${SCRIPT_DIR}/${dir}" ]]; then
      chown -R -- "${owner}:" "${SCRIPT_DIR}/${dir}" 2>/dev/null || true
    fi
  done
  runuser -u "$owner" -- env HOME="$home" \
    PATH="${home}/.cargo/bin:${home}/.local/share/pnpm:${PATH}" "$@"
}

# A checkout has the web sources, so rebuild: an upgrade must not embed an old web/dist.
# A bundle ships web/dist only.
build_web_ui() {
  local web="${SCRIPT_DIR}/web"
  local quiet=(env CI=true COREPACK_ENABLE_DOWNLOAD_PROMPT=0)
  if [[ -f "${web}/package.json" ]] && build_as sh -c 'command -v node && command -v pnpm' >/dev/null 2>&1; then
    run_with_spinner "Installing web dependencies" build_as "${quiet[@]}" pnpm --dir "$web" install --frozen-lockfile || \
      run_with_spinner "Installing web dependencies" build_as "${quiet[@]}" pnpm --dir "$web" install --no-frozen-lockfile
    run_with_spinner "Building embedded web UI" build_as "${quiet[@]}" pnpm --dir "$web" run build
  elif [[ -f "${web}/package.json" ]] && build_as sh -c 'command -v node && command -v npm' >/dev/null 2>&1; then
    run_with_spinner "Installing web dependencies" build_as "${quiet[@]}" npm --prefix "$web" install
    run_with_spinner "Building embedded web UI" build_as "${quiet[@]}" npm --prefix "$web" run build
  elif [[ -f "${web}/dist/index.html" ]]; then
    if [[ -f "${web}/package.json" ]]; then
      warn "Node.js with pnpm or npm not found: keeping web/dist, which may be older than this source."
    else
      ok "Using prebuilt embedded UI (web/dist)."
    fi
  else
    fail "web/dist/index.html is missing and Node.js with pnpm or npm isn't installed."
    exit 1
  fi
}

prepare_binary() {
  local auto_use_prebuilt="${1:-0}"
  SOURCE_BINARY=""
  if [[ -n "$PREBUILT_BIN" ]]; then
    if [[ "$auto_use_prebuilt" == "1" ]]; then
      ok "Using matching prebuilt ${HOST_ARCH} binary (${PREBUILT_BIN})"
      SOURCE_BINARY="$PREBUILT_BIN"
    elif prompt_yn "Use matching prebuilt ${HOST_ARCH} binary (${PREBUILT_BIN})?" "y"; then
      SOURCE_BINARY="$PREBUILT_BIN"
    fi
  fi

  if [[ -n "$SOURCE_BINARY" ]]; then
    return 0
  fi

  if [[ ! -f "${SCRIPT_DIR}/Cargo.toml" ]]; then
    fail "Cannot build from source: Cargo.toml not found in ${SCRIPT_DIR}."
    exit 1
  fi

  build_web_ui

  if [[ -z "$CARGO_BIN" ]]; then
    warn "Rust toolchain (cargo) not found."
    if prompt_yn "Install Rust via rustup.rs now (~200 MB, needed once to compile)?" "y"; then
      if command -v curl >/dev/null 2>&1; then
        run_with_spinner "Installing Rust toolchain via rustup" build_as bash -c "curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal"
        export PATH="${HOME}/.cargo/bin:${PATH}"
        CARGO_BIN="$(find_cargo || true)"
      else
        fail "curl is required to install rustup automatically."
        exit 1
      fi
    else
      fail "Cannot compile salo-server without cargo."
      exit 1
    fi
  fi

  if [[ -z "$CARGO_BIN" ]]; then
    fail "cargo was still not detected after installation."
    exit 1
  fi

  if ! command -v cc >/dev/null 2>&1 && ! command -v gcc >/dev/null 2>&1; then
    fail "No C compiler (gcc/cc) found. Install build-essential / base-devel first (needed to compile sqlite3)."
    exit 1
  fi

  echo ""
  info "Compiling salo-server (release mode — this can take 2–5 minutes on an SBC)..."
  # Always build (cargo only redoes what changed): a binary left in target/ may be an old version.
  run_with_spinner "Building salo-server (${HOST_ARCH})" build_as "$CARGO_BIN" build --release -p salo-server \
    --manifest-path "${SCRIPT_DIR}/Cargo.toml" --target-dir "${SCRIPT_DIR}/target"
  SOURCE_BINARY="${SCRIPT_DIR}/target/release/salo-server"
}

wait_for_health() {
  local port="$1"
  local mode="$2"
  local install_dir="${3:-}"
  HEALTH_JSON=""
  for _ in $(seq 1 30); do
    if HEALTH_JSON="$(curl -fsS "http://127.0.0.1:${port}/api/v1/health" 2>/dev/null)"; then
      return 0
    fi
    sleep 0.5
  done

  fail "Salo server did not become healthy on http://127.0.0.1:${port}/api/v1/health."
  if [[ "$mode" == "system" ]]; then
    journalctl -u salo.service -n 20 --no-pager >&2 || true
  elif [[ -n "$install_dir" ]]; then
    tail -n 20 "${install_dir}/salo.log" >&2 || true
  fi
  exit 1
}

# The salo-start / salo-stop / salo-status / salo-reset scripts of a portable install,
# written on install and again on update. Uses INSTALL_DIR, DATA_DIR and PORT.
write_portable_helpers() {
  cat >"${INSTALL_DIR}/bin/salo-start" <<EOF
#!/usr/bin/env bash
set -euo pipefail
INSTALL_DIR="${INSTALL_DIR}"
PID_FILE="\${INSTALL_DIR}/salo.pid"
LOG_FILE="\${INSTALL_DIR}/salo.log"
if [[ -f "\$PID_FILE" ]] && kill -0 "\$(cat "\$PID_FILE")" 2>/dev/null; then
  echo "Salo is already running (PID \$(cat "\$PID_FILE"))."
  exit 0
fi
set -a
# shellcheck disable=SC1091
source "\${INSTALL_DIR}/salo.env"
set +a
cd "\${INSTALL_DIR}"
nohup "\${INSTALL_DIR}/bin/salo-server" >"\$LOG_FILE" 2>&1 &
echo \$! >"\$PID_FILE"
echo "Salo started (PID \$!, log: \$LOG_FILE)"
EOF

  cat >"${INSTALL_DIR}/bin/salo-stop" <<EOF
#!/usr/bin/env bash
set -euo pipefail
PID_FILE="${INSTALL_DIR}/salo.pid"
if [[ -f "\$PID_FILE" ]]; then
  pid="\$(cat "\$PID_FILE")"
  kill "\$pid" 2>/dev/null || true
  rm -f "\$PID_FILE"
  echo "Salo stopped."
else
  echo "Salo is not running."
fi
EOF

  cat >"${INSTALL_DIR}/bin/salo-status" <<EOF
#!/usr/bin/env bash
PID_FILE="${INSTALL_DIR}/salo.pid"
if [[ -f "\$PID_FILE" ]] && kill -0 "\$(cat "\$PID_FILE")" 2>/dev/null; then
  echo "Running (PID \$(cat "\$PID_FILE"))"
  curl -fsS "http://127.0.0.1:${PORT}/api/v1/health" 2>/dev/null && echo "" || true
else
  echo "Stopped"
  exit 1
fi
EOF

  cat >"${INSTALL_DIR}/bin/salo-reset" <<EOF
#!/usr/bin/env bash
set -euo pipefail
"${INSTALL_DIR}/bin/salo-stop" || true
# Copy everything first: if any copy fails, nothing is deleted.
BAK=""
abort() {
  [[ -z "\$BAK" ]] || rm -rf -- "\$BAK"
  echo "Could not make a complete safety backup (is the disk full?); nothing was deleted." >&2
  "${INSTALL_DIR}/bin/salo-start" || true
  exit 1
  }
mkdir -p "${DATA_DIR}/backups" || abort
BAK="\$(mktemp -d "${DATA_DIR}/backups/pre-reset-\$(date +%Y%m%d-%H%M%S)-XXXXXX")" || abort
for f in salo.db salo.db-wal .jwt_secret; do
  [[ -f "${DATA_DIR}/\$f" ]] || continue
  cp -a -- "${DATA_DIR}/\$f" "\$BAK/\$f" || abort
done
rm -f "${DATA_DIR}/salo.db" "${DATA_DIR}/salo.db-wal" "${DATA_DIR}/salo.db-shm" "${DATA_DIR}/.jwt_secret"
echo "Factory reset complete (backup saved to \$BAK)."
"${INSTALL_DIR}/bin/salo-start"
EOF

  chmod +x "${INSTALL_DIR}/bin/salo-start" "${INSTALL_DIR}/bin/salo-stop" "${INSTALL_DIR}/bin/salo-status" "${INSTALL_DIR}/bin/salo-reset"
}

GUI_INSTALLED=0
CLI_INSTALLED=0

install_control_gui() {
  [[ "$MODE" == "system" ]] || return 0

  if id -u salo >/dev/null 2>&1 && [[ -n "${TARGET_USER:-}" && "$TARGET_USER" != "root" ]]; then
    usermod -aG salo "$TARGET_USER" 2>/dev/null || true
  fi

  if [[ -f "${SCRIPT_DIR}/deploy/salo-admin.sh" ]]; then
    install -m 0755 "${SCRIPT_DIR}/deploy/salo-admin.sh" /usr/local/bin/salo-admin
    ok "Installed admin helper (/usr/local/bin/salo-admin)"
  fi

  if [[ -f "${SCRIPT_DIR}/deploy/org.salo.server.policy" ]]; then
    mkdir -p /usr/share/polkit-1/actions
    install -m 0644 "${SCRIPT_DIR}/deploy/org.salo.server.policy" /usr/share/polkit-1/actions/org.salo.server.policy
  fi

  if [[ -f "${SCRIPT_DIR}/deploy/salo-control.svg" ]]; then
    mkdir -p /usr/share/icons/hicolor/scalable/apps
    install -m 0644 "${SCRIPT_DIR}/deploy/salo-control.svg" /usr/share/icons/hicolor/scalable/apps/salo-control.svg
  fi

  if [[ -f "${SCRIPT_DIR}/deploy/salo-control.desktop" ]]; then
    mkdir -p /usr/share/applications
    install -m 0644 "${SCRIPT_DIR}/deploy/salo-control.desktop" /usr/share/applications/salo-control.desktop
    update-desktop-database /usr/share/applications 2>/dev/null || true
  fi

  # Only a bundle's ready-made binary: one left in target/ may be an old version.
  local control_bin=""
  if binary_matches_arch "${SCRIPT_DIR}/salo-control" "$HOST_ARCH"; then
    control_bin="${SCRIPT_DIR}/salo-control"
  fi

  if [[ -n "$control_bin" ]]; then
    install -m 0755 "$control_bin" /usr/local/bin/salo-control
    GUI_INSTALLED=1
    ok "Installed Salo Server Control GUI (/usr/local/bin/salo-control)"
  elif [[ -f "${SCRIPT_DIR}/crates/salo-control/Cargo.toml" && -n "$CARGO_BIN" ]]; then
    local should_build=0
    if [[ -t 0 && ( -n "${DISPLAY:-}" || -n "${WAYLAND_DISPLAY:-}" ) ]]; then
      if prompt_yn "Build & install Salo Server Control desktop GUI from source (~1–2 min)?" "y"; then
        should_build=1
      fi
    elif [[ -x /usr/local/bin/salo-control ]]; then
      should_build=1
    fi

    if [[ $should_build -eq 1 ]]; then
      if run_with_spinner "Building salo-control GUI (${HOST_ARCH})" build_as "$CARGO_BIN" build --release \
        --manifest-path "${SCRIPT_DIR}/crates/salo-control/Cargo.toml" \
        --target-dir "${SCRIPT_DIR}/crates/salo-control/target"; then
        if [[ -x "${SCRIPT_DIR}/crates/salo-control/target/release/salo-control" ]]; then
          install -m 0755 "${SCRIPT_DIR}/crates/salo-control/target/release/salo-control" /usr/local/bin/salo-control
          GUI_INSTALLED=1
          ok "Built & installed Salo Server Control GUI (/usr/local/bin/salo-control)"
        fi
      else
        warn "Could not build salo-control GUI (headless/missing display dev libs); server remains unaffected."
      fi
    fi
  fi

  [[ -x /usr/local/bin/salo-control ]] && GUI_INSTALLED=1 || true
}

# The `salo` terminal command (start, stop, status, backups, a menu), for both install modes:
# /usr/local/bin/salo for a dedicated install, ~/.local/bin/salo for a portable one.
install_salo_cli() {
  local dest="/usr/local/bin/salo"
  [[ "$MODE" == "system" ]] || dest="${TARGET_HOME}/.local/bin/salo"

  # A bundle's ready-made binary, else build: one left in target/ may be an old version.
  local cli_bin=""
  if binary_matches_arch "${SCRIPT_DIR}/salo" "$HOST_ARCH"; then
    cli_bin="${SCRIPT_DIR}/salo"
  elif [[ -f "${SCRIPT_DIR}/crates/salo-control/Cargo.toml" && -n "$CARGO_BIN" ]]; then
    if run_with_spinner "Building the salo command (${HOST_ARCH})" build_as "$CARGO_BIN" build --release --bin salo \
      --manifest-path "${SCRIPT_DIR}/crates/salo-control/Cargo.toml" \
      --target-dir "${SCRIPT_DIR}/crates/salo-control/target"; then
      cli_bin="${SCRIPT_DIR}/crates/salo-control/target/release/salo"
    fi
  fi
  if [[ -z "$cli_bin" || ! -x "$cli_bin" ]]; then
    warn "Could not install the salo command; the server is unaffected."
    return 0
  fi

  install -d "$(dirname "$dest")"
  install -m 0755 "$cli_bin" "$dest"
  if [[ "$MODE" != "system" && ${EUID:-$(id -u)} -eq 0 && -n "${TARGET_USER:-}" ]]; then
    chown "${TARGET_USER}:${TARGET_USER}" "$(dirname "$dest")" "$dest" 2>/dev/null || true
  fi
  CLI_INSTALLED=1
  ok "Installed the salo command (${dest})"
  if [[ "$MODE" != "system" && ":${PATH}:" != *":${TARGET_HOME}/.local/bin:"* ]]; then
    warn "${TARGET_HOME}/.local/bin is not on your PATH yet: add it, or run ${dest} directly."
  fi
  return 0
}

# --- Banner & System Detection ------------------------------------------------
clear 2>/dev/null || true
echo ""
echo "${CYAN}${BOLD}  ╭────────────────────────────────────────────────────────────╮${RESET}"
echo "${CYAN}${BOLD}  │${RESET}   ${WHITE}${BOLD}SALO SERVER INSTALLER${RESET}  ${DIM}·  Factory-Fresh Self-Hosting${RESET}     ${CYAN}${BOLD}│${RESET}"
echo "${CYAN}${BOLD}  │${RESET}   ${DIM}Nutrition · Quests · Pixel Hero · 7-Day Reminders${RESET}        ${CYAN}${BOLD}│${RESET}"
echo "${CYAN}${BOLD}  ╰────────────────────────────────────────────────────────────╯${RESET}"
echo ""

HOST_ARCH="$(uname -m)"
OS_NAME="$(detect_distro)"
RAM_SIZE="$(detect_ram)"
HAS_SYSTEMCTL=0; command -v systemctl >/dev/null 2>&1 && HAS_SYSTEMCTL=1
HAS_TAILSCALE=0; command -v tailscale >/dev/null 2>&1 && HAS_TAILSCALE=1
CARGO_BIN="$(find_cargo || true)"

# Only the binary a bundle ships. A source checkout is always rebuilt.
PREBUILT_BIN=""
if binary_matches_arch "${SCRIPT_DIR}/salo-server" "$HOST_ARCH"; then
  PREBUILT_BIN="${SCRIPT_DIR}/salo-server"
fi

TARGET_USER="${SUDO_USER:-$USER}"
TARGET_HOME="$(getent passwd "$TARGET_USER" 2>/dev/null | cut -d: -f6 || echo "$HOME")"
LOCAL_INSTALL_DIR="${TARGET_HOME}/.local/share/salo"

EXISTING_SYSTEM=0
[[ -f /etc/systemd/system/salo.service || -x /usr/local/bin/salo-server ]] && EXISTING_SYSTEM=1
EXISTING_LOCAL=0
[[ -x "${LOCAL_INSTALL_DIR}/bin/salo-server" ]] && EXISTING_LOCAL=1

echo "  ${DIM}Host OS      :${RESET} ${WHITE}${OS_NAME}${RESET}"
echo "  ${DIM}Architecture :${RESET} ${WHITE}${HOST_ARCH}${RESET} (${RAM_SIZE} RAM)"
echo "  ${DIM}Source Dir   :${RESET} ${WHITE}${SCRIPT_DIR}${RESET}"
if [[ -n "$PREBUILT_BIN" ]]; then
  echo "  ${DIM}Binary Ready :${RESET} ${GREEN}Yes${RESET} (${PREBUILT_BIN})"
else
  echo "  ${DIM}Binary Ready :${RESET} ${AMBER}Will build from source${RESET} (${CARGO_BIN:-cargo not installed yet})"
fi
if [[ $EXISTING_SYSTEM -eq 1 || $EXISTING_LOCAL -eq 1 ]]; then
  EXISTING_DESC=""
  [[ $EXISTING_SYSTEM -eq 1 ]] && EXISTING_DESC+="Dedicated (/usr/local/bin) "
  [[ $EXISTING_LOCAL -eq 1 ]] && EXISTING_DESC+="Portable (~/.local/share/salo)"
  echo "  ${DIM}Existing     :${RESET} ${CYAN}${EXISTING_DESC}${RESET}"
fi

# --- Existing Install Action (Update vs Reconfigure) -------------------------
if [[ $UPDATE_MODE -eq 0 && $FACTORY_RESET -eq 0 && -z "$MODE" && ( $EXISTING_SYSTEM -eq 1 || $EXISTING_LOCAL -eq 1 ) ]]; then
  step "1/6" "Existing Salo Installation Detected"
  echo "  ${BOLD}1)${RESET} ${WHITE}Update existing installation${RESET} ${GREEN}[Keeps accounts, database & settings]${RESET}"
  echo "  ${BOLD}2)${RESET} ${WHITE}Reconfigure / Fresh setup${RESET}    ${DIM}(change port/mode or factory reset)${RESET}"
  echo ""
  UPD_CHOICE="$(prompt_default "Select action (1 or 2)" "1")"
  if [[ "$UPD_CHOICE" != "2" ]]; then
    UPDATE_MODE=1
  fi
fi

if [[ $UPDATE_MODE -eq 1 ]]; then
  if [[ -z "$MODE" ]]; then
    if [[ $EXISTING_SYSTEM -eq 1 && $EXISTING_LOCAL -eq 1 ]]; then
      echo ""
      echo "  ${BOLD}1)${RESET} Dedicated System Install (/usr/local/bin/salo-server)"
      echo "  ${BOLD}2)${RESET} Portable User Install (${LOCAL_INSTALL_DIR})"
      WHICH_UPD="$(prompt_default "Which installation to update (1 or 2)" "1")"
      [[ "$WHICH_UPD" == "2" ]] && MODE="local" || MODE="system"
    elif [[ $EXISTING_SYSTEM -eq 1 ]]; then
      MODE="system"
    elif [[ $EXISTING_LOCAL -eq 1 ]]; then
      MODE="local"
    else
      fail "No existing Salo installation found to update. Run ./install.sh without --update for a fresh install."
      exit 1
    fi
  fi

  if [[ "$MODE" == "system" && ${EUID:-$(id -u)} -ne 0 ]]; then
    info "Updating Dedicated Server mode needs sudo privileges."
    exec sudo -E bash "${SCRIPT_DIR}/install.sh" --update --mode system
  fi

  if [[ "$MODE" == "system" ]]; then
    BIN_PATH="/usr/local/bin/salo-server"
    ENV_FILE="/etc/salo/salo.env"
    DATA_DIR="/var/lib/salo"
  else
    INSTALL_DIR="$LOCAL_INSTALL_DIR"
    BIN_PATH="${INSTALL_DIR}/bin/salo-server"
    ENV_FILE="${INSTALL_DIR}/salo.env"
    DATA_DIR="${INSTALL_DIR}/data"
  fi

  PORT="$(read_env_var "$ENV_FILE" "SALO_PORT" "8080")"
  HOST="$(read_env_var "$ENV_FILE" "SALO_HOST" "0.0.0.0")"
  DB_PATH="$(read_env_var "$ENV_FILE" "SALO_DB_PATH" "${DATA_DIR}/salo.db")"
  DATA_DIR="$(dirname "$DB_PATH")"

  ensure_sqlite3

  step "1/3" "Prepare Updated Binary (${MODE})"
  prepare_binary 1

  step "2/3" "Backup Database & Swap Binary"
  if [[ "$MODE" == "system" ]]; then
    systemctl stop salo.service 2>/dev/null || true
  else
    "${INSTALL_DIR}/bin/salo-stop" 2>/dev/null || true
  fi

  if [[ -f "$DB_PATH" ]]; then
    if ! BAK_DIR="$(make_safety_backup pre-update)"; then
      fail "Could not make a complete pre-update backup (is the disk full?); nothing was updated."
      if [[ "$MODE" == "system" ]]; then
        systemctl start salo.service || true
      else
        warn "Start the server again with ${INSTALL_DIR}/bin/salo-start"
      fi
      exit 1
    fi
    ok "Pre-update backup saved to ${BAK_DIR}"
  fi

  install -m 0755 "$SOURCE_BINARY" "$BIN_PATH"
  ok "Updated binary at ${BIN_PATH}"
  [[ "$MODE" == "system" ]] || write_portable_helpers

  if [[ "$MODE" == "system" ]]; then
    chown -R salo:salo "$DATA_DIR" 2>/dev/null || true
    if [[ -f /usr/local/bin/salo-backup && -f "${SCRIPT_DIR}/deploy/backup.sh" ]]; then
      install -m 0755 "${SCRIPT_DIR}/deploy/backup.sh" /usr/local/bin/salo-backup
      ok "Updated /usr/local/bin/salo-backup"
    fi
    install_control_gui
    systemctl daemon-reload
    systemctl start salo.service
  else
    if [[ ${EUID:-$(id -u)} -eq 0 && -n "${SUDO_USER:-}" ]]; then
      chown -R "${TARGET_USER}:${TARGET_USER}" "$INSTALL_DIR"
      su - "$TARGET_USER" -c "${INSTALL_DIR}/bin/salo-start" >/dev/null
    else
      "${INSTALL_DIR}/bin/salo-start" >/dev/null
    fi
  fi
  install_salo_cli

  step "3/3" "Verify Health & Finish"
  wait_for_health "$PORT" "$MODE" "${INSTALL_DIR:-}"
  ok "Server updated and running (existing accounts, data, config & Tailscale preserved)"

  LAN_IP="$(get_lan_ip)"
  TS_DNS=""
  [[ $HAS_TAILSCALE -eq 1 ]] && TS_DNS="$(get_tailscale_dns)"

  echo ""
  echo "${GREEN}${BOLD}  ╭────────────────────────────────────────────────────────────╮${RESET}"
  echo "${GREEN}${BOLD}  │${RESET}   ${WHITE}${BOLD}SALO UPDATED${RESET}                                             ${GREEN}${BOLD}│${RESET}"
  echo "${GREEN}${BOLD}  ╰────────────────────────────────────────────────────────────╯${RESET}"
  echo ""
  echo "  ${BOLD}Access Links:${RESET}"
  echo "    Localhost : ${CYAN}http://127.0.0.1:${PORT}${RESET}"
  [[ "$HOST" == "0.0.0.0" && -n "$LAN_IP" ]] && echo "    Home WiFi : ${CYAN}http://${LAN_IP}:${PORT}${RESET}"
  [[ -n "$TS_DNS" ]] && echo "    Tailscale : ${CYAN}https://${TS_DNS}${RESET}"
  [[ $CLI_INSTALLED -eq 1 ]] && echo "    Manage    : ${CYAN}salo --status${RESET} ${DIM}· salo --control · salo --help${RESET}"
  [[ $GUI_INSTALLED -eq 1 ]] && echo "    Control   : ${CYAN}salo-control${RESET} ${DIM}(or 'Salo Server Control' in app menu)${RESET}"
  echo ""
  rm -f "$LOG_FILE"
  exit 0
fi

# --- Step 1: Choose Install Mode ---------------------------------------------
step "1/6" "Choose Installation Mode"

if [[ -z "$MODE" ]]; then
  echo "  ${BOLD}1)${RESET} ${WHITE}Dedicated Server (systemd service)${RESET} ${GREEN}[Recommended for Pi 5 / SBC / Server PC]${RESET}"
  echo "     ${DIM}Installs to /usr/local/bin/salo-server, fresh DB in /var/lib/salo, auto-starts on boot.${RESET}"
  echo "  ${BOLD}2)${RESET} ${WHITE}Portable User Install (~/.local/share/salo)${RESET}"
  echo "     ${DIM}No root required. Includes salo-start / salo-stop / salo-reset helper commands.${RESET}"
  echo ""
  CHOICE="$(prompt_default "Select install mode (1 or 2)" "1")"
  case "$CHOICE" in
    2) MODE="local" ;;
    *) MODE="system" ;;
  esac
fi

if [[ "$MODE" == "system" ]]; then
  if [[ $HAS_SYSTEMCTL -eq 0 ]]; then
    warn "systemctl not found on this host; falling back to Portable User Install."
    MODE="local"
  elif [[ ${EUID:-$(id -u)} -ne 0 ]]; then
    echo ""
    info "Dedicated Server mode needs sudo privileges to install /usr/local/bin/salo-server and systemd units."
    REEXEC_ARGS=(--mode system)
    [[ $FACTORY_RESET -eq 1 ]] && REEXEC_ARGS+=(--factory-reset)
    exec sudo -E bash "${SCRIPT_DIR}/install.sh" "${REEXEC_ARGS[@]}"
  fi
fi

TARGET_USER="${SUDO_USER:-$USER}"
TARGET_HOME="$(getent passwd "$TARGET_USER" 2>/dev/null | cut -d: -f6 || echo "$HOME")"

if [[ "$MODE" == "system" ]]; then
  BIN_PATH="/usr/local/bin/salo-server"
  ENV_FILE="/etc/salo/salo.env"
  DATA_DIR="/var/lib/salo"
  ok "Selected: Dedicated Server (systemd · /var/lib/salo)"
else
  INSTALL_DIR="${TARGET_HOME}/.local/share/salo"
  BIN_PATH="${INSTALL_DIR}/bin/salo-server"
  ENV_FILE="${INSTALL_DIR}/salo.env"
  DATA_DIR="${INSTALL_DIR}/data"
  ok "Selected: Portable User Install (${INSTALL_DIR})"
fi
ensure_sqlite3

# --- Step 2: Factory-Fresh Database Check ------------------------------------
step "2/6" "Database & Accounts Check"

DB_PATH="${DATA_DIR}/salo.db"
info "This installer never imports accounts from ./data/ — target state is kept isolated."

DO_WIPE=0
if [[ -f "$DB_PATH" ]]; then
  warn "An existing database was found at ${DB_PATH}."
  if [[ $FACTORY_RESET -eq 1 ]]; then
    DO_WIPE=1
  elif prompt_yn "Factory reset it (wipe all existing accounts & logs; backup saved first)?" "n"; then
    DO_WIPE=1
  else
    ok "Keeping existing database at ${DB_PATH}."
  fi
else
  ok "Factory-fresh setup: 0 accounts (you'll create the first Admin account on first visit)."
fi

# --- Step 3: Network, Port & Tailscale Options -------------------------------
step "3/6" "Network, Port & Family Access"

PORT=""
while [[ -z "$PORT" ]]; do
  raw_port="$(prompt_default "Server port" "8080")"
  if [[ "$raw_port" =~ ^[0-9]+$ ]] && (( raw_port >= 1 && raw_port <= 65535 )); then
    PORT="$raw_port"
  else
    warn "Enter a valid port number between 1 and 65535."
  fi
done

echo ""
echo "  ${BOLD}1)${RESET} LAN + Localhost (${WHITE}0.0.0.0${RESET}) ${DIM}— reachable on home Wi-Fi AND Tailscale${RESET}"
echo "  ${BOLD}2)${RESET} Localhost only  (${WHITE}127.0.0.1${RESET}) ${DIM}— strict proxy / Tailscale-only bind${RESET}"
BIND_CHOICE="$(prompt_default "Bind address (1 or 2)" "1")"
if [[ "$BIND_CHOICE" == "2" ]]; then
  HOST="127.0.0.1"
else
  HOST="0.0.0.0"
fi

TAILSCALE_MODE="skip"
if [[ $HAS_TAILSCALE -eq 1 ]]; then
  echo ""
  ok "Tailscale detected on this machine."
  echo "  ${BOLD}1)${RESET} ${WHITE}Tailscale Funnel${RESET} ${GREEN}— Public HTTPS link (family needs NO Tailscale app)${RESET}"
  echo "  ${BOLD}2)${RESET} ${WHITE}Tailscale Serve${RESET}  ${DIM}— Private tailnet HTTPS (family signs into Tailscale)${RESET}"
  echo "  ${BOLD}3)${RESET} ${WHITE}Skip Tailscale${RESET}   ${DIM}— Configure LAN or custom reverse proxy later${RESET}"
  TS_CHOICE="$(prompt_default "Tailscale exposure (1, 2, or 3)" "1")"
  case "$TS_CHOICE" in
    1) TAILSCALE_MODE="funnel" ;;
    2) TAILSCALE_MODE="serve" ;;
    *) TAILSCALE_MODE="skip" ;;
  esac
else
  echo ""
  info "Tailscale is not installed (you can use LAN Wi-Fi now and add Tailscale Funnel anytime later)."
fi

echo ""
USDA_KEY="$(prompt_default "Optional USDA FoodData Central API key (leave blank for built-in DEMO_KEY)" "DEMO_KEY")"

ENABLE_BACKUP_TIMER=0
if [[ "$MODE" == "system" ]]; then
  if prompt_yn "Install nightly 03:15 SQLite backup timer (safe WAL online snapshots)?" "y"; then
    ENABLE_BACKUP_TIMER=1
  fi
fi

# --- Step 4: Prepare salo-server Binary --------------------------------------
step "4/6" "Prepare Salo Binary"
prepare_binary 0

# --- Step 5: Install Files, Config & Service ---------------------------------
step "5/6" "Install Service, Config & Factory-Fresh State"

# Stop running target service/process before swapping binary or resetting DB
if [[ "$MODE" == "system" ]]; then
  systemctl stop salo.service 2>/dev/null || true
else
  if [[ -f "${INSTALL_DIR}/salo.pid" ]]; then
    old_pid="$(cat "${INSTALL_DIR}/salo.pid" 2>/dev/null || true)"
    [[ -n "$old_pid" ]] && kill "$old_pid" 2>/dev/null || true
    rm -f "${INSTALL_DIR}/salo.pid"
  fi
fi

# Create directories & install binary
if [[ "$MODE" == "system" ]]; then
  if ! id -u salo >/dev/null 2>&1; then
    NOLOGIN_BIN="/usr/sbin/nologin"
    [[ -x "$NOLOGIN_BIN" ]] || NOLOGIN_BIN="/sbin/nologin"
    [[ -x "$NOLOGIN_BIN" ]] || NOLOGIN_BIN="/bin/false"
    useradd --system --home-dir "$DATA_DIR" --create-home --shell "$NOLOGIN_BIN" salo
    ok "Created locked system user 'salo'"
  fi

  mkdir -p /etc/salo "$DATA_DIR"
  install -m 0755 "$SOURCE_BINARY" "$BIN_PATH"
  ok "Installed binary to ${BIN_PATH}"
else
  mkdir -p "${INSTALL_DIR}/bin" "$DATA_DIR"
  install -m 0755 "$SOURCE_BINARY" "$BIN_PATH"
  ok "Installed binary to ${BIN_PATH}"
fi

# Perform factory reset if requested
if [[ $DO_WIPE -eq 1 && -f "$DB_PATH" ]]; then
  if ! BAK_DIR="$(make_safety_backup pre-reset)"; then
    fail "Could not make a complete backup before the factory reset (is the disk full?); nothing was deleted."
    exit 1
  fi
  rm -f "${DATA_DIR}/salo.db" "${DATA_DIR}/salo.db-wal" "${DATA_DIR}/salo.db-shm" "${DATA_DIR}/.jwt_secret"
  ok "Factory reset applied (previous files backed up to ${BAK_DIR})"
fi

# Write environment config
cat >"$ENV_FILE" <<EOF
# Managed by Salo installer
SALO_HOST=${HOST}
SALO_PORT=${PORT}
SALO_DB_PATH=${DB_PATH}
SALO_USDA_API_KEY=${USDA_KEY}
SALO_EXTERNAL_LOOKUPS=true
RUST_LOG=info
EOF

if [[ "$MODE" == "system" ]]; then
  chown -R salo:salo "$DATA_DIR"
  chmod 0750 "$DATA_DIR"
  chown root:salo "$ENV_FILE"
  chmod 0640 "$ENV_FILE"

  cat >/etc/systemd/system/salo.service <<EOF
[Unit]
Description=Salo Self-Hosted Nutrition & Quests Server
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User=salo
Group=salo
WorkingDirectory=${DATA_DIR}
EnvironmentFile=-${ENV_FILE}
ExecStart=${BIN_PATH}
Restart=on-failure
RestartSec=3

# Sandboxing & Hardening
NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ProtectHome=true
ReadWritePaths=${DATA_DIR}

[Install]
WantedBy=multi-user.target
EOF
  ok "Installed hardened /etc/systemd/system/salo.service"

  if [[ $ENABLE_BACKUP_TIMER -eq 1 ]]; then
    if [[ -f "${SCRIPT_DIR}/deploy/backup.sh" ]]; then
      install -m 0755 "${SCRIPT_DIR}/deploy/backup.sh" /usr/local/bin/salo-backup
    fi
    cat >/etc/systemd/system/salo-backup.service <<EOF
[Unit]
Description=Salo SQLite Online Snapshot Backup

[Service]
Type=oneshot
User=salo
Group=salo
Environment=SALO_DB_PATH=${DB_PATH}
ExecStart=/usr/local/bin/salo-backup
EOF
    cat >/etc/systemd/system/salo-backup.timer <<EOF
[Unit]
Description=Daily Salo Database Backup at 03:15

[Timer]
OnCalendar=*-*-* 03:15:00
RandomizedDelaySec=120
Persistent=true

[Install]
WantedBy=timers.target
EOF
    ok "Installed daily 03:15 backup timer (salo-backup.timer)"
  fi

  systemctl daemon-reload
  systemctl enable --now salo.service
  [[ $ENABLE_BACKUP_TIMER -eq 1 ]] && systemctl enable --now salo-backup.timer
  install_control_gui
else
  write_portable_helpers

  # Ensure files belong to target user if invoked via sudo
  if [[ ${EUID:-$(id -u)} -eq 0 && -n "${SUDO_USER:-}" ]]; then
    chown -R "${TARGET_USER}:${TARGET_USER}" "$INSTALL_DIR"
    su - "$TARGET_USER" -c "${INSTALL_DIR}/bin/salo-start" >/dev/null
  else
    "${INSTALL_DIR}/bin/salo-start" >/dev/null
  fi
  ok "Started portable salo-server in ${INSTALL_DIR}"
fi
install_salo_cli

# --- Step 6: Tailscale Exposure & Live Verification --------------------------
step "6/6" "Verify Health & Remote Access"

wait_for_health "$PORT" "$MODE" "${INSTALL_DIR:-}"

HAS_USERS_MSG="${AMBER}Existing accounts present${RESET}"
if [[ "$HEALTH_JSON" == *'"has_users":false'* ]]; then
  HAS_USERS_MSG="${GREEN}Factory Fresh (0 accounts — first user becomes Admin)${RESET}"
fi
ok "Health check OK · ${HAS_USERS_MSG}"

TAILSCALE_ACTION_URL=""
if [[ "$TAILSCALE_MODE" == "funnel" ]]; then
  TS_OUT="$(tailscale funnel --bg "$PORT" 2>&1 || true)"
  if echo "$TS_OUT" | grep -qE "https://login\.tailscale\.com/[^[:space:]]+"; then
    TAILSCALE_ACTION_URL="$(echo "$TS_OUT" | grep -oE "https://login\.tailscale\.com/[^[:space:]]+" | head -n1)"
    warn "Tailscale Funnel needs a one-time click in your Tailscale Admin Console:"
    echo "     ${CYAN}${TAILSCALE_ACTION_URL}${RESET}"
  elif echo "$TS_OUT" | grep -qi "Access denied"; then
    warn "Tailscale Serve/Funnel requires root. Run once: ${CYAN}sudo tailscale funnel --bg ${PORT}${RESET}"
  else
    ok "Tailscale Funnel configured on HTTPS -> 127.0.0.1:${PORT}"
  fi
elif [[ "$TAILSCALE_MODE" == "serve" ]]; then
  TS_OUT="$(tailscale serve --bg "$PORT" 2>&1 || true)"
  if echo "$TS_OUT" | grep -qi "Access denied"; then
    warn "Tailscale Serve requires root. Run once: ${CYAN}sudo tailscale serve --bg ${PORT}${RESET}"
  else
    ok "Tailscale Serve (private tailnet) configured on HTTPS -> 127.0.0.1:${PORT}"
  fi
fi

LAN_IP="$(get_lan_ip)"
TS_DNS=""
[[ $HAS_TAILSCALE -eq 1 ]] && TS_DNS="$(get_tailscale_dns)"

echo ""
echo "${GREEN}${BOLD}  ╭────────────────────────────────────────────────────────────╮${RESET}"
echo "${GREEN}${BOLD}  │${RESET}   ${WHITE}${BOLD}SALO IS READY${RESET}                                            ${GREEN}${BOLD}│${RESET}"
echo "${GREEN}${BOLD}  ╰────────────────────────────────────────────────────────────╯${RESET}"
echo ""
echo "  ${BOLD}Access Links:${RESET}"
echo "    Localhost : ${CYAN}http://127.0.0.1:${PORT}${RESET}"
[[ "$HOST" == "0.0.0.0" && -n "$LAN_IP" ]] && echo "    Home WiFi : ${CYAN}http://${LAN_IP}:${PORT}${RESET}"
[[ -n "$TS_DNS" && "$TAILSCALE_MODE" != "skip" ]] && echo "    Tailscale : ${CYAN}https://${TS_DNS}${RESET} ${DIM}(${TAILSCALE_MODE})${RESET}"
echo ""
echo "  ${BOLD}First-Time Setup:${RESET}"
echo "    1. Open one of the links above (or paste it into the Salo Android APK)."
echo "    2. Register your ${WHITE}first account${RESET} — it automatically becomes Admin."
echo "    3. For family members, generate invite codes under ${WHITE}Profile → Settings → Admin${RESET}."
echo ""
echo "  ${BOLD}Management:${RESET}"
[[ $CLI_INSTALLED -eq 1 ]] && echo "    Manage    : ${CYAN}salo --status${RESET} ${DIM}· salo --control · salo --help${RESET}"
if [[ "$MODE" == "system" ]]; then
  echo "    Status    : ${DIM}sudo systemctl status salo${RESET}"
  echo "    Logs      : ${DIM}journalctl -u salo -f${RESET}"
  echo "    Config    : ${DIM}${ENV_FILE}${RESET}"
  echo "    Reset/Del : ${DIM}sudo ${SCRIPT_DIR}/uninstall.sh${RESET}"
  [[ $GUI_INSTALLED -eq 1 ]] && echo "    Control   : ${CYAN}salo-control${RESET} ${DIM}(or 'Salo Server Control' in app menu)${RESET}"
else
  echo "    Start/Stop: ${DIM}${INSTALL_DIR}/bin/salo-start | salo-stop | salo-status${RESET}"
  echo "    Reset DB  : ${DIM}${INSTALL_DIR}/bin/salo-reset${RESET}"
  echo "    Config    : ${DIM}${ENV_FILE}${RESET}"
  echo "    Uninstall : ${DIM}${SCRIPT_DIR}/uninstall.sh${RESET}"
fi
if [[ -n "$TAILSCALE_ACTION_URL" ]]; then
  echo ""
  echo "  ${AMBER}${BOLD}Action needed for family access without Tailscale app:${RESET}"
  echo "    Open ${CYAN}${TAILSCALE_ACTION_URL}${RESET}, approve Funnel, then re-run:"
  echo "    ${WHITE}sudo tailscale funnel --bg ${PORT}${RESET}"
fi
echo ""
rm -f "$LOG_FILE"
