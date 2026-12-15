# SciData Studio

[English](README.md) | [简体中文](README.zh-CN.md)

Cross-platform desktop app for scientific data analysis and visualization. Built for weather and earth-science workflows: **NetCDF / HDF5 / GRIB** I/O, multidimensional slicing, and a standalone plot engine (1-D line charts and 2-D heatmaps).

Stack: **Rust + GPUI Kit + dedicated Plot Engine** (CPU rendering today, wgpu reserved).

## Features

- Desktop workbench (database-IDE style): sidebar connections, multi-tab editors (data / plot / compare), inspector / slice / stats
- Bilingual UI (English / 简体中文) and light / dark themes (follow system by default)
- Progressive workflow: toolbar + sidebar + content from launch → open via toolbar → double-click / right-click Open on a saved connection → plot/compare in new tabs
- Formats: NetCDF (groups), HDF5 (named dims / coords), GRIB (parameter semantics), Demo
- Editable slices: All / Index / Range with stride
- Plots: line, scatter, heatmap, contour overlay (`contour` / d3-contour isolines), vector speed √(u²+v²)
- Real coordinate axes + units; mouse probe; scroll zoom / drag pan; time play
- Stats (min/max/mean/NaN); multi-plot compare tabs; persisted sidebar connections (Close keeps the entry; Remove deletes it)
- CSV (with coordinates) and PNG export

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

GitHub Actions builds Linux / macOS / Windows on every push to `main` (compile only; no versioned releases yet). See `.github/workflows/ci.yml`.

## Run

```bash
source scripts/env.sh   # Linux: HDF5 prefix + lavapipe + session D-Bus when needed
cargo run -p scidata-studio
```

On GPU-less Linux, `scripts/env.sh` points at the lavapipe ICD automatically. File dialogs use OS natives via `rfd` (Windows / macOS dialogs; Linux `xdg-desktop-portal`). If the system picker is missing, drag files onto the window.

At launch the shell already shows toolbar, sidebar, and content (version / about). Typical flow:

1. Use the toolbar **Open files**, or drag a `.nc` / `.h5` / `.grib2` onto the window — opened paths stay in the sidebar connection list
2. Double-click or right-click **Open** on a connection to load it and open a **Data** tab; right-click **Close file** unloads data but keeps the entry; **Remove** deletes the saved connection
3. Click **Heatmap** / **Line** to open a new **Plot** tab; use **Compare** to switch plots across files
4. Step time with **◀ Time / Time ▶** when a plot exists
5. Use **Settings** for language and theme
6. Use **Export ▾** to save CSV or a plot PNG

### Generate a sample NetCDF

```bash
cargo run -p scidata-studio --bin scidata-gen-sample
# writes tests/data/wrfout_demo.nc
```

## Layout

```text
apps/desktop          # GPUI Kit desktop app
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
- Windows / macOS installers and richer GRIB grid semantics

## Changelog

See [CHANGELOG.md](CHANGELOG.md) ([简体中文](CHANGELOG.zh-CN.md)).

## License

Apache-2.0
