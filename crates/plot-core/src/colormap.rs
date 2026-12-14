use render_api::Rgba;
use serde::{Deserialize, Serialize};

use crate::lerp_color;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorStop {
    pub t: f32,
    pub color: [u8; 4],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Colormap {
    pub name: String,
    pub stops: Vec<ColorStop>,
}

impl Colormap {
    pub fn viridis() -> Self {
        Self {
            name: "viridis".into(),
            stops: vec![
                stop(0.0, 68, 1, 84),
                stop(0.25, 59, 82, 139),
                stop(0.5, 33, 145, 140),
                stop(0.75, 94, 201, 98),
                stop(1.0, 253, 231, 37),
            ],
        }
    }

    pub fn turbo() -> Self {
        Self {
            name: "turbo".into(),
            stops: vec![
                stop(0.0, 48, 18, 59),
                stop(0.2, 33, 144, 255),
                stop(0.4, 34, 200, 180),
                stop(0.6, 180, 230, 50),
                stop(0.8, 255, 140, 30),
                stop(1.0, 200, 20, 20),
            ],
        }
    }

    pub fn coolwarm() -> Self {
        Self {
            name: "coolwarm".into(),
            stops: vec![
                stop(0.0, 59, 76, 192),
                stop(0.5, 221, 221, 221),
                stop(1.0, 180, 4, 38),
            ],
        }
    }

    pub fn by_name(name: &str) -> Self {
        match name {
            "turbo" => Self::turbo(),
            "coolwarm" => Self::coolwarm(),
            _ => Self::viridis(),
        }
    }

    pub fn map(&self, t: f32) -> Rgba {
        let t = t.clamp(0.0, 1.0);
        if self.stops.is_empty() {
            return Rgba::rgb(128, 128, 128);
        }
        if t <= self.stops[0].t {
            return rgba(self.stops[0].color);
        }
        for w in self.stops.windows(2) {
            if t <= w[1].t {
                let span = (w[1].t - w[0].t).max(1e-6);
                let local = (t - w[0].t) / span;
                return lerp_color(rgba(w[0].color), rgba(w[1].color), local);
            }
        }
        rgba(self.stops.last().unwrap().color)
    }

    pub fn map_value(&self, value: f64, min: f64, max: f64) -> Rgba {
        if !value.is_finite() {
            return Rgba::new(0, 0, 0, 0);
        }
        let span = (max - min).abs().max(f64::EPSILON);
        let t = ((value - min) / span) as f32;
        self.map(t)
    }
}

fn stop(t: f32, r: u8, g: u8, b: u8) -> ColorStop {
    ColorStop {
        t,
        color: [r, g, b, 255],
    }
}

fn rgba(c: [u8; 4]) -> Rgba {
    Rgba::new(c[0], c[1], c[2], c[3])
}
