//! Plot document model, axes and colormaps — independent of file formats.

mod axis;
mod colormap;
mod coords;
mod document;

pub use axis::{AxisSpec, Tick, build_ticks};
pub use colormap::{CURATED_COLORMAPS, ColorStop, Colormap};
pub use coords::{packing_legend, sync_axes_from_array};
pub use document::{PlotDocument, PlotKind, PlotStyle};

use render_api::Rgba;

/// Shared layout insets for plot frames (pixels).
#[derive(Debug, Clone, Copy)]
pub struct PlotInsets {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

impl Default for PlotInsets {
    fn default() -> Self {
        Self {
            left: 56.0,
            right: 72.0,
            top: 36.0,
            bottom: 44.0,
        }
    }
}

pub fn nice_ticks(min: f64, max: f64, count: usize) -> Vec<f64> {
    if !min.is_finite() || !max.is_finite() || count == 0 {
        return Vec::new();
    }
    let mut lo = min.min(max);
    let mut hi = min.max(max);
    if (hi - lo).abs() < f64::EPSILON {
        lo -= 1.0;
        hi += 1.0;
    }
    let span = hi - lo;
    let raw = span / count as f64;
    let mag = 10f64.powf(raw.log10().floor());
    let norm = raw / mag;
    let step = if norm < 1.5 {
        1.0
    } else if norm < 3.0 {
        2.0
    } else if norm < 7.0 {
        5.0
    } else {
        10.0
    } * mag;
    let start = (lo / step).floor() * step;
    let mut ticks = Vec::new();
    let mut v = start;
    while v <= hi + step * 0.5 {
        if v >= lo - step * 0.01 {
            ticks.push(v);
        }
        v += step;
        if ticks.len() > count * 3 {
            break;
        }
    }
    ticks
}

pub fn lerp_color(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    Rgba::new(
        (a.r as f32 + (b.r as f32 - a.r as f32) * t).round() as u8,
        (a.g as f32 + (b.g as f32 - a.g as f32) * t).round() as u8,
        (a.b as f32 + (b.b as f32 - a.b as f32) * t).round() as u8,
        (a.a as f32 + (b.a as f32 - a.a as f32) * t).round() as u8,
    )
}
