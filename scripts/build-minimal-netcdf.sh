#!/usr/bin/env bash
# Build a shared libnetcdf against system HDF5 with DAP/XML/NCZarr disabled.
# Used by Linux release packaging so we do not pull libxml2 (SONAME breaks on
# Ubuntu 25.10+/26.04) into the installer.
set -euo pipefail

PREFIX="${1:-${NETCDF_PREFIX:-$HOME/netcdf-minimal}}"
VERSION="${NETCDF_VERSION:-4.9.2}"
SRC_ROOT="${NETCDF_SRC_ROOT:-${RUNNER_TEMP:-/tmp}/netcdf-c-src}"
JOBS="${CMAKE_BUILD_PARALLEL_LEVEL:-$(nproc 2>/dev/null || echo 2)}"

mkdir -p "$SRC_ROOT" "$PREFIX"
ARCHIVE="$SRC_ROOT/netcdf-c-${VERSION}.tar.gz"
SRC="$SRC_ROOT/netcdf-c-${VERSION}"

if [[ ! -d "$SRC" ]]; then
  curl -fsSL \
    "https://github.com/Unidata/netcdf-c/archive/refs/tags/v${VERSION}.tar.gz" \
    -o "$ARCHIVE"
  tar -xzf "$ARCHIVE" -C "$SRC_ROOT"
fi

rm -rf "$SRC/build"
mkdir -p "$SRC/build"
cd "$SRC/build"

cmake .. \
  -DCMAKE_INSTALL_PREFIX="$PREFIX" \
  -DCMAKE_BUILD_TYPE=Release \
  -DBUILD_SHARED_LIBS=ON \
  -DENABLE_HDF5=ON \
  -DENABLE_DAP=OFF \
  -DENABLE_BYTERANGE=OFF \
  -DENABLE_LIBXML2=OFF \
  -DENABLE_NCZARR=OFF \
  -DENABLE_NCZARR_FILTERS=OFF \
  -DENABLE_TESTS=OFF \
  -DENABLE_EXAMPLES=OFF \
  -DBUILD_UTILITIES=OFF \
  -DCMAKE_C_COMPILER="${CC:-gcc}" \
  -DCMAKE_CXX_COMPILER="${CXX:-g++}"

cmake --build . --parallel "$JOBS"
cmake --install .

# Sanity: no libxml2 in the link line.
if ldd "$PREFIX/lib/libnetcdf.so" | grep -E 'libxml2\.so'; then
  echo "minimal netcdf unexpectedly links libxml2" >&2
  ldd "$PREFIX/lib/libnetcdf.so" >&2
  exit 1
fi

echo "NETCDF_DIR=$PREFIX"
echo "Minimal NetCDF installed to $PREFIX"
ls -lh "$PREFIX/lib"/libnetcdf.so*
