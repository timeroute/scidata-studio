//! HDF5 reader adapter via `hdf5-metno`.

use std::path::{Path, PathBuf};

use data_core::{
    AttributeValue, CoordinateAxis, DataArray, Dataset, DatasetFormat, DatasetId, DimSel,
    Dimension, DimensionSelection, DType, GroupNode, VariableMetadata,
};
use data_processing::{array_from_packed_slice, slice_buffer};
use format_api::{FormatError, FormatReader, FormatResult};
use hdf5_metno as hdf5;
use hdf5_metno::types::{VarLenArray, VarLenAscii, VarLenUnicode};
use hdf5_metno::{Hyperslab, ObjectReference1, ReferencedObject, Selection, SliceOrIndex};
use indexmap::IndexMap;
use ndarray::{ArrayD, IxDyn};

pub struct Hdf5Reader;

impl Hdf5Reader {
    pub fn new() -> Self {
        Self
    }
}

impl Default for Hdf5Reader {
    fn default() -> Self {
        Self::new()
    }
}

impl FormatReader for Hdf5Reader {
    fn format(&self) -> DatasetFormat {
        DatasetFormat::Hdf5
    }

    fn can_open(&self, path: &Path) -> bool {
        matches!(
            path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()),
            Some(ext) if matches!(ext.as_str(), "h5" | "hdf5" | "hdf" | "he5")
        )
    }

    fn open(&self, path: &Path) -> FormatResult<Dataset> {
        let file = hdf5::File::open(path).map_err(|e| FormatError::Message(e.to_string()))?;
        let meta = std::fs::metadata(path).ok();
        let mut root = GroupNode::root();
        walk_group(&file, &mut root, "")?;

        Ok(Dataset {
            id: DatasetId::new(),
            name: path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("dataset.h5")
                .to_string(),
            source: PathBuf::from(path),
            format: DatasetFormat::Hdf5,
            size_bytes: meta.as_ref().map(|m| m.len()),
            modified: meta.and_then(|m| m.modified().ok()).map(|t| format!("{t:?}")),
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
            hdf5::File::open(&dataset.source).map_err(|e| FormatError::Message(e.to_string()))?;
        let ds = file
            .dataset(&variable.name)
            .map_err(|e| FormatError::Message(e.to_string()))?;

        let out_shape = selection
            .output_shape(variable)
            .map_err(|e| FormatError::Message(e.to_string()))?;

        if let Ok(arr) = read_hyperslab(&ds, variable, selection) {
            let values = arr.into_iter().collect::<Vec<_>>();
            let coords = coords_for_selection(&file, variable, selection);
            return array_from_packed_slice(dataset.id, variable, out_shape, &values, coords)
                .map_err(|e| FormatError::Message(e.to_string()));
        }

        let arr: ArrayD<f64> = ds
            .read_dyn::<f64>()
            .map_err(|e| FormatError::Message(e.to_string()))?;
        let shape: Vec<usize> = arr.shape().to_vec();
        let values = arr.into_iter().collect::<Vec<_>>();
        let coords = full_coords_from_file(&file, variable, &shape);

        Ok(slice_buffer(
            dataset.id,
            variable,
            &shape,
            &values,
            None,
            &coords,
            selection,
        )
        .map_err(|e| FormatError::Message(e.to_string()))?)
    }
}

fn read_hyperslab(
    ds: &hdf5::Dataset,
    variable: &VariableMetadata,
    selection: &DimensionSelection,
) -> Result<ArrayD<f64>, FormatError> {
    if selection.dims.len() != variable.shape.len() {
        return Err(FormatError::Message("selection rank mismatch".into()));
    }
    let mut slices = Vec::with_capacity(selection.dims.len());
    for ((_, sel), &len) in selection.dims.iter().zip(variable.shape.iter()) {
        slices.push(dimsel_to_slice(sel, len)?);
    }
    let hyperslab = Hyperslab::from(slices);
    let sel = Selection::from(hyperslab);
    ds.read_slice::<f64, _, IxDyn>(sel)
        .map_err(|e| FormatError::Message(e.to_string()))
}

fn dimsel_to_slice(sel: &DimSel, len: usize) -> Result<SliceOrIndex, FormatError> {
    Ok(match sel {
        DimSel::Index(i) => {
            if *i >= len {
                return Err(FormatError::Message(format!(
                    "index {i} out of bounds for length {len}"
                )));
            }
            SliceOrIndex::Index(*i)
        }
        DimSel::All { stride } => SliceOrIndex::SliceTo {
            start: 0,
            step: (*stride).max(1),
            end: len,
            block: 1,
        },
        DimSel::Range { start, end, stride } => {
            if *start >= len || *end > len || start >= end {
                return Err(FormatError::Message(format!(
                    "invalid range [{start},{end}) for length {len}"
                )));
            }
            SliceOrIndex::SliceTo {
                start: *start,
                step: (*stride).max(1),
                end: *end,
                block: 1,
            }
        }
    })
}

fn coords_for_selection(
    file: &hdf5::File,
    variable: &VariableMetadata,
    selection: &DimensionSelection,
) -> Vec<CoordinateAxis> {
    let mut coords = Vec::new();
    for ((name, sel), &len) in selection.dims.iter().zip(variable.shape.iter()) {
        if sel.reduces() {
            continue;
        }
        let idxs = sel.indices(len).unwrap_or_default();
        if let Some(axis) = try_load_coord_axis(file, &variable.name, name, &idxs) {
            coords.push(axis);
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

fn full_coords_from_file(
    file: &hdf5::File,
    variable: &VariableMetadata,
    shape: &[usize],
) -> Vec<CoordinateAxis> {
    variable
        .dimensions
        .iter()
        .zip(shape.iter())
        .map(|(name, &len)| {
            let idxs: Vec<usize> = (0..len).collect();
            try_load_coord_axis(file, &variable.name, name, &idxs).unwrap_or_else(|| {
                CoordinateAxis {
                    name: name.clone(),
                    values: idxs.iter().map(|&i| i as f64).collect(),
                    units: None,
                }
            })
        })
        .collect()
}

/// Try reading a 1D dataset named like the dimension (with units attr) as coordinates.
fn try_load_coord_axis(
    file: &hdf5::File,
    owner_path: &str,
    dim_name: &str,
    idxs: &[usize],
) -> Option<CoordinateAxis> {
    let ds = resolve_dataset(file, owner_path, dim_name)?;
    if ds.ndim() != 1 {
        return None;
    }
    let full = ds.read_1d::<f64>().ok()?.to_vec();
    let values: Vec<f64> = idxs.iter().filter_map(|&i| full.get(i).copied()).collect();
    let units = ds.attr("units").ok().and_then(|a| attr_as_text(&a));
    Some(CoordinateAxis {
        name: dim_name.to_string(),
        values,
        units,
    })
}

fn resolve_dataset<'a>(
    file: &'a hdf5::File,
    owner_path: &str,
    name: &str,
) -> Option<hdf5::Dataset> {
    if let Ok(ds) = file.dataset(name) {
        return Some(ds);
    }
    let mut parts: Vec<&str> = owner_path.split('/').filter(|p| !p.is_empty()).collect();
    if !parts.is_empty() {
        parts.pop();
    }
    while !parts.is_empty() {
        let candidate = format!("{}/{}", parts.join("/"), name);
        if let Ok(ds) = file.dataset(&candidate) {
            return Some(ds);
        }
        parts.pop();
    }
    None
}

fn walk_group(group: &hdf5::Group, node: &mut GroupNode, path_prefix: &str) -> FormatResult<()> {
    for name in group
        .member_names()
        .map_err(|e| FormatError::Message(e.to_string()))?
    {
        if let Ok(child) = group.group(&name) {
            let child_path = qualified_name(path_prefix, &name);
            let mut child_node = GroupNode {
                name: name.clone(),
                attributes: IndexMap::new(),
                dimensions: Vec::new(),
                variables: Vec::new(),
                groups: Vec::new(),
            };
            walk_group(&child, &mut child_node, &child_path)?;
            node.groups.push(child_node);
            continue;
        }

        if let Ok(ds) = group.dataset(&name) {
            let shape = ds.shape();
            let dims = resolve_dim_names(&ds, &shape);
            for (dim_name, &len) in dims.iter().zip(shape.iter()) {
                if !node.dimensions.iter().any(|d| d.name == *dim_name) {
                    let mut dim = Dimension::new(dim_name.clone(), len);
                    // Mark coordinate if a 1D dataset with this name exists in this group.
                    if group.dataset(dim_name).is_ok() {
                        dim.coordinate_variable = Some(dim_name.clone());
                    }
                    node.dimensions.push(dim);
                }
            }
            let dtype = map_hdf5_dtype(ds.dtype().ok());
            let var_name = qualified_name(path_prefix, &name);
            let mut meta = VariableMetadata::new(var_name, dtype, dims, shape);
            if let Ok(attr_names) = ds.attr_names() {
                for an in attr_names {
                    if an == "DIMENSION_LIST" || an == "DIMENSION_LABELS" {
                        continue;
                    }
                    if let Ok(attr) = ds.attr(&an) {
                        if let Ok(v) = read_attr(&attr) {
                            match an.as_str() {
                                "long_name" | "standard_name" => {
                                    if let AttributeValue::Text(s) = &v {
                                        if an == "long_name" {
                                            meta.long_name = Some(s.clone());
                                        } else {
                                            meta.standard_name = Some(s.clone());
                                        }
                                    }
                                    meta.attributes.insert(an, v);
                                }
                                "units" => {
                                    if let AttributeValue::Text(s) = &v {
                                        meta.units = Some(s.clone());
                                    }
                                    meta.attributes.insert(an, v);
                                }
                                "_FillValue" | "missing_value" => {
                                    if let AttributeValue::Float(f) = v {
                                        meta.fill_value = Some(f);
                                    } else if let AttributeValue::Int(i) = v {
                                        meta.fill_value = Some(i as f64);
                                    }
                                }
                                "scale_factor" => {
                                    if let AttributeValue::Float(f) = v {
                                        meta.scale_factor = Some(f);
                                    } else if let AttributeValue::Int(i) = v {
                                        meta.scale_factor = Some(i as f64);
                                    }
                                }
                                "add_offset" => {
                                    if let AttributeValue::Float(f) = v {
                                        meta.add_offset = Some(f);
                                    } else if let AttributeValue::Int(i) = v {
                                        meta.add_offset = Some(i as f64);
                                    }
                                }
                                _ => {
                                    meta.attributes.insert(an, v);
                                }
                            }
                        }
                    }
                }
            }
            node.variables.push(meta);
        }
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

/// Prefer DIMENSION_LABELS, then DIMENSION_LIST / dimension-scale refs, else dim{i}.
fn resolve_dim_names(ds: &hdf5::Dataset, shape: &[usize]) -> Vec<String> {
    let nd = shape.len();
    let mut names: Vec<Option<String>> = vec![None; nd];

    if let Some(labels) = read_dimension_labels(ds, nd) {
        for (i, label) in labels.into_iter().enumerate().take(nd) {
            let trimmed = label.trim();
            if !trimmed.is_empty() {
                names[i] = Some(trimmed.to_string());
            }
        }
    }

    if names.iter().any(|n| n.is_none()) {
        if let Some(list_names) = read_dimension_list_names(ds, nd) {
            for (i, n) in list_names.into_iter().enumerate().take(nd) {
                if names[i].is_none() && !n.is_empty() {
                    names[i] = Some(n);
                }
            }
        }
    }

    names
        .into_iter()
        .enumerate()
        .map(|(i, n)| n.unwrap_or_else(|| format!("dim{i}")))
        .collect()
}

fn read_dimension_labels(ds: &hdf5::Dataset, nd: usize) -> Option<Vec<String>> {
    let attr = ds.attr("DIMENSION_LABELS").ok()?;

    if let Ok(arr) = attr.read_1d::<VarLenUnicode>() {
        if arr.len() == nd {
            return Some(arr.iter().map(|s| s.to_string()).collect());
        }
    }
    if let Ok(arr) = attr.read_1d::<VarLenAscii>() {
        if arr.len() == nd {
            return Some(arr.iter().map(|s| s.to_string()).collect());
        }
    }
    // Scalar string fallback (rare).
    if nd == 1 {
        if let Some(s) = attr_as_text(&attr) {
            return Some(vec![s]);
        }
    }
    None
}

fn read_dimension_list_names(ds: &hdf5::Dataset, nd: usize) -> Option<Vec<String>> {
    let attr = ds.attr("DIMENSION_LIST").ok()?;

    // Common case: VLEN of object references per dimension.
    if let Ok(arr) = attr.read_1d::<VarLenArray<ObjectReference1>>() {
        let mut out = Vec::with_capacity(nd);
        for i in 0..nd {
            let name = arr.get(i).and_then(|refs| {
                refs.iter().find_map(|r| dereference_scale_name(ds, r))
            });
            out.push(name.unwrap_or_default());
        }
        if out.iter().any(|s| !s.is_empty()) {
            return Some(out);
        }
    }

    // Flat object-reference array (one scale per dim).
    if let Ok(arr) = attr.read_1d::<ObjectReference1>() {
        let mut out = Vec::with_capacity(nd);
        for i in 0..nd {
            let name = arr.get(i).and_then(|r| dereference_scale_name(ds, r));
            out.push(name.unwrap_or_default());
        }
        if out.iter().any(|s| !s.is_empty()) {
            return Some(out);
        }
    }

    None
}

fn dereference_scale_name(ds: &hdf5::Dataset, reference: &ObjectReference1) -> Option<String> {
    match ds.dereference(reference).ok()? {
        ReferencedObject::Dataset(scale) => {
            let full = scale.name();
            let short = full.rsplit('/').next().unwrap_or(full.as_str());
            if short.is_empty() {
                None
            } else {
                Some(short.to_string())
            }
        }
        _ => None,
    }
}

fn map_hdf5_dtype(dt: Option<hdf5::Datatype>) -> DType {
    let Some(dt) = dt else {
        return DType::Unknown;
    };
    if dt.is::<f64>() {
        DType::F64
    } else if dt.is::<f32>() {
        DType::F32
    } else if dt.is::<i32>() {
        DType::I32
    } else if dt.is::<i64>() {
        DType::I64
    } else if dt.is::<i16>() {
        DType::I16
    } else if dt.is::<u8>() {
        DType::U8
    } else {
        DType::Unknown
    }
}

fn attr_as_text(attr: &hdf5::Attribute) -> Option<String> {
    if let Ok(v) = attr.read_scalar::<VarLenUnicode>() {
        return Some(v.to_string());
    }
    if let Ok(v) = attr.read_scalar::<VarLenAscii>() {
        return Some(v.to_string());
    }
    if let Ok(AttributeValue::Text(s)) = read_attr(attr) {
        return Some(s);
    }
    None
}

fn read_attr(attr: &hdf5::Attribute) -> FormatResult<AttributeValue> {
    if let Ok(v) = attr.read_scalar::<f64>() {
        return Ok(AttributeValue::Float(v));
    }
    if let Ok(v) = attr.read_scalar::<f32>() {
        return Ok(AttributeValue::Float(v as f64));
    }
    if let Ok(v) = attr.read_scalar::<i64>() {
        return Ok(AttributeValue::Int(v));
    }
    if let Ok(v) = attr.read_scalar::<i32>() {
        return Ok(AttributeValue::Int(v as i64));
    }
    if let Ok(v) = attr.read_scalar::<VarLenUnicode>() {
        return Ok(AttributeValue::Text(v.to_string()));
    }
    if let Ok(v) = attr.read_scalar::<VarLenAscii>() {
        return Ok(AttributeValue::Text(v.to_string()));
    }
    Ok(AttributeValue::Text("<attr>".into()))
}
