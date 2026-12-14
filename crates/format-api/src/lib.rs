//! Format-agnostic reader API. UI and plot layers never call NetCDF/HDF5/GRIB directly.

use std::path::Path;
use std::sync::Arc;

use data_core::{DataArray, Dataset, DatasetFormat, DimensionSelection, VariableMetadata};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum FormatError {
    #[error("unsupported format: {0}")]
    UnsupportedFormat(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Message(String),
    #[error(transparent)]
    Selection(#[from] data_core::selection::SelectionError),
}

pub type FormatResult<T> = Result<T, FormatError>;

/// Capability contract for a scientific format adapter.
pub trait FormatReader: Send + Sync {
    fn format(&self) -> DatasetFormat;
    fn can_open(&self, path: &Path) -> bool;
    fn open(&self, path: &Path) -> FormatResult<Dataset>;
    fn read_slice(
        &self,
        dataset: &Dataset,
        variable: &VariableMetadata,
        selection: &DimensionSelection,
    ) -> FormatResult<DataArray>;
}

/// Registry of adapters consulted by file extension / sniffing.
#[derive(Default)]
pub struct FormatRegistry {
    readers: Vec<Arc<dyn FormatReader>>,
}

impl FormatRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, reader: Arc<dyn FormatReader>) {
        self.readers.push(reader);
    }

    pub fn detect(&self, path: &Path) -> Option<Arc<dyn FormatReader>> {
        self.readers.iter().find(|r| r.can_open(path)).cloned()
    }

    pub fn open(&self, path: &Path) -> FormatResult<(Arc<dyn FormatReader>, Dataset)> {
        let reader = self.detect(path).ok_or_else(|| {
            FormatError::UnsupportedFormat(path.display().to_string())
        })?;
        let dataset = reader.open(path)?;
        Ok((reader, dataset))
    }

    pub fn readers(&self) -> &[Arc<dyn FormatReader>] {
        &self.readers
    }
}

/// Guess format from path extension.
pub fn sniff_format(path: &Path) -> DatasetFormat {
    path.extension()
        .and_then(|e| e.to_str())
        .map(DatasetFormat::from_extension)
        .unwrap_or(DatasetFormat::Unknown)
}
