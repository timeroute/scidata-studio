//! Line/scatter axis sources for profiles and other 1-D series.

use data_core::{CoordinateAxis, DataArray, Dataset, DimSel, DimensionSelection, VariableMetadata};
use plot_core::PlotDocument;

/// Which plot axis a series is assigned to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineAxis {
    X,
    Y,
}

/// Height-like names used as the default Y axis for profile plots.
pub fn is_vertical_axis_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let short = lower.rsplit('/').next().unwrap_or(lower.as_str());
    short.contains("height")
        || short.contains("altitude")
        || short.contains("msl_alt")
        || short == "gph"
        || short.contains("bottom_top")
        || short.contains("level")
        || short == "lev"
        || short == "z"
        || short.contains("pressure")
        || short == "pres"
}

/// Default X/Y series: profiles put height on Y and the field on X.
pub fn default_line_axis_sources(
    variable: &str,
    free_dim: Option<&str>,
) -> (Option<String>, Option<String>) {
    let Some(dim) = free_dim else {
        return (None, Some(variable.to_string()));
    };
    // A coordinate sampled on its own axis would otherwise plot against itself.
    if variable == dim {
        (Some("Index".into()), Some(variable.to_string()))
    } else if is_vertical_axis_name(dim) {
        (Some(variable.to_string()), Some(dim.to_string()))
    } else {
        (Some(dim.to_string()), Some(variable.to_string()))
    }
}

pub fn apply_default_line_sources(doc: &mut PlotDocument) {
    let (x_source, y_source) = default_line_axis_sources(&doc.variable, doc.x_dim.as_deref());
    doc.x_source = x_source;
    doc.y_source = y_source;
}

/// Dimension and variable names that can supply a 1-D axis for this plot.
pub fn line_axis_candidates(dataset: &Dataset, plot: &PlotDocument) -> Vec<String> {
    let mut names = vec!["Index".to_string()];
    if let Some(meta) = dataset.variable(&plot.variable) {
        for dim in &meta.dimensions {
            if !names.iter().any(|n| n == dim) {
                names.push(dim.clone());
            }
        }
    }
    let free = plot.x_dim.as_deref();
    for meta in dataset.variables() {
        if !meta.dtype.is_numeric() {
            continue;
        }
        let aligns = match free {
            Some(dim) => meta.dimensions.iter().any(|d| d == dim),
            None => meta.rank() <= 1,
        };
        if !aligns {
            continue;
        }
        if !names.iter().any(|n| n == &meta.name) {
            names.push(meta.name.clone());
        }
    }
    names
}

/// Build a selection that keeps `free_dim` open and copies fixed indexes from the plot.
pub fn aligned_selection(
    dataset_id: &str,
    meta: &VariableMetadata,
    plot: &PlotDocument,
    free_dim: Option<&str>,
) -> DimensionSelection {
    let mut selection = DimensionSelection::new(dataset_id, meta.name.clone());
    for (name, &_len) in meta.dimensions.iter().zip(meta.shape.iter()) {
        let sel = if free_dim == Some(name.as_str()) {
            DimSel::all()
        } else if let Some((_, plot_sel)) = plot.selection.dims.iter().find(|(n, _)| n == name) {
            if plot_sel.reduces() {
                plot_sel.clone()
            } else {
                DimSel::index(0)
            }
        } else {
            DimSel::index(0)
        };
        selection.dims.push((name.clone(), sel));
    }
    selection
}

pub struct AxisSeries {
    pub name: String,
    pub values: Vec<f64>,
    pub units: Option<String>,
    pub mask: Vec<bool>,
}

pub fn series_from_array_coordinate(array: &DataArray, name: &str) -> Option<AxisSeries> {
    let coord = array.coordinates.iter().find(|c| c.name == name)?;
    Some(series_from_coord(coord, array.len()))
}

pub fn series_from_coord(coord: &CoordinateAxis, len: usize) -> AxisSeries {
    let mut values = coord.values.clone();
    if values.len() != len {
        values = (0..len).map(|i| i as f64).collect();
    }
    AxisSeries {
        name: coord.name.clone(),
        mask: vec![true; values.len()],
        values,
        units: coord.units.clone(),
    }
}

pub fn index_series(len: usize) -> AxisSeries {
    AxisSeries {
        name: "Index".into(),
        values: (0..len).map(|i| i as f64).collect(),
        units: None,
        mask: vec![true; len],
    }
}

pub fn series_from_values(array: &DataArray) -> AxisSeries {
    AxisSeries {
        name: array.variable.clone(),
        values: array.values.clone(),
        units: array.units.clone(),
        mask: array.mask.valid.clone(),
    }
}

/// Pack X/Y series into the 1-D array consumed by the line renderer.
pub fn pack_line_array(raw: &DataArray, x: AxisSeries, y: AxisSeries) -> Result<DataArray, String> {
    if x.values.len() != y.values.len() {
        return Err(format!(
            "axis length mismatch: {} has {}, {} has {}",
            x.name,
            x.values.len(),
            y.name,
            y.values.len()
        ));
    }
    let len = y.values.len();
    let mut values = Vec::with_capacity(len);
    let mut mask = Vec::with_capacity(len);
    for i in 0..len {
        let x_ok = x.mask.get(i).copied().unwrap_or(true) && x.values[i].is_finite();
        let y_ok = y.mask.get(i).copied().unwrap_or(true) && y.values[i].is_finite();
        if x_ok && y_ok {
            values.push(y.values[i]);
            mask.push(true);
        } else {
            values.push(f64::NAN);
            mask.push(false);
        }
    }
    let mut array = raw.clone();
    array.variable = y.name.clone();
    array.shape = vec![len];
    array.values = values;
    array.mask = data_core::DataMask { valid: mask };
    array.units = y.units;
    array.coordinates = vec![CoordinateAxis {
        name: x.name,
        values: x.values,
        units: x.units,
    }];
    Ok(array)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_defaults_put_height_on_y() {
        let (x, y) = default_line_axis_sources("Temp", Some("MSL_alt"));
        assert_eq!(x.as_deref(), Some("Temp"));
        assert_eq!(y.as_deref(), Some("MSL_alt"));
    }

    #[test]
    fn time_series_keeps_variable_on_y() {
        let (x, y) = default_line_axis_sources("T2", Some("Time"));
        assert_eq!(x.as_deref(), Some("Time"));
        assert_eq!(y.as_deref(), Some("T2"));
    }

    #[test]
    fn coordinate_variable_defaults_to_index_on_x() {
        let (x, y) = default_line_axis_sources("MSL_alt", Some("MSL_alt"));
        assert_eq!(x.as_deref(), Some("Index"));
        assert_eq!(y.as_deref(), Some("MSL_alt"));
    }
}
