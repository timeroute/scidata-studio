export HDF5_DIR="/tmp/hdf5-prefix"
export CPATH="$HDF5_DIR/include:${CPATH:-}"
export LIBRARY_PATH="$HDF5_DIR/lib:${LIBRARY_PATH:-}"

# Software Vulkan (lavapipe) for headless / VM desktops without a GPU.
if [[ -f /usr/share/vulkan/icd.d/lvp_icd.json ]]; then
  export VK_ICD_FILENAMES="${VK_ICD_FILENAMES:-/usr/share/vulkan/icd.d/lvp_icd.json}"
fi
export LIBGL_ALWAYS_SOFTWARE="${LIBGL_ALWAYS_SOFTWARE:-1}"
