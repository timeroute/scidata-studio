# Test data

## Built-in sample (generated)

Generate a sample NetCDF file:

```bash
cargo run -p scidata-studio --bin scidata-gen-sample
```

This writes `tests/data/wrfout_demo.nc` with `T2` and `U10` variables.

## Downloaded samples (real-world formats)

Small files for manually testing each format adapter in the desktop app (Open files → double-click a connection → Heatmap/Line).

| File | Format | Size | What it contains | Source |
| --- | --- | --- | --- | --- |
| `pres_temp_4D.nc` | NetCDF classic | 2.8 KB | 4-D `pressure(time, level, latitude, longitude)` and `temperature(...)`, with `time`/`lat`/`lon`/`level` coordinate variables — good for slicing, time step and heatmap | [FSU NETCDF examples](https://people.sc.fsu.edu/~jburkardt/data/netcdf/) |
| `wetpf2_profile.nc` | NetCDF classic | 42 KB | GNSS-RO wet profile: `Temp`, `ref`, and other fields on `MSL_alt` — good for opening without a suffix and choosing the profile Y axis | CDAAC `wetPf2` sample |
| `xrr_dataset.h5` | HDF5 | 260 KB | Groups `experiment`, `metadata`, `data`, `scan` with X-ray reflectometry curves — good for HDF5 group tree and line plots | [Zenodo record 6497438](https://zenodo.org/records/6497438) |
| `CMC_glb_TMP_ISBL_1_latlon.24x.24_2021051800_P000.grib2` | GRIB2 | 252 KB | Global 24×24 regular lat/lon temperature field — good for GRIB parameter metadata and heatmap | [grib-rs testdata](https://github.com/noritada/grib-rs/blob/master/testdata/CMC_glb_TMP_ISBL_1_latlon.24x.24_2021051800_P000.grib2) |

Download commands (re-fetch):

```bash
curl -L -o tests/data/pres_temp_4D.nc "https://people.sc.fsu.edu/~jburkardt/data/netcdf/pres_temp_4D.nc"
curl -L -o tests/data/xrr_dataset.h5 "https://zenodo.org/records/6497438/files/xrr_dataset.h5?download=1"
curl -L -o tests/data/CMC_glb_TMP_ISBL_1_latlon.24x.24_2021051800_P000.grib2 "https://raw.githubusercontent.com/noritada/grib-rs/master/testdata/CMC_glb_TMP_ISBL_1_latlon.24x.24_2021051800_P000.grib2"
```
