//! GRIB1/GRIB2 reader using the pure-Rust `grib` crate.

use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use data_core::{
    AttributeValue, CoordinateAxis, DType, DataArray, Dataset, DatasetFormat, DatasetId, DimSel,
    Dimension, DimensionSelection, GroupNode, VariableMetadata,
};
use data_processing::slice_buffer;
use format_api::{FormatError, FormatReader, FormatResult};
use grib::codetables::{CodeTable4_2, Lookup};
use grib::{Grib2SubmessageDecoder, LatLons};

/// Soft cap so pathological files cannot explode the variable list.
const MAX_LISTED_MESSAGES: usize = 4096;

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

        #[derive(Clone)]
        struct MsgMeta {
            index: usize, // 1-based message number
            ny: usize,
            nx: usize,
            long_name: String,
            level_key: String,
            forecast: Option<i64>,
            meta: VariableMetadata,
            has_latlon: bool,
        }

        let mut messages: Vec<MsgMeta> = Vec::new();
        let mut truncated = false;
        for (i, (_key, submessage)) in grib.iter().enumerate() {
            if i >= MAX_LISTED_MESSAGES {
                truncated = true;
                break;
            }
            let (ny, nx) = message_shape(&submessage).unwrap_or((1, 1));
            let name = format!("msg_{:04}", i + 1);
            let has_latlon = latlon_coordinate_axes(&submessage, &[ny, nx]).is_some();
            let (y_name, x_name) = if has_latlon {
                ("latitude", "longitude")
            } else {
                ("y", "x")
            };
            let mut meta = VariableMetadata::new(
                name,
                DType::F32,
                vec![y_name.into(), x_name.into()],
                vec![ny, nx],
            );
            enrich_grib_metadata(&submessage, &mut meta);
            meta.attributes
                .insert("message_index".into(), AttributeValue::Int((i + 1) as i64));

            let long_name = meta
                .long_name
                .clone()
                .unwrap_or_else(|| format!("message {}", i + 1));
            let level_key = level_key_from_meta(&meta);
            let forecast = meta
                .attributes
                .get("forecast_time_value")
                .and_then(|v| match v {
                    AttributeValue::Int(n) => Some(*n),
                    _ => None,
                });

            messages.push(MsgMeta {
                index: i + 1,
                ny,
                nx,
                long_name,
                level_key,
                forecast,
                meta,
                has_latlon,
            });
        }

        if messages.is_empty() {
            return Err(FormatError::Message(
                "GRIB open failed: no messages".into(),
            ));
        }

        root.attributes.insert(
            "message_count".into(),
            AttributeValue::Int(messages.len() as i64),
        );
        if truncated {
            root.attributes.insert(
                "truncated".into(),
                AttributeValue::Text(format!(
                    "only first {MAX_LISTED_MESSAGES} messages listed"
                )),
            );
        }

        // Group same parameter + level + shape; multiple forecast times → time series.
        let mut groups: HashMap<(String, String, usize, usize), Vec<usize>> = HashMap::new();
        for (idx, m) in messages.iter().enumerate() {
            groups
                .entry((m.long_name.clone(), m.level_key.clone(), m.ny, m.nx))
                .or_default()
                .push(idx);
        }

        let mut used_names: HashMap<String, usize> = HashMap::new();
        let mut max_y = 1usize;
        let mut max_x = 1usize;
        let mut any_latlon = false;

        for ((_ln, _lk, ny, nx), members) in groups {
            max_y = max_y.max(ny);
            max_x = max_x.max(nx);
            let first = &messages[members[0]];
            any_latlon |= first.has_latlon;
            let (y_name, x_name) = if first.has_latlon {
                ("latitude", "longitude")
            } else {
                ("y", "x")
            };

            if members.len() == 1 {
                let mut meta = first.meta.clone();
                let base = sanitize_var_name(&first.long_name, &first.level_key);
                let name = unique_name(&mut used_names, &base);
                meta.name = name;
                root.variables.push(meta);
                continue;
            }

            // Sort by forecast time when available, else message order.
            let mut ordered = members;
            ordered.sort_by_key(|&i| {
                (
                    messages[i].forecast.unwrap_or(i64::MAX),
                    messages[i].index,
                )
            });
            let nt = ordered.len();
            let base = sanitize_var_name(&first.long_name, &first.level_key);
            let name = unique_name(&mut used_names, &base);
            let mut meta = VariableMetadata::new(
                name,
                DType::F32,
                vec!["time".into(), y_name.into(), x_name.into()],
                vec![nt, ny, nx],
            );
            meta.long_name = Some(first.long_name.clone());
            meta.standard_name = first.meta.standard_name.clone();
            meta.units = first.meta.units.clone();
            for (k, v) in &first.meta.attributes {
                if k.starts_with("level") || k.starts_with("parameter") || k == "discipline" {
                    meta.attributes.insert(k.clone(), v.clone());
                }
            }
            let indices: Vec<i64> = ordered.iter().map(|&i| messages[i].index as i64).collect();
            meta.attributes
                .insert("message_indices".into(), AttributeValue::Ints(indices));
            if let Some(ft0) = messages[ordered[0]].forecast {
                meta.attributes
                    .insert("forecast_time0".into(), AttributeValue::Int(ft0));
            }
            root.variables.push(meta);
        }

        if any_latlon {
            root.dimensions.push(Dimension::new("latitude", max_y));
            root.dimensions.push(Dimension::new("longitude", max_x));
        } else {
            root.dimensions.push(Dimension::new("y", max_y));
            root.dimensions.push(Dimension::new("x", max_x));
        }
        if root.variables.iter().any(|v| v.dimensions.iter().any(|d| d == "time")) {
            let tmax = root
                .variables
                .iter()
                .filter(|v| v.dimensions.first().map(|d| d == "time").unwrap_or(false))
                .map(|v| v.shape.first().copied().unwrap_or(1))
                .max()
                .unwrap_or(1);
            root.dimensions.insert(0, Dimension::new("time", tmax));
        }

        // Also keep raw msg_NNNN entries for direct indexing when not grouped? 
        // Grouping already covers singles; skip duplicate msg_ list to avoid UI clutter.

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
            source_paths: Vec::new(),
            concat_variable: None,
        })
    }

    fn read_slice(
        &self,
        dataset: &Dataset,
        variable: &VariableMetadata,
        selection: &DimensionSelection,
    ) -> FormatResult<DataArray> {
        let file = File::open(&dataset.source)?;
        let reader = BufReader::new(file);
        let grib = grib::from_reader(reader)
            .map_err(|e| FormatError::Message(format!("GRIB open failed: {e}")))?;

        // Time series: message_indices attribute.
        if let Some(AttributeValue::Ints(indices)) = variable.attributes.get("message_indices") {
            let time_sel = selection
                .dims
                .iter()
                .find(|(n, _)| n == "time")
                .map(|(_, s)| s);
            let t_index = time_index(time_sel)?;
            let msg_no = indices
                .get(t_index)
                .copied()
                .ok_or_else(|| FormatError::Message(format!("time index {t_index} out of range")))?
                as usize;

            let (_key, submessage) = grib
                .iter()
                .nth(msg_no.saturating_sub(1))
                .ok_or_else(|| FormatError::Message(format!("GRIB message {msg_no} not found")))?;

            return decode_message_slice(submessage, variable, selection, dataset.id, true);
        }

        // Single message via message_index or msg_NNNN name.
        let msg_no: usize = variable
            .attributes
            .get("message_index")
            .and_then(|v| match v {
                AttributeValue::Int(n) => Some(*n as usize),
                _ => None,
            })
            .or_else(|| {
                variable
                    .name
                    .strip_prefix("msg_")
                    .and_then(|s| s.parse().ok())
            })
            .ok_or_else(|| FormatError::Message(format!("bad GRIB var {}", variable.name)))?;

        let (_key, submessage) = grib
            .iter()
            .nth(msg_no.saturating_sub(1))
            .ok_or_else(|| FormatError::Message(format!("GRIB message {msg_no} not found")))?;

        decode_message_slice(submessage, variable, selection, dataset.id, false)
    }
}

fn decode_message_slice<R: grib::Grib2Read>(
    submessage: grib::SubMessage<'_, R>,
    variable: &VariableMetadata,
    selection: &DimensionSelection,
    dataset_id: DatasetId,
    drop_time_dim: bool,
) -> FormatResult<DataArray> {
    let spatial = if drop_time_dim && variable.shape.len() >= 3 {
        vec![variable.shape[1], variable.shape[2]]
    } else if variable.shape.len() >= 2 {
        vec![variable.shape[0], variable.shape[1]]
    } else {
        vec![1, 1]
    };
    let (ny, nx) = message_shape(&submessage).unwrap_or((spatial[0], spatial[1]));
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

    let y_name = if coords.is_some() { "latitude" } else { "y" };
    let x_name = if coords.is_some() {
        "longitude"
    } else {
        "x"
    };

    let coords = coords
        .map(|mut c| {
            c[0].name = y_name.into();
            c[1].name = x_name.into();
            c
        })
        .filter(|c| c.len() == 2 && c[0].values.len() == shape[0] && c[1].values.len() == shape[1])
        .unwrap_or_else(|| {
            vec![
                CoordinateAxis {
                    name: y_name.into(),
                    values: (0..shape[0]).map(|i| i as f64).collect(),
                    units: None,
                },
                CoordinateAxis {
                    name: x_name.into(),
                    values: (0..shape[1]).map(|i| i as f64).collect(),
                    units: None,
                },
            ]
        });

    meta.shape = shape.clone();
    meta.dimensions = vec![y_name.into(), x_name.into()];

    // Strip time from selection for the 2-D decode.
    let mut sel = selection.clone();
    sel.dims.retain(|(n, _)| n != "time");

    Ok(slice_buffer(
        dataset_id,
        &meta,
        &shape,
        &values,
        None,
        &coords,
        &sel,
    )
    .map_err(|e| FormatError::Message(e.to_string()))?)
}

fn level_key_from_meta(meta: &VariableMetadata) -> String {
    let level = meta
        .attributes
        .get("level")
        .map(|v| v.as_display())
        .unwrap_or_default();
    let units = meta
        .attributes
        .get("level_units")
        .map(|v| v.as_display())
        .unwrap_or_default();
    let ltype = meta
        .attributes
        .get("level_type")
        .map(|v| v.as_display())
        .unwrap_or_default();
    format!("{level}{units}{ltype}")
}

fn sanitize_var_name(long_name: &str, level_key: &str) -> String {
    let mut s: String = long_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    while s.contains("__") {
        s = s.replace("__", "_");
    }
    let s = s.trim_matches('_').to_string();
    let base = if s.is_empty() { "field".into() } else { s };
    let lvl: String = level_key
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(24)
        .collect();
    if lvl.is_empty() {
        base
    } else {
        format!("{base}_{lvl}")
    }
}

fn unique_name(used: &mut HashMap<String, usize>, base: &str) -> String {
    let n = used.entry(base.to_string()).or_insert(0);
    *n += 1;
    if *n == 1 {
        base.to_string()
    } else {
        format!("{base}_{n}")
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

    let mut lats = Vec::with_capacity(ny);
    let mut lons = Vec::with_capacity(nx);
    for j in 0..ny {
        lats.push(points[j * nx].0);
    }
    for i in 0..nx {
        lons.push(points[i].1);
    }

    Some(vec![
        CoordinateAxis {
            name: "latitude".into(),
            values: lats,
            units: Some("degrees_north".into()),
        },
        CoordinateAxis {
            name: "longitude".into(),
            values: lons,
            units: Some("degrees_east".into()),
        },
    ])
}

/// Resolve the GRIB time selection to a single message index.
///
/// Only `Index` is supported: decoding stacks one message at a time, so an
/// `All`/`Range` selection cannot be honoured. Returning an explicit error
/// is deliberate — silently decoding the first message would present a
/// single field as if it were the requested time series.
fn time_index(sel: Option<&DimSel>) -> FormatResult<usize> {
    match sel {
        Some(DimSel::Index(i)) => Ok(*i),
        Some(DimSel::All { .. }) | Some(DimSel::Range { .. }) => Err(FormatError::Message(
            "GRIB time series: reading multiple time steps at once (All/Range) is not \
             supported yet; select a single time index"
                .into(),
        )),
        // Selections built from variable defaults always carry the time dim;
        // a missing entry keeps the historical first-step behaviour.
        None => Ok(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_index_accepts_single_index() {
        assert_eq!(time_index(Some(&DimSel::index(3))).unwrap(), 3);
        assert_eq!(time_index(None).unwrap(), 0);
    }

    #[test]
    fn time_index_rejects_all_and_range() {
        assert!(time_index(Some(&DimSel::all())).is_err());
        assert!(time_index(Some(&DimSel::range(0, 4))).is_err());
    }
}
