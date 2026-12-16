#!/usr/bin/env bash
# Tests for deploy/backup.sh and deploy/salo-admin.sh, against temp directories only.
#
# salo-admin.sh runs as a sed-patched temp copy inside `unshare -r` (fake root), with
# stub systemctl, chown and runuser first on PATH. The real service, /etc/salo,
# /var/lib/salo and /usr/local/bin are never touched.
set -euo pipefail
shopt -s nullglob

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

cargo build -q -p salo-server
SALO_SERVER_BIN="$ROOT/target/debug/salo-server"
[[ -x "$SALO_SERVER_BIN" ]] || { echo "missing $SALO_SERVER_BIN" >&2; exit 1; }

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

# --- stubs -------------------------------------------------------------------

STUBS="$TMP/stubs"
mkdir -p "$STUBS"
cat >"$STUBS/systemctl" <<'EOF'
#!/usr/bin/env bash
printf '%s\n' "$*" >>"$STUB_LOG_DIR/systemctl.log"
[[ "${1:-}" == is-active ]] && exit "${STUB_IS_ACTIVE_EXIT:-1}"
exit 0
EOF
cat >"$STUBS/chown" <<'EOF'
#!/usr/bin/env bash
exit 0
EOF
cat >"$STUBS/runuser" <<'EOF'
#!/usr/bin/env bash
printf '%s\n' "$*" >>"$STUB_LOG_DIR/runuser.log"
while [[ $# -gt 0 && "$1" != "--" ]]; do shift; done
shift
exec "$@"
EOF

# Extra stub dir that makes `id -u salo` succeed, as on a dedicated install.
SALO_USER_STUBS="$TMP/stubs-salo-user"
mkdir -p "$SALO_USER_STUBS"
cat >"$SALO_USER_STUBS/id" <<EOF
#!/usr/bin/env bash
if [[ "\$*" == "-u salo" ]]; then echo 961; exit 0; fi
exec "$(command -v id)" "\$@"
EOF
chmod +x "$STUBS"/* "$SALO_USER_STUBS"/*

# --- fixtures ----------------------------------------------------------------

sql() { sqlite3 -batch -init /dev/null "$@"; }

die() {
  echo "$*" >&2
  exit 1
}

# A WAL-mode database with one marker row.
make_good_db() { # <path> <marker>
  sql "$1" "PRAGMA journal_mode=WAL; CREATE TABLE marker(v TEXT); INSERT INTO marker VALUES ('$2');" >/dev/null
}

# An index over 2,000 rows whose root page is zeroed.
make_corrupt_db() { # <path>
  local root page_size
  sql "$1" "CREATE TABLE t(id INTEGER PRIMARY KEY, v TEXT); CREATE INDEX t_v ON t(v);
    WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i < 1999)
    INSERT INTO t(v) SELECT 'value-' || i || '-xxxxxxxxxxxxxxxxxxxx' FROM n;"
  root="$(sql "$1" "SELECT rootpage FROM sqlite_master WHERE name = 't_v';")"
  page_size="$(sql "$1" 'PRAGMA page_size;')"
  dd if=/dev/zero of="$1" bs="$page_size" seek=$((root - 1)) count=1 conv=notrunc status=none
  [[ "$(sql "$1" 'PRAGMA integrity_check;' 2>/dev/null)" != ok ]] || die "fixture: corrupt DB passes integrity_check"
}

# A pre-* backup directory whose 3 marker rows exist only in salo.db-wal.
make_wal_backup_dir() { # <work dir> <backup dir to create>
  mkdir -p "$1"
  python3 -I - "$1" "$2" <<'PY'
import os, shutil, sqlite3, sys
work, dest = sys.argv[1], sys.argv[2]
db = os.path.join(work, "salo.db")
con = sqlite3.connect(db, isolation_level=None)
con.execute("PRAGMA journal_mode=WAL")
con.execute("PRAGMA wal_autocheckpoint=0")
con.execute("CREATE TABLE marker(v TEXT)")
for v in ("wal-1", "wal-2", "wal-3"):
    con.execute("INSERT INTO marker VALUES (?)", (v,))
os.makedirs(dest)
shutil.copyfile(db, os.path.join(dest, "salo.db"))
shutil.copyfile(db + "-wal", os.path.join(dest, "salo.db-wal"))
con.close()
PY
}

new_case_dir() { # <name>
  local d="$TMP/$1"
  mkdir -p "$d/data/backups"
  printf '%s' "$d"
}

# --- salo-admin harness ------------------------------------------------------

# Writes <case dir>/salo-admin.sh: deploy/salo-admin.sh pointed at <case dir>/data.
patch_admin() { # <case dir>
  local d="$1"
  printf 'SALO_DB_PATH=%s\n' "$d/data/salo.db" >"$d/salo.env"
  sed -e "s|^ENV_FILE=.*|ENV_FILE=\"$d/salo.env\"|" \
    -e "s|/usr/local/bin/salo-backup|$d/no-such-salo-backup|g" \
    -e "s|/usr/local/bin/salo-server|$SALO_SERVER_BIN|g" \
    -e "s|/var/lib/salo/salo.db|$d/data/salo.db|g" \
    deploy/salo-admin.sh >"$d/salo-admin.sh"
  grep -qF "ENV_FILE=\"$d/salo.env\"" "$d/salo-admin.sh" || die "patch: ENV_FILE not replaced"
  if grep -nE '/etc/salo|/usr/local/bin/|/var/lib/salo' "$d/salo-admin.sh" >&2; then
    die "patch: copy still references system paths"
  fi
}

# Runs the patched copy as fake root. EXTRA_STUB_PATH, if set, goes first on PATH.
admin() { # <case dir> <salo-admin args...>
  local d="$1"
  shift
  [[ -f "$d/salo-admin.sh" ]] || patch_admin "$d"
  unshare -r env PATH="${EXTRA_STUB_PATH:+$EXTRA_STUB_PATH:}$STUBS:$PATH" STUB_LOG_DIR="$d" \
    bash "$d/salo-admin.sh" "$@"
}

# A refused restore changed nothing: no systemctl call, no safety backup, no staging.
assert_restore_refused() { # <case dir> <exit status> [expected stderr text]
  local d="$1" status="$2" expected="${3:-integrity check}" pre
  [[ "$status" -ne 0 ]] || die "restore exited 0"
  grep -qF "$expected" "$d/err" || die "stderr lacks '$expected': $(cat "$d/err")"
  cmp -s "$d/live-before.db" "$d/data/salo.db" || die "live DB changed"
  [[ ! -e "$d/systemctl.log" ]] || die "systemctl was called: $(tr '\n' ';' <"$d/systemctl.log")"
  pre=("$d"/data/backups/pre-restore-*)
  [[ ${#pre[@]} -eq 0 ]] || die "a safety backup was made: ${pre[*]}"
  [[ ! -e "$d/data/.restore-staging" ]] || die ".restore-staging remains"
}

# --- cases -------------------------------------------------------------------

case_backup_ok() {
  local d gz
  d="$(new_case_dir backup_ok)"
  make_good_db "$d/data/salo.db" backup-ok
  SALO_DB_PATH="$d/data/salo.db" SALO_BACKUP_DIR="$d/out-backups" bash deploy/backup.sh >"$d/out" 2>"$d/err" ||
    die "backup.sh failed: $(cat "$d/err")"
  gz=("$d"/out-backups/salo-*.db.gz)
  [[ ${#gz[@]} -eq 1 ]] || die "expected one salo-*.db.gz, found ${#gz[@]}"
  gzip -dc "${gz[0]}" >"$d/unpacked.db"
  [[ "$(sql "$d/unpacked.db" 'PRAGMA integrity_check;')" == ok ]] || die "backup fails integrity_check"
  [[ "$(sql "$d/unpacked.db" 'SELECT v FROM marker;')" == backup-ok ]] || die "backup lacks the marker"
}

case_backup_corrupt() {
  local d status=0 left
  d="$(new_case_dir backup_corrupt)"
  make_corrupt_db "$d/data/salo.db"
  SALO_DB_PATH="$d/data/salo.db" SALO_BACKUP_DIR="$d/out-backups" bash deploy/backup.sh >"$d/out" 2>"$d/err" ||
    status=$?
  [[ $status -ne 0 ]] || die "backup.sh exited 0"
  grep -q 'integrity check' "$d/err" || die "stderr lacks 'integrity check': $(cat "$d/err")"
  left=("$d"/out-backups/salo-*.db "$d"/out-backups/salo-*.db.gz)
  [[ ${#left[@]} -eq 0 ]] || die "backup files remain: ${left[*]}"
}

case_admin_backup_fallback_ok() {
  local d gz
  d="$(new_case_dir admin_backup_fallback_ok)"
  make_good_db "$d/data/salo.db" admin-backup-ok
  admin "$d" backup >"$d/out" 2>"$d/err" || die "salo-admin backup failed: $(cat "$d/err")"
  grep -q '^Backup created: ' "$d/out" || die "no success line: $(cat "$d/out")"
  gz=("$d"/data/backups/salo-*.db.gz)
  [[ ${#gz[@]} -eq 1 ]] || die "expected one salo-*.db.gz, found ${#gz[@]}"
  gzip -dc "${gz[0]}" >"$d/unpacked.db"
  [[ "$(sql "$d/unpacked.db" 'SELECT v FROM marker;')" == admin-backup-ok ]] || die "backup lacks the marker"
}

case_admin_backup_fallback_corrupt() {
  local d status=0 left
  d="$(new_case_dir admin_backup_fallback_corrupt)"
  make_corrupt_db "$d/data/salo.db"
  admin "$d" backup >"$d/out" 2>"$d/err" || status=$?
  [[ $status -ne 0 ]] || die "salo-admin backup exited 0"
  grep -q 'integrity check' "$d/err" || die "stderr lacks 'integrity check': $(cat "$d/err")"
  left=("$d"/data/backups/salo-*.db "$d"/data/backups/salo-*.db.gz)
  [[ ${#left[@]} -eq 0 ]] || die "backup files remain: ${left[*]}"
}

case_restore_ok() {
  local d pre
  d="$(new_case_dir restore_ok)"
  make_good_db "$d/data/salo.db" live
  make_good_db "$d/snapshot.db" from-backup
  gzip -c "$d/snapshot.db" >"$d/data/backups/salo-20260101-000000.db.gz"
  admin "$d" restore salo-20260101-000000.db.gz >"$d/out" 2>"$d/err" || die "restore failed: $(cat "$d/err")"
  [[ "$(sql "$d/data/salo.db" 'SELECT v FROM marker;')" == from-backup ]] || die "live DB lacks the backup's marker"
  grep -qx 'stop salo.service' "$d/systemctl.log" || die "no 'stop salo.service' in systemctl.log"
  grep -qx 'start salo.service' "$d/systemctl.log" || die "no 'start salo.service' in systemctl.log"
  [[ ! -e "$d/data/.restore-staging" ]] || die ".restore-staging remains"
  pre=("$d"/data/backups/pre-restore-*)
  [[ ${#pre[@]} -eq 1 ]] || die "expected one pre-restore-* safety backup, found ${#pre[@]}"
  [[ "$(sql "${pre[0]}/salo.db" 'SELECT v FROM marker;')" == live ]] || die "safety backup lacks the old live DB"
}

case_restore_corrupt() {
  local d status=0
  d="$(new_case_dir restore_corrupt)"
  make_good_db "$d/data/salo.db" live
  cp "$d/data/salo.db" "$d/live-before.db"
  make_corrupt_db "$d/corrupt.db"
  gzip -c "$d/corrupt.db" >"$d/data/backups/salo-20260101-000000.db.gz"
  admin "$d" restore salo-20260101-000000.db.gz >"$d/out" 2>"$d/err" || status=$?
  assert_restore_refused "$d" "$status"
}

case_restore_truncated() {
  local d status=0 size
  d="$(new_case_dir restore_truncated)"
  make_good_db "$d/data/salo.db" live
  cp "$d/data/salo.db" "$d/live-before.db"
  make_good_db "$d/snapshot.db" from-backup
  gzip -c "$d/snapshot.db" >"$d/full.db.gz"
  size="$(stat -c '%s' "$d/full.db.gz")"
  head -c $((size / 2)) "$d/full.db.gz" >"$d/data/backups/salo-20260101-000000.db.gz"
  admin "$d" restore salo-20260101-000000.db.gz >"$d/out" 2>"$d/err" || status=$?
  assert_restore_refused "$d" "$status"
}

case_restore_empty() {
  local d status=0
  d="$(new_case_dir restore_empty)"
  make_good_db "$d/data/salo.db" live
  cp "$d/data/salo.db" "$d/live-before.db"
  gzip -c /dev/null >"$d/data/backups/salo-20260101-000000.db.gz"
  admin "$d" restore salo-20260101-000000.db.gz >"$d/out" 2>"$d/err" || status=$?
  assert_restore_refused "$d" "$status"
}

case_restore_no_tables() {
  local d status=0
  d="$(new_case_dir restore_no_tables)"
  make_good_db "$d/data/salo.db" live
  cp "$d/data/salo.db" "$d/live-before.db"
  sql "$d/no-tables.db" 'PRAGMA user_version=1;'
  [[ "$(stat -c '%s' "$d/no-tables.db")" -ge 4096 ]] || die "fixture: no-tables DB is under 4096 bytes"
  [[ "$(sql "$d/no-tables.db" 'PRAGMA integrity_check;')" == ok ]] || die "fixture: no-tables DB fails integrity_check"
  gzip -c "$d/no-tables.db" >"$d/data/backups/salo-20260101-000000.db.gz"
  admin "$d" restore salo-20260101-000000.db.gz >"$d/out" 2>"$d/err" || status=$?
  assert_restore_refused "$d" "$status" "contains no tables"
}

# Runs inside `unshare -rm`: a 5 MiB tmpfs holds the data dir, with room for the live DB and
# the staged copy but not the safety copy. Results are copied out before the mount goes away.
DISK_FULL_INNER="$(
  cat <<'EOF'
set -euo pipefail
d="$1" stubs="$2" m="$1/mnt"
sql() { sqlite3 -batch -init /dev/null "$@"; }
mount -t tmpfs -o size=5m tmpfs "$m"
mkdir -p "$m/data/backups"
sql "$m/data/salo.db" "CREATE TABLE marker(v TEXT); INSERT INTO marker VALUES ('live');
  CREATE TABLE pad(b BLOB); INSERT INTO pad VALUES (randomblob(2000000));"
cp "$m/data/salo.db" "$d/live-before.db"
sql "$d/snapshot.db" "CREATE TABLE marker(v TEXT); INSERT INTO marker VALUES ('from-backup');
  CREATE TABLE pad(b BLOB); INSERT INTO pad VALUES (zeroblob(2000000));"
gzip -c "$d/snapshot.db" >"$m/data/backups/salo-20260101-000000.db.gz"
status=0
env PATH="$stubs:$PATH" STUB_LOG_DIR="$d" STUB_IS_ACTIVE_EXIT=0 \
  bash "$d/salo-admin.sh" restore salo-20260101-000000.db.gz >"$d/out" 2>"$d/err" || status=$?
printf '%s\n' "$status" >"$d/status"
cp "$m/data/salo.db" "$d/live-after.db"
ls -A "$m/data" >"$d/data.ls"
ls -A "$m/data/backups" >"$d/backups.ls"
EOF
)"

case_restore_disk_full() {
  local d
  d="$(new_case_dir restore_disk_full)"
  mkdir "$d/mnt"
  patch_admin "$d"
  printf 'SALO_DB_PATH=%s\n' "$d/mnt/data/salo.db" >"$d/salo.env"
  unshare -rm bash -c "$DISK_FULL_INNER" _ "$d" "$STUBS" || die "disk-full setup failed"
  [[ "$(cat "$d/status")" -ne 0 ]] || die "restore exited 0: $(cat "$d/out")"
  grep -q 'nothing was changed' "$d/err" || die "stderr lacks 'nothing was changed': $(cat "$d/err")"
  cmp -s "$d/live-before.db" "$d/live-after.db" || die "live DB changed"
  ! grep -q '^pre-restore-' "$d/backups.ls" || die "a partial safety backup remains: $(cat "$d/backups.ls")"
  ! grep -qx '.restore-staging' "$d/data.ls" || die ".restore-staging remains"
  [[ "$(tr '\n' ';' <"$d/systemctl.log")" == 'is-active --quiet salo.service;stop salo.service;start salo.service;' ]] ||
    die "expected is-active, stop, start; got: $(tr '\n' ';' <"$d/systemctl.log")"
}

case_restore_dir_with_wal() {
  local d
  d="$(new_case_dir restore_dir_with_wal)"
  make_good_db "$d/data/salo.db" live
  make_wal_backup_dir "$d/wal-work" "$d/data/backups/pre-test"
  printf 'fixture-jwt\n' >"$d/data/backups/pre-test/.jwt_secret"
  mkdir "$d/probe"
  cp "$d/data/backups/pre-test/salo.db" "$d/probe/salo.db"
  [[ "$(sql "$d/probe/salo.db" "SELECT count(*) FROM sqlite_master WHERE name = 'marker';")" == 0 ]] ||
    die "fixture: marker rows are not WAL-only"
  admin "$d" restore pre-test >"$d/out" 2>"$d/err" || die "restore failed: $(cat "$d/err")"
  [[ "$(sql "$d/data/salo.db" 'SELECT count(*) FROM marker;')" == 3 ]] || die "live DB lacks the 3 WAL rows"
  [[ "$(cat "$d/data/.jwt_secret")" == fixture-jwt ]] || die ".jwt_secret not restored"
  [[ ! -e "$d/data/.restore-staging" ]] || die ".restore-staging remains"
}

case_admin_db_check() {
  local d
  d="$(new_case_dir admin_db_check)"
  make_good_db "$d/data/salo.db" live
  admin "$d" db-check >"$d/out" 2>"$d/err" || die "db-check failed: $(cat "$d/err")"
  grep -qF '"integrity_ok":true' "$d/out" || die "no \"integrity_ok\":true in: $(cat "$d/out")"
  python3 -I -c 'import json, sys; json.load(sys.stdin)' <"$d/out" || die "stdout is not pure JSON"
}

case_admin_db_check_as_salo() {
  local d
  d="$(new_case_dir admin_db_check_as_salo)"
  make_good_db "$d/data/salo.db" live
  EXTRA_STUB_PATH="$SALO_USER_STUBS" admin "$d" db-check >"$d/out" 2>"$d/err" ||
    die "db-check failed: $(cat "$d/err")"
  grep -qF '"integrity_ok":true' "$d/out" || die "no \"integrity_ok\":true in: $(cat "$d/out")"
  grep -qxF -- "-u salo -- $SALO_SERVER_BIN db-check --db $d/data/salo.db" "$d/runuser.log" ||
    die "db-check did not run through runuser -u salo"
}

case_admin_db_check_no_server() {
  local d status=0
  d="$(new_case_dir admin_db_check_no_server)"
  make_good_db "$d/data/salo.db" live
  patch_admin "$d"
  sed -i "s|$SALO_SERVER_BIN|$d/no-such-salo-server|g" "$d/salo-admin.sh"
  admin "$d" db-check >"$d/out" 2>"$d/err" || status=$?
  [[ $status -eq 1 ]] || die "expected exit 1, got $status"
  grep -qF "$d/no-such-salo-server" "$d/err" || die "stderr does not name the missing binary: $(cat "$d/err")"
  [[ ! -s "$d/out" ]] || die "unexpected stdout: $(cat "$d/out")"
}

# --- runner ------------------------------------------------------------------

failures=0
run_case() { # <name>
  local name="$1" status
  set +e
  (
    set -e
    "case_$name"
  ) >"$TMP/$name.log" 2>&1
  status=$?
  set -e
  if [[ $status -eq 0 ]]; then
    echo "PASS $name"
  else
    echo "FAIL $name"
    sed 's/^/    /' "$TMP/$name.log"
    failures=$((failures + 1))
  fi
}

run_case backup_ok
run_case backup_corrupt

if unshare -r true 2>/dev/null; then
  mkdir "$TMP/tmpfs-probe"
  if unshare -rm mount -t tmpfs -o size=1m tmpfs "$TMP/tmpfs-probe" 2>/dev/null; then
    run_case restore_disk_full
  else
    echo "SKIP restore_disk_full (no tmpfs mount in a user namespace)"
  fi
  for name in admin_backup_fallback_ok admin_backup_fallback_corrupt restore_ok restore_corrupt \
    restore_truncated restore_empty restore_no_tables restore_dir_with_wal admin_db_check admin_db_check_as_salo admin_db_check_no_server; do
    run_case "$name"
  done
else
  echo "SKIP salo-admin cases (no user namespaces)"
fi

if [[ $failures -ne 0 ]]; then
  echo "$failures case(s) failed"
  exit 1
fi
echo "All cases passed"
