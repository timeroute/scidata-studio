//! HDF5 reader adapter via `hdf5-metno`.

use std::path::{Path, PathBuf};

use data_core::{
    AttributeValue, CoordinateAxis, DataArray, Dataset, DatasetFormat, DatasetId, DimSel,
    Dimension, DimensionSelection, DType, GroupNode, VariableMetadata,
};
use data_processing::{array_from_packed_slice, slice_buffer};
use format_api::{FormatError, FormatReader, FormatResult};
use hdf5_metno as hdf5;
use hdf5_metno::{Hyperslab, Selection, SliceOrIndex};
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
        walk_group(&file, &mut root)?;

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
            let coords = coords_for_selection(variable, selection);
            return array_from_packed_slice(dataset.id, variable, out_shape, &values, coords)
                .map_err(|e| FormatError::Message(e.to_string()));
        }

        let arr: ArrayD<f64> = ds
            .read_dyn::<f64>()
            .map_err(|e| FormatError::Message(e.to_string()))?;
        let shape: Vec<usize> = arr.shape().to_vec();
        let values = arr.into_iter().collect::<Vec<_>>();
        let coords: Vec<CoordinateAxis> = variable
            .dimensions
            .iter()
            .zip(shape.iter())
            .map(|(name, &len)| CoordinateAxis {
                name: name.clone(),
                values: (0..len).map(|i| i as f64).collect(),
                units: None,
            })
            .collect();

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
    variable: &VariableMetadata,
    selection: &DimensionSelection,
) -> Vec<CoordinateAxis> {
    let mut coords = Vec::new();
    for ((name, sel), &len) in selection.dims.iter().zip(variable.shape.iter()) {
        if sel.reduces() {
            continue;
        }
        let idxs = sel.indices(len).unwrap_or_default();
        coords.push(CoordinateAxis {
            name: name.clone(),
            values: idxs.iter().map(|&i| i as f64).collect(),
            units: None,
        });
    }
    coords
}

fn walk_group(group: &hdf5::Group, node: &mut GroupNode) -> FormatResult<()> {
    for name in group
        .member_names()
        .map_err(|e| FormatError::Message(e.to_string()))?
    {
        if let Ok(child) = group.group(&name) {
            let mut child_node = GroupNode {
                name: name.clone(),
                attributes: IndexMap::new(),
                dimensions: Vec::new(),
                variables: Vec::new(),
                groups: Vec::new(),
            };
            walk_group(&child, &mut child_node)?;
            node.groups.push(child_node);
            continue;
        }

        if let Ok(ds) = group.dataset(&name) {
            let shape = ds.shape();
            let dims: Vec<String> = shape
                .iter()
                .enumerate()
                .map(|(i, _)| format!("dim{i}"))
                .collect();
            for (i, &len) in shape.iter().enumerate() {
                let dim_name = format!("dim{i}");
                if !node.dimensions.iter().any(|d| d.name == dim_name) {
                    node.dimensions.push(Dimension::new(dim_name, len));
                }
            }
            let dtype = map_hdf5_dtype(ds.dtype().ok());
            let mut meta = VariableMetadata::new(name, dtype, dims, shape);
            if let Ok(attr_names) = ds.attr_names() {
                for an in attr_names {
                    if let Ok(attr) = ds.attr(&an) {
                        if let Ok(v) = read_attr(&attr) {
                            match an.as_str() {
                                "long_name" => {
                                    if let AttributeValue::Text(s) = &v {
                                        meta.long_name = Some(s.clone());
                                    }
                                }
                                "units" => {
                                    if let AttributeValue::Text(s) = &v {
                                        meta.units = Some(s.clone());
                                    }
                                }
                                "_FillValue" | "missing_value" => {
                                    if let AttributeValue::Float(f) = v {
                                        meta.fill_value = Some(f);
                                    }
                                }
                                "scale_factor" => {
                                    if let AttributeValue::Float(f) = v {
                                        meta.scale_factor = Some(f);
                                    }
                                }
                                "add_offset" => {
                                    if let AttributeValue::Float(f) = v {
                                        meta.add_offset = Some(f);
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
    if let Ok(v) = attr.read_scalar::<hdf5::types::VarLenUnicode>() {
        return Ok(AttributeValue::Text(v.to_string()));
    }
    Ok(AttributeValue::Text("<attr>".into()))
}
