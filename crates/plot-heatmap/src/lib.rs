//! 2D heatmap drawing onto a CPU framebuffer.

mod coastline;
mod digits;
mod vector;

pub use coastline::draw_coastlines;
pub use vector::render_vector_overlay;

use data_core::DataArray;
use digits::draw_text_5x7;
use plot_core::{PlotDocument, PlotInsets, PlotKind, build_ticks};
use plot_interaction::ViewTransform;
use render_api::{Framebuffer, PlotRenderer, Rgba};
use render_cpu::CpuRenderer;

pub struct HeatmapPlot;

#[derive(Debug, Clone, Copy)]
pub struct HeatmapProbe {
    pub row: usize,
    pub col: usize,
    pub x: f64,
    pub y: f64,
    pub value: f64,
}

impl HeatmapPlot {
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

        let insets = PlotInsets {
            right: 88.0,
            ..PlotInsets::default()
        };
        let plot_x0 = insets.left;
        let plot_y0 = insets.top;
        let plot_x1 = width as f32 - insets.right;
        let plot_y1 = height as f32 - insets.bottom;
        if plot_x1 <= plot_x0 || plot_y1 <= plot_y0 {
            return renderer;
        }

        let (ny, nx, values) = match data.as_2d() {
            Some(v) => v,
            None => return renderer,
        };
        if ny == 0 || nx == 0 {
            return renderer;
        }

        let (dmin, dmax) = data.finite_minmax().unwrap_or((0.0, 1.0));
        let vmin = doc.vmin.unwrap_or(dmin);
        let vmax = doc.vmax.unwrap_or(dmax);
        let cmap = doc.colormap();

        let (x_lo, x_hi) = axis_extent(data, 1).unwrap_or((0.0, (nx - 1) as f64));
        let (y_lo, y_hi) = axis_extent(data, 0).unwrap_or((0.0, (ny - 1) as f64));
        let (x_lo, x_hi, y_lo, y_hi) = if let Some(v) = view {
            (v.x_min, v.x_max, v.y_min, v.y_max)
        } else {
            (x_lo, x_hi, y_lo, y_hi)
        };

        let fb = renderer.framebuffer_mut();
        let plot_w = (plot_x1 - plot_x0).max(1.0);
        let plot_h = (plot_y1 - plot_y0).max(1.0);

        // The column index depends only on px and the row index only on py,
        // so resolve each axis once instead of scanning the coordinate axis
        // for every pixel (plot_w + plot_h lookups, not plot_w * plot_h).
        let col_indices = axis_pixel_indices(data, 1, nx, plot_w, x_lo, x_hi, false);
        let row_indices = axis_pixel_indices(data, 0, ny, plot_h, y_lo, y_hi, true);
        for (py, &j) in row_indices.iter().enumerate() {
            for (px, &i) in col_indices.iter().enumerate() {
                let px = px as i32;
                let py = py as i32;
                let idx = j * nx + i;
                let color = if data.mask.is_valid(idx) {
                    cmap.map_value(values[idx], vmin, vmax)
                } else {
                    Rgba::rgb(30, 30, 30)
                };
                fb.set(plot_x0 as i32 + px, plot_y0 as i32 + py, color);
            }
        }

        // Coastline basemap only when the axes are named lon/lat, not grid indexes.
        if axes_are_geographic(data) {
            draw_coastlines(fb, x_lo, x_hi, y_lo, y_hi, plot_x0, plot_y0, plot_w, plot_h);
        }

        // Contour overlays via the `contour` crate (d3-contour / smoothed isolines).
        if matches!(doc.kind, PlotKind::Contour) {
            draw_contours(
                fb, data, ny, nx, values, vmin, vmax, plot_x0, plot_y0, plot_w, plot_h, x_lo, x_hi,
                y_lo, y_hi,
            );
        }

        // Colorbar
        let cb_x0 = (plot_x1 + 16.0) as i32;
        let cb_x1 = (plot_x1 + 32.0) as i32;
        let cb_y0 = plot_y0 as i32;
        let cb_y1 = plot_y1 as i32;
        for y in cb_y0..cb_y1 {
            let t = 1.0 - (y - cb_y0) as f32 / (cb_y1 - cb_y0).max(1) as f32;
            let color = cmap.map(t);
            for x in cb_x0..cb_x1 {
                fb.set(x, y, color);
            }
        }

        // Colorbar ticks + labels (y inverted: vmax at top).
        let ticks = build_ticks(vmin, vmax, plot_y1, plot_y0, 5);
        // Pick high-contrast ink against the plot background (light vs dark theme).
        let bg_luma = (doc.style.background[0] as u16
            + doc.style.background[1] as u16
            + doc.style.background[2] as u16)
            / 3;
        let tick_color = if bg_luma >= 140 {
            Rgba::rgb(28, 35, 45)
        } else {
            Rgba::rgb(230, 235, 240)
        };
        for tick in &ticks {
            if !tick_in_range(tick.value, vmin, vmax) {
                continue;
            }
            let y = tick.position.round() as i32;
            if y < cb_y0 || y > cb_y1 {
                continue;
            }
            fb.line(cb_x1, y, cb_x1 + 5, y, tick_color);
            // Vertically center the 7px glyph on the tick, kept on the bar.
            let label_y = (y - 3).clamp(cb_y0, (cb_y1 - 7).max(cb_y0));
            draw_text_5x7(fb, cb_x1 + 7, label_y, &tick.label, tick_color);
        }

        let xticks = build_ticks(x_lo, x_hi, plot_x0, plot_x1, 5);
        let yticks = build_ticks(y_lo, y_hi, plot_y1, plot_y0, 5);
        for tick in &xticks {
            if !tick_in_range(tick.value, x_lo, x_hi) {
                continue;
            }
            let x = tick.position.round() as i32;
            if x < plot_x0 as i32 || x > plot_x1 as i32 {
                continue;
            }
            fb.line(x, plot_y1 as i32, x, plot_y1 as i32 + 4, tick_color);
            let label_w = digits::text_width(&tick.label);
            let lx = (x - label_w / 2).max(0);
            draw_text_5x7(fb, lx, plot_y1 as i32 + 6, &tick.label, tick_color);
        }
        for tick in &yticks {
            if !tick_in_range(tick.value, y_lo, y_hi) {
                continue;
            }
            let y = tick.position.round() as i32;
            if y < plot_y0 as i32 || y > plot_y1 as i32 {
                continue;
            }
            fb.line(plot_x0 as i32 - 4, y, plot_x0 as i32, y, tick_color);
            let label_w = digits::text_width(&tick.label);
            let lx = (plot_x0 as i32 - label_w - 6).max(0);
            draw_text_5x7(fb, lx, y - 3, &tick.label, tick_color);
        }
        if let Some(name) = data.coordinates.get(1).map(|c| c.name.as_str()) {
            let title_w = digits::text_width(name);
            let tx = ((plot_x0 + plot_x1) as i32 - title_w) / 2;
            draw_text_5x7(
                fb,
                tx.max(0),
                (height as i32 - 12).max(plot_y1 as i32 + 16),
                name,
                tick_color,
            );
        }
        if let Some(name) = data.coordinates.first().map(|c| c.name.as_str()) {
            draw_text_5x7(fb, 4, 4, name, tick_color);
        }

        let border = Rgba::rgb(90, 100, 115);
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

    /// Draw a U/V quiver overlay on an already-rendered heatmap framebuffer.
    pub fn overlay_vectors(
        renderer: &mut CpuRenderer,
        u: &DataArray,
        v: &DataArray,
        view: Option<&ViewTransform>,
    ) {
        let width = renderer.framebuffer().width as f32;
        let height = renderer.framebuffer().height as f32;
        let insets = PlotInsets {
            right: 88.0,
            ..PlotInsets::default()
        };
        let plot_x0 = insets.left;
        let plot_y0 = insets.top;
        let plot_x1 = width - insets.right;
        let plot_y1 = height - insets.bottom;
        if plot_x1 <= plot_x0 || plot_y1 <= plot_y0 {
            return;
        }
        let fb = renderer.framebuffer_mut();
        render_vector_overlay(
            fb,
            u,
            v,
            view,
            plot_x0,
            plot_y0,
            plot_x1 - plot_x0,
            plot_y1 - plot_y0,
            0,
        );
    }

    /// Probe value at normalized plot coordinates in \[0,1\]×\[0,1\] (top-left origin).
    pub fn probe(data: &DataArray, u: f32, v: f32) -> Option<HeatmapProbe> {
        Self::probe_with_view(data, u, v, None)
    }

    pub fn probe_with_view(
        data: &DataArray,
        u: f32,
        v: f32,
        view: Option<&ViewTransform>,
    ) -> Option<HeatmapProbe> {
        let (ny, nx, _) = data.as_2d()?;
        if ny == 0 || nx == 0 {
            return None;
        }
        let (x_lo, x_hi) = axis_extent(data, 1).unwrap_or((0.0, (nx - 1) as f64));
        let (y_lo, y_hi) = axis_extent(data, 0).unwrap_or((0.0, (ny - 1) as f64));
        let (x_lo, x_hi, y_lo, y_hi) = if let Some(view) = view {
            (view.x_min, view.x_max, view.y_min, view.y_max)
        } else {
            (x_lo, x_hi, y_lo, y_hi)
        };
        let u = u.clamp(0.0, 1.0);
        let v = v.clamp(0.0, 1.0);
        let x = x_lo + (x_hi - x_lo) * u as f64;
        let y = y_hi - (y_hi - y_lo) * v as f64;
        let i = world_to_index(data, 1, x, nx);
        let j = world_to_index(data, 0, y, ny);
        let value = data.value_at(j * nx + i)?;
        Some(HeatmapProbe {
            row: j,
            col: i,
            x,
            y,
            value,
        })
    }
}

fn tick_in_range(value: f64, a: f64, b: f64) -> bool {
    let lo = a.min(b);
    let hi = a.max(b);
    let pad = (hi - lo).abs() * 1e-6 + 1e-9;
    value >= lo - pad && value <= hi + pad
}

fn axes_are_geographic(data: &DataArray) -> bool {
    let Some(y) = data.coordinates.first() else {
        return false;
    };
    let Some(x) = data.coordinates.get(1) else {
        return false;
    };
    is_longitude_name(&x.name) && is_latitude_name(&y.name)
}

fn is_longitude_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let short = lower.rsplit('/').next().unwrap_or(lower.as_str());
    short == "lon"
        || short == "long"
        || short.contains("longitude")
        || short == "xlong"
        || short.starts_with("xlong_")
}

fn is_latitude_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let short = lower.rsplit('/').next().unwrap_or(lower.as_str());
    short == "lat" || short.contains("latitude") || short == "xlat" || short.starts_with("xlat_")
}

fn axis_extent(data: &DataArray, coord_idx: usize) -> Option<(f64, f64)> {
    let c = data.coordinates.get(coord_idx)?;
    let lo = c.values.iter().copied().reduce(f64::min)?;
    let hi = c.values.iter().copied().reduce(f64::max)?;
    Some((lo, hi))
}

fn world_to_index(data: &DataArray, coord_idx: usize, world: f64, fallback_len: usize) -> usize {
    if let Some(c) = data.coordinates.get(coord_idx)
        && c.values.len() >= 2
    {
        // Nearest sample along the axis (handles non-uniform lightly).
        let mut best = 0usize;
        let mut best_d = f64::INFINITY;
        for (i, &v) in c.values.iter().enumerate() {
            let d = (v - world).abs();
            if d < best_d {
                best_d = d;
                best = i;
            }
        }
        return best.min(fallback_len.saturating_sub(1));
    }
    let (lo, hi) = axis_extent(data, coord_idx).unwrap_or((0.0, (fallback_len - 1) as f64));
    let span = (hi - lo).abs().max(f64::EPSILON);
    let t = ((world - lo) / span).clamp(0.0, 1.0);
    ((t * (fallback_len - 1) as f64).round() as usize).min(fallback_len - 1)
}

#[allow(clippy::too_many_arguments)]
fn draw_contours(
    fb: &mut Framebuffer,
    data: &DataArray,
    ny: usize,
    nx: usize,
    values: &[f64],
    vmin: f64,
    vmax: f64,
    plot_x0: f32,
    plot_y0: f32,
    plot_w: f32,
    plot_h: f32,
    x_lo: f64,
    x_hi: f64,
    y_lo: f64,
    y_hi: f64,
) {
    if ny < 2 || nx < 2 || values.len() < ny * nx {
        return;
    }

    let span = (vmax - vmin).abs().max(f64::EPSILON);
    let n_levels = 8usize;
    let thresholds: Vec<f64> = (1..n_levels)
        .map(|i| vmin + span * i as f64 / n_levels as f64)
        .collect();

    // ContourBuilder expects finite samples; push missing cells below all thresholds.
    let fill = vmin - span;
    let samples: Vec<f64> = values
        .iter()
        .copied()
        .map(|v| if v.is_finite() { v } else { fill })
        .collect();

    let (x_origin, x_step) = grid_axis(data, 1, nx, x_lo, x_hi);
    let (y_origin, y_step) = grid_axis(data, 0, ny, y_lo, y_hi);

    // Keep isolines in grid-index space so rim filtering is reliable
    // (ContourBuilder maps the outer edge to index 0 / nx / ny).
    let builder = contour::ContourBuilder::new(nx, ny, true);
    let Ok(lines) = builder.lines(&samples, &thresholds) else {
        return;
    };

    let to_px = |gx: f64, gy: f64| -> (f32, f32) {
        let x = gx * x_step + x_origin;
        let y = gy * y_step + y_origin;
        let u = ((x - x_lo) / (x_hi - x_lo).abs().max(f64::EPSILON)) as f32;
        let v = ((y_hi - y) / (y_hi - y_lo).abs().max(f64::EPSILON)) as f32;
        (
            plot_x0 + u.clamp(0.0, 1.0) * plot_w,
            plot_y0 + v.clamp(0.0, 1.0) * plot_h,
        )
    };

    let stroke = Rgba::new(252, 252, 255, 245);
    let halo = Rgba::new(12, 14, 18, 110);
    let rim =
        |gx: f64, gy: f64| gx <= 0.6 || gy <= 0.6 || gx >= nx as f64 - 0.6 || gy >= ny as f64 - 0.6;

    for line in &lines {
        for ls in &line.geometry().0 {
            if ls.0.len() < 2 {
                continue;
            }
            // Split at rim touches so domain-border frames disappear.
            let mut run: Vec<(f64, f64)> = Vec::new();
            let flush = |fb: &mut Framebuffer, run: &mut Vec<(f64, f64)>| {
                if run.len() < 2 {
                    run.clear();
                    return;
                }
                let smooth = chaikin(run, 3);
                let screen: Vec<(f32, f32)> =
                    smooth.iter().map(|&(gx, gy)| to_px(gx, gy)).collect();
                let densified = densify_screen(&screen, 1.25);
                for w in densified.windows(2) {
                    let (x0, y0) = w[0];
                    let (x1, y1) = w[1];
                    fb.stroke_aa(x0, y0, x1, y1, halo, 3.2);
                    fb.stroke_aa(x0, y0, x1, y1, stroke, 1.8);
                }
                run.clear();
            };
            for c in &ls.0 {
                if rim(c.x, c.y) {
                    flush(fb, &mut run);
                } else {
                    run.push((c.x, c.y));
                }
            }
            flush(fb, &mut run);
        }
    }
}

/// Chaikin corner-cutting for visually smoother isolines.
fn chaikin(points: &[(f64, f64)], iterations: usize) -> Vec<(f64, f64)> {
    let mut pts = points.to_vec();
    for _ in 0..iterations {
        if pts.len() < 2 {
            break;
        }
        let mut next = Vec::with_capacity(pts.len() * 2);
        next.push(pts[0]);
        for w in pts.windows(2) {
            let (x0, y0) = w[0];
            let (x1, y1) = w[1];
            next.push((0.75 * x0 + 0.25 * x1, 0.75 * y0 + 0.25 * y1));
            next.push((0.25 * x0 + 0.75 * x1, 0.25 * y0 + 0.75 * y1));
        }
        next.push(*pts.last().unwrap());
        pts = next;
    }
    pts
}

/// Resample a screen-space polyline so consecutive points are ~`step_px` apart.
fn densify_screen(points: &[(f32, f32)], step_px: f32) -> Vec<(f32, f32)> {
    if points.len() < 2 {
        return points.to_vec();
    }
    let step = step_px.max(0.5);
    let mut out = Vec::with_capacity(points.len() * 2);
    out.push(points[0]);
    for w in points.windows(2) {
        let (x0, y0) = w[0];
        let (x1, y1) = w[1];
        let dx = x1 - x0;
        let dy = y1 - y0;
        let dist = (dx * dx + dy * dy).sqrt();
        if dist <= step {
            out.push((x1, y1));
            continue;
        }
        let n = (dist / step).ceil() as i32;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            out.push((x0 + dx * t, y0 + dy * t));
        }
    }
    out
}

fn grid_axis(data: &DataArray, coord_idx: usize, len: usize, lo: f64, hi: f64) -> (f64, f64) {
    if let Some(c) = data.coordinates.get(coord_idx)
        && c.values.len() == len
        && len >= 2
    {
        let a = c.values[0];
        let b = c.values[len - 1];
        return (a, (b - a) / (len - 1) as f64);
    }
    if len <= 1 {
        return (lo, 1.0);
    }
    (lo, (hi - lo) / (len - 1) as f64)
}

/// Resolve the data index for every pixel along one plot axis.
///
/// `invert` flips the mapping so pixel 0 is the high end (display rows:
/// top = high y). Uses the exact same world-coordinate math the per-pixel
/// loop used before, so rendered output is unchanged.
fn axis_pixel_indices(
    data: &DataArray,
    coord_idx: usize,
    len: usize,
    plot_len: f32,
    lo: f64,
    hi: f64,
    invert: bool,
) -> Vec<usize> {
    (0..plot_len as i32)
        .map(|p| {
            let t = (p as f32 + 0.5) / plot_len;
            let world = if invert {
                hi - (hi - lo) * t as f64
            } else {
                lo + (hi - lo) * t as f64
            };
            world_to_index(data, coord_idx, world, len)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use data_core::{CoordinateAxis, DType, DataMask, DatasetId};

    fn grid(ny: usize, nx: usize, y_coords: Vec<f64>, x_coords: Vec<f64>) -> DataArray {
        DataArray {
            dataset_id: DatasetId::new(),
            variable: "field".into(),
            dtype: DType::F64,
            shape: vec![ny, nx],
            values: vec![0.0; ny * nx],
            mask: DataMask::all_valid(ny * nx),
            coordinates: vec![
                CoordinateAxis {
                    name: "y".into(),
                    values: y_coords,
                    units: None,
                },
                CoordinateAxis {
                    name: "x".into(),
                    values: x_coords,
                    units: None,
                },
            ],
            units: None,
            long_name: None,
        }
    }

    /// The precomputed per-axis indices must match the old per-pixel
    /// world_to_index calls exactly, including non-uniform axes.
    #[test]
    fn axis_pixel_indices_match_per_pixel_lookup() {
        let y_coords = vec![-30.0, -10.0, 0.0, 5.0, 40.0];
        let x_coords = vec![100.0, 101.0, 103.0, 110.0, 130.0, 131.0];
        let data = grid(5, 6, y_coords, x_coords);
        let (plot_w, plot_h) = (37.0f32, 23.0f32);
        let (x_lo, x_hi, y_lo, y_hi) = (99.0, 132.0, -32.0, 42.0);

        let cols = axis_pixel_indices(&data, 1, 6, plot_w, x_lo, x_hi, false);
        assert_eq!(cols.len(), plot_w as usize);
        for (px, &i) in cols.iter().enumerate() {
            let u = (px as f32 + 0.5) / plot_w;
            let world_x = x_lo + (x_hi - x_lo) * u as f64;
            assert_eq!(i, world_to_index(&data, 1, world_x, 6), "px={px}");
        }

        let rows = axis_pixel_indices(&data, 0, 5, plot_h, y_lo, y_hi, true);
        assert_eq!(rows.len(), plot_h as usize);
        for (py, &j) in rows.iter().enumerate() {
            let v = (py as f32 + 0.5) / plot_h;
            let world_y = y_hi - (y_hi - y_lo) * v as f64;
            assert_eq!(j, world_to_index(&data, 0, world_y, 5), "py={py}");
        }
        // Top row is the high-y end, bottom row the low-y end.
        assert_eq!(rows[0], 4);
        assert_eq!(*rows.last().unwrap(), 0);
    }

    #[test]
    fn grid_index_axes_are_not_geographic() {
        let data = grid(4, 4, vec![0.0, 1.0, 2.0, 3.0], vec![0.0, 1.0, 2.0, 3.0]);
        assert!(!axes_are_geographic(&data));
    }

    #[test]
    fn lon_lat_axes_are_geographic() {
        let mut data = grid(2, 2, vec![-10.0, 10.0], vec![100.0, 120.0]);
        data.coordinates[0].name = "lat".into();
        data.coordinates[1].name = "lon".into();
        assert!(axes_are_geographic(&data));
    }

    #[test]
    fn axis_pixel_indices_without_coordinates() {
        let mut data = grid(4, 4, vec![], vec![]);
        data.coordinates.clear();
        let cols = axis_pixel_indices(&data, 1, 4, 8.0, 0.0, 3.0, false);
        assert_eq!(cols, vec![0, 1, 1, 1, 2, 2, 2, 3]);
    }
}
