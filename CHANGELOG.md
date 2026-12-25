# Changelog

[English](CHANGELOG.md) | [简体中文](CHANGELOG.zh-CN.md)

All notable changes to SciData Studio are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.2] - 2026-12-25

Workbench readability, plot correctness, and data-path fixes since 0.1.1.

### Changed

- Data-tab variable cards show compact metadata and omit empty Fill, Scale, and Offset
- Sidebar file details sit in one readable row per field, and the expanded file follows the active data tab
- File sidebar and plot inspector widths can be dragged
- Compare pickers name the left and right plots; welcome steps read as one quiet line
- Removing a sidebar file is labeled Remove from list, distinct from Close
- Heatmap rendering looks up each axis once per pixel row and column
- Application icon is a circle with a transparent background

### Fixed

- File modification times display as a calendar date and clock time
- Heatmaps on grid indexes no longer draw stray coastline strokes, and axis ticks are labeled
- Color-scale captions name the range held across times when stats describe the current slice
- A coordinate plotted on its own axis defaults to Index on X instead of a diagonal
- Plots without a time dimension hide the time stepper and Play
- Compare draws each pane on its own axis range
- Heatmap axis and colorbar ticks stay inside the plotted range
- Line-plot ticks stay inside the frame
- At the minimum window size, the plot caption stays above the status bar and the inspector scrolls
- The status bar shows the error in place of Ready
- Secondary text uses the theme foreground so dark-theme labels stay readable
- Opening a real file no longer substitutes synthetic demo data
- GRIB and concatenated All/Range time selections report an error when the full series cannot be read
- Concatenated datasets use concat_time so a native time dimension stays readable
- Preferences and sidebar connection history share one config directory
- Compare writes the right-hand color scale back to the session

## [0.1.1] - 2026-12-23

Workbench refresh after the first public release.

### Changed

- Workbench chrome uses GPUI Kit theme tokens and standard components: TabBar, StatusBar, Dialog settings, DescriptionList metadata, Tag format labels, and selected Button states
- Welcome screen keeps the brand-first layout and restores the quiet Open / Inspect / Plot steps
- Plot raster chrome follows the active light/dark theme
- Plot and Compare panes size the rendered field to the available view
- Open accepts any file suffix and reports a parse error when the file cannot be read
- Line and scatter plots choose the X and Y series from dropdowns, including a height axis for profile data
- Website download button follows the visitor's OS and CPU; the site language follows the browser locale
- Website SEO: sitemap, schema, and Search Console verification

### Fixed

- Settings language and theme choices apply immediately
- Compare time stepping, the plot footer, and the status bar stay on the same time index, including when Left and Right use the same plot
- Colorbar tick labels stay distinct when the value range is narrow
- Sidebar file metadata stays readable in the narrow connection list
- NetCDF slices keep the last sample on each selected axis

## [0.1.0] - 2026-12-18

First public GitHub release of the current workbench.

### Fixed

- Linux `.deb` / `.rpm` target Ubuntu 24.04+ and Fedora 40+; vendor only NetCDF/HDF5 (minimal NetCDF without libxml2/DAP) under `/usr/lib/scidata-studio`, with no hard Depends/Requires (RPM AutoReq disabled)

### Added

- Plot zoom (scroll wheel), Shift-drag pan, and Reset view; colorbar tick labels with stronger contrast
- Dual-pane Compare tab with linked time stepping; Left|Right picker columns stay side-by-side
- Geographic coastline basemap on lat/lon heatmaps
- Vector-speed plots with quiver arrow overlay (U/V)
- Richer GRIB listing (up to 4096 messages, param/level grouping into time series, lat/lon dims)
- Multi-file **Concat time** virtual dataset along a shared variable
- Apache-2.0 `LICENSE` file
- Application icon (teal “S” / data-grid mark) with `.icns` / `.ico` / hicolor PNGs for packaged installers and the website favicon
- Multi-platform release packages via `.github/workflows/release.yml`:
  - Linux **`.deb` / `.rpm`** for **x86_64 (amd64)** and **aarch64 (arm64)**
  - macOS **`.dmg`** (`.app` inside) for Apple Silicon and Intel
  - Windows installer **`.exe`** (Inno Setup) for x86_64 and ARM64
- GitHub Pages site under `docs/` (EN/中文) with product gallery
- `scidata-bench-metrics` release harness and published CPU/RSS highlights
- Scientific console UI: branded empty hero, teal instrument palette, Catalog / Inspect / Visualize workflow
- Settings dialog (language, theme, version); progressive open → inspect → plot-on-demand flow
- Optional `netcdf` / `hdf5` Cargo features (default on); Demo + GRIB always available
- Windows / macOS local build notes and GitHub Actions CI (`ubuntu` / `macos` / `windows`)
- Bilingual project docs: English-default `README.md` / `CHANGELOG.md` with Chinese counterparts
- File drag-and-drop import when the system picker is unavailable
- Open/save via `rfd` (OS native / xdg-desktop-portal); `scripts/env.sh` can start a session D-Bus for portal on VMs
- Heatmap colorbar picker with curated defaults (viridis / plasma / inferno / magma / cividis / turbo / coolwarm)
- 1D plots: Line/Scatter type switch and X-axis dimension picker; indexed dims steppable in the inspector
- Large 2D fields: automatic display stride (~1M cells) plus NetCDF/HDF5 hyperslab reads

### Added

- Close individual files (catalog ×) or Close all without disturbing unrelated open files

### Fixed

- Opening a second file no longer replaces the first (Demo reader used a shared dataset id / overly broad path match)
- Visualize chart-type buttons show a selected (primary) state for the active plot kind

### Changed

- Removed the workspace save/restore concept; open files and sidebar connections only
- Removed Enter path; open via system file picker or drag-and-drop only
- Empty start is toolbar + sidebar + content; content shows version/about only (no Recent panel)
- Sidebar persists every opened-file connection; Close file keeps the entry, Remove deletes it; double-click or context Open loads the file
- Merged “Open many” into Open files (multi-select)
- IDE-style layout from launch: toolbar + sidebar + content; empty content shows version/about. Double-click / Open opens a data tab; plot and compare each open their own tabs
- Plot actions (Heatmap / Line / Contour / …) stay off the global chrome bar
- Removed auto-load Demo and the Load Demo toolbar action from the desktop UI

### Fixed

- Contour overlays use the `contour` crate (d3-contour), Chaikin densify, Xiaolin Wu antialiased strokes, and rim filtering so isolines stay smooth without a domain-edge frame
- Open file shows a clear error (and relies on drag-and-drop) when Linux has no portal/zenity backend
- Export is a dropdown: choose CSV or PNG; each opens one save dialog
- Heatmap color scale locked to the full time-series min/max so time steps stay comparable
- Initial SciData Studio desktop workspace (Rust + GPUI Kit), format adapters, CPU plot engine, bilingual UI, and light/dark themes
