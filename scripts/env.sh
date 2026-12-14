export HDF5_DIR="/tmp/hdf5-prefix"
export CPATH="$HDF5_DIR/include:${CPATH:-}"
export LIBRARY_PATH="$HDF5_DIR/lib:${LIBRARY_PATH:-}"

# Software Vulkan (lavapipe) for headless / VM desktops without a GPU.
if [[ -f /usr/share/vulkan/icd.d/lvp_icd.json ]]; then
  export VK_ICD_FILENAMES="${VK_ICD_FILENAMES:-/usr/share/vulkan/icd.d/lvp_icd.json}"
fi
export LIBGL_ALWAYS_SOFTWARE="${LIBGL_ALWAYS_SOFTWARE:-1}"

# Session D-Bus for xdg-desktop-portal file dialogs (rfd). Zenity is the
# fallback when the portal bus is missing — install `zenity` on minimal VMs.
if [[ -z "${XDG_RUNTIME_DIR:-}" ]]; then
  export XDG_RUNTIME_DIR="/run/user/$(id -u)"
fi
mkdir -p "$XDG_RUNTIME_DIR" 2>/dev/null || true

need_dbus=0
if [[ -z "${DBUS_SESSION_BUS_ADDRESS:-}" ]]; then
  need_dbus=1
elif [[ "${DBUS_SESSION_BUS_ADDRESS}" == unix:path=* ]]; then
  bus_path="${DBUS_SESSION_BUS_ADDRESS#unix:path=}"
  bus_path="${bus_path%%,*}"
  [[ -S "$bus_path" ]] || need_dbus=1
fi
if [[ "$need_dbus" -eq 1 ]] && command -v dbus-launch >/dev/null 2>&1; then
  # shellcheck disable=SC2046
  eval "$(dbus-launch --sh-syntax)"
fi
