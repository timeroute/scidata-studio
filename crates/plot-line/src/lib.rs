//! 1D line plot drawing onto a CPU framebuffer.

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

        let fb = renderer.framebuffer_mut();
        fb.fill_rect(
            plot_x0 as i32,
            plot_y0 as i32,
            plot_x1 as i32,
            plot_y1 as i32,
            Rgba::rgb(12, 16, 22),
        );

        if doc.style.grid {
            let xticks = build_ticks(xmin, xmax, plot_x0, plot_x1, 6);
            let yticks = build_ticks(ymin, ymax, plot_y1, plot_y0, 6);
            let grid = Rgba::rgb(40, 48, 58);
            for t in &xticks {
                fb.line(
                    t.position as i32,
                    plot_y0 as i32,
                    t.position as i32,
                    plot_y1 as i32,
                    grid,
                );
            }
            for t in &yticks {
                fb.line(
                    plot_x0 as i32,
                    t.position as i32,
                    plot_x1 as i32,
                    t.position as i32,
                    grid,
                );
            }
        }

        let samples = downsample_1d(&series, ((plot_x1 - plot_x0) as usize).max(64));
        let line = Rgba::new(
            doc.style.line_color[0],
            doc.style.line_color[1],
            doc.style.line_color[2],
            doc.style.line_color[3],
        );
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
            let px = plot_x0 + ((x - xmin) / xspan) as f32 * (plot_x1 - plot_x0);
            let py = plot_y1 - ((y - ymin) / yspan) as f32 * (plot_y1 - plot_y0);
            let p = (px as i32, py as i32);
            if scatter {
                fb.fill_rect(p.0 - 1, p.1 - 1, p.0 + 2, p.1 + 2, line);
            } else if let Some(q) = prev {
                fb.line(q.0, q.1, p.0, p.1, line);
            }
            prev = Some(p);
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

fn x_values(doc: &PlotDocument, data: &DataArray, len: usize) -> Vec<f64> {
    let coord = doc
        .x_dim
        .as_ref()
        .and_then(|name| data.coordinates.iter().find(|c| &c.name == name))
        .or_else(|| data.coordinates.first());
    if let Some(c) = coord {
        if c.values.len() == len {
            return c.values.clone();
        }
    }
    (0..len).map(|i| i as f64).collect()
}
