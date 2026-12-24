//! Synthetic WRF-style demo dataset (no external files required).

use std::collections::HashMap;
use std::f64::consts::PI;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::{Duration, TimeZone, Utc};
use data_core::{
    AttributeValue, CoordinateAxis, DataArray, Dataset, DatasetFormat, DatasetId, Dimension,
    DimensionSelection, DType, GroupNode, VariableMetadata,
};
use data_processing::slice_buffer;
use format_api::{FormatError, FormatReader, FormatResult};
use indexmap::IndexMap;

const DEMO_PATH: &str = "demo://wrfout_d01_sample";

#[derive(Clone)]
struct StoredVar {
    meta: VariableMetadata,
    values: Vec<f64>,
    coords: Vec<CoordinateAxis>,
}

#[derive(Clone)]
struct DemoStore {
    dataset: Dataset,
    vars: HashMap<String, StoredVar>,
}

/// Built-in demo reader that synthesizes a small WRF-like cube.
pub struct DemoReader {
    store: Mutex<Option<DemoStore>>,
}

impl DemoReader {
    pub fn new() -> Self {
        Self {
            store: Mutex::new(None),
        }
    }

    pub fn demo_path() -> PathBuf {
        PathBuf::from(DEMO_PATH)
    }

    fn ensure(&self) -> FormatResult<DemoStore> {
        let mut guard = self
            .store
            .lock()
            .map_err(|_| FormatError::Message("demo store lock poisoned".into()))?;
        if guard.is_none() {
            *guard = Some(build_wrf_demo());
        }
        Ok(guard.as_ref().unwrap().clone())
    }
}

impl Default for DemoReader {
    fn default() -> Self {
        Self::new()
    }
}

impl FormatReader for DemoReader {
    fn format(&self) -> DatasetFormat {
        DatasetFormat::Demo
    }

    fn can_open(&self, path: &Path) -> bool {
        // Demo data is synthetic, so only claim the explicit demo:// URI.
        // Matching real filenames (e.g. a user's own wrfout_demo.nc) would
        // silently substitute fabricated data for the file's contents.
        path.to_string_lossy().starts_with("demo://")
    }

    fn open(&self, path: &Path) -> FormatResult<Dataset> {
        let mut ds = self.ensure()?.dataset;
        // Fresh id per open so multiple demo paths do not clobber each other in the session map.
        ds.id = DatasetId::new();
        if path != Path::new(DEMO_PATH) {
            ds.source = path.to_path_buf();
            ds.name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("demo")
                .to_string();
        }
        Ok(ds)
    }

    fn read_slice(
        &self,
        dataset: &Dataset,
        variable: &VariableMetadata,
        selection: &DimensionSelection,
    ) -> FormatResult<DataArray> {
        let store = self.ensure()?;
        let stored = store
            .vars
            .get(&variable.name)
            .ok_or_else(|| FormatError::Message(format!("unknown variable {}", variable.name)))?;
        Ok(slice_buffer(
            dataset.id,
            &stored.meta,
            &stored.meta.shape,
            &stored.values,
            None,
            &stored.coords,
            selection,
        )
        .map_err(|e| FormatError::Message(e.to_string()))?)
    }
}

fn build_wrf_demo() -> DemoStore {
    let n_time = 12usize;
    let n_z = 8usize;
    let n_y = 40usize;
    let n_x = 48usize;

    let mut attrs = IndexMap::new();
    attrs.insert(
        "TITLE".into(),
        AttributeValue::Text("SciData Studio WRF-like demo".into()),
    );
    attrs.insert(
        "MAP_PROJ".into(),
        AttributeValue::Int(1),
    );
    attrs.insert(
        "SIMULATION_START_DATE".into(),
        AttributeValue::Text("2024-01-01_00:00:00".into()),
    );

    let dims = vec![
        Dimension {
            name: "Time".into(),
            length: n_time,
            unlimited: true,
            coordinate_variable: Some("XTIME".into()),
        },
        Dimension::new("bottom_top", n_z),
        Dimension {
            name: "south_north".into(),
            length: n_y,
            unlimited: false,
            coordinate_variable: Some("XLAT".into()),
        },
        Dimension {
            name: "west_east".into(),
            length: n_x,
            unlimited: false,
            coordinate_variable: Some("XLONG".into()),
        },
    ];

    let start = Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap();
    let time_vals: Vec<f64> = (0..n_time)
        .map(|i| (start + Duration::hours(i as i64)).timestamp() as f64)
        .collect();
    let lat: Vec<f64> = (0..n_y)
        .map(|j| 30.0 + j as f64 * 0.1)
        .collect();
    let lon: Vec<f64> = (0..n_x)
        .map(|i| 110.0 + i as f64 * 0.1)
        .collect();
    let levels: Vec<f64> = (0..n_z).map(|k| 1000.0 - k as f64 * 100.0).collect();

    let mut vars = HashMap::new();

    // T2(Time, south_north, west_east)
    {
        let mut meta = VariableMetadata::new(
            "T2",
            DType::F32,
            vec!["Time".into(), "south_north".into(), "west_east".into()],
            vec![n_time, n_y, n_x],
        );
        meta.long_name = Some("Temperature at 2m".into());
        meta.units = Some("K".into());
        meta.fill_value = Some(-9999.0);
        let mut values = vec![0.0; n_time * n_y * n_x];
        for t in 0..n_time {
            for j in 0..n_y {
                for i in 0..n_x {
                    let idx = t * n_y * n_x + j * n_x + i;
                    let diurnal = 4.0 * (2.0 * PI * t as f64 / n_time as f64).sin();
                    let spatial = 2.0
                        * ((i as f64 / n_x as f64) * 2.0 * PI).sin()
                        * ((j as f64 / n_y as f64) * PI).cos();
                    values[idx] = 273.15 + 15.0 + diurnal + spatial;
                }
            }
        }
        let coords = vec![
            CoordinateAxis {
                name: "Time".into(),
                values: time_vals.clone(),
                units: Some("seconds since 1970-01-01".into()),
            },
            CoordinateAxis {
                name: "south_north".into(),
                values: lat.clone(),
                units: Some("degrees_north".into()),
            },
            CoordinateAxis {
                name: "west_east".into(),
                values: lon.clone(),
                units: Some("degrees_east".into()),
            },
        ];
        vars.insert(
            "T2".into(),
            StoredVar {
                meta: meta.clone(),
                values,
                coords,
            },
        );
    }

    // U10 / V10
    for (name, long_name, phase) in [
        ("U10", "U at 10m", 0.0),
        ("V10", "V at 10m", 0.5),
    ] {
        let mut meta = VariableMetadata::new(
            name,
            DType::F32,
            vec!["Time".into(), "south_north".into(), "west_east".into()],
            vec![n_time, n_y, n_x],
        );
        meta.long_name = Some(long_name.into());
        meta.units = Some("m s-1".into());
        let mut values = vec![0.0; n_time * n_y * n_x];
        for t in 0..n_time {
            for j in 0..n_y {
                for i in 0..n_x {
                    let idx = t * n_y * n_x + j * n_x + i;
                    values[idx] = 3.0
                        * ((i as f64 / 8.0 + t as f64 * 0.2 + phase).sin())
                        + 1.5 * ((j as f64 / 10.0).cos());
                }
            }
        }
        vars.insert(
            name.into(),
            StoredVar {
                meta,
                values,
                coords: vec![
                    CoordinateAxis {
                        name: "Time".into(),
                        values: time_vals.clone(),
                        units: Some("seconds since 1970-01-01".into()),
                    },
                    CoordinateAxis {
                        name: "south_north".into(),
                        values: lat.clone(),
                        units: Some("degrees_north".into()),
                    },
                    CoordinateAxis {
                        name: "west_east".into(),
                        values: lon.clone(),
                        units: Some("degrees_east".into()),
                    },
                ],
            },
        );
    }

    // Temperature(Time, bottom_top, south_north, west_east)
    {
        let mut meta = VariableMetadata::new(
            "Temperature",
            DType::F32,
            vec![
                "Time".into(),
                "bottom_top".into(),
                "south_north".into(),
                "west_east".into(),
            ],
            vec![n_time, n_z, n_y, n_x],
        );
        meta.long_name = Some("Potential temperature".into());
        meta.units = Some("K".into());
        let mut values = vec![0.0; n_time * n_z * n_y * n_x];
        for t in 0..n_time {
            for k in 0..n_z {
                for j in 0..n_y {
                    for i in 0..n_x {
                        let idx = ((t * n_z + k) * n_y + j) * n_x + i;
                        values[idx] = 290.0 + k as f64 * 3.0
                            + 2.0 * (t as f64 * 0.3).sin()
                            + 0.5 * ((i + j) as f64 * 0.05).cos();
                    }
                }
            }
        }
        vars.insert(
            "Temperature".into(),
            StoredVar {
                meta,
                values,
                coords: vec![
                    CoordinateAxis {
                        name: "Time".into(),
                        values: time_vals.clone(),
                        units: Some("seconds since 1970-01-01".into()),
                    },
                    CoordinateAxis {
                        name: "bottom_top".into(),
                        values: levels.clone(),
                        units: Some("hPa".into()),
                    },
                    CoordinateAxis {
                        name: "south_north".into(),
                        values: lat.clone(),
                        units: Some("degrees_north".into()),
                    },
                    CoordinateAxis {
                        name: "west_east".into(),
                        values: lon.clone(),
                        units: Some("degrees_east".into()),
                    },
                ],
            },
        );
    }

    // PSFC
    {
        let mut meta = VariableMetadata::new(
            "PSFC",
            DType::F32,
            vec!["Time".into(), "south_north".into(), "west_east".into()],
            vec![n_time, n_y, n_x],
        );
        meta.long_name = Some("Surface pressure".into());
        meta.units = Some("Pa".into());
        let mut values = vec![0.0; n_time * n_y * n_x];
        for t in 0..n_time {
            for j in 0..n_y {
                for i in 0..n_x {
                    let idx = t * n_y * n_x + j * n_x + i;
                    values[idx] = 101325.0 - j as f64 * 20.0 + (t as f64).sin() * 100.0;
                }
            }
        }
        vars.insert(
            "PSFC".into(),
            StoredVar {
                meta,
                values,
                coords: vec![
                    CoordinateAxis {
                        name: "Time".into(),
                        values: time_vals,
                        units: Some("seconds since 1970-01-01".into()),
                    },
                    CoordinateAxis {
                        name: "south_north".into(),
                        values: lat,
                        units: Some("degrees_north".into()),
                    },
                    CoordinateAxis {
                        name: "west_east".into(),
                        values: lon,
                        units: Some("degrees_east".into()),
                    },
                ],
            },
        );
    }

    let mut root = GroupNode::root();
    root.attributes = attrs;
    root.dimensions = dims;
    let mut variables: Vec<VariableMetadata> = vars.values().map(|v| v.meta.clone()).collect();
    variables.sort_by(|a, b| a.name.cmp(&b.name));
    root.variables = variables;

    let dataset = Dataset {
        id: DatasetId::new(),
        name: "wrfout_d01_sample".into(),
        source: PathBuf::from(DEMO_PATH),
        format: DatasetFormat::Demo,
        size_bytes: Some(vars.values().map(|v| v.values.len() * 8).sum::<usize>() as u64),
        modified: Some(Utc::now().to_rfc3339()),
        root,
        source_paths: Vec::new(),
        concat_variable: None,
    };

    DemoStore { dataset, vars }
}

/// Convenience: open the built-in demo through a one-off reader.
pub fn open_demo() -> FormatResult<(Arc<DemoReader>, Dataset)> {
    let reader = Arc::new(DemoReader::new());
    let dataset = reader.open(&DemoReader::demo_path())?;
    Ok((reader, dataset))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn can_open_exact_demo_names_only() {
        let r = DemoReader::new();
        assert!(r.can_open(Path::new("demo://wrf")));
        assert!(r.can_open(&DemoReader::demo_path()));
        // Real files must never be claimed, whatever they are named.
        assert!(!r.can_open(Path::new("/tmp/wrfout_demo.nc")));
        assert!(!r.can_open(Path::new("wrfout_demo")));
        assert!(!r.can_open(Path::new("demo")));
        assert!(!r.can_open(Path::new("/tmp/wrfout_demo_b.nc")));
        assert!(!r.can_open(Path::new("/tmp/other.nc")));
    }

    #[test]
    fn open_assigns_unique_dataset_ids() {
        let r = DemoReader::new();
        let a = r.open(Path::new("demo://a")).expect("open a");
        let b = r.open(Path::new("demo://b")).expect("open b");
        assert_ne!(a.id, b.id);
    }
}
