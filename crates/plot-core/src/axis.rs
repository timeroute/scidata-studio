use serde::{Deserialize, Serialize};

use crate::nice_ticks;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AxisSpec {
    pub label: String,
    pub units: Option<String>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub auto: bool,
}

impl AxisSpec {
    pub fn auto(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            units: None,
            min: None,
            max: None,
            auto: true,
        }
    }

    pub fn with_units(mut self, units: impl Into<String>) -> Self {
        self.units = Some(units.into());
        self
    }

    pub fn resolve_range(&self, data_min: f64, data_max: f64) -> (f64, f64) {
        let mut lo = if self.auto {
            data_min
        } else {
            self.min.unwrap_or(data_min)
        };
        let mut hi = if self.auto {
            data_max
        } else {
            self.max.unwrap_or(data_max)
        };
        if !lo.is_finite() || !hi.is_finite() {
            return (0.0, 1.0);
        }
        if (hi - lo).abs() < f64::EPSILON {
            lo -= 1.0;
            hi += 1.0;
        }
        (lo, hi)
    }

    pub fn title(&self) -> String {
        match &self.units {
            Some(u) if !u.is_empty() => format!("{} [{}]", self.label, u),
            _ => self.label.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Tick {
    pub value: f64,
    pub label: String,
    pub position: f32,
}

pub fn build_ticks(min: f64, max: f64, pixel0: f32, pixel1: f32, count: usize) -> Vec<Tick> {
    let ticks = nice_ticks(min, max, count);
    let span = (max - min).abs().max(f64::EPSILON);
    ticks
        .into_iter()
        .map(|value| {
            let t = ((value - min) / span) as f32;
            let position = pixel0 + (pixel1 - pixel0) * t;
            Tick {
                value,
                label: format_tick(value),
                position,
            }
        })
        .collect()
}

fn format_tick(v: f64) -> String {
    if v.abs() >= 1000.0 || (v != 0.0 && v.abs() < 0.01) {
        format!("{v:.2e}")
    } else if v.abs() >= 100.0 {
        format!("{v:.0}")
    } else if v.abs() >= 10.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.2}")
    }
}
