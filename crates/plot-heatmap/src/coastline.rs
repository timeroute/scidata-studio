//! Coarse WGS84 coastline polylines for geographic heatmap basemaps.

use render_api::{Framebuffer, Rgba};

/// Simplified world coastlines as lon/lat polylines (degrees, WGS84).
/// Generated as coarse continent outlines — not Natural Earth precision.
static COASTLINES: &[&[(f32, f32)]] = &[
    // North America (incl. Central America tip)
    &[
        (-168.0, 65.0),
        (-165.0, 54.0),
        (-158.0, 58.0),
        (-152.0, 59.0),
        (-140.0, 60.0),
        (-130.0, 55.0),
        (-124.0, 48.0),
        (-124.0, 40.0),
        (-118.0, 34.0),
        (-110.0, 24.0),
        (-105.0, 22.0),
        (-97.0, 26.0),
        (-90.0, 29.0),
        (-84.0, 30.0),
        (-81.0, 25.0),
        (-80.0, 27.0),
        (-82.0, 31.0),
        (-76.0, 35.0),
        (-74.0, 40.0),
        (-70.0, 43.0),
        (-67.0, 45.0),
        (-60.0, 47.0),
        (-55.0, 52.0),
        (-58.0, 55.0),
        (-62.0, 58.0),
        (-70.0, 60.0),
        (-78.0, 62.0),
        (-85.0, 65.0),
        (-95.0, 68.0),
        (-110.0, 70.0),
        (-130.0, 70.0),
        (-140.0, 70.0),
        (-156.0, 71.0),
        (-168.0, 68.0),
        (-168.0, 65.0),
    ],
    // Greenland
    &[
        (-73.0, 76.0),
        (-60.0, 75.0),
        (-45.0, 70.0),
        (-40.0, 65.0),
        (-42.0, 60.0),
        (-50.0, 60.0),
        (-55.0, 65.0),
        (-60.0, 70.0),
        (-68.0, 74.0),
        (-73.0, 76.0),
    ],
    // South America
    &[
        (-81.0, 12.0),
        (-75.0, 8.0),
        (-78.0, 0.0),
        (-80.0, -5.0),
        (-76.0, -15.0),
        (-72.0, -18.0),
        (-70.0, -25.0),
        (-72.0, -35.0),
        (-74.0, -42.0),
        (-72.0, -50.0),
        (-68.0, -55.0),
        (-65.0, -55.0),
        (-60.0, -52.0),
        (-58.0, -45.0),
        (-55.0, -35.0),
        (-50.0, -28.0),
        (-40.0, -22.0),
        (-35.0, -8.0),
        (-40.0, 0.0),
        (-50.0, 2.0),
        (-55.0, 5.0),
        (-60.0, 8.0),
        (-70.0, 12.0),
        (-75.0, 12.0),
        (-81.0, 12.0),
    ],
    // Europe (mainland + Scandinavia outline)
    &[
        (-10.0, 36.0),
        (-9.0, 39.0),
        (-9.0, 43.0),
        (-5.0, 43.0),
        (-1.0, 43.5),
        (0.0, 49.0),
        (-5.0, 48.5),
        (-5.0, 50.0),
        (1.0, 51.0),
        (4.0, 52.0),
        (8.0, 54.0),
        (10.0, 58.0),
        (12.0, 60.0),
        (10.0, 63.0),
        (15.0, 68.0),
        (25.0, 70.0),
        (30.0, 70.0),
        (32.0, 60.0),
        (30.0, 55.0),
        (28.0, 50.0),
        (28.0, 45.0),
        (25.0, 42.0),
        (20.0, 40.0),
        (15.0, 38.0),
        (10.0, 36.0),
        (5.0, 36.0),
        (0.0, 36.0),
        (-5.0, 36.0),
        (-10.0, 36.0),
    ],
    // British Isles (coarse)
    &[
        (-8.0, 50.0),
        (-5.0, 50.0),
        (-2.0, 51.0),
        (1.5, 52.0),
        (-1.0, 55.0),
        (-3.0, 58.0),
        (-6.0, 58.0),
        (-7.0, 55.0),
        (-8.0, 54.0),
        (-10.0, 52.0),
        (-8.0, 50.0),
    ],
    // Africa
    &[
        (-17.0, 15.0),
        (-10.0, 30.0),
        (-5.0, 35.0),
        (0.0, 36.0),
        (10.0, 37.0),
        (20.0, 32.0),
        (32.0, 31.0),
        (35.0, 28.0),
        (43.0, 12.0),
        (51.0, 12.0),
        (43.0, -10.0),
        (40.0, -15.0),
        (35.0, -25.0),
        (32.0, -30.0),
        (25.0, -34.0),
        (18.0, -35.0),
        (15.0, -28.0),
        (12.0, -15.0),
        (12.0, -5.0),
        (8.0, 0.0),
        (0.0, 5.0),
        (-10.0, 5.0),
        (-15.0, 10.0),
        (-17.0, 15.0),
    ],
    // Madagascar
    &[
        (43.0, -12.0),
        (50.0, -15.0),
        (47.0, -25.0),
        (44.0, -25.0),
        (43.0, -20.0),
        (43.0, -12.0),
    ],
    // Asia (mainland coast, rough)
    &[
        (28.0, 41.0),
        (35.0, 36.0),
        (40.0, 30.0),
        (48.0, 30.0),
        (56.0, 27.0),
        (60.0, 25.0),
        (68.0, 23.0),
        (72.0, 20.0),
        (80.0, 15.0),
        (85.0, 20.0),
        (90.0, 22.0),
        (95.0, 16.0),
        (98.0, 10.0),
        (105.0, 5.0),
        (110.0, 10.0),
        (115.0, 20.0),
        (120.0, 25.0),
        (122.0, 30.0),
        (122.0, 38.0),
        (125.0, 40.0),
        (130.0, 42.0),
        (135.0, 45.0),
        (140.0, 50.0),
        (145.0, 55.0),
        (150.0, 60.0),
        (160.0, 62.0),
        (170.0, 65.0),
        (180.0, 68.0),
        (170.0, 70.0),
        (140.0, 72.0),
        (110.0, 75.0),
        (90.0, 75.0),
        (70.0, 72.0),
        (60.0, 70.0),
        (50.0, 68.0),
        (40.0, 65.0),
        (35.0, 55.0),
        (30.0, 48.0),
        (28.0, 41.0),
    ],
    // Indian subcontinent / Sri Lanka hint
    &[
        (72.0, 22.0),
        (70.0, 20.0),
        (72.0, 15.0),
        (77.0, 8.0),
        (80.0, 10.0),
        (80.0, 15.0),
        (88.0, 22.0),
        (80.0, 22.0),
        (72.0, 22.0),
    ],
    // Japan (coarse)
    &[
        (130.0, 32.0),
        (132.0, 34.0),
        (136.0, 35.0),
        (140.0, 36.0),
        (142.0, 40.0),
        (145.0, 43.0),
        (142.0, 45.0),
        (140.0, 42.0),
        (138.0, 37.0),
        (135.0, 34.0),
        (131.0, 33.0),
        (130.0, 32.0),
    ],
    // SE Asia islands / Philippines hint
    &[
        (120.0, 18.0),
        (122.0, 14.0),
        (125.0, 10.0),
        (126.0, 7.0),
        (122.0, 6.0),
        (120.0, 10.0),
        (119.0, 15.0),
        (120.0, 18.0),
    ],
    // Indonesia / New Guinea outline (very coarse)
    &[
        (95.0, 5.0),
        (100.0, 0.0),
        (105.0, -6.0),
        (110.0, -8.0),
        (115.0, -8.0),
        (120.0, -5.0),
        (125.0, -8.0),
        (130.0, -5.0),
        (135.0, -5.0),
        (140.0, -8.0),
        (145.0, -10.0),
        (150.0, -10.0),
        (148.0, -5.0),
        (140.0, -2.0),
        (135.0, 0.0),
        (125.0, 2.0),
        (115.0, 2.0),
        (105.0, 2.0),
        (98.0, 5.0),
        (95.0, 5.0),
    ],
    // Australia
    &[
        (113.0, -22.0),
        (115.0, -30.0),
        (116.0, -35.0),
        (120.0, -34.0),
        (130.0, -32.0),
        (135.0, -35.0),
        (140.0, -38.0),
        (145.0, -38.0),
        (150.0, -37.0),
        (153.0, -28.0),
        (153.0, -25.0),
        (145.0, -18.0),
        (142.0, -12.0),
        (135.0, -12.0),
        (130.0, -12.0),
        (125.0, -15.0),
        (120.0, -18.0),
        (115.0, -20.0),
        (113.0, -22.0),
    ],
    // New Zealand (North + South as one coarse loop)
    &[
        (172.0, -35.0),
        (175.0, -37.0),
        (178.0, -38.0),
        (177.0, -41.0),
        (174.0, -41.5),
        (172.0, -43.0),
        (168.0, -46.0),
        (167.0, -45.0),
        (170.0, -42.0),
        (172.0, -40.0),
        (174.0, -36.0),
        (172.0, -35.0),
    ],
    // Antarctica (simplified coastal ring)
    &[
        (-180.0, -70.0),
        (-150.0, -72.0),
        (-120.0, -73.0),
        (-90.0, -72.0),
        (-60.0, -65.0),
        (-45.0, -62.0),
        (-30.0, -70.0),
        (0.0, -70.0),
        (30.0, -70.0),
        (60.0, -68.0),
        (90.0, -66.0),
        (120.0, -66.0),
        (150.0, -68.0),
        (180.0, -70.0),
    ],
];

/// Densify a coarse polyline so AA strokes look continuous at typical plot sizes.
fn densify(poly: &[(f32, f32)], max_step_deg: f32) -> Vec<(f32, f32)> {
    if poly.len() < 2 {
        return poly.to_vec();
    }
    let step = max_step_deg.max(0.25);
    let mut out = Vec::with_capacity(poly.len() * 4);
    out.push(poly[0]);
    for w in poly.windows(2) {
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

fn looks_geographic(x_lo: f64, x_hi: f64, y_lo: f64, y_hi: f64) -> bool {
    let y_min = y_lo.min(y_hi);
    let y_max = y_lo.max(y_hi);
    let x_min = x_lo.min(x_hi);
    let x_max = x_lo.max(x_hi);
    let y_ok = y_min >= -95.0 && y_max <= 95.0 && (y_max - y_min) >= 5.0;
    let lon180 = x_min >= -185.0 && x_max <= 185.0;
    let lon360 = x_min >= -5.0 && x_max <= 365.0;
    let x_ok = (lon180 || lon360) && (x_max - x_min) >= 5.0;
    y_ok && x_ok
}

fn lon_to_axis(lon: f32, x_lo: f64, x_hi: f64) -> f32 {
    // Prefer a wrap that keeps the vertex inside a 0..360 axis when needed.
    let mut lon = lon as f64;
    let xmin = x_lo.min(x_hi);
    let xmax = x_lo.max(x_hi);
    if xmin >= -5.0 && xmax > 180.0 && lon < 0.0 {
        lon += 360.0;
    }
    lon as f32
}

/// Draw coastline basemap when axes look geographic.
#[allow(clippy::too_many_arguments)]
pub fn draw_coastlines(
    fb: &mut Framebuffer,
    x_lo: f64,
    x_hi: f64,
    y_lo: f64,
    y_hi: f64,
    plot_x0: f32,
    plot_y0: f32,
    plot_w: f32,
    plot_h: f32,
) {
    if !looks_geographic(x_lo, x_hi, y_lo, y_hi) {
        return;
    }
    let x_span = (x_hi - x_lo).abs().max(f64::EPSILON);
    let y_span = (y_hi - y_lo).abs().max(f64::EPSILON);
    let color = Rgba::new(170, 178, 188, 160);

    let to_px = |lon: f32, lat: f32| -> (f32, f32) {
        let lon = lon_to_axis(lon, x_lo, x_hi) as f64;
        let lat = lat as f64;
        let u = ((lon - x_lo) / x_span) as f32;
        // High latitude at top when y increases north (same as heatmap).
        let v = ((y_hi - lat) / y_span) as f32;
        (plot_x0 + u * plot_w, plot_y0 + v * plot_h)
    };

    for poly in COASTLINES {
        let dense = densify(poly, 1.5);
        for w in dense.windows(2) {
            let (x0, y0) = to_px(w[0].0, w[0].1);
            let (x1, y1) = to_px(w[1].0, w[1].1);
            // Skip segments that jump across the antimeridian in screen space.
            if (x1 - x0).abs() > plot_w * 0.45 {
                continue;
            }
            let Some((cx0, cy0, cx1, cy1)) = clip_segment(
                x0,
                y0,
                x1,
                y1,
                plot_x0,
                plot_y0,
                plot_x0 + plot_w,
                plot_y0 + plot_h,
            ) else {
                continue;
            };
            fb.line_aa(cx0, cy0, cx1, cy1, color);
        }
    }
}

/// Cohen–Sutherland clip so coastlines stay inside the field.
#[allow(clippy::too_many_arguments)]
fn clip_segment(
    mut x0: f32,
    mut y0: f32,
    mut x1: f32,
    mut y1: f32,
    xmin: f32,
    ymin: f32,
    xmax: f32,
    ymax: f32,
) -> Option<(f32, f32, f32, f32)> {
    const LEFT: u8 = 1;
    const RIGHT: u8 = 2;
    const BOTTOM: u8 = 4;
    const TOP: u8 = 8;
    let code = |x: f32, y: f32| {
        let mut c = 0;
        if x < xmin {
            c |= LEFT;
        } else if x > xmax {
            c |= RIGHT;
        }
        if y < ymin {
            c |= TOP;
        } else if y > ymax {
            c |= BOTTOM;
        }
        c
    };
    let mut c0 = code(x0, y0);
    let mut c1 = code(x1, y1);
    loop {
        if c0 == 0 && c1 == 0 {
            return Some((x0, y0, x1, y1));
        }
        if c0 & c1 != 0 {
            return None;
        }
        let out = if c0 != 0 { c0 } else { c1 };
        let (x, y) = if out & TOP != 0 {
            if (y1 - y0).abs() < f32::EPSILON {
                return None;
            }
            let x = x0 + (x1 - x0) * (ymin - y0) / (y1 - y0);
            (x, ymin)
        } else if out & BOTTOM != 0 {
            if (y1 - y0).abs() < f32::EPSILON {
                return None;
            }
            let x = x0 + (x1 - x0) * (ymax - y0) / (y1 - y0);
            (x, ymax)
        } else if out & RIGHT != 0 {
            if (x1 - x0).abs() < f32::EPSILON {
                return None;
            }
            let y = y0 + (y1 - y0) * (xmax - x0) / (x1 - x0);
            (xmax, y)
        } else {
            if (x1 - x0).abs() < f32::EPSILON {
                return None;
            }
            let y = y0 + (y1 - y0) * (xmin - x0) / (x1 - x0);
            (xmin, y)
        };
        if out == c0 {
            x0 = x;
            y0 = y;
            c0 = code(x0, y0);
        } else {
            x1 = x;
            y1 = y;
            c1 = code(x1, y1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coastline_point_budget() {
        let n: usize = COASTLINES.iter().map(|p| p.len()).sum();
        assert!(n >= 200, "too sparse: {n}");
        assert!(n <= 8000, "too dense: {n}");
    }

    #[test]
    fn geographic_gate() {
        assert!(looks_geographic(-180.0, 180.0, -90.0, 90.0));
        assert!(looks_geographic(0.0, 360.0, -90.0, 90.0));
        assert!(!looks_geographic(0.0, 100.0, 0.0, 1000.0));
    }
}
