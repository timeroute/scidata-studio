//! Cross-platform file dialogs via [`rfd`].
//!
//! - Windows / macOS: OS native dialogs
//! - Linux: `xdg-desktop-portal` (rfd default); rfd itself may fall back to
//!   zenity — this crate does not spawn zenity
//!
//! When Linux looks to have neither a session bus nor zenity on `PATH`, open
//! returns [`PickOutcomeMulti::Unavailable`] so the UI can show an error and
//! fall back to drag-and-drop.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Open the system file manager and try to select `path` (or its parent folder).
pub fn reveal_in_file_manager(path: &Path) -> Result<(), String> {
    let path = if path.exists() {
        path.to_path_buf()
    } else if let Some(parent) = path.parent().filter(|p| p.exists()) {
        parent.to_path_buf()
    } else {
        return Err(format!("path does not exist: {}", path.display()));
    };

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .args(["-R", &path.display().to_string()])
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    #[cfg(target_os = "windows")]
    {
        // explorer /select,path — path must not be quoted oddly; use absolute.
        let arg = format!("/select,{}", path.display());
        Command::new("explorer")
            .arg(arg)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    #[cfg(target_os = "linux")]
    {
        // Prefer FileManager1.ShowItems so the file is selected when supported.
        let uri = path_to_file_uri(&path);
        let shown = Command::new("dbus-send")
            .args([
                "--session",
                "--dest=org.freedesktop.FileManager1",
                "--type=method_call",
                "/org/freedesktop/FileManager1",
                "org.freedesktop.FileManager1.ShowItems",
                &format!("array:string:{uri}"),
                "string:",
            ])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if shown {
            return Ok(());
        }
        let folder = if path.is_dir() {
            path
        } else {
            path.parent().map(Path::to_path_buf).unwrap_or(path)
        };
        Command::new("xdg-open")
            .arg(&folder)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = path;
        Err("reveal in file manager is not supported on this platform".into())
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

/// Multi-select scientific files (also used for the primary Open file action).
pub fn pick_open_files(title: &str) -> PickOutcomeMulti {
    #[cfg(target_os = "linux")]
    if !linux_picker_likely_available() {
        return PickOutcomeMulti::Unavailable(
            "No file dialog backend (need xdg-desktop-portal or zenity)",
        );
    }
    match rfd::FileDialog::new()
        .set_title(title)
        .pick_files()
    {
        Some(paths) if !paths.is_empty() => PickOutcomeMulti::Paths(paths),
        Some(_) | None => PickOutcomeMulti::Cancelled,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickOutcomeMulti {
    Paths(Vec<PathBuf>),
    Cancelled,
    Unavailable(&'static str),
}

#[cfg(target_os = "linux")]
fn linux_picker_likely_available() -> bool {
    which("zenity").is_some() || portal_desktop_available()
}

/// rfd talks to the desktop portal. A session bus alone is not enough.
#[cfg(target_os = "linux")]
fn portal_desktop_available() -> bool {
    if !session_bus_usable() {
        return false;
    }
    Command::new("dbus-send")
        .args([
            "--session",
            "--print-reply",
            "--dest=org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus.NameHasOwner",
            "string:org.freedesktop.portal.Desktop",
        ])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .is_some_and(|out| String::from_utf8_lossy(&out.stdout).contains("boolean true"))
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
fn path_to_file_uri(path: &Path) -> String {
    let abs = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let raw = abs.to_string_lossy();
    let encoded: String = raw
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect();
    format!("file://{encoded}")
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
