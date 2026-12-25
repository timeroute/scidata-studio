# SciData Studio

[English](README.md) | [简体中文](README.zh-CN.md) | [Website](https://timeroute.github.io/scidata-studio/)

Cross-platform desktop app for scientific data analysis and visualization. Built for weather and earth-science workflows: **NetCDF / HDF5 / GRIB** I/O, multidimensional slicing, and a standalone plot engine (1-D line charts and 2-D heatmaps).

Stack: **Rust + GPUI Kit + dedicated Plot Engine** (CPU rendering today, wgpu reserved).

<p align="center">
  <img src="docs/screenshots/en-light-home.png" alt="SciData Studio welcome screen (English, light theme)" width="920">
</p>

## Screenshots

English UI shots below. For the Chinese interface, see [README.zh-CN.md](README.zh-CN.md).

### Welcome — light / dark

| Light | Dark |
| --- | --- |
| ![Welcome light](docs/screenshots/en-light-home.png) | ![Welcome dark](docs/screenshots/en-dark-home.png) |

### Workflow — Data, Plot, Compare

| Data tab | Plot tab |
| --- | --- |
| ![Data tab](docs/screenshots/en-light-data.png) | ![Plot tab](docs/screenshots/en-light-plot.png) |

<p align="center">
  <img src="docs/screenshots/en-light-compare.png" alt="Compare tab with Left and Right plots (English, light)" width="920">
</p>

### Settings — language & theme

<p align="center">
  <img src="docs/screenshots/en-light-settings.png" alt="Settings dialog (English, light)" width="720">
</p>

## Features

- Desktop workbench: sidebar connections, Data / Plot tabs, plot settings panel (type, X/Y axes, colormap, slice, statistics); file sidebar and plot inspector widths can be dragged
- Welcome screen with Open, then Inspect and Plot; Settings applies language and theme immediately
- Dual-pane **Compare** with linked time stepping; **Concat time** builds a virtual multi-file time series
- Bilingual UI (English / 简体中文) and light / dark themes (follow system by default)
- Workflow: open files from the toolbar or drag them in, with any suffix → the Data tab opens automatically → click Plot on a variable card to open a Plot tab
- Formats: NetCDF (groups), HDF5 (named dims / coords), GRIB (parameter grouping + lat/lon when available), Demo
- Editable slices: All / Index / Range with stride
- Plots: line, scatter, heatmap, contour overlay; **vector speed** heatmap with quiver arrows; geographic **coastline** basemap on lat/lon axes
- Zoom (scroll), Shift-drag pan, Reset view; colorbar tick labels; cursor value probe; time stepping / play
- Stats (min/max/mean/NaN); persisted sidebar connections (Close keeps the entry; Remove deletes it)
- CSV (with coordinates) and PNG export
- Lean CPU path (v0.1.0 release, sample `wrfout_demo.nc`): open ~5 ms, heatmap 960×640 ~58 ms, headless peak RSS ~19 MB; GUI with plot ~186 MB on this Linux/lavapipe VM — see [docs/metrics.md](docs/metrics.md)

## Performance

| Metric (release, Linux VM) | Typical |
| --- | --- |
| Open sample NetCDF | ~5 ms |
| Heatmap render 960×640 | ~58 ms |
| Line render 960×640 | ~2 ms |
| Headless peak RSS | ~19 MB |
| GUI RSS (idle → with T2 plot) | ~157 → ~186 MB |
| Release binary | ~51 MB |

```bash
cargo run -p scidata-studio --release --bin scidata-bench-metrics -- tests/data/wrfout_demo.nc
```

## Download

Prebuilt packages are attached to [GitHub Releases](https://github.com/timeroute/scidata-studio/releases) (starting with **v0.1.0**):

| Platform | Architectures | Package |
| --- | --- | --- |
| Linux | x86_64 (`amd64`), aarch64 (`arm64`) | `.deb` and `.rpm` |
| macOS | Apple Silicon (`aarch64`), Intel (`x86_64`) | `.dmg` |
| Windows | x86_64, ARM64 | installer `.exe` |

Linux examples:

```bash
# Debian / Ubuntu (x86_64)
sudo apt install ./scidata-studio_*_amd64.deb

# Debian / Ubuntu (ARM64)
sudo apt install ./scidata-studio_*_arm64.deb

# Fedora / RHEL-like (x86_64)
sudo dnf install ./scidata-studio-*-1.x86_64.rpm

# Fedora / RHEL-like (ARM64)
sudo dnf install ./scidata-studio-*-1.aarch64.rpm
```

Linux `.deb` / `.rpm` support **Ubuntu 24.04+** and **Fedora 40+** (and
compatible RHEL 9 / derivatives). Both formats vendor only NetCDF/HDF5 under
`/usr/lib/scidata-studio` (minimal NetCDF without libxml2/DAP) and declare
**no hard package Requires/Depends** for those libraries — RPM auto-deps are
disabled too — so SONAME renames on newer distros do not block `dnf`/`apt`
install. A Vulkan ICD (e.g. `mesa-vulkan-drivers`) is recommended.

Then launch with `scidata-studio`.

### China mirror (Gitee)

Mirror: [gitee.com/chinesejar/scidata-studio](https://gitee.com/chinesejar/scidata-studio).
Gitee can import git history but does **not** copy GitHub Release attachments.
This repo syncs installers with `scripts/sync-release-to-gitee.sh` from the
release workflow.

Configure on GitHub Settings → Secrets:

1. Secret: `GITEE_ACCESS_TOKEN` (Gitee PAT with release write access)
2. Optional variables: `GITEE_OWNER` / `GITEE_REPO` (default `chinesejar` / `scidata-studio`)

One-shot sync for an existing tag:

```bash
export GITEE_ACCESS_TOKEN=...
export TAG=v0.1.2
export ASSET_DIR=packages
./scripts/sync-release-to-gitee.sh
```

## Dependencies

### Rust

- Rust **1.85+** (recommended 1.100; see `rust-toolchain.toml`)

Default features enable **NetCDF** and **HDF5** (system libraries required). Demo + pure-Rust GRIB always build. To skip native formats:

```bash
cargo build -p scidata-studio --no-default-features
```

### Linux

```bash
sudo apt-get install -y \
  build-essential pkg-config clang cmake \
  libfontconfig1-dev libfreetype6-dev \
  libxkbcommon-dev libxkbcommon-x11-dev \
  libxcb-xkb-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
  libwayland-dev \
  libnetcdf-dev libhdf5-dev \
  mesa-vulkan-drivers
```

On Ubuntu, HDF5 headers live under `/usr/include/hdf5/serial`. Before building:

```bash
./scripts/setup-hdf5-env.sh
source scripts/env.sh
```

### macOS

```bash
brew install netcdf hdf5 pkg-config
export HDF5_DIR="$(brew --prefix hdf5)"
export NETCDF_DIR="$(brew --prefix netcdf)"
export PKG_CONFIG_PATH="$NETCDF_DIR/lib/pkgconfig:$HDF5_DIR/lib/pkgconfig:${PKG_CONFIG_PATH:-}"
cargo build -p scidata-studio --release
```

### Windows

Use [vcpkg](https://vcpkg.io/) (MSVC toolchain):

```powershell
vcpkg install hdf5:x64-windows netcdf-c:x64-windows
$env:HDF5_DIR = "$env:VCPKG_ROOT\installed\x64-windows"
$env:NETCDF_DIR = "$env:VCPKG_ROOT\installed\x64-windows"
$env:PATH = "$env:HDF5_DIR\bin;$env:PATH"
# Install a Vulkan SDK for GPUI linking, then:
cargo build -p scidata-studio --release
```

GitHub Actions builds Linux / macOS / Windows on every push to `main` (see `.github/workflows/ci.yml`). Tagged releases package installers via `.github/workflows/release.yml`.

## Run

```bash
source scripts/env.sh   # Linux: HDF5 prefix + lavapipe + session D-Bus when needed
cargo run -p scidata-studio
```

On GPU-less Linux, `scripts/env.sh` points at the lavapipe ICD automatically. File dialogs use OS natives via `rfd` (Windows / macOS dialogs; Linux `xdg-desktop-portal`). If the system picker is missing, drag files onto the window.

At launch the shell already shows toolbar, sidebar, and a workbench welcome. Typical flow:

1. Use the toolbar **Open files**, or drag a file onto the window — the suffix is not required; a parse error is shown if the file cannot be read. Opened paths stay in the sidebar connection list
2. Opening files (toolbar or drag-and-drop) automatically opens a **Data** tab; a saved connection can also be double-clicked / right-clicked **Open**. Right-click **Close file** unloads data but keeps the entry; **Remove** deletes the saved connection
3. Click **Plot** on a variable card in the Data tab to open a **Plot** tab; plot type, X/Y axes, colormap, slice, and statistics are in the panel on the right side of that tab
4. Step time with the previous/next controls when a plot exists
5. Use **Settings…** for language and theme
6. Use **Export ▾** to save CSV or a plot PNG

<p align="center">
  <img src="docs/screenshots/en-light-plot.png" alt="Heatmap plot with in-tab settings (English, light)" width="920">
</p>

### Generate a sample NetCDF

```bash
cargo run -p scidata-studio --bin scidata-gen-sample
# writes tests/data/wrfout_demo.nc
```

## Website

Static site in [`docs/`](docs/) (English + [中文](docs/zh/)), intended for **GitHub Pages**:

- After the first push, open the repo **Settings → Pages**
- Build and deployment: **GitHub Actions** (workflow [`.github/workflows/pages.yml`](.github/workflows/pages.yml))
- Site URL: https://timeroute.github.io/scidata-studio/  
  Chinese: https://timeroute.github.io/scidata-studio/zh/

## Layout

```text
apps/desktop          # GPUI Kit desktop app
docs/                 # GitHub Pages site + screenshots
crates/
  app-core            # session, open-file, plot documents
  data-core           # Dataset / Variable / Slice models
  data-processing     # slicing and downsampling
  data-cache          # slice cache
  format-*            # NetCDF / HDF5 / GRIB / Demo adapters
  plot-*              # plot core, line, heatmap, interaction state
  render-*            # render abstraction and CPU framebuffer
  ui-shell            # branding, locale, theme preference
resources/colormaps   # colormap assets
```

## Tests

```bash
source scripts/env.sh
cargo test -p data-core -p data-processing -p plot-core
```

## Roadmap

- Persistent multi-panel dock layout and linked multi-plot views
- wgpu-accelerated heatmaps
- Richer GRIB grid semantics; signed macOS / Windows installers

## Changelog

See [CHANGELOG.md](CHANGELOG.md) ([简体中文](CHANGELOG.zh-CN.md)).

## License

Apache-2.0 — see [LICENSE](LICENSE).
