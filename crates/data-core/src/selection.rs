use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::VariableMetadata;

/// How one dimension participates in a slice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DimSel {
    /// Keep the full axis (or a strided sample of it).
    All { stride: usize },
    /// Fix a single index (reduces rank by 1).
    Index(usize),
    /// Inclusive start / exclusive end with optional stride.
    Range {
        start: usize,
        end: usize,
        stride: usize,
    },
}

impl DimSel {
    pub fn all() -> Self {
        Self::All { stride: 1 }
    }

    pub fn index(i: usize) -> Self {
        Self::Index(i)
    }

    pub fn range(start: usize, end: usize) -> Self {
        Self::Range {
            start,
            end,
            stride: 1,
        }
    }

    pub fn reduces(&self) -> bool {
        matches!(self, Self::Index(_))
    }

    pub fn output_len(&self, dim_len: usize) -> Result<usize, SelectionError> {
        match self {
            Self::All { stride } => {
                let stride = (*stride).max(1);
                Ok(dim_len.div_ceil(stride))
            }
            Self::Index(i) => {
                if *i >= dim_len {
                    Err(SelectionError::IndexOutOfBounds {
                        index: *i,
                        length: dim_len,
                    })
                } else {
                    Ok(1)
                }
            }
            Self::Range { start, end, stride } => {
                if *start >= dim_len || *end > dim_len || start >= end {
                    return Err(SelectionError::InvalidRange {
                        start: *start,
                        end: *end,
                        length: dim_len,
                    });
                }
                let stride = (*stride).max(1);
                Ok((*end - *start).div_ceil(stride))
            }
        }
    }

    pub fn indices(&self, dim_len: usize) -> Result<Vec<usize>, SelectionError> {
        match self {
            Self::All { stride } => {
                let stride = (*stride).max(1);
                Ok((0..dim_len).step_by(stride).collect())
            }
            Self::Index(i) => {
                if *i >= dim_len {
                    Err(SelectionError::IndexOutOfBounds {
                        index: *i,
                        length: dim_len,
                    })
                } else {
                    Ok(vec![*i])
                }
            }
            Self::Range { start, end, stride } => {
                if *start >= dim_len || *end > dim_len || start >= end {
                    return Err(SelectionError::InvalidRange {
                        start: *start,
                        end: *end,
                        length: dim_len,
                    });
                }
                let stride = (*stride).max(1);
                Ok((*start..*end).step_by(stride).collect())
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SliceResultKind {
    Scalar,
    Series1D,
    Field2D,
    VolumeND,
}

/// User-facing slice description for one variable.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DimensionSelection {
    pub dataset_id: String,
    pub variable: String,
    /// Parallel to the variable's dimension list.
    pub dims: Vec<(String, DimSel)>,
}

impl DimensionSelection {
    pub fn new(dataset_id: impl Into<String>, variable: impl Into<String>) -> Self {
        Self {
            dataset_id: dataset_id.into(),
            variable: variable.into(),
            dims: Vec::new(),
        }
    }

    pub fn with_dim(mut self, name: impl Into<String>, sel: DimSel) -> Self {
        self.dims.push((name.into(), sel));
        self
    }

    pub fn from_variable_defaults(dataset_id: impl Into<String>, meta: &VariableMetadata) -> Self {
        let mut sel = Self::new(dataset_id, meta.name.clone());
        for (i, (name, &len)) in meta.dimensions.iter().zip(meta.shape.iter()).enumerate() {
            // Heuristic: fix leading time-like dims to 0, keep spatial axes.
            let lower = name.to_ascii_lowercase();
            let is_time = lower.contains("time") || lower == "t";
            let is_vertical = lower.contains("bottom_top")
                || lower.contains("level")
                || lower.contains("height")
                || lower.contains("pressure")
                || lower == "z";
            let sel_dim = if (is_time || is_vertical) && meta.rank() > 2 {
                DimSel::index(0.min(len.saturating_sub(1)))
            } else if meta.rank() > 2 && i < meta.rank().saturating_sub(2) {
                DimSel::index(0.min(len.saturating_sub(1)))
            } else {
                DimSel::all()
            };
            sel.dims.push((name.clone(), sel_dim));
        }
        sel
    }

    pub fn result_kind(&self, meta: &VariableMetadata) -> Result<SliceResultKind, SelectionError> {
        let shape = self.output_shape(meta)?;
        Ok(match shape.len() {
            0 => SliceResultKind::Scalar,
            1 => SliceResultKind::Series1D,
            2 => SliceResultKind::Field2D,
            _ => SliceResultKind::VolumeND,
        })
    }

    pub fn output_shape(&self, meta: &VariableMetadata) -> Result<Vec<usize>, SelectionError> {
        if self.dims.len() != meta.dimensions.len() {
            return Err(SelectionError::DimensionMismatch {
                expected: meta.dimensions.len(),
                got: self.dims.len(),
            });
        }
        let mut out = Vec::new();
        for ((name, sel), (expected_name, &len)) in self
            .dims
            .iter()
            .zip(meta.dimensions.iter().zip(meta.shape.iter()))
        {
            if name != expected_name {
                return Err(SelectionError::DimensionNameMismatch {
                    expected: expected_name.clone(),
                    got: name.clone(),
                });
            }
            let n = sel.output_len(len)?;
            if !sel.reduces() {
                out.push(n);
            }
        }
        Ok(out)
    }

    pub fn set_index(&mut self, dim: &str, index: usize) {
        if let Some((_, sel)) = self.dims.iter_mut().find(|(n, _)| n == dim) {
            *sel = DimSel::index(index);
        }
    }

    pub fn set_all(&mut self, dim: &str) {
        if let Some((_, sel)) = self.dims.iter_mut().find(|(n, _)| n == dim) {
            *sel = DimSel::all();
        }
    }

    pub fn set_range(&mut self, dim: &str, start: usize, end: usize, stride: usize) {
        if let Some((_, sel)) = self.dims.iter_mut().find(|(n, _)| n == dim) {
            let stride = stride.max(1);
            let end = end.max(start.saturating_add(1));
            *sel = DimSel::Range { start, end, stride };
        }
    }

    pub fn set_sel(&mut self, dim: &str, next: DimSel) {
        if let Some((_, sel)) = self.dims.iter_mut().find(|(n, _)| n == dim) {
            *sel = next;
        }
    }

    /// Cycle All → Index(0) → Range(0..len) → All for interactive editors.
    pub fn cycle_mode(&mut self, dim: &str, dim_len: usize) {
        let Some((_, sel)) = self.dims.iter_mut().find(|(n, _)| n == dim) else {
            return;
        };
        let len = dim_len.max(1);
        *sel = match sel {
            DimSel::All { .. } => DimSel::index(0),
            DimSel::Index(_) => DimSel::range(0, len),
            DimSel::Range { .. } => DimSel::all(),
        };
    }
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SelectionError {
    #[error("dimension count mismatch: expected {expected}, got {got}")]
    DimensionMismatch { expected: usize, got: usize },
    #[error("dimension name mismatch: expected {expected}, got {got}")]
    DimensionNameMismatch { expected: String, got: String },
    #[error("index {index} out of bounds for length {length}")]
    IndexOutOfBounds { index: usize, length: usize },
    #[error("invalid range [{start}, {end}) for length {length}")]
    InvalidRange {
        start: usize,
        end: usize,
        length: usize,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DType, VariableMetadata};

    #[test]
    fn reduces_time_keeps_spatial() {
        let meta = VariableMetadata::new(
            "T2",
            DType::F32,
            vec!["Time".into(), "south_north".into(), "west_east".into()],
            vec![24, 50, 60],
        );
        let sel = DimensionSelection::from_variable_defaults("ds", &meta);
        assert_eq!(sel.dims[0].1, DimSel::index(0));
        assert!(matches!(sel.dims[1].1, DimSel::All { .. }));
        assert!(matches!(sel.dims[2].1, DimSel::All { .. }));
        assert_eq!(sel.output_shape(&meta).unwrap(), vec![50, 60]);
    }
}
