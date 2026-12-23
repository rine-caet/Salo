#!/usr/bin/env bash
set -Eeuo pipefail

# ==============================================================================
#  Salo Factory-Fresh Migration Bundle Packager
#  Produces a clean tar.gz ready to copy to any PC, Raspberry Pi 5, Orange Pi 5,
#  or Rock 5C — with zero accounts, databases, or private keys included.
# ==============================================================================

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd -- "${SCRIPT_DIR}/.." && pwd)"
OUT_PATH="${ROOT_DIR}/salo-server-bundle.tar.gz"
INCLUDE_BINARY=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --include-binary)
      INCLUDE_BINARY=1
      shift
      ;;
    --out)
      OUT_PATH="$2"
      shift 2
      ;;
    -h|--help)
      cat <<EOF
Usage: ./deploy/pack-bundle.sh [--include-binary] [--out /path/to/bundle.tar.gz]

Packages a factory-fresh Salo server archive containing install.sh, uninstall.sh,
source crates, prebuilt web/dist UI, and deploy configs (never data/, *.db, or keys).
EOF
      exit 0
      ;;
    *)
      echo "Unknown argument: $1" >&2
      exit 1
      ;;
  esac
done

if [[ ! -f "${ROOT_DIR}/web/dist/index.html" ]]; then
  echo "Building web/dist..."
  pnpm --dir "${ROOT_DIR}/web" run build
fi

STAGE_PARENT="$(mktemp -d)"
trap 'rm -rf "$STAGE_PARENT"' EXIT
STAGE_DIR="${STAGE_PARENT}/salo"
mkdir -p "${STAGE_DIR}/web"

cp "${ROOT_DIR}/install.sh" "${STAGE_DIR}/install.sh"
cp "${ROOT_DIR}/uninstall.sh" "${STAGE_DIR}/uninstall.sh"
cp "${ROOT_DIR}/Cargo.toml" "${STAGE_DIR}/Cargo.toml"
cp "${ROOT_DIR}/Cargo.lock" "${STAGE_DIR}/Cargo.lock"
cp "${ROOT_DIR}/README.md" "${STAGE_DIR}/README.md"
cp "${ROOT_DIR}/LICENSE" "${STAGE_DIR}/LICENSE"
# Copy sources without build output (a local salo-control target/ can be gigabytes).
tar -C "${ROOT_DIR}" --exclude='target' -cf - crates | tar -C "${STAGE_DIR}" -xf -
cp -a "${ROOT_DIR}/deploy" "${STAGE_DIR}/deploy"
cp -a "${ROOT_DIR}/web/dist" "${STAGE_DIR}/web/dist"

# Scrub any accidental runtime/database files and local GUI build targets from staged tree
rm -rf "${STAGE_DIR}/crates/salo-control/target"
find "$STAGE_DIR" \( -name "*.db*" -o -name ".jwt_secret" -o -name "*.keystore" -o -name "salo-server-bundle*.tar.gz" \) -delete

if [[ $INCLUDE_BINARY -eq 1 && -x "${ROOT_DIR}/target/release/salo-server" ]]; then
  cp "${ROOT_DIR}/target/release/salo-server" "${STAGE_DIR}/salo-server"
  chmod +x "${STAGE_DIR}/salo-server"
fi

if [[ $INCLUDE_BINARY -eq 1 && -x "${ROOT_DIR}/crates/salo-control/target/release/salo-control" ]]; then
  cp "${ROOT_DIR}/crates/salo-control/target/release/salo-control" "${STAGE_DIR}/salo-control"
  chmod +x "${STAGE_DIR}/salo-control"
fi

if [[ $INCLUDE_BINARY -eq 1 && -x "${ROOT_DIR}/crates/salo-control/target/release/salo" ]]; then
  cp "${ROOT_DIR}/crates/salo-control/target/release/salo" "${STAGE_DIR}/salo"
  chmod +x "${STAGE_DIR}/salo"
fi

chmod +x "${STAGE_DIR}/install.sh" "${STAGE_DIR}/uninstall.sh" "${STAGE_DIR}/deploy/backup.sh" "${STAGE_DIR}/deploy/pack-bundle.sh" "${STAGE_DIR}/deploy/salo-admin.sh"

tar -C "$STAGE_PARENT" -czf "$OUT_PATH" salo
SIZE_STR="$(ls -lh "$OUT_PATH" | awk '{print $5}')"
echo "Created clean migration bundle: ${OUT_PATH} (${SIZE_STR})"
