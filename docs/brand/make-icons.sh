#!/usr/bin/env bash
# Builds every Salo icon from the SVGs in this folder:
#   web/public        favicon/PWA icons (SVG, PNG 192/512, maskable 512)
#   src-tauri/icons   desktop app icons
#   src-tauri/gen/android/.../res   Android launcher icons (adaptive + themed + legacy)
#   deploy            salo-control's icon
# Needs rsvg-convert and the web app's node_modules (for the tauri CLI).
# Android's res folder is git-ignored: run this again after `tauri android init`.
set -Eeuo pipefail

BRAND="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd -- "${BRAND}/../.." && pwd)"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

png() { rsvg-convert -w "$2" -h "$2" "${BRAND}/$1.svg" -o "$3"; }

# Web.
cp "${BRAND}/salo-icon.svg" "${ROOT}/web/public/icon.svg"
cp "${BRAND}/salo-icon-maskable.svg" "${ROOT}/web/public/icon-maskable.svg"
png salo-icon 192 "${ROOT}/web/public/icon-192.png"
png salo-icon 512 "${ROOT}/web/public/icon-512.png"
png salo-icon-maskable 512 "${ROOT}/web/public/icon-maskable-512.png"

# salo-control.
cp "${BRAND}/salo-control-icon.svg" "${ROOT}/deploy/salo-control.svg"

# Desktop and Android, through the tauri CLI (adaptive icon with background, foreground and
# the one-colour layer Android 13+ uses for themed icons).
png salo-icon 1024 "${TMP}/icon.png"
png android-background 1024 "${TMP}/bg.png"
png android-foreground 1024 "${TMP}/fg.png"
png android-monochrome 1024 "${TMP}/mono.png"
cat > "${TMP}/manifest.json" <<'EOF'
{ "default": "icon.png", "bg_color": "#1b1612", "android_bg": "bg.png", "android_fg": "fg.png",
  "android_fg_scale": 100, "android_monochrome": "mono.png" }
EOF
(cd "${ROOT}/src-tauri" && ../web/node_modules/.bin/tauri icon "${TMP}/manifest.json" -o "${TMP}/out" >/dev/null 2>&1)
for f in 32x32.png 128x128.png 128x128@2x.png icon.png icon.ico icon.icns; do
  cp "${TMP}/out/${f}" "${ROOT}/src-tauri/icons/${f}"
done

RES="${ROOT}/src-tauri/gen/android/app/src/main/res"
if [[ -d "$RES" ]]; then
  cp -r "${TMP}/out/android/." "$RES/"
  # Launchers older than Android 8 use these two whole; tauri crops them, so draw them here.
  for d in mdpi:48 hdpi:72 xhdpi:96 xxhdpi:144 xxxhdpi:192; do
    png salo-icon "${d#*:}" "${RES}/mipmap-${d%%:*}/ic_launcher.png"
    png salo-icon-round "${d#*:}" "${RES}/mipmap-${d%%:*}/ic_launcher_round.png"
  done
else
  echo "No Android project at ${RES}; skipped the Android icons." >&2
fi
echo "Icons built."
