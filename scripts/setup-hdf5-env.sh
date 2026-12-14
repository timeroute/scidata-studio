#!/usr/bin/env bash
set -euo pipefail

PREFIX="${HDF5_PREFIX:-/tmp/hdf5-prefix}"
mkdir -p "$PREFIX/include" "$PREFIX/lib"

if [[ -f /usr/include/hdf5/serial/hdf5.h ]]; then
  ln -sfn /usr/include/hdf5/serial/* "$PREFIX/include/"
elif [[ -f /usr/include/hdf5.h ]]; then
  ln -sfn /usr/include/hdf5.h "$PREFIX/include/hdf5.h"
  ln -sfn /usr/include/H5*.h "$PREFIX/include/" 2>/dev/null || true
else
  echo "hdf5 headers not found; install libhdf5-dev" >&2
  exit 1
fi

if [[ -e /usr/lib/x86_64-linux-gnu/libhdf5_serial.so ]]; then
  ln -sfn /usr/lib/x86_64-linux-gnu/libhdf5_serial.so "$PREFIX/lib/libhdf5.so"
elif [[ -e /usr/lib/libhdf5.so ]]; then
  ln -sfn /usr/lib/libhdf5.so "$PREFIX/lib/libhdf5.so"
fi

cat > scripts/env.sh <<EOF
export HDF5_DIR="$PREFIX"
export CPATH="\$HDF5_DIR/include:\${CPATH:-}"
export LIBRARY_PATH="\$HDF5_DIR/lib:\${LIBRARY_PATH:-}"
EOF

echo "HDF5_DIR=$PREFIX"
echo "Run: source scripts/env.sh"
