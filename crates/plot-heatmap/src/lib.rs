//! 2D heatmap drawing onto a CPU framebuffer.

use data_core::DataArray;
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

        for py in 0..plot_h as i32 {
            for px in 0..plot_w as i32 {
                let u = (px as f32 + 0.5) / plot_w;
                let v = (py as f32 + 0.5) / plot_h;
                let world_x = x_lo + (x_hi - x_lo) * u as f64;
                let world_y = y_hi - (y_hi - y_lo) * v as f64; // top = high y in display
                let i = world_to_index(data, 1, world_x, nx);
                let j = world_to_index(data, 0, world_y, ny);
                let idx = j * nx + i;
                let color = if data.mask.is_valid(idx) {
                    cmap.map_value(values[idx], vmin, vmax)
                } else {
                    Rgba::rgb(30, 30, 30)
                };
                fb.set(plot_x0 as i32 + px, plot_y0 as i32 + py, color);
            }
        }

        // Contour overlays (simple marching on a coarse grid).
        if matches!(doc.kind, PlotKind::Contour) {
            draw_contours(fb, data, ny, nx, values, vmin, vmax, plot_x0, plot_y0, plot_w, plot_h, x_lo, x_hi, y_lo, y_hi);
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

        let _ = build_ticks(vmin, vmax, plot_y1, plot_y0, 5);
        let _ = (x_lo, x_hi, y_lo, y_hi);
        renderer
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

fn axis_extent(data: &DataArray, coord_idx: usize) -> Option<(f64, f64)> {
    let c = data.coordinates.get(coord_idx)?;
    let lo = c.values.iter().copied().reduce(f64::min)?;
    let hi = c.values.iter().copied().reduce(f64::max)?;
    Some((lo, hi))
}

fn world_to_index(data: &DataArray, coord_idx: usize, world: f64, fallback_len: usize) -> usize {
    if let Some(c) = data.coordinates.get(coord_idx) {
        if c.values.len() >= 2 {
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
    }
    let (lo, hi) = axis_extent(data, coord_idx).unwrap_or((0.0, (fallback_len - 1) as f64));
    let span = (hi - lo).abs().max(f64::EPSILON);
    let t = ((world - lo) / span).clamp(0.0, 1.0);
    ((t * (fallback_len - 1) as f64).round() as usize).min(fallback_len - 1)
}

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
    let levels = 6usize;
    let span = (vmax - vmin).abs().max(f64::EPSILON);
    let stroke = Rgba::new(255, 255, 255, 180);
    for level_i in 1..levels {
        let level = vmin + span * level_i as f64 / levels as f64;
        for j in 0..ny.saturating_sub(1) {
            for i in 0..nx.saturating_sub(1) {
                let a = values[j * nx + i];
                let b = values[j * nx + i + 1];
                let c = values[(j + 1) * nx + i];
                if !a.is_finite() || !b.is_finite() || !c.is_finite() {
                    continue;
                }
                let crosses_ab = (a - level) * (b - level) <= 0.0;
                let crosses_ac = (a - level) * (c - level) <= 0.0;
                if !crosses_ab && !crosses_ac {
                    continue;
                }
                let xa = coord_or_index(data, 1, i, x_lo, x_hi, nx);
                let xb = coord_or_index(data, 1, i + 1, x_lo, x_hi, nx);
                let ya = coord_or_index(data, 0, j, y_lo, y_hi, ny);
                let yc = coord_or_index(data, 0, j + 1, y_lo, y_hi, ny);
                let to_px = |x: f64, y: f64| -> (i32, i32) {
                    let u = ((x - x_lo) / (x_hi - x_lo).abs().max(f64::EPSILON)) as f32;
                    let v = ((y_hi - y) / (y_hi - y_lo).abs().max(f64::EPSILON)) as f32;
                    (
                        (plot_x0 + u.clamp(0.0, 1.0) * plot_w) as i32,
                        (plot_y0 + v.clamp(0.0, 1.0) * plot_h) as i32,
                    )
                };
                if crosses_ab {
                    let t = ((level - a) / (b - a).abs().max(f64::EPSILON)).clamp(0.0, 1.0);
                    let x = xa + (xb - xa) * t;
                    let (px, py) = to_px(x, ya);
                    fb.fill_rect(px - 1, py - 1, px + 1, py + 1, stroke);
                }
                if crosses_ac {
                    let t = ((level - a) / (c - a).abs().max(f64::EPSILON)).clamp(0.0, 1.0);
                    let y = ya + (yc - ya) * t;
                    let (px, py) = to_px(xa, y);
                    fb.fill_rect(px - 1, py - 1, px + 1, py + 1, stroke);
                }
            }
        }
    }
}

fn coord_or_index(
    data: &DataArray,
    coord_idx: usize,
    index: usize,
    lo: f64,
    hi: f64,
    len: usize,
) -> f64 {
    if let Some(c) = data.coordinates.get(coord_idx) {
        if let Some(v) = c.values.get(index) {
            return *v;
        }
    }
    if len <= 1 {
        return lo;
    }
    lo + (hi - lo) * index as f64 / (len - 1) as f64
}
