use std::path::PathBuf;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::VariableMetadata;

/// Stable identifier for an opened dataset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DatasetId(pub Uuid);

impl DatasetId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for DatasetId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for DatasetId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DatasetFormat {
    NetCDF,
    Hdf5,
    Grib,
    Demo,
    /// Multi-file / derived view (e.g. concat along time). Not opened from a path.
    Virtual,
    Unknown,
}

impl DatasetFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NetCDF => "NetCDF",
            Self::Hdf5 => "HDF5",
            Self::Grib => "GRIB",
            Self::Demo => "Demo",
            Self::Virtual => "Virtual",
            Self::Unknown => "Unknown",
        }
    }

    pub fn from_extension(ext: &str) -> Self {
        match ext.to_ascii_lowercase().as_str() {
            "nc" | "nc4" | "cdf" => Self::NetCDF,
            "h5" | "hdf5" | "hdf" | "he5" => Self::Hdf5,
            "grib" | "grb" | "grib2" | "grb2" => Self::Grib,
            _ => Self::Unknown,
        }
    }
}

impl std::fmt::Display for DatasetFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AttributeValue {
    Text(String),
    Int(i64),
    Float(f64),
    Ints(Vec<i64>),
    Floats(Vec<f64>),
    Texts(Vec<String>),
    Bool(bool),
}

impl AttributeValue {
    pub fn as_display(&self) -> String {
        match self {
            Self::Text(s) => s.clone(),
            Self::Int(v) => v.to_string(),
            Self::Float(v) => format!("{v}"),
            Self::Bool(v) => v.to_string(),
            Self::Ints(v) => format!("{v:?}"),
            Self::Floats(v) => format!("{v:?}"),
            Self::Texts(v) => format!("{v:?}"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Dimension {
    pub name: String,
    pub length: usize,
    pub unlimited: bool,
    pub coordinate_variable: Option<String>,
}

impl Dimension {
    pub fn new(name: impl Into<String>, length: usize) -> Self {
        Self {
            name: name.into(),
            length,
            unlimited: false,
            coordinate_variable: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupNode {
    pub name: String,
    pub attributes: IndexMap<String, AttributeValue>,
    pub dimensions: Vec<Dimension>,
    pub variables: Vec<VariableMetadata>,
    pub groups: Vec<GroupNode>,
}

impl GroupNode {
    pub fn root() -> Self {
        Self {
            name: "/".into(),
            attributes: IndexMap::new(),
            dimensions: Vec::new(),
            variables: Vec::new(),
            groups: Vec::new(),
        }
    }

    pub fn find_variable(&self, name: &str) -> Option<&VariableMetadata> {
        if let Some(v) = self.variables.iter().find(|v| v.name == name) {
            return Some(v);
        }
        for g in &self.groups {
            if let Some(v) = g.find_variable(name) {
                return Some(v);
            }
        }
        None
    }

    pub fn all_variables(&self) -> Vec<&VariableMetadata> {
        let mut out = Vec::new();
        self.collect_variables(&mut out);
        out
    }

    fn collect_variables<'a>(&'a self, out: &mut Vec<&'a VariableMetadata>) {
        out.extend(self.variables.iter());
        for g in &self.groups {
            g.collect_variables(out);
        }
    }
}

/// Unified scientific dataset handle (metadata only; payloads load on demand).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Dataset {
    pub id: DatasetId,
    pub name: String,
    pub source: PathBuf,
    pub format: DatasetFormat,
    pub size_bytes: Option<u64>,
    pub modified: Option<String>,
    pub root: GroupNode,
    /// Paths participating in a virtual multi-file concatenation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_paths: Vec<PathBuf>,
    /// Variable name concatenated along `time` for [`DatasetFormat::Virtual`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concat_variable: Option<String>,
}

impl Dataset {
    pub fn dimensions(&self) -> &[Dimension] {
        &self.root.dimensions
    }

    pub fn variables(&self) -> Vec<&VariableMetadata> {
        self.root.all_variables()
    }

    pub fn variable(&self, name: &str) -> Option<&VariableMetadata> {
        self.root.find_variable(name)
    }

    pub fn attributes(&self) -> &IndexMap<String, AttributeValue> {
        &self.root.attributes
    }
}
