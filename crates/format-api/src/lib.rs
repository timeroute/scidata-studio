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
        let mut errors = Vec::new();
        let claimed = self.detect(path);
        if let Some(reader) = claimed.clone() {
            match reader.open(path) {
                Ok(dataset) => return Ok((reader, dataset)),
                Err(err) => errors.push(format!("{}: {err}", reader.format())),
            }
        }
        // Suffix is only a hint. Fall back to readers whose magic matches the file.
        let magic = sniff_magic(path);
        for reader in &self.readers {
            if reader.format() == DatasetFormat::Demo {
                continue;
            }
            if claimed
                .as_ref()
                .is_some_and(|claimed| claimed.format() == reader.format())
            {
                continue;
            }
            if !magic_allows(magic, reader.format()) {
                continue;
            }
            match reader.open(path) {
                Ok(dataset) => return Ok((reader.clone(), dataset)),
                Err(err) => errors.push(format!("{}: {err}", reader.format())),
            }
        }
        let detail = if errors.is_empty() {
            path.display().to_string()
        } else {
            format!("{} ({})", path.display(), errors.join("; "))
        };
        Err(FormatError::Message(format!("could not parse {detail}")))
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileMagic {
    NetcdfClassic,
    Hdf5,
    Grib,
    Unknown,
}

fn sniff_magic(path: &Path) -> FileMagic {
    let Ok(mut file) = std::fs::File::open(path) else {
        return FileMagic::Unknown;
    };
    let mut buf = [0u8; 8];
    let Ok(n) = std::io::Read::read(&mut file, &mut buf) else {
        return FileMagic::Unknown;
    };
    let bytes = &buf[..n];
    if bytes.starts_with(b"CDF") {
        FileMagic::NetcdfClassic
    } else if bytes.starts_with(&[0x89, b'H', b'D', b'F']) {
        FileMagic::Hdf5
    } else if bytes.starts_with(b"GRIB") {
        FileMagic::Grib
    } else {
        FileMagic::Unknown
    }
}

fn magic_allows(magic: FileMagic, format: DatasetFormat) -> bool {
    match (magic, format) {
        (FileMagic::NetcdfClassic, DatasetFormat::NetCDF) => true,
        // NetCDF-4 files are HDF5 containers.
        (FileMagic::Hdf5, DatasetFormat::NetCDF | DatasetFormat::Hdf5) => true,
        (FileMagic::Grib, DatasetFormat::Grib) => true,
        _ => false,
    }
}
