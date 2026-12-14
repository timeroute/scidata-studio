# SciData Studio

[English](README.md) | [简体中文](README.zh-CN.md)

Cross-platform desktop app for scientific data analysis and visualization. Built for weather and earth-science workflows: **NetCDF / HDF5 / GRIB** I/O, multidimensional slicing, and a standalone plot engine (1-D line charts and 2-D heatmaps).

Stack: **Rust + GPUI Kit + dedicated Plot Engine** (CPU rendering today, wgpu reserved).

## Features (first usable slice)

- Desktop workbench: dataset list, variable browser, plot workspace, inspector / slice panel, time-step controls
- Bilingual UI (English / 简体中文) and light / dark themes (default: follow system language and appearance)
- Built-in WRF-like demo dataset (T2 heatmap and time series with no external files)
- Format adapters: `NetCDF` (libnetcdf), `HDF5` (hdf5-metno), `GRIB` (pure Rust `grib`), `Demo`
- Shared dimension-slice model (fixed index / full axis / range)
- 1-D line plots and 2-D heatmaps with colorbars
- CSV and image export entry points

Out of scope for now: map basemaps, GIS, 3-D globe.

## Dependencies

### Rust

- Rust **1.85+** (recommended 1.100; see `rust-toolchain.toml`)

### System libraries (Linux example)

```bash
sudo apt-get install -y \
  build-essential pkg-config clang cmake \
  libfontconfig1-dev libfreetype6-dev \
  libxkbcommon-dev libxkbcommon-x11-dev \
  libxcb-xkb-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
  libwayland-dev \
  libnetcdf-dev libhdf5-dev libeccodes-dev
```

On Ubuntu, HDF5 headers live under `/usr/include/hdf5/serial`. Before building you can set:

```bash
export HDF5_DIR=/tmp/hdf5-prefix
mkdir -p "$HDF5_DIR/include" "$HDF5_DIR/lib"
ln -sfn /usr/include/hdf5/serial/* "$HDF5_DIR/include/"
ln -sfn /usr/lib/x86_64-linux-gnu/libhdf5_serial.so "$HDF5_DIR/lib/libhdf5.so"
```

Or simply:

```bash
./scripts/setup-hdf5-env.sh
source scripts/env.sh
```

## Run

```bash
source scripts/env.sh   # HDF5 prefix + lavapipe when no GPU is available
cargo run -p scidata-studio
```

On GPU-less Linux, install `mesa-vulkan-drivers`; `scripts/env.sh` points at the lavapipe ICD automatically.

On launch the app loads the demo WRF dataset and draws a `T2` heatmap. You can:

1. Select a variable on the left
2. Click **Heatmap** / **Line** to create a plot
3. Step time with **◀ Time / Time ▶**
4. Use **Open…** for local `.nc` / `.h5` / `.grib2` files
5. Use **Export** for CSV and plot images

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

- Persistent multi-panel dock layout, linked plots, animation playback
- Contour / statistical plots / wgpu-accelerated heatmaps
- Workspace save / reproducible analysis flows
- Windows / macOS installers and richer GRIB grid semantics

## Changelog

See [CHANGELOG.md](CHANGELOG.md) ([简体中文](CHANGELOG.zh-CN.md)).

## License

Apache-2.0
