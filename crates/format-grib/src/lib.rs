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
use grib::codetables::{CodeTable4_2, Lookup};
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
            let (ny, nx) = message_shape(&submessage).unwrap_or((1, 1));
            let mut meta = VariableMetadata::new(
                name.clone(),
                DType::F32,
                vec!["y".into(), "x".into()],
                vec![ny, nx],
            );

            enrich_grib_metadata(&submessage, &mut meta);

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

        let (ny, nx) = message_shape(&submessage).unwrap_or((
            variable.shape[0],
            variable.shape.get(1).copied().unwrap_or(1),
        ));
        let coords = latlon_coordinate_axes(&submessage, &[ny, nx]);
        let mut meta = variable.clone();
        if meta.long_name.is_none() {
            enrich_grib_metadata(&submessage, &mut meta);
        }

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

        let coords = coords.filter(|c| {
            c.len() == 2 && c[0].values.len() == shape[0] && c[1].values.len() == shape[1]
        }).unwrap_or_else(|| {
            vec![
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
            ]
        });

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

fn enrich_grib_metadata<R>(sub: &grib::SubMessage<'_, R>, meta: &mut VariableMetadata) {
    let discipline = sub.indicator().discipline;
    meta.attributes
        .insert("discipline".into(), AttributeValue::Int(i64::from(discipline)));

    let category = sub.prod_def().parameter_category();
    let parameter = sub.prod_def().parameter_number();

    if let (Some(category), Some(parameter)) = (category, parameter) {
        meta.attributes.insert(
            "parameter_category".into(),
            AttributeValue::Int(i64::from(category)),
        );
        meta.attributes.insert(
            "parameter_number".into(),
            AttributeValue::Int(i64::from(parameter)),
        );

        // grib cookbook: CodeTable4_2(discipline, category).lookup(parameter)
        let looked_up = CodeTable4_2::new(discipline, category).lookup(usize::from(parameter));
        let desc = looked_up.to_string();
        if !desc.is_empty() && !desc.starts_with("code '") {
            meta.long_name = Some(desc.clone());
            meta.standard_name = Some(desc);
        } else {
            let fallback = format!("discipline={discipline}/category={category}/number={parameter}");
            meta.long_name = Some(fallback.clone());
            meta.standard_name = Some(fallback);
            meta.attributes
                .insert("parameter_name".into(), AttributeValue::Text(looked_up.to_string()));
        }
    } else if meta.long_name.is_none() {
        meta.long_name = Some(meta.name.clone());
    }

    if let Some(ft) = sub.prod_def().forecast_time() {
        meta.attributes
            .insert("forecast_time".into(), AttributeValue::Text(ft.to_string()));
        meta.attributes.insert(
            "forecast_time_value".into(),
            AttributeValue::Int(i64::from(ft.value)),
        );
    }

    if let Some((first, second)) = sub.prod_def().fixed_surfaces() {
        let level = first.value();
        if level.is_finite() {
            meta.attributes
                .insert("level".into(), AttributeValue::Float(level));
        }
        if let Some(unit) = first.unit() {
            meta.attributes
                .insert("level_units".into(), AttributeValue::Text(unit.to_string()));
        }
        let (stype, _, _) = first.describe();
        meta.attributes
            .insert("level_type".into(), AttributeValue::Text(stype));

        let level2 = second.value();
        if level2.is_finite() {
            meta.attributes
                .insert("level2".into(), AttributeValue::Float(level2));
        }
    }
}

fn message_shape<R>(sub: &grib::SubMessage<'_, R>) -> Option<(usize, usize)> {
    // Prefer explicit grid template shape: (ni, nj) → (ny, nx) = (nj, ni).
    if let Ok((ni, nj)) = sub.grid_shape() {
        if ni > 0 && nj > 0 {
            return Some((nj, ni));
        }
    }
    latlon_shape(sub)
}

fn latlon_shape<R>(sub: &grib::SubMessage<'_, R>) -> Option<(usize, usize)> {
    let latlons = sub.latlons().ok()?;
    let n = latlons.count();
    if n == 0 {
        return None;
    }
    let side = (n as f64).sqrt().round() as usize;
    if side * side == n {
        Some((side, side))
    } else {
        Some((1, n))
    }
}

/// Build lat/lon coordinate axes from `latlons()` when the point count matches the 2D shape.
fn latlon_coordinate_axes<R>(
    sub: &grib::SubMessage<'_, R>,
    shape: &[usize],
) -> Option<Vec<CoordinateAxis>> {
    if shape.len() != 2 {
        return None;
    }
    let ny = shape[0];
    let nx = shape[1];
    let expected = ny.checked_mul(nx)?;

    let points: Vec<(f64, f64)> = sub.latlons().ok()?.collect();
    if points.len() != expected {
        return None;
    }

    // Assume i (x/lon) varies fastest: index = j * nx + i.
    let mut lats = Vec::with_capacity(ny);
    let mut lons = Vec::with_capacity(nx);
    for j in 0..ny {
        lats.push(points[j * nx].0);
    }
    for i in 0..nx {
        lons.push(points[i].1);
    }

    // Sanity: first row should share roughly constant lat when regular.
    Some(vec![
        CoordinateAxis {
            name: "y".into(),
            values: lats,
            units: Some("degrees_north".into()),
        },
        CoordinateAxis {
            name: "x".into(),
            values: lons,
            units: Some("degrees_east".into()),
        },
    ])
}
