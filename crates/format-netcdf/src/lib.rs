//! NetCDF reader adapter (libnetcdf via the `netcdf` crate).

use std::path::{Path, PathBuf};

use data_core::{
    AttributeValue, CoordinateAxis, DataArray, Dataset, DatasetFormat, DatasetId, Dimension,
    DimensionSelection, DType, GroupNode, VariableMetadata,
};
use data_processing::slice_buffer;
use format_api::{FormatError, FormatReader, FormatResult};
use indexmap::IndexMap;
use netcdf::types::{FloatType, IntType, NcVariableType};

pub struct NetcdfReader;

impl NetcdfReader {
    pub fn new() -> Self {
        Self
    }
}

impl Default for NetcdfReader {
    fn default() -> Self {
        Self::new()
    }
}

impl FormatReader for NetcdfReader {
    fn format(&self) -> DatasetFormat {
        DatasetFormat::NetCDF
    }

    fn can_open(&self, path: &Path) -> bool {
        matches!(
            path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()),
            Some(ext) if matches!(ext.as_str(), "nc" | "nc4" | "cdf")
        )
    }

    fn open(&self, path: &Path) -> FormatResult<Dataset> {
        let file = netcdf::open(path).map_err(|e| FormatError::Message(e.to_string()))?;
        let meta = std::fs::metadata(path).ok();
        let mut root = GroupNode::root();

        for attr in file.attributes() {
            if let Ok(v) = attr_to_value(&attr) {
                root.attributes.insert(attr.name().to_string(), v);
            }
        }

        for dim in file.dimensions() {
            root.dimensions.push(Dimension {
                name: dim.name().to_string(),
                length: dim.len(),
                unlimited: dim.is_unlimited(),
                coordinate_variable: None,
            });
        }

        for var in file.variables() {
            root.variables.push(variable_meta(&var)?);
        }

        for dim in &mut root.dimensions {
            if root.variables.iter().any(|v| v.name == dim.name) {
                dim.coordinate_variable = Some(dim.name.clone());
            }
        }

        Ok(Dataset {
            id: DatasetId::new(),
            name: path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("dataset.nc")
                .to_string(),
            source: PathBuf::from(path),
            format: DatasetFormat::NetCDF,
            size_bytes: meta.as_ref().map(|m| m.len()),
            modified: meta.and_then(|m| m.modified().ok()).map(|t| format!("{t:?}")),
            root,
        })
    }

    fn read_slice(
        &self,
        dataset: &Dataset,
        variable: &VariableMetadata,
        selection: &DimensionSelection,
    ) -> FormatResult<DataArray> {
        let file =
            netcdf::open(&dataset.source).map_err(|e| FormatError::Message(e.to_string()))?;
        let var = file
            .variable(&variable.name)
            .ok_or_else(|| FormatError::Message(format!("variable {} missing", variable.name)))?;

        let extents: Vec<_> = variable.shape.iter().map(|&n| 0..n).collect();
        let values_raw: Vec<f64> = var
            .get_values::<f64, _>(extents)
            .map_err(|e| FormatError::Message(e.to_string()))?;

        let coords = load_coordinates(&file, variable);
        Ok(slice_buffer(
            dataset.id,
            variable,
            &variable.shape,
            &values_raw,
            None,
            &coords,
            selection,
        )
        .map_err(|e| FormatError::Message(e.to_string()))?)
    }
}

fn variable_meta(var: &netcdf::Variable<'_>) -> FormatResult<VariableMetadata> {
    let dimensions: Vec<String> = var.dimensions().iter().map(|d| d.name().to_string()).collect();
    let shape: Vec<usize> = var.dimensions().iter().map(|d| d.len()).collect();
    let dtype = map_dtype(var.vartype());
    let mut meta = VariableMetadata::new(var.name(), dtype, dimensions, shape);

    let mut attributes = IndexMap::new();
    for attr in var.attributes() {
        if let Ok(v) = attr_to_value(&attr) {
            match attr.name() {
                "long_name" => {
                    if let AttributeValue::Text(s) = &v {
                        meta.long_name = Some(s.clone());
                    }
                }
                "standard_name" => {
                    if let AttributeValue::Text(s) = &v {
                        meta.standard_name = Some(s.clone());
                    }
                }
                "units" => {
                    if let AttributeValue::Text(s) = &v {
                        meta.units = Some(s.clone());
                    }
                }
                "_FillValue" | "missing_value" => {
                    if let Some(f) = attr_as_f64(&v) {
                        if attr.name() == "_FillValue" {
                            meta.fill_value = Some(f);
                        } else {
                            meta.missing_value = Some(f);
                        }
                    }
                }
                "scale_factor" => meta.scale_factor = attr_as_f64(&v),
                "add_offset" => meta.add_offset = attr_as_f64(&v),
                _ => {}
            }
            attributes.insert(attr.name().to_string(), v);
        }
    }
    meta.attributes = attributes;
    Ok(meta)
}

fn load_coordinates(file: &netcdf::File, variable: &VariableMetadata) -> Vec<CoordinateAxis> {
    let mut coords = Vec::new();
    for name in &variable.dimensions {
        if let Some(cvar) = file.variable(name) {
            let len = cvar.dimensions().first().map(|d| d.len()).unwrap_or(0);
            if len == 0 {
                continue;
            }
            match cvar.get_values::<f64, _>([0..len]) {
                Ok(values) => {
                    let units = cvar.attribute("units").and_then(|a| {
                        attr_to_value(&a).ok().and_then(|v| match v {
                            AttributeValue::Text(s) => Some(s),
                            _ => None,
                        })
                    });
                    coords.push(CoordinateAxis {
                        name: name.clone(),
                        values,
                        units,
                    });
                }
                Err(_) => {
                    coords.push(CoordinateAxis {
                        name: name.clone(),
                        values: (0..len).map(|i| i as f64).collect(),
                        units: None,
                    });
                }
            }
        } else {
            let len = variable
                .dimensions
                .iter()
                .zip(variable.shape.iter())
                .find(|(d, _)| *d == name)
                .map(|(_, &l)| l)
                .unwrap_or(0);
            coords.push(CoordinateAxis {
                name: name.clone(),
                values: (0..len).map(|i| i as f64).collect(),
                units: None,
            });
        }
    }
    coords
}

fn map_dtype(vt: NcVariableType) -> DType {
    match vt {
        NcVariableType::Int(IntType::I8) => DType::I8,
        NcVariableType::Int(IntType::I16) => DType::I16,
        NcVariableType::Int(IntType::I32) => DType::I32,
        NcVariableType::Int(IntType::I64) => DType::I64,
        NcVariableType::Int(IntType::U8) => DType::U8,
        NcVariableType::Int(IntType::U16) => DType::U16,
        NcVariableType::Int(IntType::U32) => DType::U32,
        NcVariableType::Int(IntType::U64) => DType::U64,
        NcVariableType::Float(FloatType::F32) => DType::F32,
        NcVariableType::Float(FloatType::F64) => DType::F64,
        NcVariableType::String | NcVariableType::Char => DType::String,
        _ => DType::Unknown,
    }
}

fn attr_to_value(attr: &netcdf::Attribute) -> FormatResult<AttributeValue> {
    use netcdf::AttributeValue as AV;
    match attr.value().map_err(|e| FormatError::Message(e.to_string()))? {
        AV::Uchar(v) => Ok(AttributeValue::Int(v as i64)),
        AV::Schar(v) => Ok(AttributeValue::Int(v as i64)),
        AV::Short(v) => Ok(AttributeValue::Int(v as i64)),
        AV::Int(v) => Ok(AttributeValue::Int(v as i64)),
        AV::Ushort(v) => Ok(AttributeValue::Int(v as i64)),
        AV::Uint(v) => Ok(AttributeValue::Int(v as i64)),
        AV::Ulonglong(v) => Ok(AttributeValue::Int(v as i64)),
        AV::Longlong(v) => Ok(AttributeValue::Int(v)),
        AV::Float(v) => Ok(AttributeValue::Float(v as f64)),
        AV::Double(v) => Ok(AttributeValue::Float(v)),
        AV::Str(v) => Ok(AttributeValue::Text(v)),
        AV::Uchars(v) => Ok(AttributeValue::Ints(v.into_iter().map(|x| x as i64).collect())),
        AV::Schars(v) => Ok(AttributeValue::Ints(v.into_iter().map(|x| x as i64).collect())),
        AV::Shorts(v) => Ok(AttributeValue::Ints(v.into_iter().map(|x| x as i64).collect())),
        AV::Ints(v) => Ok(AttributeValue::Ints(v.into_iter().map(|x| x as i64).collect())),
        AV::Ushorts(v) => Ok(AttributeValue::Ints(v.into_iter().map(|x| x as i64).collect())),
        AV::Uints(v) => Ok(AttributeValue::Ints(v.into_iter().map(|x| x as i64).collect())),
        AV::Longlongs(v) => Ok(AttributeValue::Ints(v)),
        AV::Ulonglongs(v) => Ok(AttributeValue::Ints(v.into_iter().map(|x| x as i64).collect())),
        AV::Floats(v) => Ok(AttributeValue::Floats(v.into_iter().map(|x| x as f64).collect())),
        AV::Doubles(v) => Ok(AttributeValue::Floats(v)),
        AV::Strs(v) => Ok(AttributeValue::Texts(v)),
    }
}

fn attr_as_f64(v: &AttributeValue) -> Option<f64> {
    match v {
        AttributeValue::Float(f) => Some(*f),
        AttributeValue::Int(i) => Some(*i as f64),
        _ => None,
    }
}
