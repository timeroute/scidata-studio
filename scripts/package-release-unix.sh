#!/usr/bin/env bash
# Package SciData Studio for Linux (.deb + .rpm) or macOS (.tar.gz).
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
rm -rf dist/pkgroot "dist/scidata-studio-${VERSION}-${ASSET}"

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
  mkdir -p "$PKGROOT/usr/bin"
  install -m 0755 "$BIN" "$PKGROOT/usr/bin/scidata-studio"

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
  ls -lh dist/*."${NFPM_ARCH}".deb dist/*."${NFPM_ARCH}".rpm 2>/dev/null \
    || ls -lh dist/*.deb dist/*.rpm
  exit 0
fi

# --- macOS portable archive ---
NAME="scidata-studio-${VERSION}-${ASSET}"
STAGE="dist/${NAME}"
mkdir -p "$STAGE/bin" "$STAGE/lib"

cp "$BIN" "$STAGE/bin/scidata-studio"
chmod +x "$STAGE/bin/scidata-studio"

for f in README.md README.zh-CN.md CHANGELOG.md CHANGELOG.zh-CN.md; do
  [[ -f "$f" ]] && cp "$f" "$STAGE/"
done

cat > "$STAGE/README-PACKAGE.txt" <<EOF
SciData Studio ${VERSION} (${ASSET})

Contents:
  bin/scidata-studio   main executable
  lib/                 bundled NetCDF / HDF5 (and related) shared libraries
  scidata-studio       launcher (sets library path)

Prefer: ./scidata-studio

Website: https://timeroute.github.io/scidata-studio/
EOF

if command -v dylibbundler >/dev/null 2>&1; then
  dylibbundler -od -b \
    -x "$STAGE/bin/scidata-studio" \
    -d "$STAGE/lib" \
    -p "@executable_path/../lib/"
else
  echo "dylibbundler not found; shipping binary without bundled dylibs" >&2
fi

cat > "$STAGE/scidata-studio" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")" && pwd)"
export DYLD_LIBRARY_PATH="${ROOT}/lib${DYLD_LIBRARY_PATH:+:$DYLD_LIBRARY_PATH}"
exec "${ROOT}/bin/scidata-studio" "$@"
EOF
chmod +x "$STAGE/scidata-studio"

ARCHIVE="dist/${NAME}.tar.gz"
tar -C dist -czf "$ARCHIVE" "$NAME"
ls -lh "$ARCHIVE"
