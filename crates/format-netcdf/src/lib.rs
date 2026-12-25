//! NetCDF reader adapter (libnetcdf via the `netcdf` crate).

use std::path::{Path, PathBuf};

use data_core::{
    AttributeValue, CoordinateAxis, DType, DataArray, Dataset, DatasetFormat, DatasetId, DimSel,
    Dimension, DimensionSelection, GroupNode, VariableMetadata,
};
use data_processing::{array_from_packed_slice, slice_buffer};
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

        fill_group_from_file(&file, &mut root, "")?;

        // Recurse NetCDF4 groups into Dataset.root.groups.
        if let Ok(groups) = file.groups() {
            for group in groups {
                let gname = group.name();
                let mut child = GroupNode {
                    name: gname.clone(),
                    attributes: IndexMap::new(),
                    dimensions: Vec::new(),
                    variables: Vec::new(),
                    groups: Vec::new(),
                };
                fill_group_from_ncgroup(&group, &mut child, &gname)?;
                root.groups.push(child);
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
            modified: meta
                .and_then(|m| m.modified().ok())
                .map(data_core::format_modified_time),
            root,
            source_paths: Vec::new(),
            concat_variable: None,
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
        // variable.name may be a path like "group/var" for nested NetCDF4 variables.
        let var = file
            .variable(&variable.name)
            .ok_or_else(|| FormatError::Message(format!("variable {} missing", variable.name)))?;

        let out_shape = selection
            .output_shape(variable)
            .map_err(|e| FormatError::Message(e.to_string()))?;

        // Prefer hyperslab so large fields never fully enter RAM.
        if let Ok(values_raw) = read_hyperslab(&var, variable, selection) {
            let coords = load_coordinates_selected(&file, variable, selection);
            return array_from_packed_slice(dataset.id, variable, out_shape, &values_raw, coords)
                .map_err(|e| FormatError::Message(e.to_string()));
        }

        let extents: Vec<_> = variable.shape.iter().map(|&n| 0..n).collect();
        let values_raw: Vec<f64> = var
            .get_values::<f64, _>(extents)
            .map_err(|e| FormatError::Message(e.to_string()))?;
        let coords = load_coordinates(&file, variable);
        slice_buffer(
            dataset.id,
            variable,
            &variable.shape,
            &values_raw,
            None,
            &coords,
            selection,
        )
        .map_err(|e| FormatError::Message(e.to_string()))
    }
}

fn fill_group_from_file(
    file: &netcdf::File,
    node: &mut GroupNode,
    path_prefix: &str,
) -> FormatResult<()> {
    for attr in file.attributes() {
        if let Ok(v) = attr_to_value(&attr) {
            node.attributes.insert(attr.name().to_string(), v);
        }
    }

    for dim in file.dimensions() {
        node.dimensions.push(Dimension {
            name: dim.name().to_string(),
            length: dim.len(),
            unlimited: dim.is_unlimited(),
            coordinate_variable: None,
        });
    }

    for var in file.variables() {
        let mut meta = variable_meta(&var)?;
        meta.name = qualified_name(path_prefix, &var.name());
        node.variables.push(meta);
    }

    link_coordinate_dims(node);
    Ok(())
}

fn fill_group_from_ncgroup(
    group: &netcdf::Group<'_>,
    node: &mut GroupNode,
    path_prefix: &str,
) -> FormatResult<()> {
    for attr in group.attributes() {
        if let Ok(v) = attr_to_value(&attr) {
            node.attributes.insert(attr.name().to_string(), v);
        }
    }

    for dim in group.dimensions() {
        node.dimensions.push(Dimension {
            name: dim.name().to_string(),
            length: dim.len(),
            unlimited: dim.is_unlimited(),
            coordinate_variable: None,
        });
    }

    for var in group.variables() {
        let mut meta = variable_meta(&var)?;
        // Full path so File::variable("a/b/var") resolves nested groups.
        meta.name = qualified_name(path_prefix, &var.name());
        node.variables.push(meta);
    }

    link_coordinate_dims(node);

    for child_group in group.groups() {
        let child_name = child_group.name();
        let child_path = qualified_name(path_prefix, &child_name);
        let mut child = GroupNode {
            name: child_name,
            attributes: IndexMap::new(),
            dimensions: Vec::new(),
            variables: Vec::new(),
            groups: Vec::new(),
        };
        fill_group_from_ncgroup(&child_group, &mut child, &child_path)?;
        node.groups.push(child);
    }
    Ok(())
}

fn qualified_name(path_prefix: &str, name: &str) -> String {
    if path_prefix.is_empty() {
        name.to_string()
    } else {
        format!("{path_prefix}/{name}")
    }
}

fn link_coordinate_dims(node: &mut GroupNode) {
    for dim in &mut node.dimensions {
        let short = dim.name.as_str();
        let has_coord = node
            .variables
            .iter()
            .any(|v| v.name == short || v.name.rsplit('/').next() == Some(short));
        if has_coord {
            dim.coordinate_variable = Some(dim.name.clone());
        }
    }
}

fn read_hyperslab(
    var: &netcdf::Variable<'_>,
    variable: &VariableMetadata,
    selection: &DimensionSelection,
) -> Result<Vec<f64>, FormatError> {
    if selection.dims.len() != variable.shape.len() {
        return Err(FormatError::Message("selection rank mismatch".into()));
    }
    let mut extents: Vec<netcdf::Extent> = Vec::with_capacity(selection.dims.len());
    for ((_, sel), &len) in selection.dims.iter().zip(variable.shape.iter()) {
        extents.push(dimsel_to_extent(sel, len)?);
    }
    var.get_values::<f64, _>(extents)
        .map_err(|e| FormatError::Message(e.to_string()))
}

fn dimsel_to_extent(sel: &DimSel, len: usize) -> Result<netcdf::Extent, FormatError> {
    Ok(match sel {
        DimSel::Index(i) => {
            if *i >= len {
                return Err(FormatError::Message(format!(
                    "index {i} out of bounds for length {len}"
                )));
            }
            (*i).into()
        }
        DimSel::All { stride } => {
            let stride = (*stride).max(1);
            // `step_by` converts to an exclusive end one short of the last index.
            netcdf::Extent::SliceCount {
                start: 0,
                count: len.div_ceil(stride),
                stride: stride as isize,
            }
        }
        DimSel::Range { start, end, stride } => {
            if *start >= len || *end > len || start >= end {
                return Err(FormatError::Message(format!(
                    "invalid range [{start},{end}) for length {len}"
                )));
            }
            let stride = (*stride).max(1);
            netcdf::Extent::SliceCount {
                start: *start,
                count: (*end - *start).div_ceil(stride),
                stride: stride as isize,
            }
        }
    })
}

#[allow(clippy::single_range_in_vec_init)] // [0..len] is a netcdf Extent, not a Vec
fn load_coordinates_selected(
    file: &netcdf::File,
    variable: &VariableMetadata,
    selection: &DimensionSelection,
) -> Vec<CoordinateAxis> {
    let mut coords = Vec::new();
    for ((name, sel), &len) in selection.dims.iter().zip(variable.shape.iter()) {
        if sel.reduces() {
            continue;
        }
        let idxs = sel.indices(len).unwrap_or_default();
        if let Some(cvar) = resolve_variable(file, &variable.name, name) {
            let full_len = cvar.dimensions().first().map(|d| d.len()).unwrap_or(len);
            let full = cvar
                .get_values::<f64, _>([0..full_len])
                .unwrap_or_else(|_| (0..full_len).map(|i| i as f64).collect());
            let values: Vec<f64> = idxs.iter().filter_map(|&i| full.get(i).copied()).collect();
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
        } else {
            coords.push(CoordinateAxis {
                name: name.clone(),
                values: idxs.iter().map(|&i| i as f64).collect(),
                units: None,
            });
        }
    }
    coords
}

fn variable_meta(var: &netcdf::Variable<'_>) -> FormatResult<VariableMetadata> {
    let dimensions: Vec<String> = var
        .dimensions()
        .iter()
        .map(|d| d.name().to_string())
        .collect();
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

#[allow(clippy::single_range_in_vec_init)] // [0..len] is a netcdf Extent, not a Vec
fn load_coordinates(file: &netcdf::File, variable: &VariableMetadata) -> Vec<CoordinateAxis> {
    let mut coords = Vec::new();
    for name in &variable.dimensions {
        if let Some(cvar) = resolve_variable(file, &variable.name, name) {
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

/// Resolve a coordinate/variable relative to a (possibly nested) owner path.
fn resolve_variable<'a>(
    file: &'a netcdf::File,
    owner_path: &str,
    name: &str,
) -> Option<netcdf::Variable<'a>> {
    if let Some(v) = file.variable(name) {
        return Some(v);
    }
    let mut parts: Vec<&str> = owner_path.split('/').filter(|p| !p.is_empty()).collect();
    if !parts.is_empty() {
        parts.pop(); // drop the variable stem
    }
    while !parts.is_empty() {
        let candidate = format!("{}/{}", parts.join("/"), name);
        if let Some(v) = file.variable(&candidate) {
            return Some(v);
        }
        parts.pop();
    }
    None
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
    match attr
        .value()
        .map_err(|e| FormatError::Message(e.to_string()))?
    {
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
        AV::Uchars(v) => Ok(AttributeValue::Ints(
            v.into_iter().map(|x| x as i64).collect(),
        )),
        AV::Schars(v) => Ok(AttributeValue::Ints(
            v.into_iter().map(|x| x as i64).collect(),
        )),
        AV::Shorts(v) => Ok(AttributeValue::Ints(
            v.into_iter().map(|x| x as i64).collect(),
        )),
        AV::Ints(v) => Ok(AttributeValue::Ints(
            v.into_iter().map(|x| x as i64).collect(),
        )),
        AV::Ushorts(v) => Ok(AttributeValue::Ints(
            v.into_iter().map(|x| x as i64).collect(),
        )),
        AV::Uints(v) => Ok(AttributeValue::Ints(
            v.into_iter().map(|x| x as i64).collect(),
        )),
        AV::Longlongs(v) => Ok(AttributeValue::Ints(v)),
        AV::Ulonglongs(v) => Ok(AttributeValue::Ints(
            v.into_iter().map(|x| x as i64).collect(),
        )),
        AV::Floats(v) => Ok(AttributeValue::Floats(
            v.into_iter().map(|x| x as f64).collect(),
        )),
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
