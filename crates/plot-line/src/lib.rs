//! 1D line plot drawing onto a CPU framebuffer.

mod digits;

use data_core::DataArray;
use data_processing::downsample_1d;
use plot_core::{PlotDocument, PlotInsets, PlotKind, build_ticks};
use plot_interaction::ViewTransform;
use render_api::{PlotRenderer, Rgba};
use render_cpu::CpuRenderer;

pub struct LinePlot;

#[derive(Debug, Clone, Copy)]
pub struct LineProbe {
    pub index: usize,
    pub x: f64,
    pub value: f64,
}

impl LinePlot {
    pub fn render(doc: &PlotDocument, data: &DataArray, width: u32, height: u32) -> CpuRenderer {
        Self::render_with_view(doc, data, width, height, None)
    }

    pub fn render_with_view(
        doc: &PlotDocument,
        data: &DataArray,
        width: u32,
        height: u32,
        view: Option<&ViewTransform>,
    ) -> CpuRenderer {
        let mut renderer = CpuRenderer::new(width, height);
        let bg = Rgba::new(
            doc.style.background[0],
            doc.style.background[1],
            doc.style.background[2],
            doc.style.background[3],
        );
        renderer.clear(bg);

        let insets = PlotInsets::default();
        let plot_x0 = insets.left;
        let plot_y0 = insets.top;
        let plot_x1 = width as f32 - insets.right;
        let plot_y1 = height as f32 - insets.bottom;
        if plot_x1 <= plot_x0 || plot_y1 <= plot_y0 {
            return renderer;
        }

        let series: Vec<f64> = if let Some(vals) = data.as_1d() {
            vals.to_vec()
        } else {
            data.values.clone()
        };
        if series.is_empty() {
            return renderer;
        }

        let xs = x_values(doc, data, series.len());

        let (ymin, ymax) = series
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .fold(None, |acc, v| match acc {
                None => Some((v, v)),
                Some((a, b)) => Some((a.min(v), b.max(v))),
            })
            .unwrap_or((0.0, 1.0));
        let (xmin, xmax) = xs
            .iter()
            .copied()
            .fold((xs[0], xs[0]), |(a, b), v| (a.min(v), b.max(v)));
        let (xmin, xmax) = doc.x_axis.resolve_range(xmin, xmax);
        let (ymin, ymax) = doc.y_axis.resolve_range(ymin, ymax);
        let (xmin, xmax, ymin, ymax) = if let Some(v) = view {
            (v.x_min, v.x_max, v.y_min, v.y_max)
        } else {
            (xmin, xmax, ymin, ymax)
        };
        if ![xmin, xmax, ymin, ymax].into_iter().all(f64::is_finite) {
            return renderer;
        }

        let fb = renderer.framebuffer_mut();
        fb.fill_rect(
            plot_x0 as i32,
            plot_y0 as i32,
            plot_x1 as i32,
            plot_y1 as i32,
            bg,
        );

        let ink = contrasting_ink(bg);
        let grid = muted_ink(bg);
        let xticks = build_ticks(xmin, xmax, plot_x0, plot_x1, 6);
        let yticks = build_ticks(ymin, ymax, plot_y1, plot_y0, 6);
        if doc.style.grid {
            for t in &xticks {
                if !tick_inside(t.value, t.position, xmin, xmax, plot_x0, plot_x1) {
                    continue;
                }
                fb.line(
                    t.position as i32,
                    plot_y0 as i32,
                    t.position as i32,
                    plot_y1 as i32,
                    grid,
                );
            }
            for t in &yticks {
                if !tick_inside(t.value, t.position, ymin, ymax, plot_y0, plot_y1) {
                    continue;
                }
                fb.line(
                    plot_x0 as i32,
                    t.position as i32,
                    plot_x1 as i32,
                    t.position as i32,
                    grid,
                );
            }
        }
        for t in &xticks {
            if !tick_inside(t.value, t.position, xmin, xmax, plot_x0, plot_x1) {
                continue;
            }
            let label_w = digits::text_width(&t.label);
            let x = (t.position as i32 - label_w / 2).max(0);
            digits::draw_text_5x7(fb, x, plot_y1 as i32 + 6, &t.label, ink);
        }
        for t in &yticks {
            if !tick_inside(t.value, t.position, ymin, ymax, plot_y0, plot_y1) {
                continue;
            }
            let label_w = digits::text_width(&t.label);
            let x = (plot_x0 as i32 - label_w - 4).max(0);
            digits::draw_text_5x7(fb, x, t.position as i32 - 3, &t.label, ink);
        }

        let samples = downsample_1d(&series, ((plot_x1 - plot_x0) as usize).max(64));
        let preferred = Rgba::new(
            doc.style.line_color[0],
            doc.style.line_color[1],
            doc.style.line_color[2],
            doc.style.line_color[3],
        );
        let line = if color_distance(preferred, bg) < 80 {
            ink
        } else {
            preferred
        };
        let xspan = (xmax - xmin).abs().max(f64::EPSILON);
        let yspan = (ymax - ymin).abs().max(f64::EPSILON);

        let scatter = matches!(doc.kind, PlotKind::Scatter);
        let mut prev: Option<(i32, i32)> = None;
        for (idx, y) in samples {
            if !y.is_finite() {
                prev = None;
                continue;
            }
            let x = xs.get(idx).copied().unwrap_or(idx as f64);
            if !x.is_finite() {
                prev = None;
                continue;
            }
            let px = plot_x0 + ((x - xmin) / xspan) as f32 * (plot_x1 - plot_x0);
            let py = plot_y1 - ((y - ymin) / yspan) as f32 * (plot_y1 - plot_y0);
            let Some(p) = pixel_point(px, py) else {
                prev = None;
                continue;
            };
            if scatter {
                // Marker is a 3×3 rect around the point; use saturating math so
                // extreme zoom / out-of-range casts cannot overflow in debug.
                fb.fill_rect(
                    p.0.saturating_sub(1),
                    p.1.saturating_sub(1),
                    p.0.saturating_add(2),
                    p.1.saturating_add(2),
                    line,
                );
            } else if let Some(q) = prev {
                fb.line(q.0, q.1, p.0, p.1, line);
            }
            prev = Some(p);
        }

        let border = ink;
        fb.line(
            plot_x0 as i32,
            plot_y0 as i32,
            plot_x1 as i32,
            plot_y0 as i32,
            border,
        );
        fb.line(
            plot_x0 as i32,
            plot_y1 as i32,
            plot_x1 as i32,
            plot_y1 as i32,
            border,
        );
        fb.line(
            plot_x0 as i32,
            plot_y0 as i32,
            plot_x0 as i32,
            plot_y1 as i32,
            border,
        );
        fb.line(
            plot_x1 as i32,
            plot_y0 as i32,
            plot_x1 as i32,
            plot_y1 as i32,
            border,
        );

        renderer
    }

    pub fn probe(doc: &PlotDocument, data: &DataArray, u: f32) -> Option<LineProbe> {
        let series: Vec<f64> = if let Some(vals) = data.as_1d() {
            vals.to_vec()
        } else {
            data.values.clone()
        };
        if series.is_empty() {
            return None;
        }
        let xs = x_values(doc, data, series.len());
        let (xmin, xmax) = xs
            .iter()
            .copied()
            .fold((xs[0], xs[0]), |(a, b), v| (a.min(v), b.max(v)));
        let (xmin, xmax) = doc.x_axis.resolve_range(xmin, xmax);
        let target = xmin + (xmax - xmin) * u.clamp(0.0, 1.0) as f64;
        let mut best = 0usize;
        let mut best_d = f64::INFINITY;
        for (i, &x) in xs.iter().enumerate() {
            let d = (x - target).abs();
            if d < best_d {
                best_d = d;
                best = i;
            }
        }
        let value = data.value_at(best)?;
        Some(LineProbe {
            index: best,
            x: xs[best],
            value,
        })
    }
}

fn tick_inside(value: f64, position: f32, a: f64, b: f64, pixel0: f32, pixel1: f32) -> bool {
    let lo = a.min(b);
    let hi = a.max(b);
    let pad = (hi - lo).abs() * 1e-6 + 1e-9;
    let pix_lo = pixel0.min(pixel1);
    let pix_hi = pixel0.max(pixel1);
    value >= lo - pad && value <= hi + pad && position >= pix_lo - 0.5 && position <= pix_hi + 0.5
}

fn luma(color: Rgba) -> u32 {
    (color.r as u32 * 3 + color.g as u32 * 6 + color.b as u32) / 10
}

fn color_distance(a: Rgba, b: Rgba) -> u32 {
    a.r.abs_diff(b.r) as u32 + a.g.abs_diff(b.g) as u32 + a.b.abs_diff(b.b) as u32
}

fn contrasting_ink(bg: Rgba) -> Rgba {
    if luma(bg) >= 140 {
        Rgba::rgb(28, 36, 48)
    } else {
        Rgba::rgb(226, 232, 240)
    }
}

fn muted_ink(bg: Rgba) -> Rgba {
    if luma(bg) >= 140 {
        Rgba::rgb(176, 184, 194)
    } else {
        Rgba::rgb(70, 82, 96)
    }
}

fn x_values(doc: &PlotDocument, data: &DataArray, len: usize) -> Vec<f64> {
    let coord = doc
        .x_source
        .as_ref()
        .or(doc.x_dim.as_ref())
        .and_then(|name| data.coordinates.iter().find(|c| &c.name == name))
        .or_else(|| data.coordinates.first());
    if let Some(c) = coord
        && c.values.len() == len
    {
        return c.values.clone();
    }
    (0..len).map(|i| i as f64).collect()
}

/// Map plot-space floats to drawable pixels. Rejects non-finite values and
/// clamps so marker padding (`±2`) cannot overflow `i32` arithmetic.
fn pixel_point(px: f32, py: f32) -> Option<(i32, i32)> {
    if !px.is_finite() || !py.is_finite() {
        return None;
    }
    // Stay well inside i32 so f32 rounding cannot land on i32::MAX/MIN.
    const LIMIT: f32 = 1_000_000_000.0;
    let px = px.clamp(-LIMIT, LIMIT);
    let py = py.clamp(-LIMIT, LIMIT);
    Some((px as i32, py as i32))
}

#[cfg(test)]
mod tests {
    use super::*;
    use data_core::{CoordinateAxis, DType, DataArray, DataMask, DatasetId, DimensionSelection};
    use plot_core::{AxisSpec, PlotDocument, PlotKind, PlotStyle};

    #[test]
    fn scatter_extreme_coords_do_not_overflow() {
        let id = DatasetId::new();
        let data = DataArray {
            dataset_id: id,
            variable: "v".into(),
            dtype: DType::F64,
            shape: vec![4],
            values: vec![1e30, -1e30, f64::NAN, 0.0],
            mask: DataMask::all_valid(4),
            coordinates: vec![CoordinateAxis {
                name: "x".into(),
                values: vec![-1e30, 1e30, 0.0, 1.0],
                units: None,
            }],
            units: None,
            long_name: None,
        };
        let doc = PlotDocument {
            id: "t".into(),
            kind: PlotKind::Scatter,
            dataset_id: id.to_string(),
            variable: "v".into(),
            selection: DimensionSelection::new(id.to_string(), "v"),
            x_axis: AxisSpec::auto("x"),
            y_axis: AxisSpec::auto("y"),
            style: PlotStyle::default(),
            time_index: 0,
            x_dim: Some("x".into()),
            x_source: Some("x".into()),
            y_source: Some("v".into()),
            vmin: None,
            vmax: None,
            vector_uv: None,
        };
        let _ = LinePlot::render(&doc, &data, 320, 240);
    }

    #[test]
    fn profile_line_draws_visible_pixels() {
        let id = DatasetId::new();
        let n = 64;
        let xs: Vec<f64> = (0..n).map(|i| -70.0 + i as f64).collect();
        let ys: Vec<f64> = (0..n).map(|i| 2.0 + i as f64).collect();
        let data = DataArray {
            dataset_id: id,
            variable: "MSL_alt".into(),
            dtype: DType::F64,
            shape: vec![n],
            values: ys,
            mask: DataMask::all_valid(n),
            coordinates: vec![CoordinateAxis {
                name: "Temp".into(),
                values: xs,
                units: Some("Celsius_degree".into()),
            }],
            units: Some("km".into()),
            long_name: None,
        };
        let mut doc = PlotDocument::new_line(
            "t",
            id.to_string(),
            "Temp",
            DimensionSelection::new(id.to_string(), "Temp"),
        );
        doc.x_source = Some("Temp".into());
        doc.y_source = Some("MSL_alt".into());
        doc.style.background = [255, 255, 255, 255];
        // A dark preferred color must stay visible on a light plot background.
        doc.style.line_color = [20, 20, 20, 255];
        let rendered = LinePlot::render(&doc, &data, 480, 320);
        let line = doc.style.line_color;
        let lineish = rendered
            .framebuffer()
            .pixels
            .iter()
            .filter(|px| {
                px.r.abs_diff(line[0]) < 8
                    && px.g.abs_diff(line[1]) < 8
                    && px.b.abs_diff(line[2]) < 8
            })
            .count();
        assert!(
            lineish > 40,
            "profile line should be visible, line pixels={lineish}"
        );
    }

    #[test]
    fn pixel_point_rejects_nan_and_clamps() {
        assert!(pixel_point(f32::NAN, 0.0).is_none());
        let (x, y) = pixel_point(1.0e20, -1.0e20).unwrap();
        assert!(x < i32::MAX - 2);
        assert!(y > i32::MIN + 2);
        let _ = x.saturating_add(2);
        let _ = y.saturating_sub(1);
    }
}
