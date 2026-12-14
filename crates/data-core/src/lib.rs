//! Core scientific data models shared across format adapters and plot engines.

mod array;
mod dataset;
mod dtype;
pub mod selection;
mod variable;

pub use array::{CoordinateAxis, DataArray, DataMask};
pub use dataset::{AttributeValue, Dataset, DatasetFormat, DatasetId, Dimension, GroupNode};
pub use dtype::DType;
pub use selection::{DimSel, DimensionSelection, SelectionError, SliceResultKind};
pub use variable::VariableMetadata;
