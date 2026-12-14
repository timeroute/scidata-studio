//! 2D heatmap drawing onto a CPU framebuffer.

use data_core::DataArray;
use plot_core::{PlotDocument, PlotInsets, build_ticks};
use render_api::{PlotRenderer, Rgba};
use render_cpu::CpuRenderer;

pub struct HeatmapPlot;

impl HeatmapPlot {
    pub fn render(doc: &PlotDocument, data: &DataArray, width: u32, height: u32) -> CpuRenderer {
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

        let fb = renderer.framebuffer_mut();
        let plot_w = (plot_x1 - plot_x0).max(1.0);
        let plot_h = (plot_y1 - plot_y0).max(1.0);

        for py in 0..plot_h as i32 {
            for px in 0..plot_w as i32 {
                let u = (px as f32 + 0.5) / plot_w;
                let v = (py as f32 + 0.5) / plot_h;
                let i = ((u * nx as f32) as usize).min(nx - 1);
                // Image-style: row 0 at top of array maps to top of plot.
                let j = ((v * ny as f32) as usize).min(ny - 1);
                let idx = j * nx + i;
                let color = if data.mask.is_valid(idx) {
                    cmap.map_value(values[idx], vmin, vmax)
                } else {
                    Rgba::rgb(30, 30, 30)
                };
                fb.set(plot_x0 as i32 + px, plot_y0 as i32 + py, color);
            }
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
        renderer
    }

    /// Probe value at normalized plot coordinates in \[0,1\]×\[0,1\].
    pub fn probe(data: &DataArray, u: f32, v: f32) -> Option<(usize, usize, f64)> {
        let (ny, nx, values) = data.as_2d()?;
        if ny == 0 || nx == 0 {
            return None;
        }
        let i = ((u.clamp(0.0, 1.0) * nx as f32) as usize).min(nx - 1);
        let j = ((v.clamp(0.0, 1.0) * ny as f32) as usize).min(ny - 1);
        let idx = j * nx + i;
        let val = data.value_at(idx)?;
        let _ = values;
        Some((j, i, val))
    }
}
