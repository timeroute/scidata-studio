//! Quiver / vector overlay for heatmap plots.

use data_core::DataArray;
use plot_interaction::ViewTransform;
use render_api::{Framebuffer, Rgba};

/// Draw a U/V quiver overlay onto `fb`.
///
/// `stride` of `0` (or when callers want auto) picks a step so there are
/// roughly 20–40 arrows along the longer grid axis.
#[allow(clippy::too_many_arguments)]
pub fn render_vector_overlay(
    fb: &mut Framebuffer,
    u: &DataArray,
    v: &DataArray,
    view: Option<&ViewTransform>,
    plot_x0: f32,
    plot_y0: f32,
    plot_w: f32,
    plot_h: f32,
    stride: usize,
) {
    let (ny_u, nx_u, u_vals) = match u.as_2d() {
        Some(t) => t,
        None => return,
    };
    let (ny_v, nx_v, v_vals) = match v.as_2d() {
        Some(t) => t,
        None => return,
    };
    let ny = ny_u.min(ny_v);
    let nx = nx_u.min(nx_v);
    if ny == 0 || nx == 0 {
        return;
    }

    let (x_lo, x_hi) = axis_extent(u, 1)
        .or_else(|| axis_extent(v, 1))
        .unwrap_or((0.0, (nx - 1) as f64));
    let (y_lo, y_hi) = axis_extent(u, 0)
        .or_else(|| axis_extent(v, 0))
        .unwrap_or((0.0, (ny - 1) as f64));
    let (x_lo, x_hi, y_lo, y_hi) = if let Some(view) = view {
        (view.x_min, view.x_max, view.y_min, view.y_max)
    } else {
        (x_lo, x_hi, y_lo, y_hi)
    };
    let x_span = (x_hi - x_lo).abs().max(f64::EPSILON);
    let y_span = (y_hi - y_lo).abs().max(f64::EPSILON);

    let step = if stride == 0 {
        auto_stride(nx, ny)
    } else {
        stride.max(1)
    };

    // Reference speed: 95th-ish percentile via simple max-of-sampled speeds.
    let mut max_speed = 0.0f64;
    let mut j = step / 2;
    while j < ny {
        let mut i = step / 2;
        while i < nx {
            let idx_u = j * nx_u + i.min(nx_u - 1);
            let idx_v = j * nx_v + i.min(nx_v - 1);
            if u.mask.is_valid(idx_u) && v.mask.is_valid(idx_v) {
                let uu = u_vals[idx_u];
                let vv = v_vals[idx_v];
                if uu.is_finite() && vv.is_finite() {
                    max_speed = max_speed.max((uu * uu + vv * vv).sqrt());
                }
            }
            i += step;
        }
        j += step;
    }
    if max_speed < f64::EPSILON {
        max_speed = 1.0;
    }

    // Arrow length capped to a fraction of cell spacing in screen pixels.
    let cell_px = (plot_w / (nx as f32 / step as f32).max(1.0))
        .min(plot_h / (ny as f32 / step as f32).max(1.0));
    let max_len = (cell_px * 0.85).clamp(4.0, 28.0);
    let color = Rgba::new(245, 248, 255, 220);
    let head_color = Rgba::new(255, 255, 255, 230);

    let mut j = step / 2;
    while j < ny {
        let mut i = step / 2;
        while i < nx {
            let idx_u = j * nx_u + i.min(nx_u - 1);
            let idx_v = j * nx_v + i.min(nx_v - 1);
            if !(u.mask.is_valid(idx_u) && v.mask.is_valid(idx_v)) {
                i += step;
                continue;
            }
            let uu = u_vals[idx_u];
            let vv = v_vals[idx_v];
            if !uu.is_finite() || !vv.is_finite() {
                i += step;
                continue;
            }
            let speed = (uu * uu + vv * vv).sqrt();
            if speed < max_speed * 1e-4 {
                i += step;
                continue;
            }

            let (wx, wy) = cell_world(u, v, i, j, nx, ny, x_lo, x_hi, y_lo, y_hi);
            let px = plot_x0 + (((wx - x_lo) / x_span) as f32) * plot_w;
            let py = plot_y0 + (((y_hi - wy) / y_span) as f32) * plot_h;
            if px < plot_x0 || px > plot_x0 + plot_w || py < plot_y0 || py > plot_y0 + plot_h {
                i += step;
                continue;
            }

            let scale = (speed / max_speed) as f32;
            let len = (max_len * scale).clamp(2.0, max_len);
            let ang = vv.atan2(uu) as f32;
            // Screen y grows downward; flip the north component.
            let dx = ang.cos() * len;
            let dy = -ang.sin() * len;
            let x1 = px + dx;
            let y1 = py + dy;
            fb.line_aa(px, py, x1, y1, color);

            // Arrowhead
            let head = (len * 0.35).clamp(2.0, 8.0);
            let left = ang + 2.6;
            let right = ang - 2.6;
            fb.line_aa(
                x1,
                y1,
                x1 - left.cos() * head,
                y1 + left.sin() * head,
                head_color,
            );
            fb.line_aa(
                x1,
                y1,
                x1 - right.cos() * head,
                y1 + right.sin() * head,
                head_color,
            );

            i += step;
        }
        j += step;
    }
}

fn auto_stride(nx: usize, ny: usize) -> usize {
    let longer = nx.max(ny).max(1);
    // Target ~28 arrows along the longer axis.
    let target = 28usize;
    longer.div_ceil(target).clamp(1, longer)
}

fn axis_extent(data: &DataArray, coord_idx: usize) -> Option<(f64, f64)> {
    let c = data.coordinates.get(coord_idx)?;
    let lo = c.values.iter().copied().reduce(f64::min)?;
    let hi = c.values.iter().copied().reduce(f64::max)?;
    Some((lo, hi))
}

#[allow(clippy::too_many_arguments)]
fn cell_world(
    u: &DataArray,
    v: &DataArray,
    i: usize,
    j: usize,
    nx: usize,
    ny: usize,
    x_lo: f64,
    x_hi: f64,
    y_lo: f64,
    y_hi: f64,
) -> (f64, f64) {
    let x = coord_at(u, 1, i)
        .or_else(|| coord_at(v, 1, i))
        .unwrap_or_else(|| {
            if nx <= 1 {
                x_lo
            } else {
                x_lo + (x_hi - x_lo) * i as f64 / (nx - 1) as f64
            }
        });
    let y = coord_at(u, 0, j)
        .or_else(|| coord_at(v, 0, j))
        .unwrap_or_else(|| {
            if ny <= 1 {
                y_lo
            } else {
                y_lo + (y_hi - y_lo) * j as f64 / (ny - 1) as f64
            }
        });
    (x, y)
}

fn coord_at(data: &DataArray, coord_idx: usize, index: usize) -> Option<f64> {
    data.coordinates
        .get(coord_idx)
        .and_then(|c| c.values.get(index).copied())
}

#[cfg(test)]
mod tests {
    use super::*;
    use data_core::{CoordinateAxis, DType, DataMask, DatasetId};
    use render_api::Rgba;

    fn grid(name: &str, nx: usize, ny: usize, fill: f64) -> DataArray {
        DataArray {
            dataset_id: DatasetId::new(),
            variable: name.into(),
            dtype: DType::F64,
            shape: vec![ny, nx],
            values: vec![fill; nx * ny],
            mask: DataMask::all_valid(nx * ny),
            coordinates: vec![
                CoordinateAxis {
                    name: "lat".into(),
                    values: (0..ny)
                        .map(|j| -90.0 + 180.0 * j as f64 / (ny - 1).max(1) as f64)
                        .collect(),
                    units: Some("degrees_north".into()),
                },
                CoordinateAxis {
                    name: "lon".into(),
                    values: (0..nx)
                        .map(|i| -180.0 + 360.0 * i as f64 / (nx - 1).max(1) as f64)
                        .collect(),
                    units: Some("degrees_east".into()),
                },
            ],
            units: None,
            long_name: None,
        }
    }

    #[test]
    fn quiver_draws_without_panic() {
        let u = grid("u", 64, 32, 1.0);
        let mut v = grid("v", 64, 32, 0.5);
        // Vary a few cells
        for i in 0..v.values.len() {
            v.values[i] = (i % 7) as f64 * 0.1;
        }
        let mut fb = Framebuffer::new(400, 300, Rgba::rgb(0, 0, 0));
        render_vector_overlay(&mut fb, &u, &v, None, 40.0, 20.0, 300.0, 240.0, 0);
    }

    #[test]
    fn auto_stride_targets_band() {
        let s = auto_stride(280, 140);
        let arrows = 280 / s;
        assert!((20..=40).contains(&arrows), "arrows={arrows} stride={s}");
    }
}
