# Performance notes (v0.0.1)

Measured on a Linux cloud VM (x86_64, lavapipe CPU Vulkan) with a
**release** build (`cargo build -p scidata-studio --release`).

Sample file: `tests/data/wrfout_demo.nc` (WRF-like demo, T2 slice `40×48`).

Reproduce the headless numbers:

```bash
source scripts/env.sh
cargo run -p scidata-studio --release --bin scidata-bench-metrics -- tests/data/wrfout_demo.nc
```

## Headless pipeline (no GUI)

| Step | Typical |
| --- | --- |
| Open sample NetCDF | ~5 ms |
| Heatmap render 960×640 | ~58 ms |
| Line render 960×640 | ~2 ms |
| Peak RSS during bench | ~19 MB |
| `scidata-studio` release binary | ~51 MB |

## Desktop GUI (release)

| State | RSS |
| --- | --- |
| Idle welcome shell | ~157 MB |
| After open + T2 heatmap | ~186 MB |

GUI RSS includes the GPUI / Vulkan (lavapipe) stack on this VM and will
vary by GPU driver, OS compositor, and open tabs.
