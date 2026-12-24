use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::{AttributeValue, DType};

/// Metadata describing a scientific variable without loading its payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VariableMetadata {
    pub name: String,
    pub long_name: Option<String>,
    pub standard_name: Option<String>,
    pub units: Option<String>,
    pub dtype: DType,
    pub dimensions: Vec<String>,
    pub shape: Vec<usize>,
    pub attributes: IndexMap<String, AttributeValue>,
    pub missing_value: Option<f64>,
    pub fill_value: Option<f64>,
    pub scale_factor: Option<f64>,
    pub add_offset: Option<f64>,
}

impl VariableMetadata {
    pub fn new(
        name: impl Into<String>,
        dtype: DType,
        dimensions: Vec<String>,
        shape: Vec<usize>,
    ) -> Self {
        Self {
            name: name.into(),
            long_name: None,
            standard_name: None,
            units: None,
            dtype,
            dimensions,
            shape,
            attributes: IndexMap::new(),
            missing_value: None,
            fill_value: None,
            scale_factor: None,
            add_offset: None,
        }
    }

    pub fn rank(&self) -> usize {
        self.shape.len()
    }

    pub fn display_name(&self) -> &str {
        self.long_name.as_deref().unwrap_or(self.name.as_str())
    }

    /// Decode a raw packed value into physical units.
    pub fn decode_value(&self, raw: f64) -> Option<f64> {
        if self.is_missing(raw) {
            return None;
        }
        let scale = self.scale_factor.unwrap_or(1.0);
        let offset = self.add_offset.unwrap_or(0.0);
        Some(raw * scale + offset)
    }

    pub fn is_missing(&self, raw: f64) -> bool {
        if !raw.is_finite() {
            return true;
        }
        if let Some(mv) = self.missing_value {
            if (raw - mv).abs() < f64::EPSILON {
                return true;
            }
        }
        if let Some(fv) = self.fill_value {
            if (raw - fv).abs() < f64::EPSILON {
                return true;
            }
        }
        false
    }
}
