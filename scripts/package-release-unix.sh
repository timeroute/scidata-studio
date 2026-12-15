#!/usr/bin/env bash
# Package SciData Studio for Linux (.deb + .rpm) or macOS (.dmg).
set -euo pipefail

: "${ASSET:?ASSET is required}"
: "${VERSION:?VERSION is required}"
: "${TARGET:?TARGET is required}"

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

BIN="target/${TARGET}/release/scidata-studio"
if [[ ! -x "$BIN" ]]; then
  echo "missing binary: $BIN" >&2
  exit 1
fi

mkdir -p dist
rm -rf dist/pkgroot "dist/scidata-studio-${VERSION}-${ASSET}" "dist/dmgroot-${ASSET}" \
  "dist/SciData Studio.app"

if [[ "$(uname -s)" == "Linux" ]]; then
  case "$ASSET" in
    linux-x86_64) NFPM_ARCH="amd64" ;;
    linux-aarch64) NFPM_ARCH="arm64" ;;
    *)
      echo "unsupported Linux asset: $ASSET" >&2
      exit 1
      ;;
  esac

  if ! command -v nfpm >/dev/null 2>&1; then
    echo "nfpm is required to build .deb/.rpm packages" >&2
    exit 1
  fi

  PKGROOT="$(pwd)/dist/pkgroot"
  mkdir -p "$PKGROOT/usr/bin" \
    "$PKGROOT/usr/share/icons/hicolor/256x256/apps" \
    "$PKGROOT/usr/share/icons/hicolor/128x128/apps" \
    "$PKGROOT/usr/share/icons/hicolor/64x64/apps" \
    "$PKGROOT/usr/share/icons/hicolor/48x48/apps" \
    "$PKGROOT/usr/share/icons/hicolor/32x32/apps" \
    "$PKGROOT/usr/share/pixmaps"
  install -m 0755 "$BIN" "$PKGROOT/usr/bin/scidata-studio"
  install -m 0644 resources/icons/scidata-studio-256.png \
    "$PKGROOT/usr/share/icons/hicolor/256x256/apps/scidata-studio.png"
  install -m 0644 resources/icons/scidata-studio-128.png \
    "$PKGROOT/usr/share/icons/hicolor/128x128/apps/scidata-studio.png"
  install -m 0644 resources/icons/scidata-studio-64.png \
    "$PKGROOT/usr/share/icons/hicolor/64x64/apps/scidata-studio.png"
  install -m 0644 resources/icons/scidata-studio-48.png \
    "$PKGROOT/usr/share/icons/hicolor/48x48/apps/scidata-studio.png"
  install -m 0644 resources/icons/scidata-studio-32.png \
    "$PKGROOT/usr/share/icons/hicolor/32x32/apps/scidata-studio.png"
  install -m 0644 resources/icons/scidata-studio-256.png \
    "$PKGROOT/usr/share/pixmaps/scidata-studio.png"

  DESKTOP="$(pwd)/packaging/linux/scidata-studio.desktop"
  README="$(pwd)/README.md"
  README_ZH="$(pwd)/README.zh-CN.md"
  CFG="$(pwd)/dist/nfpm-${ASSET}.yaml"

  sed \
    -e "s|__NFPM_ARCH__|${NFPM_ARCH}|g" \
    -e "s|__VERSION__|${VERSION}|g" \
    -e "s|__PKGROOT__|${PKGROOT}|g" \
    -e "s|__DESKTOP__|${DESKTOP}|g" \
    -e "s|__README__|${README}|g" \
    -e "s|__README_ZH__|${README_ZH}|g" \
    packaging/linux/nfpm.yaml.tpl > "$CFG"

  nfpm pkg --config "$CFG" --packager deb --target dist/
  nfpm pkg --config "$CFG" --packager rpm --target dist/

  echo "Linux packages:"
  ls -lh dist/*.deb dist/*.rpm
  exit 0
fi

# --- macOS .app + .dmg ---
APP_NAME="SciData Studio.app"
APP="dist/${APP_NAME}"
MACOS_DIR="${APP}/Contents/MacOS"
FRAMEWORKS_DIR="${APP}/Contents/Frameworks"
RESOURCES_DIR="${APP}/Contents/Resources"

mkdir -p "$MACOS_DIR" "$FRAMEWORKS_DIR" "$RESOURCES_DIR"
install -m 0755 "$BIN" "${MACOS_DIR}/scidata-studio"
install -m 0644 resources/icons/scidata-studio.icns "${RESOURCES_DIR}/AppIcon.icns"

sed -e "s|__VERSION__|${VERSION}|g" packaging/macos/Info.plist.tpl \
  > "${APP}/Contents/Info.plist"

# Bundle Homebrew NetCDF/HDF5 dylibs next to the executable.
if command -v dylibbundler >/dev/null 2>&1; then
  dylibbundler -od -b \
    -x "${MACOS_DIR}/scidata-studio" \
    -d "$FRAMEWORKS_DIR" \
    -p "@executable_path/../Frameworks/"
else
  echo "dylibbundler not found; shipping app without bundled dylibs" >&2
fi

# Stage a drag-to-Applications DMG root.
DMGROOT="dist/dmgroot-${ASSET}"
mkdir -p "$DMGROOT"
rm -rf "${DMGROOT:?}/${APP_NAME}"
cp -R "$APP" "$DMGROOT/"
ln -s /Applications "${DMGROOT}/Applications"

DMG="dist/scidata-studio-${VERSION}-${ASSET}.dmg"
rm -f "$DMG"
hdiutil create \
  -volname "SciData Studio ${VERSION}" \
  -srcfolder "$DMGROOT" \
  -ov \
  -format UDZO \
  "$DMG"

ls -lh "$DMG"
