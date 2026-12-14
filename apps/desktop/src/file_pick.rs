//! Native file pickers with Linux fallbacks for headless / VM desktops.
//!
//! `rfd` on Linux prefers xdg-desktop-portal (needs a session D-Bus). When the
//! portal is unavailable it falls back to zenity; if zenity is also missing the
//! call returns `None` with only a log line — indistinguishable from cancel.
//! This module tries zenity first on Linux so failures are explicit, then rfd.

use std::path::PathBuf;
use std::process::Command;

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
    {
        match zenity_open(title) {
            Zenity::Ok(path) => return PickOutcome::Path(path),
            Zenity::Cancelled => return PickOutcome::Cancelled,
            Zenity::Missing => {}
            Zenity::Failed(msg) => {
                tracing::warn!(%msg, "zenity open failed; trying rfd");
            }
        }
    }

    let path = rfd::FileDialog::new()
        .set_title(title)
        .add_filter("Scientific data", SCI_EXTENSIONS)
        .pick_file();

    match path {
        Some(path) => PickOutcome::Path(path),
        None => {
            // On Linux we only reach rfd when zenity was missing/broken. A bare
            // `None` is usually a silent portal failure — surface the path dialog.
            #[cfg(target_os = "linux")]
            {
                return PickOutcome::Unavailable(
                    "No file dialog backend (install zenity or xdg-desktop-portal)",
                );
            }
            #[cfg(not(target_os = "linux"))]
            {
                PickOutcome::Cancelled
            }
        }
    }
}

pub fn pick_save_file(title: &str, file_name: &str) -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        match zenity_save(title, file_name) {
            Zenity::Ok(path) => return Some(path),
            Zenity::Cancelled => return None,
            Zenity::Missing | Zenity::Failed(_) => {}
        }
    }

    rfd::FileDialog::new()
        .set_title(title)
        .set_file_name(file_name)
        .save_file()
}

#[cfg(target_os = "linux")]
enum Zenity {
    Ok(PathBuf),
    Cancelled,
    Missing,
    Failed(String),
}

#[cfg(target_os = "linux")]
fn zenity_open(title: &str) -> Zenity {
    if which("zenity").is_none() {
        return Zenity::Missing;
    }
    let mut cmd = Command::new("zenity");
    cmd.args([
        "--file-selection",
        "--title",
        title,
        "--file-filter",
        "Scientific data (*.nc *.nc4 *.h5 *.hdf5 *.grib *.grb *.grib2 *.grb2) | *.nc *.nc4 *.h5 *.hdf5 *.grib *.grb *.grib2 *.grb2",
        "--file-filter",
        "All files | *",
    ]);
    run_zenity(cmd)
}

#[cfg(target_os = "linux")]
fn zenity_save(title: &str, file_name: &str) -> Zenity {
    if which("zenity").is_none() {
        return Zenity::Missing;
    }
    let mut cmd = Command::new("zenity");
    cmd.args([
        "--file-selection",
        "--save",
        "--confirm-overwrite",
        "--title",
        title,
        "--filename",
        file_name,
    ]);
    run_zenity(cmd)
}

#[cfg(target_os = "linux")]
fn run_zenity(mut cmd: Command) -> Zenity {
    match cmd.output() {
        Ok(out) => {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if text.is_empty() {
                    Zenity::Cancelled
                } else {
                    Zenity::Ok(PathBuf::from(text))
                }
            } else if out.status.code() == Some(1) {
                Zenity::Cancelled
            } else {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                Zenity::Failed(if err.is_empty() {
                    format!("zenity exited {:?}", out.status.code())
                } else {
                    err
                })
            }
        }
        Err(err) => {
            if err.kind() == std::io::ErrorKind::NotFound {
                Zenity::Missing
            } else {
                Zenity::Failed(err.to_string())
            }
        }
    }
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
