# Changelog

[English](CHANGELOG.md) | [简体中文](CHANGELOG.zh-CN.md)

All notable changes to SciData Studio are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Scientific console UI: branded empty hero, teal instrument palette, Catalog / Inspect / Visualize workflow
- Settings dialog (language, theme, version); progressive open → inspect → plot-on-demand flow
- Optional `netcdf` / `hdf5` Cargo features (default on); Demo + GRIB always available
- Windows / macOS local build notes and GitHub Actions CI (`ubuntu` / `macos` / `windows`, compile only — no versioned releases yet)
- Bilingual project docs: English-default `README.md` / `CHANGELOG.md` with Chinese counterparts
- File drag-and-drop import; **Enter path** dialog when the system picker is unavailable
- Open/save via `rfd` (OS native / xdg-desktop-portal); `scripts/env.sh` can start a session D-Bus for portal on VMs
- Heatmap colorbar picker with curated defaults (viridis / plasma / inferno / magma / cividis / turbo / coolwarm)
- 1D plots: Line/Scatter type switch and X-axis dimension picker; indexed dims steppable in the inspector
- Large 2D fields: automatic display stride (~1M cells) plus NetCDF/HDF5 hyperslab reads

### Added

- Close individual files (catalog ×), Close all, and Close workspace without disturbing unrelated open files; opening a workspace merges into the session

### Fixed

- Opening a second file no longer replaces the first (Demo reader used a shared dataset id / overly broad path match)
- Visualize chart-type buttons show a selected (primary) state for the active plot kind

### Changed

- Empty start is workspace-first: center CTAs are Open file / Open workspace, with a persisted recent list
- Merged “Open many” into Open files (multi-select); keep Open workspace as the session restore action
- IDE-style layout from launch: toolbar + sidebar + content; empty content shows version/about and recent. Double-click opens a data tab; plot and compare each open their own tabs
- Plot actions (Heatmap / Line / Contour / …) stay off the global chrome bar
- Removed auto-load Demo and the Load Demo toolbar action from the desktop UI

### Fixed

- Contour overlays use the `contour` crate (d3-contour), Chaikin densify, Xiaolin Wu antialiased strokes, and rim filtering so isolines stay smooth without a domain-edge frame
- Open file falls back to Enter path when Linux has no portal/zenity backend
- Export is a dropdown: choose CSV or PNG; each opens one save dialog

## [0.1.0] - 2026-12-14

### Added

- Initial SciData Studio desktop workspace (Rust + GPUI Kit)
- Dataset browser, variable inspector, plot workspace, and dimension slicing
- Format adapters for NetCDF, HDF5, GRIB, and built-in Demo WRF data
- CPU plot engine: line charts and heatmaps with colorbars
- CSV and plot-image export entry points
- English / 简体中文 UI strings with system-locale default
- Light / dark themes with system-appearance default and toolbar cycling

### Fixed

- Heatmap color scale locked to the full time-series min/max so time steps stay comparable
