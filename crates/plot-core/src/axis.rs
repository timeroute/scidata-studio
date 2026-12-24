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
    let step = tick_step(&ticks, span);
    let mut decimals = label_decimals(&ticks, step);
    let mut labels = ticks
        .iter()
        .map(|value| format_tick(*value, step, decimals))
        .collect::<Vec<_>>();
    while decimals < 8 && !labels_are_distinct(&labels) {
        decimals += 1;
        labels = ticks
            .iter()
            .map(|value| format_tick(*value, step, decimals))
            .collect();
    }
    ticks
        .into_iter()
        .zip(labels)
        .map(|(value, label)| {
            let t = ((value - min) / span) as f32;
            let position = pixel0 + (pixel1 - pixel0) * t;
            Tick {
                value,
                label,
                position,
            }
        })
        .collect()
}

fn tick_step(ticks: &[f64], span: f64) -> f64 {
    ticks
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .find(|step| *step > 0.0)
        .unwrap_or(span)
}

fn label_decimals(ticks: &[f64], step: f64) -> usize {
    let mag = ticks
        .iter()
        .map(|value| value.abs())
        .fold(step.abs(), f64::max);
    if mag >= 1000.0 || (mag > 0.0 && mag < 0.01) {
        sci_decimals(mag, step)
    } else {
        linear_decimals(step)
    }
}

fn sci_decimals(mag: f64, step: f64) -> usize {
    if step <= 0.0 || !step.is_finite() || mag <= 0.0 || mag.is_nan() {
        return 2;
    }
    (mag.log10() - step.log10()).ceil().clamp(0.0, 6.0) as usize
}

fn linear_decimals(step: f64) -> usize {
    if step <= 0.0 || !step.is_finite() || step >= 1.0 {
        return 0;
    }
    (-step.log10()).ceil().clamp(0.0, 6.0) as usize
}

fn format_tick(v: f64, step: f64, decimals: usize) -> String {
    if !v.is_finite() {
        return String::new();
    }
    let abs = v.abs();
    if abs >= 1000.0 || (v != 0.0 && abs < 0.01) {
        format!("{v:.decimals$e}")
    } else if decimals == 0 && step >= 1.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.decimals$}")
    }
}

fn labels_are_distinct(labels: &[String]) -> bool {
    let mut seen = std::collections::HashSet::new();
    labels.iter().all(|label| seen.insert(label))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_pressure_range_keeps_distinct_tick_labels() {
        let ticks = build_ticks(100_800.0, 101_600.0, 0.0, 100.0, 5);
        let labels: Vec<_> = ticks.iter().map(|tick| tick.label.clone()).collect();
        assert!(
            labels.len() >= 2,
            "expected several ticks for a pressure colorbar, got {labels:?}"
        );
        assert!(
            labels_are_distinct(&labels),
            "colorbar ticks collapsed to the same label: {labels:?}"
        );
    }

    #[test]
    fn unit_interval_ticks_keep_fractional_labels() {
        let ticks = build_ticks(0.0, 1.0, 0.0, 100.0, 5);
        let labels: Vec<_> = ticks.iter().map(|tick| tick.label.clone()).collect();
        assert!(labels_are_distinct(&labels), "{labels:?}");
    }
}
