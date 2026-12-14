use serde::{Deserialize, Serialize};

use crate::{DType, DatasetId, VariableMetadata};

/// Optional missing-data mask; `true` means valid.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DataMask {
    pub valid: Vec<bool>,
}

impl DataMask {
    pub fn all_valid(len: usize) -> Self {
        Self {
            valid: vec![true; len],
        }
    }

    pub fn is_valid(&self, idx: usize) -> bool {
        self.valid.get(idx).copied().unwrap_or(false)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoordinateAxis {
    pub name: String,
    pub values: Vec<f64>,
    pub units: Option<String>,
}

/// Unified in-memory array after decode / scale / offset.
///
/// Values are stored as `f64` for analysis convenience after applying packing
/// rules; [`VariableMetadata::dtype`] still records the source type.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataArray {
    pub dataset_id: DatasetId,
    pub variable: String,
    pub dtype: DType,
    pub shape: Vec<usize>,
    pub values: Vec<f64>,
    pub mask: DataMask,
    pub coordinates: Vec<CoordinateAxis>,
    pub units: Option<String>,
    pub long_name: Option<String>,
}

impl DataArray {
    pub fn from_decoded(
        dataset_id: DatasetId,
        meta: &VariableMetadata,
        shape: Vec<usize>,
        values: Vec<f64>,
        mask: DataMask,
        coordinates: Vec<CoordinateAxis>,
    ) -> Self {
        Self {
            dataset_id,
            variable: meta.name.clone(),
            dtype: meta.dtype,
            shape,
            values,
            mask,
            coordinates,
            units: meta.units.clone(),
            long_name: meta.long_name.clone(),
        }
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    pub fn rank(&self) -> usize {
        self.shape.len()
    }

    pub fn value_at(&self, index: usize) -> Option<f64> {
        if !self.mask.is_valid(index) {
            return None;
        }
        self.values.get(index).copied()
    }

    pub fn finite_minmax(&self) -> Option<(f64, f64)> {
        let mut iter = self
            .values
            .iter()
            .enumerate()
            .filter(|(i, v)| self.mask.is_valid(*i) && v.is_finite())
            .map(|(_, v)| *v);
        let first = iter.next()?;
        let mut min = first;
        let mut max = first;
        for v in iter {
            min = min.min(v);
            max = max.max(v);
        }
        Some((min, max))
    }

    pub fn as_1d(&self) -> Option<&[f64]> {
        if self.shape.len() == 1 {
            Some(&self.values)
        } else {
            None
        }
    }

    pub fn as_2d(&self) -> Option<(usize, usize, &[f64])> {
        if self.shape.len() == 2 {
            Some((self.shape[0], self.shape[1], &self.values))
        } else {
            None
        }
    }
}
