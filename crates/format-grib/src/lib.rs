//! GRIB1/GRIB2 reader using the pure-Rust `grib` crate.

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use data_core::{
    AttributeValue, CoordinateAxis, DataArray, Dataset, DatasetFormat, DatasetId, Dimension,
    DimensionSelection, DType, GroupNode, VariableMetadata,
};
use data_processing::slice_buffer;
use format_api::{FormatError, FormatReader, FormatResult};
use grib::{Grib2SubmessageDecoder, LatLons};

pub struct GribReader;

impl GribReader {
    pub fn new() -> Self {
        Self
    }
}

impl Default for GribReader {
    fn default() -> Self {
        Self::new()
    }
}

impl FormatReader for GribReader {
    fn format(&self) -> DatasetFormat {
        DatasetFormat::Grib
    }

    fn can_open(&self, path: &Path) -> bool {
        matches!(
            path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()),
            Some(ext) if matches!(ext.as_str(), "grib" | "grb" | "grib2" | "grb2")
        )
    }

    fn open(&self, path: &Path) -> FormatResult<Dataset> {
        let file = File::open(path)?;
        let reader = BufReader::new(file);
        let grib = grib::from_reader(reader)
            .map_err(|e| FormatError::Message(format!("GRIB open failed: {e}")))?;

        let mut root = GroupNode::root();
        root.attributes
            .insert("Conventions".into(), AttributeValue::Text("GRIB".into()));

        for (i, (_key, submessage)) in grib.iter().enumerate() {
            if i >= 64 {
                root.attributes.insert(
                    "truncated".into(),
                    AttributeValue::Text("only first 64 messages listed".into()),
                );
                break;
            }
            let name = format!("msg_{:04}", i + 1);
            let (ny, nx) = latlon_shape(&submessage).unwrap_or((1, 1));
            let mut meta = VariableMetadata::new(
                name.clone(),
                DType::F32,
                vec!["y".into(), "x".into()],
                vec![ny, nx],
            );
            meta.long_name = Some(name.clone());
            if !root.dimensions.iter().any(|d| d.name == "y") {
                root.dimensions.push(Dimension::new("y", ny));
            }
            if !root.dimensions.iter().any(|d| d.name == "x") {
                root.dimensions.push(Dimension::new("x", nx));
            }
            // Keep max extents across messages.
            if let Some(d) = root.dimensions.iter_mut().find(|d| d.name == "y") {
                d.length = d.length.max(ny);
            }
            if let Some(d) = root.dimensions.iter_mut().find(|d| d.name == "x") {
                d.length = d.length.max(nx);
            }
            root.variables.push(meta);
        }

        let meta = std::fs::metadata(path).ok();
        Ok(Dataset {
            id: DatasetId::new(),
            name: path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("dataset.grib2")
                .to_string(),
            source: PathBuf::from(path),
            format: DatasetFormat::Grib,
            size_bytes: meta.as_ref().map(|m| m.len()),
            modified: meta.and_then(|m| m.modified().ok()).map(|t| format!("{t:?}")),
            root,
        })
    }

    fn read_slice(
        &self,
        dataset: &Dataset,
        variable: &VariableMetadata,
        selection: &DimensionSelection,
    ) -> FormatResult<DataArray> {
        let msg_no: usize = variable
            .name
            .strip_prefix("msg_")
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| FormatError::Message(format!("bad GRIB var {}", variable.name)))?;

        let file = File::open(&dataset.source)?;
        let reader = BufReader::new(file);
        let grib = grib::from_reader(reader)
            .map_err(|e| FormatError::Message(format!("GRIB open failed: {e}")))?;

        let (_key, submessage) = grib
            .iter()
            .nth(msg_no.saturating_sub(1))
            .ok_or_else(|| FormatError::Message(format!("GRIB message {msg_no} not found")))?;

        let (ny, nx) = latlon_shape(&submessage).unwrap_or((variable.shape[0], variable.shape.get(1).copied().unwrap_or(1)));
        let decoder = Grib2SubmessageDecoder::from(submessage)
            .map_err(|e| FormatError::Message(e.to_string()))?;
        let values: Vec<f64> = decoder
            .dispatch()
            .map_err(|e| FormatError::Message(e.to_string()))?
            .map(f64::from)
            .collect();

        let shape = if ny.saturating_mul(nx) == values.len() {
            vec![ny, nx]
        } else {
            vec![1, values.len().max(1)]
        };
        let coords = vec![
            CoordinateAxis {
                name: "y".into(),
                values: (0..shape[0]).map(|i| i as f64).collect(),
                units: None,
            },
            CoordinateAxis {
                name: "x".into(),
                values: (0..shape[1]).map(|i| i as f64).collect(),
                units: None,
            },
        ];

        let mut meta = variable.clone();
        meta.shape = shape.clone();
        meta.dimensions = vec!["y".into(), "x".into()];

        Ok(slice_buffer(
            dataset.id,
            &meta,
            &shape,
            &values,
            None,
            &coords,
            selection,
        )
        .map_err(|e| FormatError::Message(e.to_string()))?)
    }
}

fn latlon_shape<R>(sub: &grib::SubMessage<'_, R>) -> Option<(usize, usize)> {
    // Count grid points from lat/lon iterator when available.
    let latlons = sub.latlons().ok()?;
    let n = latlons.count();
    if n == 0 {
        return None;
    }
    // Prefer a square-ish factorization when template shape is unavailable.
    let side = (n as f64).sqrt().round() as usize;
    if side * side == n {
        Some((side, side))
    } else {
        Some((1, n))
    }
}
