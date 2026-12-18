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

# Vendor the NetCDF/HDF5 dependency closure (xml2, curl, ICU, ssl, …) next to
# the binary. Ubuntu 25.10 renamed libxml2 → libxml2-16 (SONAME .so.16); a
# Depends line cannot bridge that ABI break. Keep only glibc/gcc + desktop GUI
# libs on the OS — those package names stay relatively stable.
linux_keep_on_system() {
  case "$1" in
    linux-vdso.so*|ld-linux*|libc.so*|libm.so*|libdl.so*|libpthread.so*|\
    librt.so*|libutil.so*|libresolv.so*|libnss_*.so*|libgcc_s.so*|libstdc++.so.*)
      return 0
      ;;
    # Desktop / display stack — declared in nfpm Depends / Recommends.
    libxcb*.so*|libxkbcommon*.so*|libX*.so*|libwayland*.so*|libfontconfig*.so*|\
    libfreetype*.so*|libpng*.so*|libglib-*.so*|libpcre*.so*|libffi.so*)
      return 0
      ;;
    *)
      return 1
      ;;
  esac
}

bundle_linux_private_libs() {
  local bin="$1"
  local libdir="$2"
  local seen_file queue_file cur line soname path dest
  if ! command -v patchelf >/dev/null 2>&1; then
    echo "patchelf is required to bundle NetCDF/HDF5 into Linux packages" >&2
    exit 1
  fi
  mkdir -p "$libdir"
  seen_file="$(mktemp)"
  queue_file="$(mktemp)"
  printf '%s\n' "$bin" > "$queue_file"

  while [[ -s "$queue_file" ]]; do
    cur="$(head -n 1 "$queue_file")"
    tail -n +2 "$queue_file" > "${queue_file}.rest"
    mv "${queue_file}.rest" "$queue_file"

    while IFS= read -r line; do
      # Only "name => path" rows — skip the bare ld-linux interpreter line.
      [[ "$line" == *"=>"* ]] || continue
      soname="$(awk '{print $1}' <<<"$line")"
      path="$(awk '{print $3}' <<<"$line")"
      soname="$(basename "$soname")"
      [[ -n "$soname" ]] || continue
      linux_keep_on_system "$soname" && continue
      if grep -Fxq -- "$soname" "$seen_file" 2>/dev/null; then
        continue
      fi
      echo "$soname" >> "$seen_file"
      if [[ -z "$path" || "$path" == "not" || ! -f "$path" ]]; then
        echo "missing required library for packaging: $soname" >&2
        exit 1
      fi
      dest="${libdir}/${soname}"
      cp -L "$path" "$dest"
      chmod 0755 "$dest"
      echo "$dest" >> "$queue_file"
    done < <(ldd "$cur" 2>/dev/null || true)
  done

  patchelf --set-rpath '$ORIGIN/../lib/scidata-studio' "$bin"
  find "$libdir" -maxdepth 1 -type f -name '*.so*' -print0 \
    | while IFS= read -r -d '' dest; do
      patchelf --set-rpath '$ORIGIN' "$dest"
    done

  echo "Bundled private libs into ${libdir}:"
  ls -lh "$libdir"
  if ! ldd "$bin" | awk '
    /libnetcdf\.so|libhdf5|libxml2\.so/ {
      if ($0 ~ /not found/) { bad=1; print }
      else if ($3 ~ /scidata-studio\//) { ok=1 }
      else { print "unexpected resolution:", $0; bad=1 }
    }
    END { exit bad || !ok }
  '; then
    echo "bundled NetCDF stack did not resolve via RPATH" >&2
    ldd "$bin" >&2 || true
    exit 1
  fi

  rm -f "$seen_file" "$queue_file" "${queue_file}.rest"
}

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
    "$PKGROOT/usr/lib/scidata-studio" \
    "$PKGROOT/usr/share/icons/hicolor/256x256/apps" \
    "$PKGROOT/usr/share/icons/hicolor/128x128/apps" \
    "$PKGROOT/usr/share/icons/hicolor/64x64/apps" \
    "$PKGROOT/usr/share/icons/hicolor/48x48/apps" \
    "$PKGROOT/usr/share/icons/hicolor/32x32/apps" \
    "$PKGROOT/usr/share/pixmaps"
  install -m 0755 "$BIN" "$PKGROOT/usr/bin/scidata-studio"
  bundle_linux_private_libs \
    "$PKGROOT/usr/bin/scidata-studio" \
    "$PKGROOT/usr/lib/scidata-studio"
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

# Bundle non-system dylibs into Frameworks/ and rewrite install names.
# Compatible with macOS /bin/bash 3.2 (no associative arrays).
bundle_macos_dylibs() {
  local bin="$1"
  local fw="$2"
  local seen_file queue_file cur dep base dest
  seen_file="$(mktemp)"
  queue_file="$(mktemp)"
  printf '%s\n' "$bin" > "$queue_file"

  while [[ -s "$queue_file" ]]; do
    cur="$(head -n 1 "$queue_file")"
    tail -n +2 "$queue_file" > "${queue_file}.rest"
    mv "${queue_file}.rest" "$queue_file"

    otool -L "$cur" 2>/dev/null | awk 'NR>1 {print $1}' | while IFS= read -r dep; do
      [[ -z "$dep" || "$dep" != /* ]] && continue
      case "$dep" in
        /System/*|/usr/lib/*) continue ;;
      esac
      [[ -f "$dep" ]] || continue
      base="$(basename "$dep")"
      dest="${fw}/${base}"
      if ! grep -Fxq -- "$dep" "$seen_file" 2>/dev/null; then
        echo "$dep" >> "$seen_file"
        if [[ ! -f "$dest" ]]; then
          cp -L "$dep" "$dest"
          chmod u+w "$dest" || true
        fi
        echo "$dest" >> "$queue_file"
      fi
      install_name_tool -change "$dep" "@executable_path/../Frameworks/${base}" "$cur" 2>/dev/null || true
    done
  done

  # Rewrite ids / inner references for every bundled library.
  # Avoid nullglob/arrays for bash 3.2 portability.
  find "$fw" -type f \( -name '*.dylib' -o -name '*.so' \) 2>/dev/null | while IFS= read -r dest; do
    base="$(basename "$dest")"
    install_name_tool -id "@executable_path/../Frameworks/${base}" "$dest" 2>/dev/null || true
    otool -L "$dest" 2>/dev/null | awk 'NR>1 {print $1}' | while IFS= read -r dep; do
      [[ -z "$dep" || "$dep" != /* ]] && continue
      case "$dep" in
        /System/*|/usr/lib/*) continue ;;
      esac
      base="$(basename "$dep")"
      if [[ -f "${fw}/${base}" ]]; then
        install_name_tool -change "$dep" "@executable_path/../Frameworks/${base}" "$dest" 2>/dev/null || true
      fi
    done
  done

  rm -f "$seen_file" "$queue_file" "${queue_file}.rest"
}

bundle_macos_dylibs "${MACOS_DIR}/scidata-studio" "$FRAMEWORKS_DIR"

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
