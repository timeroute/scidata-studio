//! Map live [`DataArray`] coordinates onto [`PlotDocument`] axes.

use data_core::DataArray;

use crate::{AxisSpec, PlotDocument, PlotKind};

/// Refresh axis labels / units / auto-ranges from the sliced array.
pub fn sync_axes_from_array(doc: &mut PlotDocument, array: &DataArray) {
    let y_units = array.units.clone();
    match doc.kind {
        PlotKind::Line | PlotKind::Scatter => {
            let x_coord = doc
                .x_source
                .as_ref()
                .or(doc.x_dim.as_ref())
                .and_then(|name| array.coordinates.iter().find(|c| &c.name == name))
                .or_else(|| array.coordinates.first());
            if let Some(c) = x_coord {
                let mut axis = AxisSpec::auto(c.name.clone());
                if let Some(u) = &c.units {
                    axis = axis.with_units(u.clone());
                }
                if let (Some(lo), Some(hi)) = (
                    c.values.iter().copied().reduce(f64::min),
                    c.values.iter().copied().reduce(f64::max),
                ) {
                    if doc.x_axis.auto {
                        axis.min = Some(lo);
                        axis.max = Some(hi);
                    } else {
                        axis.min = doc.x_axis.min;
                        axis.max = doc.x_axis.max;
                        axis.auto = false;
                    }
                }
                doc.x_axis = axis;
            }
            let mut y = AxisSpec::auto(array.variable.clone());
            if let Some(u) = y_units {
                y = y.with_units(u);
            }
            if !doc.y_axis.auto {
                y.auto = false;
                y.min = doc.y_axis.min;
                y.max = doc.y_axis.max;
            }
            doc.y_axis = y;
        }
        PlotKind::Heatmap | PlotKind::Contour => {
            // Rank collapsed by slicing: treat as a 1-D profile axes.
            if array.rank() < 2 {
                let x_coord = array.coordinates.first();
                if let Some(c) = x_coord {
                    let mut axis = AxisSpec::auto(c.name.clone());
                    if let Some(u) = &c.units {
                        axis = axis.with_units(u.clone());
                    }
                    if let (Some(lo), Some(hi)) = (
                        c.values.iter().copied().reduce(f64::min),
                        c.values.iter().copied().reduce(f64::max),
                    ) {
                        axis.min = Some(lo);
                        axis.max = Some(hi);
                    }
                    doc.x_axis = axis;
                }
                let mut y = AxisSpec::auto(array.variable.clone());
                if let Some(u) = y_units {
                    y = y.with_units(u);
                }
                doc.y_axis = y;
                return;
            }
            // Free axes after slice: [y, x] for typical 2D fields.
            let y_coord = array.coordinates.first();
            let x_coord = array.coordinates.get(1);
            if let Some(c) = x_coord {
                let mut axis = AxisSpec::auto(c.name.clone());
                if let Some(u) = &c.units {
                    axis = axis.with_units(u.clone());
                }
                if let (Some(lo), Some(hi)) = (
                    c.values.iter().copied().reduce(f64::min),
                    c.values.iter().copied().reduce(f64::max),
                ) {
                    axis.min = Some(lo);
                    axis.max = Some(hi);
                }
                doc.x_axis = axis;
            }
            if let Some(c) = y_coord {
                let mut axis = AxisSpec::auto(c.name.clone());
                if let Some(u) = &c.units {
                    axis = axis.with_units(u.clone());
                }
                if let (Some(lo), Some(hi)) = (
                    c.values.iter().copied().reduce(f64::min),
                    c.values.iter().copied().reduce(f64::max),
                ) {
                    axis.min = Some(lo);
                    axis.max = Some(hi);
                }
                doc.y_axis = axis;
            }
            let _ = y_units;
        }
    }
}

/// Format packing attrs for legend / status lines.
pub fn packing_legend(fill: Option<f64>, scale: Option<f64>, offset: Option<f64>) -> String {
    let mut parts = Vec::new();
    if let Some(v) = fill {
        parts.push(format!("fill={v}"));
    }
    if let Some(v) = scale {
        parts.push(format!("scale={v}"));
    }
    if let Some(v) = offset {
        parts.push(format!("offset={v}"));
    }
    parts.join(" · ")
}
