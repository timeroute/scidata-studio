//! Cross-platform file dialogs via [`rfd`].
//!
//! - Windows / macOS: OS native dialogs
//! - Linux: `xdg-desktop-portal` (rfd default); rfd itself may fall back to
//!   zenity — this crate does not spawn zenity
//!
//! When Linux looks to have neither a session bus nor zenity on `PATH`, open
//! returns [`PickOutcome::Unavailable`] so the UI can offer Enter path / drop.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickOutcome {
    /// User selected a path.
    Path(PathBuf),
    /// User cancelled a working dialog.
    Cancelled,
    /// No usable dialog backend (show in-app path entry).
    Unavailable(&'static str),
}

const SCI_EXTENSIONS: &[&str] = &["nc", "nc4", "h5", "hdf5", "grib", "grb", "grib2", "grb2"];

pub fn pick_open_file(title: &str) -> PickOutcome {
    #[cfg(target_os = "linux")]
    if !linux_picker_likely_available() {
        return PickOutcome::Unavailable(
            "No file dialog backend (need xdg-desktop-portal or zenity)",
        );
    }

    match rfd::FileDialog::new()
        .set_title(title)
        .add_filter("Scientific data", SCI_EXTENSIONS)
        .pick_file()
    {
        Some(path) => PickOutcome::Path(path),
        None => PickOutcome::Cancelled,
    }
}

pub fn pick_save_file(title: &str, file_name: &str) -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    if !linux_picker_likely_available() {
        tracing::warn!("save dialog unavailable: no portal bus or zenity");
        return None;
    }

    rfd::FileDialog::new()
        .set_title(title)
        .set_file_name(file_name)
        .save_file()
}

pub fn pick_workspace_file(title: &str) -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    if !linux_picker_likely_available() {
        return None;
    }
    rfd::FileDialog::new()
        .set_title(title)
        .add_filter("Workspace", &["json"])
        .pick_file()
}

pub fn pick_open_files(title: &str) -> Vec<PathBuf> {
    #[cfg(target_os = "linux")]
    if !linux_picker_likely_available() {
        return Vec::new();
    }
    rfd::FileDialog::new()
        .set_title(title)
        .add_filter("Scientific data", SCI_EXTENSIONS)
        .pick_files()
        .unwrap_or_default()
}

#[cfg(target_os = "linux")]
fn linux_picker_likely_available() -> bool {
    session_bus_usable() || which("zenity").is_some()
}

#[cfg(target_os = "linux")]
fn session_bus_usable() -> bool {
    if let Ok(addr) = std::env::var("DBUS_SESSION_BUS_ADDRESS") {
        if let Some(path) = unix_path_from_dbus_addr(&addr) {
            return Path::new(path).exists();
        }
        return !addr.is_empty();
    }
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(|dir| PathBuf::from(dir).join("bus").exists())
        .unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn unix_path_from_dbus_addr(addr: &str) -> Option<&str> {
    let rest = addr.strip_prefix("unix:path=")?;
    Some(rest.split(',').next().unwrap_or(rest))
}

#[cfg(target_os = "linux")]
fn which(bin: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths).find_map(|dir| {
            let candidate = dir.join(bin);
            candidate.is_file().then_some(candidate)
        })
    })
}
