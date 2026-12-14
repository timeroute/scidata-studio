//! Slice helpers operating on dense row-major buffers.

use data_core::{
    CoordinateAxis, DataArray, DataMask, DatasetId, DimensionSelection, SelectionError,
    VariableMetadata,
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ProcessError {
    #[error(transparent)]
    Selection(#[from] SelectionError),
    #[error("{0}")]
    Message(String),
}

/// Extract a dense sub-array from a full variable buffer using [`DimensionSelection`].
pub fn slice_buffer(
    dataset_id: DatasetId,
    meta: &VariableMetadata,
    full_shape: &[usize],
    full_values: &[f64],
    full_mask: Option<&[bool]>,
    coordinates: &[CoordinateAxis],
    selection: &DimensionSelection,
) -> Result<DataArray, ProcessError> {
    if full_shape != meta.shape.as_slice() {
        return Err(ProcessError::Message(format!(
            "shape mismatch for {}: {:?} vs {:?}",
            meta.name, full_shape, meta.shape
        )));
    }
    let expected_len: usize = full_shape.iter().product();
    if full_values.len() != expected_len {
        return Err(ProcessError::Message(format!(
            "buffer length {} does not match shape product {expected_len}",
            full_values.len()
        )));
    }

    let axis_indices: Vec<Vec<usize>> = selection
        .dims
        .iter()
        .zip(full_shape.iter())
        .map(|((_, sel), &len)| sel.indices(len))
        .collect::<Result<_, _>>()?;

    let out_shape = selection.output_shape(meta)?;
    let out_len: usize = if out_shape.is_empty() {
        1
    } else {
        out_shape.iter().product()
    };

    let mut values = Vec::with_capacity(out_len);
    let mut mask = Vec::with_capacity(out_len);
    let mut out_coords = Vec::new();

    // Keep coordinates for non-reduced axes.
    for ((name, sel), coord) in selection.dims.iter().zip(coordinates.iter()) {
        if sel.reduces() {
            continue;
        }
        if coord.name == *name {
            let idxs = sel.indices(coord.values.len()).unwrap_or_default();
            let values: Vec<f64> = idxs
                .iter()
                .filter_map(|&i| coord.values.get(i).copied())
                .collect();
            out_coords.push(CoordinateAxis {
                name: coord.name.clone(),
                values,
                units: coord.units.clone(),
            });
        }
    }

    let strides = row_major_strides(full_shape);
    walk_indices(&axis_indices, &mut Vec::new(), &mut |picked| {
        let flat = flat_index(picked, &strides);
        let raw = full_values[flat];
        let valid = full_mask.map(|m| m[flat]).unwrap_or(raw.is_finite());
        let decoded = if valid {
            meta.decode_value(raw)
        } else {
            None
        };
        match decoded {
            Some(v) => {
                values.push(v);
                mask.push(true);
            }
            None => {
                values.push(f64::NAN);
                mask.push(false);
            }
        }
    });

    Ok(DataArray::from_decoded(
        dataset_id,
        meta,
        out_shape,
        values,
        DataMask { valid: mask },
        out_coords,
    ))
}

fn row_major_strides(shape: &[usize]) -> Vec<usize> {
    let mut strides = vec![1; shape.len()];
    for i in (0..shape.len().saturating_sub(1)).rev() {
        strides[i] = strides[i + 1] * shape[i + 1];
    }
    strides
}

fn flat_index(indices: &[usize], strides: &[usize]) -> usize {
    indices.iter().zip(strides.iter()).map(|(i, s)| i * s).sum()
}

fn walk_indices(axes: &[Vec<usize>], current: &mut Vec<usize>, visit: &mut dyn FnMut(&[usize])) {
    if current.len() == axes.len() {
        visit(current);
        return;
    }
    let axis = &axes[current.len()];
    for &i in axis {
        current.push(i);
        walk_indices(axes, current, visit);
        current.pop();
    }
}

/// Soft cap on free cells for heatmap display (after stride). ~1024².
pub const MAX_DISPLAY_CELLS: usize = 1_048_576;

/// Build a default selection that yields a 2D field when possible, else 1D.
pub fn default_plot_selection(
    dataset_id: &str,
    meta: &VariableMetadata,
) -> DimensionSelection {
    DimensionSelection::from_variable_defaults(dataset_id, meta)
}

/// Increase strides on free axes so the output cell count stays under `max_cells`.
///
/// Used for large 2D fields so we read/render a screen-friendly grid instead of
/// the full native resolution. Mutates `All` / `Range` selections only.
pub fn apply_display_limit(
    selection: &mut DimensionSelection,
    meta: &VariableMetadata,
    max_cells: usize,
) {
    let max_cells = max_cells.max(1);
    for _ in 0..8 {
        let Ok(shape) = selection.output_shape(meta) else {
            return;
        };
        if shape.len() < 2 {
            return;
        }
        let cells = shape.iter().try_fold(1usize, |a, &b| a.checked_mul(b));
        let Some(cells) = cells else {
            bump_free_strides(selection, 4);
            continue;
        };
        if cells <= max_cells {
            return;
        }
        let factor = ((cells as f64 / max_cells as f64).sqrt().ceil() as usize).max(2);
        bump_free_strides(selection, factor);
    }
}

fn bump_free_strides(selection: &mut DimensionSelection, factor: usize) {
    let factor = factor.max(2);
    for (_, sel) in selection.dims.iter_mut() {
        match sel {
            data_core::DimSel::All { stride } => {
                *stride = (*stride).max(1).saturating_mul(factor);
            }
            data_core::DimSel::Range { stride, .. } => {
                *stride = (*stride).max(1).saturating_mul(factor);
            }
            data_core::DimSel::Index(_) => {}
        }
    }
}

/// Decode a packed buffer that is already sliced to `out_shape` (hyperslab path).
pub fn array_from_packed_slice(
    dataset_id: DatasetId,
    meta: &VariableMetadata,
    out_shape: Vec<usize>,
    packed: &[f64],
    coordinates: Vec<CoordinateAxis>,
) -> Result<DataArray, ProcessError> {
    let expected: usize = if out_shape.is_empty() {
        1
    } else {
        out_shape.iter().product()
    };
    if packed.len() != expected {
        return Err(ProcessError::Message(format!(
            "packed length {} does not match output shape product {expected}",
            packed.len()
        )));
    }
    let mut values = Vec::with_capacity(expected);
    let mut mask = Vec::with_capacity(expected);
    for &raw in packed {
        match meta.decode_value(raw) {
            Some(v) => {
                values.push(v);
                mask.push(true);
            }
            None => {
                values.push(f64::NAN);
                mask.push(false);
            }
        }
    }
    Ok(DataArray::from_decoded(
        dataset_id,
        meta,
        out_shape,
        values,
        DataMask { valid: mask },
        coordinates,
    ))
}

/// Summary statistics over finite, valid samples.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArrayStats {
    pub count: usize,
    pub finite: usize,
    pub nan_or_masked: usize,
    pub min: f64,
    pub max: f64,
    pub mean: f64,
}

impl ArrayStats {
    pub fn from_array(array: &DataArray) -> Option<Self> {
        let mut min = f64::INFINITY;
        let mut max = f64::NEG_INFINITY;
        let mut sum = 0.0;
        let mut finite = 0usize;
        let mut nan_or_masked = 0usize;
        for (i, &v) in array.values.iter().enumerate() {
            if !array.mask.is_valid(i) || !v.is_finite() {
                nan_or_masked += 1;
                continue;
            }
            finite += 1;
            min = min.min(v);
            max = max.max(v);
            sum += v;
        }
        if finite == 0 {
            return None;
        }
        Some(Self {
            count: array.values.len(),
            finite,
            nan_or_masked,
            min,
            max,
            mean: sum / finite as f64,
        })
    }
}

/// Equal-width histogram over finite valid samples.
pub fn histogram(array: &DataArray, bins: usize) -> Option<(f64, f64, Vec<usize>)> {
    let bins = bins.clamp(4, 128);
    let stats = ArrayStats::from_array(array)?;
    let span = (stats.max - stats.min).abs().max(f64::EPSILON);
    let mut counts = vec![0usize; bins];
    for (i, &v) in array.values.iter().enumerate() {
        if !array.mask.is_valid(i) || !v.is_finite() {
            continue;
        }
        let t = ((v - stats.min) / span * bins as f64).floor() as usize;
        let idx = t.min(bins - 1);
        counts[idx] += 1;
    }
    Some((stats.min, stats.max, counts))
}

/// Downsample a 1D series for plotting.
pub fn downsample_1d(values: &[f64], max_points: usize) -> Vec<(usize, f64)> {
    if values.len() <= max_points || max_points == 0 {
        return values.iter().copied().enumerate().collect();
    }
    let step = values.len() as f64 / max_points as f64;
    let mut out = Vec::with_capacity(max_points);
    for i in 0..max_points {
        let idx = ((i as f64 + 0.5) * step) as usize;
        let idx = idx.min(values.len() - 1);
        out.push((idx, values[idx]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use data_core::{DType, DimSel};

    #[test]
    fn slice_time_zero_2d() {
        let meta = VariableMetadata::new(
            "T2",
            DType::F32,
            vec!["Time".into(), "y".into(), "x".into()],
            vec![2, 2, 3],
        );
        // t0: 1..6, t1: 10..15
        let values: Vec<f64> = (1..=6).chain(10..=15).map(|v| v as f64).collect();
        let sel = DimensionSelection::new("ds", "T2")
            .with_dim("Time", DimSel::index(0))
            .with_dim("y", DimSel::all())
            .with_dim("x", DimSel::all());
        let arr = slice_buffer(
            DatasetId::new(),
            &meta,
            &meta.shape,
            &values,
            None,
            &[],
            &sel,
        )
        .unwrap();
        assert_eq!(arr.shape, vec![2, 3]);
        assert_eq!(arr.values, vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    }

    #[test]
    fn display_limit_raises_stride_on_large_2d() {
        let meta = VariableMetadata::new(
            "field",
            DType::F32,
            vec!["y".into(), "x".into()],
            vec![4000, 4000],
        );
        let mut sel = DimensionSelection::new("ds", "field")
            .with_dim("y", DimSel::all())
            .with_dim("x", DimSel::all());
        apply_display_limit(&mut sel, &meta, 1_000_000);
        let shape = sel.output_shape(&meta).unwrap();
        let cells: usize = shape.iter().product();
        assert!(cells <= 1_000_000, "cells={cells} shape={shape:?}");
        assert!(matches!(sel.dims[0].1, DimSel::All { stride } if stride > 1));
    }
}
