//! Interaction state for scientific plots (zoom / pan / probe).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewTransform {
    /// Data-space visible range.
    pub x_min: f64,
    pub x_max: f64,
    pub y_min: f64,
    pub y_max: f64,
}

impl ViewTransform {
    pub fn from_range(x_min: f64, x_max: f64, y_min: f64, y_max: f64) -> Self {
        Self {
            x_min,
            x_max,
            y_min,
            y_max,
        }
    }

    pub fn zoom_at(&mut self, fx: f64, fy: f64, factor: f64) {
        let factor = factor.clamp(0.1, 10.0);
        let x = self.x_min + (self.x_max - self.x_min) * fx;
        let y = self.y_min + (self.y_max - self.y_min) * fy;
        let xspan = (self.x_max - self.x_min) * factor;
        let yspan = (self.y_max - self.y_min) * factor;
        self.x_min = x - xspan * fx;
        self.x_max = x + xspan * (1.0 - fx);
        self.y_min = y - yspan * fy;
        self.y_max = y + yspan * (1.0 - fy);
    }

    pub fn pan(&mut self, dx_frac: f64, dy_frac: f64) {
        let xspan = self.x_max - self.x_min;
        let yspan = self.y_max - self.y_min;
        self.x_min -= dx_frac * xspan;
        self.x_max -= dx_frac * xspan;
        self.y_min -= dy_frac * yspan;
        self.y_max -= dy_frac * yspan;
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProbeState {
    pub active: bool,
    pub u: f32,
    pub v: f32,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InteractionState {
    pub view: Option<ViewTransform>,
    pub probe: ProbeState,
    pub playing: bool,
    pub play_fps: f32,
}

impl Default for InteractionState {
    fn default() -> Self {
        Self {
            view: None,
            probe: ProbeState::default(),
            playing: false,
            play_fps: 4.0,
        }
    }
}
