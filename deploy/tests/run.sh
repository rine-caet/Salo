#!/usr/bin/env bash
# Tests for deploy/backup.sh, deploy/salo-admin.sh and functions cut out of install.sh and
# uninstall.sh, against temp directories only.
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
case "${1:-}" in
  is-active) exit "${STUB_IS_ACTIVE_EXIT:-1}" ;;
  stop) exit "${STUB_STOP_EXIT:-0}" ;;
  start) exit "${STUB_START_EXIT:-0}" ;;
esac
exit 0
EOF
cat >"$STUBS/chown" <<'EOF'
#!/usr/bin/env bash
exit 0
EOF
# runuser drops every capability before it runs the command. Inside `unshare -r` the files
# all belong to the mapped uid 0, so the command keeps owner access but loses the
# DAC override: like the real salo account, it cannot write into a directory of mode 0500.
cat >"$STUBS/runuser" <<'EOF'
#!/usr/bin/env bash
printf '%s\n' "$*" >>"$STUB_LOG_DIR/runuser.log"
while [[ $# -gt 0 && "$1" != "--" ]]; do shift; done
shift
exec setpriv --inh-caps=-all --ambient-caps=-all --bounding-set=-all -- "$@"
EOF

# Extra stub dir that makes `id -u salo` succeed, as on a dedicated install.
SALO_USER_STUBS="$TMP/stubs-salo-user"
mkdir -p "$SALO_USER_STUBS"
cat >"$SALO_USER_STUBS/id" <<EOF
#!/usr/bin/env bash
if [[ "\$*" == "-u salo" ]]; then echo 961; exit 0; fi
exec "$(command -v id)" "\$@"
EOF

# Extra stub dir whose `date` gives every safety backup the same stamp, as two restores
# within one second would get.
SAME_SECOND_STUBS="$TMP/stubs-same-second"
mkdir -p "$SAME_SECOND_STUBS"
cat >"$SAME_SECOND_STUBS/date" <<EOF
#!/usr/bin/env bash
if [[ "\$*" == "+%Y%m%d-%H%M%S" ]]; then echo 20260101-120000; exit 0; fi
exec "$(command -v date)" "\$@"
EOF

# Extra stub dir whose `cmp` always reports a difference, so a safety copy fails its check.
FAILING_CMP_STUBS="$TMP/stubs-failing-cmp"
mkdir -p "$FAILING_CMP_STUBS"
printf '#!/usr/bin/env bash\nexit 1\n' >"$FAILING_CMP_STUBS/cmp"

# Extra stub dir whose `sqlite3` logs the real directory of every salo.db it is given, then
# runs the real sqlite3. It shows where restore staged the copy it verifies.
SQLITE_LOG_STUBS="$TMP/stubs-sqlite-log"
mkdir -p "$SQLITE_LOG_STUBS"
cat >"$SQLITE_LOG_STUBS/sqlite3" <<EOF
#!/usr/bin/env bash
for a in "\$@"; do
  if [[ "\$a" == *salo.db ]]; then (cd -- "\$(dirname -- "\$a")" && pwd -P) >>"\$STUB_LOG_DIR/sqlite3-dirs.log"; fi
done
exec "$(command -v sqlite3)" "\$@"
EOF

# Extra stub dir whose `mktemp -d` plays the salo account winning a race: when its template
# contains $SWAP_MATCH, it makes the directory, moves it out of the way and leaves a symlink
# to $SWAP_TARGET under its name.
SWAP_STUBS="$TMP/stubs-swap"
mkdir -p "$SWAP_STUBS"
cat >"$SWAP_STUBS/mktemp" <<EOF
#!/usr/bin/env bash
dir="\$("$(command -v mktemp)" "\$@")" || exit 1
if [[ "\${*: -1}" == *"\$SWAP_MATCH"* ]]; then
  mv -- "\$dir" "\$STUB_LOG_DIR/moved-\$(basename -- "\$dir")"
  ln -s -- "\$SWAP_TARGET" "\$dir"
fi
printf '%s\n' "\$dir"
EOF
chmod +x "$STUBS"/* "$SALO_USER_STUBS"/* "$SAME_SECOND_STUBS"/* "$FAILING_CMP_STUBS"/* "$SQLITE_LOG_STUBS"/* \
  "$SWAP_STUBS"/*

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
    -e "s|/usr/local/bin/salo-backup|$d/salo-backup|g" \
    -e "s|/usr/local/bin/salo-server|$SALO_SERVER_BIN|g" \
    -e "s|/var/lib/salo/salo.db|$d/data/salo.db|g" \
    deploy/salo-admin.sh >"$d/salo-admin.sh"
  grep -qF "ENV_FILE=\"$d/salo.env\"" "$d/salo-admin.sh" || die "patch: ENV_FILE not replaced"
  if grep -nE '/etc/salo|/usr/local/bin/|/var/lib/salo' "$d/salo-admin.sh" >&2; then
    die "patch: copy still references system paths"
  fi
}

# Runs the patched copy as fake root. EXTRA_STUB_PATH, if set, goes first on PATH. The
# STUB_*_EXIT variables set the systemctl stub's exit codes.
admin() { # <case dir> <salo-admin args...>
  local d="$1"
  shift
  [[ -f "$d/salo-admin.sh" ]] || patch_admin "$d"
  unshare -r env PATH="${EXTRA_STUB_PATH:+$EXTRA_STUB_PATH:}$STUBS:$PATH" STUB_LOG_DIR="$d" \
    STUB_IS_ACTIVE_EXIT="${STUB_IS_ACTIVE_EXIT:-1}" STUB_STOP_EXIT="${STUB_STOP_EXIT:-0}" \
    STUB_START_EXIT="${STUB_START_EXIT:-0}" bash "$d/salo-admin.sh" "$@"
}

# No restore staging directory is left, beside the data dir or in it.
assert_no_staging() { # <case dir>
  local left
  left=("$1"/.salo-restore-staging.* "$1"/data/.salo-restore-staging.* "$1"/data/.restore-staging*)
  [[ ${#left[@]} -eq 0 ]] || die "staging remains: ${left[*]}"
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
  assert_no_staging "$d"
}

# Prints the marker of each pre-restore-* safety backup, sorted, on one line.
safety_markers() { # <case dir>
  local p
  for p in "$1"/data/backups/pre-restore-*; do
    sql "$p/salo.db" 'SELECT v FROM marker;'
  done | sort | tr '\n' ' '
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
  assert_no_staging "$d"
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
ls -A "$m" >"$d/mnt.ls"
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
  ! grep -q 'restore-staging' "$d/mnt.ls" "$d/data.ls" || die "staging remains: $(cat "$d/mnt.ls" "$d/data.ls")"
  [[ "$(tr '\n' ';' <"$d/systemctl.log")" == 'is-active --quiet salo.service;stop salo.service;start salo.service;' ]] ||
    die "expected is-active, stop, start; got: $(tr '\n' ';' <"$d/systemctl.log")"
}

# Runs inside `unshare -rm`: a tmpfs of <size> holds the backup dir, and the live DB is
# 2 MB of random bytes. At 1m the .backup copy runs out of space; at 3m the copy fits but
# gzip does not. The backup dir's listing is copied out before the mount goes away.
BACKUP_FULL_INNER="$(
  cat <<'EOF'
set -euo pipefail
d="$1" stubs="$2" size="$3" runner="$4" backup_sh="$5"
mount -t tmpfs -o size="$size" tmpfs "$d/data/backups"
status=0
if [[ "$runner" == backup.sh ]]; then
  SALO_DB_PATH="$d/data/salo.db" SALO_BACKUP_DIR="$d/data/backups" bash "$backup_sh" >"$d/out" 2>"$d/err" ||
    status=$?
else
  env PATH="$stubs:$PATH" STUB_LOG_DIR="$d" bash "$d/salo-admin.sh" backup >"$d/out" 2>"$d/err" || status=$?
fi
printf '%s\n' "$status" >"$d/status"
ls -A "$d/data/backups" >"$d/backups.ls"
EOF
)"

# A backup that runs out of space fails and leaves nothing in the backup dir.
backup_full_case() { # <case name> <tmpfs size> <backup.sh|salo-admin>
  local d
  d="$(new_case_dir "$1")"
  sql "$d/data/salo.db" "CREATE TABLE pad(b BLOB); INSERT INTO pad VALUES (randomblob(2000000));"
  [[ "$3" == backup.sh ]] || patch_admin "$d"
  unshare -rm bash -c "$BACKUP_FULL_INNER" _ "$d" "$STUBS" "$2" "$3" "$ROOT/deploy/backup.sh" ||
    die "backup-full setup failed"
  [[ "$(cat "$d/status")" -ne 0 ]] || die "backup exited 0: $(cat "$d/out")"
  [[ ! -s "$d/backups.ls" ]] || die "left in the backup dir: $(tr '\n' ' ' <"$d/backups.ls")"
}
case_backup_copy_full() { backup_full_case backup_copy_full 1m backup.sh; }
case_backup_gzip_full() { backup_full_case backup_gzip_full 3m backup.sh; }
case_admin_backup_fallback_gzip_full() { backup_full_case admin_backup_fallback_gzip_full 3m salo-admin; }

# Two restores within one second each keep their own safety backup, and a third whose safety
# copy fails removes only its own directory, never an earlier one.
case_restore_same_second() {
  local d status=0 pre
  d="$(new_case_dir restore_same_second)"
  make_good_db "$d/data/salo.db" original
  make_good_db "$d/a.db" from-a
  make_good_db "$d/b.db" from-b
  gzip -c "$d/a.db" >"$d/data/backups/salo-20260101-000000.db.gz"
  gzip -c "$d/b.db" >"$d/data/backups/salo-20260102-000000.db.gz"
  EXTRA_STUB_PATH="$SAME_SECOND_STUBS" admin "$d" restore salo-20260101-000000.db.gz >"$d/out" 2>"$d/err" ||
    die "first restore failed: $(cat "$d/err")"
  EXTRA_STUB_PATH="$SAME_SECOND_STUBS" admin "$d" restore salo-20260102-000000.db.gz >"$d/out" 2>"$d/err" ||
    die "second restore failed: $(cat "$d/err")"
  [[ "$(sql "$d/data/salo.db" 'SELECT v FROM marker;')" == from-b ]] || die "live DB lacks the second backup's marker"
  pre=("$d"/data/backups/pre-restore-*)
  [[ ${#pre[@]} -eq 2 ]] || die "expected two pre-restore-* safety backups, found ${#pre[@]}: ${pre[*]}"
  [[ "$(safety_markers "$d")" == "from-a original " ]] || die "safety backups hold: $(safety_markers "$d")"

  EXTRA_STUB_PATH="$SAME_SECOND_STUBS:$FAILING_CMP_STUBS" admin "$d" restore salo-20260101-000000.db.gz \
    >"$d/out" 2>"$d/err" || status=$?
  [[ $status -ne 0 ]] || die "third restore exited 0 although its safety copy failed"
  grep -qF 'could not make a complete safety backup' "$d/err" || die "unexpected stderr: $(cat "$d/err")"
  [[ "$(sql "$d/data/salo.db" 'SELECT v FROM marker;')" == from-b ]] || die "live DB changed"
  pre=("$d"/data/backups/pre-restore-*)
  [[ ${#pre[@]} -eq 2 ]] || die "after the failed safety copy, expected two safety backups, found ${#pre[@]}"
  [[ "$(safety_markers "$d")" == "from-a original " ]] || die "safety backups now hold: $(safety_markers "$d")"
  assert_no_staging "$d"
}

# A pre-* directory in which <file> is a symlink to a database outside the backups is refused,
# and the link's target is untouched: root must not read or write through a link that the
# salo account, which owns backups/, could plant.
restore_dir_symlink_case() { # <case name> <salo.db|salo.db-wal|.jwt_secret>
  local d status=0
  d="$(new_case_dir "$1")"
  make_good_db "$d/data/salo.db" live
  cp "$d/data/salo.db" "$d/live-before.db"
  printf 'live-jwt\n' >"$d/data/.jwt_secret"
  make_good_db "$d/outside.db" outside
  cp "$d/outside.db" "$d/outside-before.db"
  mkdir "$d/data/backups/pre-evil"
  [[ "$2" == salo.db ]] || make_good_db "$d/data/backups/pre-evil/salo.db" from-backup
  ln -s "$d/outside.db" "$d/data/backups/pre-evil/$2"
  admin "$d" restore pre-evil >"$d/out" 2>"$d/err" || status=$?
  assert_restore_refused "$d" "$status" "symbolic link"
  cmp -s "$d/outside-before.db" "$d/outside.db" || die "the link's target changed"
  [[ ! -L "$d/data/.jwt_secret" && "$(cat "$d/data/.jwt_secret")" == live-jwt ]] || die "live .jwt_secret changed"
}
case_restore_dir_symlinked_db() { restore_dir_symlink_case restore_dir_symlinked_db salo.db; }
case_restore_dir_symlinked_wal() { restore_dir_symlink_case restore_dir_symlinked_wal salo.db-wal; }
case_restore_dir_symlinked_jwt() { restore_dir_symlink_case restore_dir_symlinked_jwt .jwt_secret; }

# A backup name that is itself a symlink, to a directory or to a .db.gz outside the backups,
# is refused.
case_restore_target_is_symlink() {
  local d status=0
  d="$(new_case_dir restore_target_is_symlink)"
  make_good_db "$d/data/salo.db" live
  cp "$d/data/salo.db" "$d/live-before.db"
  mkdir "$d/elsewhere"
  make_good_db "$d/elsewhere/salo.db" elsewhere
  gzip -c "$d/elsewhere/salo.db" >"$d/elsewhere.db.gz"
  ln -s "$d/elsewhere" "$d/data/backups/pre-link"
  ln -s "$d/elsewhere.db.gz" "$d/data/backups/salo-20260101-000000.db.gz"
  admin "$d" restore pre-link >"$d/out" 2>"$d/err" || status=$?
  assert_restore_refused "$d" "$status" "symbolic link"
  status=0
  admin "$d" restore salo-20260101-000000.db.gz >"$d/out" 2>"$d/err" || status=$?
  assert_restore_refused "$d" "$status" "symbolic link"
}

# Restore verifies its copy in a new directory beside the data dir, which only root can
# change, and not inside the data dir, which the salo account owns.
case_restore_staging_outside_data_dir() {
  local d parent dir
  d="$(new_case_dir restore_staging_outside_data_dir)"
  make_good_db "$d/data/salo.db" live
  make_good_db "$d/snapshot.db" from-backup
  gzip -c "$d/snapshot.db" >"$d/data/backups/salo-20260101-000000.db.gz"
  EXTRA_STUB_PATH="$SQLITE_LOG_STUBS" admin "$d" restore salo-20260101-000000.db.gz >"$d/out" 2>"$d/err" ||
    die "restore failed: $(cat "$d/err")"
  [[ "$(sql "$d/data/salo.db" 'SELECT v FROM marker;')" == from-backup ]] || die "live DB lacks the backup's marker"
  [[ -s "$d/sqlite3-dirs.log" ]] || die "sqlite3 never checked a staged salo.db"
  parent="$(cd "$d" && pwd -P)"
  while IFS= read -r dir; do
    [[ "$(dirname "$dir")" == "$parent" && "$(basename "$dir")" == .salo-restore-staging.* ]] ||
      die "the staged copy was checked in $dir, not in a new directory beside the data dir"
  done <"$d/sqlite3-dirs.log"
  assert_no_staging "$d"
}

# If a new staging or safety directory is replaced by a symlink before restore enters it,
# restore stops before writing anything there, and the live database is unchanged.
restore_swapped_dir_case() { # <case name> <mktemp template part to swap> <expected stderr text>
  local d status=0 left
  d="$(new_case_dir "$1")"
  make_good_db "$d/data/salo.db" live
  cp "$d/data/salo.db" "$d/live-before.db"
  make_good_db "$d/snapshot.db" from-backup
  gzip -c "$d/snapshot.db" >"$d/data/backups/salo-20260101-000000.db.gz"
  # Root-owned, mode 0700 and empty, like /etc/credstore on systemd hosts.
  mkdir -m 0700 "$d/outside-dir"
  SWAP_MATCH="$2" SWAP_TARGET="$d/outside-dir" EXTRA_STUB_PATH="$SWAP_STUBS" STUB_IS_ACTIVE_EXIT=0 \
    admin "$d" restore salo-20260101-000000.db.gz >"$d/out" 2>"$d/err" || status=$?
  [[ $status -ne 0 ]] || die "restore exited 0"
  grep -qF "$3" "$d/err" || die "stderr lacks '$3': $(cat "$d/err")"
  cmp -s "$d/live-before.db" "$d/data/salo.db" || die "live DB changed"
  [[ -d "$d/outside-dir" ]] || die "the symlink's target directory was removed"
  left=("$d"/outside-dir/* "$d"/outside-dir/.*)
  [[ ${#left[@]} -eq 0 ]] || die "written through the symlink: ${left[*]}"
  assert_no_staging "$d"
}
case_restore_staging_swapped() {
  restore_swapped_dir_case restore_staging_swapped .salo-restore-staging. "could not be staged in a private directory"
}
case_restore_safety_dir_swapped() {
  restore_swapped_dir_case restore_safety_dir_swapped pre-restore- "could not make a complete safety backup"
}

# When others can write to the data dir's parent, restore stages in a new directory inside
# the data dir instead, on the same filesystem, and still works.
case_restore_staging_fallback() {
  local d data dir
  d="$(new_case_dir restore_staging_fallback)"
  chmod 0777 "$d"
  make_good_db "$d/data/salo.db" live
  make_good_db "$d/snapshot.db" from-backup
  gzip -c "$d/snapshot.db" >"$d/data/backups/salo-20260101-000000.db.gz"
  EXTRA_STUB_PATH="$SQLITE_LOG_STUBS" admin "$d" restore salo-20260101-000000.db.gz >"$d/out" 2>"$d/err" ||
    die "restore failed: $(cat "$d/err")"
  [[ "$(sql "$d/data/salo.db" 'SELECT v FROM marker;')" == from-backup ]] || die "live DB lacks the backup's marker"
  [[ -s "$d/sqlite3-dirs.log" ]] || die "sqlite3 never checked a staged salo.db"
  data="$(cd "$d/data" && pwd -P)"
  while IFS= read -r dir; do
    [[ "$(dirname "$dir")" == "$data" && "$(basename "$dir")" == .salo-restore-staging.* ]] ||
      die "the staged copy was checked in $dir, not in a new directory in the data dir"
  done <"$d/sqlite3-dirs.log"
  assert_no_staging "$d"
}

# When `systemctl stop` fails, restore restarts the service, changes nothing and says so.
case_restore_stop_fails() {
  local d status=0 pre
  d="$(new_case_dir restore_stop_fails)"
  make_good_db "$d/data/salo.db" live
  cp "$d/data/salo.db" "$d/live-before.db"
  make_good_db "$d/snapshot.db" from-backup
  gzip -c "$d/snapshot.db" >"$d/data/backups/salo-20260101-000000.db.gz"
  STUB_IS_ACTIVE_EXIT=0 STUB_STOP_EXIT=1 admin "$d" restore salo-20260101-000000.db.gz >"$d/out" 2>"$d/err" ||
    status=$?
  [[ $status -ne 0 ]] || die "restore exited 0"
  grep -qF 'could not stop salo.service; nothing was changed.' "$d/err" || die "unexpected stderr: $(cat "$d/err")"
  cmp -s "$d/live-before.db" "$d/data/salo.db" || die "live DB changed"
  pre=("$d"/data/backups/pre-restore-*)
  [[ ${#pre[@]} -eq 0 ]] || die "a safety backup was made: ${pre[*]}"
  assert_no_staging "$d"
  [[ "$(tr '\n' ';' <"$d/systemctl.log")" == 'is-active --quiet salo.service;stop salo.service;start salo.service;' ]] ||
    die "expected is-active, stop, start; got: $(tr '\n' ';' <"$d/systemctl.log")"
}

# When `systemctl start` fails after the database was replaced, restore exits non-zero and
# names the safety backup.
case_restore_start_fails() {
  local d status=0 pre
  d="$(new_case_dir restore_start_fails)"
  make_good_db "$d/data/salo.db" live
  make_good_db "$d/snapshot.db" from-backup
  gzip -c "$d/snapshot.db" >"$d/data/backups/salo-20260101-000000.db.gz"
  STUB_START_EXIT=1 admin "$d" restore salo-20260101-000000.db.gz >"$d/out" 2>"$d/err" || status=$?
  [[ $status -ne 0 ]] || die "restore exited 0"
  [[ "$(sql "$d/data/salo.db" 'SELECT v FROM marker;')" == from-backup ]] || die "live DB lacks the backup's marker"
  pre=("$d"/data/backups/pre-restore-*)
  [[ ${#pre[@]} -eq 1 ]] || die "expected one pre-restore-* safety backup, found ${#pre[@]}"
  grep -qF "salo.service did not start" "$d/err" || die "stderr does not say the start failed: $(cat "$d/err")"
  grep -qF "${pre[0]}" "$d/err" || die "stderr does not name the safety backup: $(cat "$d/err")"
  assert_no_staging "$d"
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
  assert_no_staging "$d"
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

# A backups/ that the salo account replaced with a link to another directory is refused:
# root makes no safety backup there, and the live database is unchanged.
case_restore_backups_dir_symlinked() {
  local d status=0 left
  d="$(new_case_dir restore_backups_dir_symlinked)"
  make_good_db "$d/data/salo.db" live
  cp "$d/data/salo.db" "$d/live-before.db"
  rmdir "$d/data/backups"
  mkdir -m 0700 "$d/elsewhere"
  ln -s "$d/elsewhere" "$d/data/backups"
  make_good_db "$d/snapshot.db" from-backup
  gzip -c "$d/snapshot.db" >"$d/elsewhere/salo-20260101-000000.db.gz"
  admin "$d" restore salo-20260101-000000.db.gz >"$d/out" 2>"$d/err" || status=$?
  [[ $status -ne 0 ]] || die "restore exited 0"
  grep -qF 'could not make a complete safety backup' "$d/err" || die "unexpected stderr: $(cat "$d/err")"
  cmp -s "$d/live-before.db" "$d/data/salo.db" || die "live DB changed"
  left=("$d"/elsewhere/pre-*)
  [[ ${#left[@]} -eq 0 ]] || die "a safety backup was made through the link: ${left[*]}"
  assert_no_staging "$d"
}

# A data path that runs through a symlink (as an admin may configure) still restores: the
# checks compare physical paths.
case_restore_symlinked_data_path() {
  local d pre
  d="$(new_case_dir restore_symlinked_data_path)"
  make_good_db "$d/data/salo.db" live
  make_good_db "$d/snapshot.db" from-backup
  gzip -c "$d/snapshot.db" >"$d/data/backups/salo-20260101-000000.db.gz"
  ln -s data "$d/data-link"
  patch_admin "$d"
  printf 'SALO_DB_PATH=%s\n' "$d/data-link/salo.db" >"$d/salo.env"
  admin "$d" restore salo-20260101-000000.db.gz >"$d/out" 2>"$d/err" || die "restore failed: $(cat "$d/err")"
  [[ "$(sql "$d/data/salo.db" 'SELECT v FROM marker;')" == from-backup ]] || die "live DB lacks the backup's marker"
  pre=("$d"/data/backups/pre-restore-*)
  [[ ${#pre[@]} -eq 1 ]] || die "expected one pre-restore-* safety backup, found ${#pre[@]}"
  assert_no_staging "$d"
}

# On a dedicated install, `salo-admin backup` runs as salo, so a link that salo planted at
# the name the backup is about to write cannot make root write into a root-only directory.
# <runner> is fallback (the inline snapshot) or salo-backup (deploy/backup.sh installed).
backup_planted_link_case() { # <case name> <fallback|salo-backup>
  local d status=0
  d="$(new_case_dir "$1")"
  make_good_db "$d/data/salo.db" live
  patch_admin "$d"
  [[ "$2" == fallback ]] || install -m 0755 deploy/backup.sh "$d/salo-backup"
  mkdir -m 0500 "$d/root-only"
  ln -s "$d/root-only/target.db" "$d/data/backups/salo-20260101-120000.db"
  EXTRA_STUB_PATH="$SALO_USER_STUBS:$SAME_SECOND_STUBS" admin "$d" backup >"$d/out" 2>"$d/err" || status=$?
  chmod 0700 "$d/root-only"
  [[ ! -e "$d/root-only/target.db" ]] || die "root wrote through the planted link"
  [[ $status -ne 0 ]] || die "backup exited 0: $(cat "$d/out")"
  grep -q '^-u salo -- ' "$d/runuser.log" || die "backup did not run through runuser -u salo"
}
case_admin_backup_as_salo_fallback_link() { backup_planted_link_case admin_backup_as_salo_fallback_link fallback; }
case_admin_backup_as_salo_script_link() { backup_planted_link_case admin_backup_as_salo_script_link salo-backup; }

# With salo-backup installed and a salo account, the backup runs as salo and works.
case_admin_backup_as_salo_ok() {
  local d gz
  d="$(new_case_dir admin_backup_as_salo_ok)"
  make_good_db "$d/data/salo.db" as-salo
  patch_admin "$d"
  install -m 0755 deploy/backup.sh "$d/salo-backup"
  EXTRA_STUB_PATH="$SALO_USER_STUBS" admin "$d" backup >"$d/out" 2>"$d/err" ||
    die "salo-admin backup failed: $(cat "$d/err")"
  grep -q '^Backup created: ' "$d/out" || die "no success line: $(cat "$d/out")"
  grep -qxF -- "-u salo -- env SALO_DB_PATH=$d/data/salo.db SALO_BACKUP_DIR=$d/data/backups $d/salo-backup" \
    "$d/runuser.log" || die "backup did not run salo-backup as salo: $(cat "$d/runuser.log" 2>&1)"
  gz=("$d"/data/backups/salo-*.db.gz)
  [[ ${#gz[@]} -eq 1 ]] || die "expected one salo-*.db.gz, found ${#gz[@]}"
  gzip -dc "${gz[0]}" >"$d/unpacked.db"
  [[ "$(sql "$d/unpacked.db" 'SELECT v FROM marker;')" == as-salo ]] || die "backup lacks the marker"
}

# --- install.sh safety backup ------------------------------------------------

# Runs install.sh's make_safety_backup <prefix> with DATA_DIR=<case dir>/data and prints its
# output. The function is cut out of install.sh, which cannot be sourced.
install_safety_backup() { # <case dir> <prefix>
  local fn
  fn="$(sed -n '/^make_safety_backup() {/,/^}/p' install.sh)"
  [[ -n "$fn" ]] || die "install.sh has no make_safety_backup function"
  env PATH="${EXTRA_STUB_PATH:+$EXTRA_STUB_PATH:}$PATH" STUB_LOG_DIR="$1" DATA_DIR="$1/data" \
    DB_PATH="$1/data/salo.db" bash -c "set -euo pipefail; $fn"$'\n''make_safety_backup "$1"' _ "$2"
}

# The pre-update backup goes into a new directory with an unpredictable name, so a link that
# salo planted at the old predictable name is never followed, and only the database files and
# .jwt_secret are copied (not salo.db.sh, which the old salo.db* glob picked up).
case_install_safety_backup_ok() {
  local d out left
  d="$(new_case_dir install_safety_backup_ok)"
  make_good_db "$d/data/salo.db" pre-update
  printf 'jwt\n' >"$d/data/.jwt_secret"
  printf 'echo planted\n' >"$d/data/salo.db.sh"
  mkdir -m 0700 "$d/profile.d"
  ln -s "$d/profile.d" "$d/data/backups/pre-update-20260101-120000"
  out="$(EXTRA_STUB_PATH="$SAME_SECOND_STUBS" install_safety_backup "$d" pre-update 2>"$d/err")" ||
    die "make_safety_backup failed: $(cat "$d/err")"
  [[ "$out" == "$d/data/backups/pre-update-20260101-120000-"?????? && -d "$out" && ! -L "$out" ]] ||
    die "unexpected backup dir: $out"
  [[ "$(sql "$out/salo.db" 'SELECT v FROM marker;')" == pre-update ]] || die "backup lacks the marker"
  [[ "$(cat "$out/.jwt_secret")" == jwt ]] || die "backup lacks .jwt_secret"
  [[ ! -e "$out/salo.db.sh" ]] || die "salo.db.sh was copied"
  left=("$d"/profile.d/* "$d"/profile.d/.*)
  [[ ${#left[@]} -eq 0 ]] || die "written through the planted link: ${left[*]}"
}

# A new backup directory replaced by a link to a root-only directory before it is entered is
# refused, and nothing is written there.
case_install_safety_backup_swapped() {
  local d status=0 left
  d="$(new_case_dir install_safety_backup_swapped)"
  make_good_db "$d/data/salo.db" pre-update
  printf 'jwt\n' >"$d/data/.jwt_secret"
  mkdir -m 0700 "$d/outside-dir"
  SWAP_MATCH=pre-update- SWAP_TARGET="$d/outside-dir" EXTRA_STUB_PATH="$SWAP_STUBS" \
    install_safety_backup "$d" pre-update >"$d/out" 2>"$d/err" || status=$?
  [[ $status -ne 0 ]] || die "make_safety_backup exited 0: $(cat "$d/out")"
  left=("$d"/outside-dir/* "$d"/outside-dir/.*)
  [[ ${#left[@]} -eq 0 ]] || die "written through the symlink: ${left[*]}"
}

# --- install.sh and uninstall.sh ---------------------------------------------

# Prints the named functions of a script that cannot be sourced.
functions_of() { # <script> <name...>
  local script="$1" name body
  shift
  for name in "$@"; do
    body="$(sed -n "/^$name() {/,/^}/p" "$script")"
    [[ -n "$body" ]] || die "$script has no $name function"
    printf '%s\n' "$body"
  done
}

# Stand-ins for the installer's output helpers.
INSTALL_UI='ok() { echo "ok: $*"; }; info() { :; }; warn() { echo "warn: $*"; }; fail() { echo "fail: $*" >&2; }
run_with_spinner() { shift; "$@"; }'

# A source checkout with an old build left behind, and stubs for cargo, node and pnpm that
# log their arguments. The cargo stub writes "new" binaries into --target-dir.
make_checkout() { # <case dir>
  local d="$1" bin
  mkdir -p "$d/src/target/release" "$d/src/web/dist" "$d/src/crates/salo-control/target/release" "$d/bin"
  touch "$d/src/Cargo.toml" "$d/src/crates/salo-control/Cargo.toml" "$d/src/web/dist/index.html"
  for bin in target/release/salo-server crates/salo-control/target/release/salo; do
    printf 'old\n' >"$d/src/$bin"
    chmod +x "$d/src/$bin"
  done
  cat >"$d/bin/cargo" <<'EOF'
#!/usr/bin/env bash
printf 'cargo %s\n' "$*" >>"$STUB_LOG_DIR/build.log"
out="" name=salo-server
while [[ $# -gt 0 ]]; do
  case "$1" in
    --target-dir) out="$2"; shift ;;
    --bin) name="$2"; shift ;;
  esac
  shift
done
mkdir -p "$out/release"
printf 'new\n' >"$out/release/$name"
chmod +x "$out/release/$name"
EOF
  printf '#!/usr/bin/env bash\nprintf "pnpm %%s\\n" "$*" >>"$STUB_LOG_DIR/build.log"\n' >"$d/bin/pnpm"
  printf '#!/usr/bin/env bash\n' >"$d/bin/node"
  chmod +x "$d/bin"/*
}

# Runs <script> after install.sh's build functions, in the checkout of <case dir>.
in_checkout() { # <case dir> <script>
  local d="$1" fns prebuilt
  fns="$(functions_of install.sh build_owner build_as build_web_ui prepare_binary install_salo_cli)"
  prebuilt="$(sed -n '/^# Only the binary a bundle ships/,/^fi$/p' install.sh)"
  [[ -n "$prebuilt" ]] || die "install.sh has no PREBUILT_BIN block"
  env PATH="$d/bin:$PATH" STUB_LOG_DIR="$d" SCRIPT_DIR="$d/src" HOST_ARCH="$(uname -m)" \
    CARGO_BIN="$d/bin/cargo" bash -c "set -euo pipefail
$INSTALL_UI
binary_matches_arch() { [[ -f \"\$1\" ]]; }
prompt_yn() { return 0; }
$fns
$prebuilt
$2"
}

case_install_source_rebuilds_binary() {
  local d out
  d="$(new_case_dir install_source_rebuilds_binary)"
  make_checkout "$d"
  out="$(in_checkout "$d" 'prepare_binary 1; echo "source=$SOURCE_BINARY"')" || die "prepare_binary failed: $out"
  grep -qxF "source=$d/src/target/release/salo-server" <<<"$out" || die "unexpected: $out"
  [[ "$(cat "$d/src/target/release/salo-server")" == new ]] || die "the old binary was kept"
  grep -q '^cargo build --release -p salo-server ' "$d/build.log" || die "cargo did not run"
}

case_install_bundle_uses_its_binary() {
  local d out
  d="$(new_case_dir install_bundle_uses_its_binary)"
  make_checkout "$d"
  printf 'bundled\n' >"$d/src/salo-server"
  out="$(in_checkout "$d" 'prepare_binary 1; echo "source=$SOURCE_BINARY"')" || die "prepare_binary failed: $out"
  grep -qxF "source=$d/src/salo-server" <<<"$out" || die "unexpected: $out"
  [[ ! -e "$d/build.log" ]] || die "something was built: $(cat "$d/build.log")"
}

# A checkout with web sources rebuilds its UI even though web/dist exists.
case_install_source_rebuilds_web() {
  local d out
  d="$(new_case_dir install_source_rebuilds_web)"
  make_checkout "$d"
  touch "$d/src/web/package.json"
  out="$(in_checkout "$d" 'build_web_ui')" || die "build_web_ui failed: $out"
  grep -qxF "pnpm --dir $d/src/web run build" "$d/build.log" || die "web UI not rebuilt: $(cat "$d/build.log" 2>&1)"
}

case_install_source_rebuilds_cli() {
  local d out
  d="$(new_case_dir install_source_rebuilds_cli)"
  make_checkout "$d"
  out="$(TARGET_HOME="$d/home" in_checkout "$d" 'MODE=local; install_salo_cli')" || die "install_salo_cli failed: $out"
  [[ "$(cat "$d/home/.local/bin/salo")" == new ]] || die "the old salo command was installed: $out"
}

# Under sudo, a checkout that belongs to someone else is built as that person.
case_install_sudo_builds_as_owner() {
  local d out fns
  d="$(new_case_dir install_sudo_builds_as_owner)"
  mkdir -p "$d/bin" "$d/src"
  printf '#!/usr/bin/env bash\necho builder\n' >"$d/bin/stat"
  printf '#!/usr/bin/env bash\necho "builder:x:1000:1000::/home/builder:/bin/bash"\n' >"$d/bin/getent"
  printf '#!/usr/bin/env bash\nprintf "%%s\\n" "$*" >>"%s/runuser.log"\n' "$d" >"$d/bin/runuser"
  chmod +x "$d/bin"/*
  fns="$(functions_of install.sh build_owner build_as)"
  out="$(unshare -r env PATH="$d/bin:$PATH" SCRIPT_DIR="$d/src" CARGO_BIN= \
    bash -c "set -euo pipefail"$'\n'"$fns"$'\n''build_as cargo build')" || die "build_as failed: $out"
  grep -q '^-u builder -- env HOME=/home/builder PATH=/home/builder/.cargo/bin:.* cargo build$' "$d/runuser.log" ||
    die "not run as the owner: $(cat "$d/runuser.log" 2>&1)"
}

# Without sqlite3 the installer installs it, or stops. PATH holds only the stubs.
ensure_sqlite3_case() { # <case dir> <apt-get stub body>
  local d="$1" fns
  mkdir -p "$d/bin"
  printf '#!%s\n%s\n' "$BASH" "$2" >"$d/bin/apt-get"
  printf '#!%s\n"$@"\n' "$BASH" >"$d/bin/sudo"
  "$(command -v chmod)" +x "$d/bin"/*
  fns="$(functions_of install.sh prompt_yn ensure_sqlite3)"
  env PATH="$d/bin" STUB_LOG_DIR="$d" CHMOD="$(command -v chmod)" ID="$(command -v id)" "$BASH" -c "set -euo pipefail
$INSTALL_UI
id() { \"\$ID\" \"\$@\"; }
CYAN= RESET= DIM=
$fns
ensure_sqlite3
echo went-on" </dev/null
}

case_install_sqlite3_installed() {
  local d out
  d="$(new_case_dir install_sqlite3_installed)"
  out="$(ensure_sqlite3_case "$d" 'echo "$*" >"$STUB_LOG_DIR/apt.log"; printf x >"$STUB_LOG_DIR/bin/sqlite3"; "$CHMOD" +x "$STUB_LOG_DIR/bin/sqlite3"' 2>"$d/err")" ||
    die "ensure_sqlite3 failed: $out $(cat "$d/err")"
  grep -qx went-on <<<"$out" || die "did not go on: $out"
  grep -qx 'install -y sqlite3' "$d/apt.log" || die "apt-get not asked for sqlite3"
}

case_install_sqlite3_missing_stops() {
  local d status=0
  d="$(new_case_dir install_sqlite3_missing_stops)"
  ensure_sqlite3_case "$d" 'exit 1' >"$d/out" 2>"$d/err" || status=$?
  [[ $status -ne 0 ]] || die "exited 0"
  ! grep -qx went-on "$d/out" || die "went on without sqlite3"
  grep -q 'sqlite3 is still missing' "$d/err" || die "unexpected stderr: $(cat "$d/err")"
}

# A portable install's salo-reset, with a salo-start that only records that it ran.
make_portable_reset() { # <case dir>
  local d="$1" fns
  mkdir -p "$d/bin" "$d/data"
  make_good_db "$d/data/salo.db" live
  printf 'jwt\n' >"$d/data/.jwt_secret"
  fns="$(functions_of install.sh write_portable_helpers)"
  INSTALL_DIR="$d" DATA_DIR="$d/data" PORT=1 bash -c "set -euo pipefail"$'\n'"$fns"$'\n''write_portable_helpers'
  printf '#!/usr/bin/env bash\ntouch "%s/started"\n' "$d" >"$d/bin/salo-start"
}

# A cp that fails on .jwt_secret, after the database has been copied, as a full disk would.
FAILING_CP_STUBS="$TMP/stubs-failing-cp"
mkdir -p "$FAILING_CP_STUBS"
cat >"$FAILING_CP_STUBS/cp" <<EOF
#!/usr/bin/env bash
[[ "\$*" != *.jwt_secret* ]] || exit 1
exec "$(command -v cp)" "\$@"
EOF
chmod +x "$FAILING_CP_STUBS/cp"

case_portable_reset_ok() {
  local d pre
  d="$(new_case_dir portable_reset_ok)"
  make_portable_reset "$d"
  bash "$d/bin/salo-reset" >"$d/out" 2>"$d/err" || die "salo-reset failed: $(cat "$d/err")"
  [[ ! -e "$d/data/salo.db" && ! -e "$d/data/.jwt_secret" ]] || die "data was not wiped"
  pre=("$d"/data/backups/pre-reset-*)
  [[ ${#pre[@]} -eq 1 ]] || die "expected one safety backup, found ${#pre[@]}"
  [[ "$(sql "${pre[0]}/salo.db" 'SELECT v FROM marker;')" == live ]] || die "safety backup lacks the marker"
  [[ "$(cat "${pre[0]}/.jwt_secret")" == jwt && -e "$d/started" ]] || die "no .jwt_secret copy, or not started"
}

case_portable_reset_copy_fails() {
  local d status=0 pre
  d="$(new_case_dir portable_reset_copy_fails)"
  make_portable_reset "$d"
  PATH="$FAILING_CP_STUBS:$PATH" bash "$d/bin/salo-reset" >"$d/out" 2>"$d/err" || status=$?
  [[ $status -ne 0 ]] || die "salo-reset exited 0"
  [[ "$(sql "$d/data/salo.db" 'SELECT v FROM marker;')" == live && -e "$d/data/.jwt_secret" ]] || die "data was deleted"
  grep -q 'nothing was deleted' "$d/err" || die "unexpected stderr: $(cat "$d/err")"
  pre=("$d"/data/backups/pre-reset-*)
  [[ ${#pre[@]} -eq 0 && -e "$d/started" ]] || die "a partial backup remains, or the server was not restarted"
}

# uninstall.sh's factory reset deletes only after a complete copy.
uninstall_wipe() { # <case dir>
  local fns
  fns="$(functions_of uninstall.sh backup_and_wipe_dir)"
  bash -c "set -euo pipefail
$INSTALL_UI
$fns
backup_and_wipe_dir \"\$1\"" _ "$1/data"
}

case_uninstall_reset_ok() {
  local d pre
  d="$(new_case_dir uninstall_reset_ok)"
  make_good_db "$d/data/salo.db" live
  printf 'jwt\n' >"$d/data/.jwt_secret"
  uninstall_wipe "$d" >"$d/out" 2>"$d/err" || die "reset failed: $(cat "$d/err")"
  [[ ! -e "$d/data/salo.db" && ! -e "$d/data/.jwt_secret" ]] || die "data was not wiped"
  pre=("$d"/data/backups/pre-reset-*)
  [[ ${#pre[@]} -eq 1 && "$(sql "${pre[0]}/salo.db" 'SELECT v FROM marker;')" == live ]] || die "no safety backup"
}

case_uninstall_reset_copy_fails() {
  local d status=0 pre
  d="$(new_case_dir uninstall_reset_copy_fails)"
  make_good_db "$d/data/salo.db" live
  printf 'jwt\n' >"$d/data/.jwt_secret"
  PATH="$FAILING_CP_STUBS:$PATH" uninstall_wipe "$d" >"$d/out" 2>"$d/err" || status=$?
  [[ $status -ne 0 ]] || die "reset exited 0"
  [[ "$(sql "$d/data/salo.db" 'SELECT v FROM marker;')" == live && -e "$d/data/.jwt_secret" ]] || die "data was deleted"
  pre=("$d"/data/backups/pre-reset-*)
  [[ ${#pre[@]} -eq 0 ]] || die "a partial backup remains: ${pre[*]}"
}

# Removing a portable install removes its salo command, unless a user service still uses it.
case_uninstall_salo_command() {
  local d fns
  d="$(new_case_dir uninstall_salo_command)"
  fns="$(functions_of uninstall.sh remove_portable_cli)"
  mkdir -p "$d/home/.local/bin" "$d/home/.config/systemd/user"
  touch "$d/home/.local/bin/salo" "$d/home/.config/systemd/user/salo-server.service"
  bash -c "set -euo pipefail"$'\n'"$INSTALL_UI"$'\n'"$fns"$'\n''remove_portable_cli "$1"' _ "$d/home" >"$d/out"
  [[ -e "$d/home/.local/bin/salo" ]] || die "removed although the user service uses it"
  rm "$d/home/.config/systemd/user/salo-server.service"
  bash -c "set -euo pipefail"$'\n'"$INSTALL_UI"$'\n'"$fns"$'\n''remove_portable_cli "$1"' _ "$d/home" >"$d/out"
  [[ ! -e "$d/home/.local/bin/salo" ]] || die "the salo command was left"
}

# --- salo-admin reset-password -----------------------------------------------

# salo-admin with a stand-in server that prints a password and logs how it was run.
patch_admin_reset() { # <case dir>
  local d="$1"
  patch_admin "$d"
  cat >"$d/fake-server" <<EOF
#!/usr/bin/env bash
printf '%s|%s|%s\n' "\$*" "\$SALO_DB_PATH" "\$SALO_HOST" >>"$d/server.log"
echo temp-password
EOF
  chmod +x "$d/fake-server"
  sed -i "s|$SALO_SERVER_BIN|$d/fake-server|g" "$d/salo-admin.sh"
}

case_admin_reset_password() {
  local d out
  d="$(new_case_dir admin_reset_password)"
  make_good_db "$d/data/salo.db" live
  patch_admin_reset "$d"
  out="$(EXTRA_STUB_PATH="$SALO_USER_STUBS" admin "$d" reset-password 'al ice' 2>"$d/err")" ||
    die "reset-password failed: $(cat "$d/err")"
  [[ "$out" == temp-password ]] || die "stdout is not just the password: $out"
  grep -qxF "reset-password al ice|$d/data/salo.db|reset-password.invalid" "$d/server.log" ||
    die "server run wrongly: $(cat "$d/server.log")"
  grep -q '^-u salo -- ' "$d/runuser.log" || die "did not run as salo"
}

case_admin_reset_password_refused() {
  local d status=0 args
  d="$(new_case_dir admin_reset_password_refused)"
  make_good_db "$d/data/salo.db" live
  patch_admin_reset "$d"
  for args in '' '--help'; do
    status=0
    admin "$d" reset-password $args >"$d/out" 2>"$d/err" || status=$?
    [[ $status -ne 0 ]] || die "reset-password '$args' exited 0"
  done
  rm "$d/data/salo.db"
  status=0
  admin "$d" reset-password alice >"$d/out" 2>"$d/err" || status=$?
  [[ $status -ne 0 ]] || die "exited 0 without a database"
  [[ ! -e "$d/server.log" ]] || die "the server ran: $(cat "$d/server.log")"
}

# --- Docker entrypoint -------------------------------------------------------

# Runs deploy/docker-entrypoint.sh as fake root with stubs: the data directory is owned by
# <owner uid>, and <host uid> is what root in the container maps to (0 = rootful Docker).
entrypoint() { # <case dir> <owner uid> <host uid>
  local d="$1"
  mkdir -p "$d/bin"
  printf '#!/usr/bin/env bash\necho "%s"\n' "$2" >"$d/bin/stat"
  printf '#!/usr/bin/env bash\necho "%s"\n' "$3" >"$d/bin/awk"
  printf '#!/usr/bin/env bash\nif [[ "$*" == *salo ]]; then echo 999; else echo 0; fi\n' >"$d/bin/id"
  printf '#!/usr/bin/env bash\necho "$*" >>"%s/chown.log"\n' "$d" >"$d/bin/chown"
  printf '#!/usr/bin/env bash\necho "setpriv $*"\n' >"$d/bin/setpriv"
  chmod +x "$d/bin"/*
  PATH="$d/bin:$PATH" SALO_DATA_DIR="$d/data" sh deploy/docker-entrypoint.sh echo server
}

case_docker_runs_as_data_owner() {
  local d out
  d="$(new_case_dir docker_runs_as_data_owner)"
  out="$(entrypoint "$d" 1000 0)"
  [[ "$out" == "setpriv --reuid=1000 --regid=1000 --clear-groups -- echo server" ]] || die "got: $out"
  [[ ! -e "$d/chown.log" ]] || die "existing data changed owner"
}

case_docker_new_folder_goes_to_salo() {
  local d out
  d="$(new_case_dir docker_new_folder_goes_to_salo)"
  out="$(entrypoint "$d" 0 0)"
  [[ "$out" == "setpriv --reuid=999 --regid=999 --clear-groups -- echo server" ]] || die "got: $out"
  grep -qx -- "-R salo:salo $d/data" "$d/chown.log" || die "not given to salo"
}

case_docker_rootless_stays_root() {
  local d out
  d="$(new_case_dir docker_rootless_stays_root)"
  out="$(entrypoint "$d" 0 1000)"
  [[ "$out" == server ]] || die "got: $out"
  [[ ! -e "$d/chown.log" ]] || die "existing data changed owner"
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
run_case install_safety_backup_ok
run_case install_safety_backup_swapped
for name in install_source_rebuilds_binary install_bundle_uses_its_binary install_source_rebuilds_web \
  install_source_rebuilds_cli install_sqlite3_installed install_sqlite3_missing_stops \
  portable_reset_ok portable_reset_copy_fails uninstall_reset_ok uninstall_reset_copy_fails \
  uninstall_salo_command docker_runs_as_data_owner docker_new_folder_goes_to_salo \
  docker_rootless_stays_root; do
  run_case "$name"
done

if unshare -r true 2>/dev/null; then
  mkdir "$TMP/tmpfs-probe"
  if unshare -rm mount -t tmpfs -o size=1m tmpfs "$TMP/tmpfs-probe" 2>/dev/null; then
    for name in restore_disk_full backup_copy_full backup_gzip_full admin_backup_fallback_gzip_full; do
      run_case "$name"
    done
  else
    echo "SKIP restore_disk_full, backup_copy_full, backup_gzip_full, admin_backup_fallback_gzip_full" \
      "(no tmpfs mount in a user namespace)"
  fi
  for name in admin_backup_fallback_ok admin_backup_fallback_corrupt restore_ok restore_corrupt \
    restore_truncated restore_empty restore_no_tables restore_same_second restore_dir_symlinked_db \
    restore_dir_symlinked_wal restore_dir_symlinked_jwt restore_target_is_symlink \
    restore_staging_outside_data_dir restore_staging_fallback restore_staging_swapped \
    restore_safety_dir_swapped restore_stop_fails restore_start_fails \
    restore_dir_with_wal restore_backups_dir_symlinked restore_symlinked_data_path \
    admin_backup_as_salo_fallback_link admin_backup_as_salo_script_link admin_backup_as_salo_ok \
    admin_db_check admin_db_check_as_salo admin_db_check_no_server admin_reset_password \
    admin_reset_password_refused install_sudo_builds_as_owner; do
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
