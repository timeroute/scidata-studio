export HDF5_DIR="/tmp/hdf5-prefix"
export CPATH="$HDF5_DIR/include:${CPATH:-}"
export LIBRARY_PATH="$HDF5_DIR/lib:${LIBRARY_PATH:-}"
