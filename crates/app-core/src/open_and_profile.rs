//! Open files without a trusted suffix, and plot a GNSS-RO profile on Y.

use std::path::{Path, PathBuf};

use plot_core::PlotKind;

use crate::{AppSession, LineAxis};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/data/wetpf2_profile.nc")
}

fn copy_without_suffix(dir: &Path) -> PathBuf {
    let dest = dir.join("wetPf2_C2E1.2026.355.00.00.R14_0001.0001");
    std::fs::copy(fixture(), &dest).expect("copy profile fixture");
    dest
}

#[test]
fn opens_netcdf_without_suffix_and_rejects_unreadable_files() {
    let tmp = std::env::temp_dir().join(format!("scidata-open-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let unsuffixed = copy_without_suffix(&tmp);
    let junk = tmp.join("notes.txt");
    std::fs::write(&junk, b"not a scientific dataset").unwrap();

    let mut session = AppSession::new();
    let id = session
        .open_path(&unsuffixed)
        .expect("NetCDF without a suffix should open");
    let ds = session.dataset(id).expect("opened dataset");
    assert!(ds.variable("Temp").is_some());
    assert!(ds.variable("MSL_alt").is_some());

    let err = session
        .open_path(&junk)
        .expect_err("plain text should fail to parse");
    let message = format!("{err:#}");
    assert!(
        message.contains("notes.txt") || message.to_ascii_lowercase().contains("parse"),
        "parse failure should be reported, got {message}"
    );

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn gnssro_temp_profile_defaults_to_height_on_y_and_can_swap_axes() {
    let mut session = AppSession::new();
    let id = session.open_path(&fixture()).expect("open profile");
    let idx = session
        .create_plot_for_variable(id, "Temp", PlotKind::Line)
        .expect("create profile plot");
    let plot = session.plots()[idx].clone();
    assert_eq!(plot.x_source.as_deref(), Some("Temp"));
    assert_eq!(plot.y_source.as_deref(), Some("MSL_alt"));

    let array = session.load_plot_array(&plot).expect("assemble profile");
    assert_eq!(array.variable, "MSL_alt");
    assert_eq!(array.len(), 768);
    assert_eq!(array.coordinates[0].name, "Temp");
    assert!(array.coordinates[0].values.iter().any(|v| v.is_finite()));
    assert!(array.values.iter().any(|v| v.is_finite()));

    session
        .set_line_axis_source(LineAxis::X, "MSL_alt")
        .expect("set X to height");
    session
        .set_line_axis_source(LineAxis::Y, "Temp")
        .expect("set Y to temperature");
    let swapped = session.active_plot().cloned().expect("active plot");
    assert_eq!(swapped.x_source.as_deref(), Some("MSL_alt"));
    assert_eq!(swapped.y_source.as_deref(), Some("Temp"));
    let swapped_array = session
        .load_plot_array(&swapped)
        .expect("assemble swapped profile");
    assert_eq!(swapped_array.variable, "Temp");
    assert_eq!(swapped_array.coordinates[0].name, "MSL_alt");
}
