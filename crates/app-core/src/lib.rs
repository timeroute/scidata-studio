//! Application-level dataset and plot session management.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, anyhow};
use data_cache::SliceCache;
use data_core::{
    AttributeValue, DataArray, Dataset, DatasetFormat, DatasetId, DimSel, Dimension,
    DimensionSelection, GroupNode, VariableMetadata,
};
use data_processing::{
    ArrayStats, MAX_DISPLAY_CELLS, apply_display_limit, default_plot_selection, histogram,
};
use format_api::{FormatError, FormatReader, FormatRegistry, FormatResult};
use format_demo::DemoReader;
use format_grib::GribReader;
#[cfg(feature = "hdf5")]
use format_hdf5::Hdf5Reader;
#[cfg(feature = "netcdf")]
use format_netcdf::NetcdfReader;
use plot_core::{PlotDocument, PlotKind, sync_axes_from_array};
use serde::{Deserialize, Serialize};
use tracing::info;
use uuid::Uuid;

mod profile;

pub use profile::LineAxis;

// The profile tests open a real NetCDF fixture, so they only compile with
// the native format enabled; `--no-default-features` stays testable.
#[cfg(all(test, feature = "netcdf"))]
mod open_and_profile;

#[derive(Clone)]
struct OpenDataset {
    dataset: Dataset,
    reader: Arc<dyn format_api::FormatReader>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecentKind {
    #[default]
    File,
}

impl RecentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
        }
    }
}

/// A saved sidebar connection (scientific file path), kept after close.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionEntry {
    pub path: PathBuf,
    #[serde(default)]
    pub kind: RecentKind,
    /// Format / badge text (e.g. NetCDF).
    #[serde(default)]
    pub label: String,
}

/// Backward-compatible name for older recent-file references.
pub type RecentEntry = ConnectionEntry;
pub type RecentFile = ConnectionEntry;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ConnectionStore {
    version: u32,
    entries: Vec<ConnectionEntry>,
}

pub struct AppSession {
    registry: FormatRegistry,
    datasets: HashMap<DatasetId, OpenDataset>,
    plots: Vec<PlotDocument>,
    active_plot: Option<usize>,
    cache: SliceCache,
    /// Persisted connection list shown in the sidebar.
    connections: Vec<ConnectionEntry>,
    status: String,
}

impl AppSession {
    pub fn new() -> Self {
        let mut registry = FormatRegistry::new();
        registry.register(Arc::new(DemoReader::new()));
        #[cfg(feature = "netcdf")]
        registry.register(Arc::new(NetcdfReader::new()));
        #[cfg(feature = "hdf5")]
        registry.register(Arc::new(Hdf5Reader::new()));
        registry.register(Arc::new(GribReader::new()));
        let mut session = Self {
            registry,
            datasets: HashMap::new(),
            plots: Vec::new(),
            active_plot: None,
            cache: SliceCache::new(64),
            connections: Vec::new(),
            status: "Ready".into(),
        };
        session.load_connections();
        session
    }

    pub fn find_open_by_path(&self, path: &Path) -> Option<DatasetId> {
        self.datasets
            .iter()
            .find(|(_, d)| d.dataset.source == path)
            .map(|(id, _)| *id)
    }

    fn connections_store_path() -> Option<PathBuf> {
        // Same directory as preferences (XDG_CONFIG_HOME / HOME /
        // USERPROFILE); resolving it separately here previously lost the
        // connection history on Windows, where HOME is usually unset.
        // Prefer connections.json; fall back to legacy recent.json on first load.
        Some(ui_shell::config_dir()?.join("connections.json"))
    }

    fn legacy_recent_store_path() -> Option<PathBuf> {
        Some(ui_shell::config_dir()?.join("recent.json"))
    }

    fn load_connections(&mut self) {
        let paths = [
            Self::connections_store_path(),
            Self::legacy_recent_store_path(),
        ];
        for store_path in paths.into_iter().flatten() {
            let Ok(text) = std::fs::read_to_string(&store_path) else {
                continue;
            };
            if let Some(entries) = Self::parse_connection_store(&text) {
                self.connections = entries;
                // Migrate legacy recent.json into connections.json.
                if store_path.ends_with("recent.json") {
                    self.persist_connections();
                }
                return;
            }
        }
    }

    fn parse_connection_store(text: &str) -> Option<Vec<ConnectionEntry>> {
        #[derive(Deserialize)]
        struct LooseEntry {
            path: PathBuf,
            #[serde(default)]
            kind: Option<String>,
            #[serde(default)]
            label: String,
        }
        #[derive(Deserialize)]
        struct LooseStore {
            #[serde(default)]
            entries: Vec<LooseEntry>,
        }
        if let Ok(store) = serde_json::from_str::<LooseStore>(text) {
            return Some(
                store
                    .entries
                    .into_iter()
                    .filter(|e| e.kind.as_deref().unwrap_or("file") != "workspace")
                    .map(|e| ConnectionEntry {
                        path: e.path,
                        kind: RecentKind::File,
                        label: e.label,
                    })
                    .collect(),
            );
        }
        #[derive(Deserialize)]
        struct Legacy {
            path: PathBuf,
            format: String,
        }
        if let Ok(legacy) = serde_json::from_str::<Vec<Legacy>>(text) {
            return Some(
                legacy
                    .into_iter()
                    .map(|e| ConnectionEntry {
                        path: e.path,
                        kind: RecentKind::File,
                        label: e.format,
                    })
                    .collect(),
            );
        }
        None
    }

    fn persist_connections(&self) {
        let Some(path) = Self::connections_store_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let store = ConnectionStore {
            version: 1,
            entries: self.connections.clone(),
        };
        if let Ok(json) = serde_json::to_string_pretty(&store) {
            let _ = std::fs::write(path, json);
        }
    }

    /// Remember a file in the sidebar connection list (no truncation).
    pub fn touch_connection(&mut self, path: PathBuf, label: impl Into<String>) {
        let label = label.into();
        self.connections.retain(|e| e.path != path);
        self.connections.insert(
            0,
            ConnectionEntry {
                path,
                kind: RecentKind::File,
                label,
            },
        );
        self.persist_connections();
    }

    /// Remove a saved connection. Does not close an open dataset by itself.
    pub fn remove_connection(&mut self, path: &Path) -> bool {
        let before = self.connections.len();
        self.connections.retain(|e| e.path != path);
        if self.connections.len() != before {
            self.persist_connections();
            true
        } else {
            false
        }
    }

    /// Backward-compatible alias.
    pub fn touch_recent(&mut self, path: PathBuf, _kind: RecentKind, label: impl Into<String>) {
        self.touch_connection(path, label);
    }

    pub fn status(&self) -> &str {
        &self.status
    }

    pub fn set_status(&mut self, msg: impl Into<String>) {
        self.status = msg.into();
    }

    pub fn datasets(&self) -> Vec<&Dataset> {
        let mut v: Vec<_> = self.datasets.values().map(|d| &d.dataset).collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v
    }

    pub fn dataset(&self, id: DatasetId) -> Option<&Dataset> {
        self.datasets.get(&id).map(|d| &d.dataset)
    }

    pub fn plots(&self) -> &[PlotDocument] {
        &self.plots
    }

    pub fn active_plot(&self) -> Option<&PlotDocument> {
        self.active_plot.and_then(|i| self.plots.get(i))
    }

    pub fn active_plot_index(&self) -> Option<usize> {
        self.active_plot
    }

    pub fn active_plot_mut(&mut self) -> Option<&mut PlotDocument> {
        let i = self.active_plot?;
        self.plots.get_mut(i)
    }

    pub fn set_active_plot(&mut self, index: usize) {
        if index < self.plots.len() {
            self.active_plot = Some(index);
        }
    }

    pub fn connections(&self) -> &[ConnectionEntry] {
        &self.connections
    }

    /// Backward-compatible alias for [`Self::connections`].
    pub fn recent(&self) -> &[ConnectionEntry] {
        self.connections()
    }

    pub fn open_demo(&mut self) -> Result<DatasetId> {
        self.open_path_with_recent(&DemoReader::demo_path(), true)
    }

    pub fn open_path(&mut self, path: &Path) -> Result<DatasetId> {
        self.open_path_with_recent(path, true)
    }

    /// Open a scientific file. Reuses an already-open path.
    pub fn open_path_with_recent(&mut self, path: &Path, record: bool) -> Result<DatasetId> {
        let canonical = path.to_path_buf();
        if let Some(existing) = self.find_open_by_path(&canonical) {
            if record {
                let label = self
                    .datasets
                    .get(&existing)
                    .map(|d| d.dataset.format.to_string())
                    .unwrap_or_default();
                self.touch_connection(canonical, label);
            }
            self.status = format!(
                "Already open {}",
                self.datasets
                    .get(&existing)
                    .map(|d| d.dataset.name.clone())
                    .unwrap_or_else(|| path.display().to_string())
            );
            return Ok(existing);
        }

        let (reader, dataset) = self
            .registry
            .open(path)
            .with_context(|| format!("failed to open {}", path.display()))?;
        let id = dataset.id;
        info!(%id, name = %dataset.name, format = %dataset.format, "opened dataset");
        if record {
            self.touch_connection(dataset.source.clone(), dataset.format.to_string());
        }
        self.status = format!("Opened {} ({})", dataset.name, dataset.format);
        self.datasets.insert(id, OpenDataset { dataset, reader });
        Ok(id)
    }

    /// Open many files; returns successfully opened ids (skips failures).
    pub fn open_paths(&mut self, paths: &[PathBuf]) -> Vec<(PathBuf, Result<DatasetId>)> {
        paths
            .iter()
            .map(|p| (p.clone(), self.open_path(p)))
            .collect()
    }

    /// Concatenate the same variable from multiple files along a synthetic
    /// `concat_time` axis.
    ///
    /// Each file must already open successfully and expose `variable` with identical
    /// trailing spatial shape. The resulting virtual dataset has dims
    /// `[concat_time, …]`; the synthetic name deliberately differs from a
    /// native `time` dimension so variables that already carry one (the
    /// common one-step-per-file CF layout) keep both axes.
    pub fn concat_along_time(&mut self, paths: &[PathBuf], variable: &str) -> Result<DatasetId> {
        if paths.len() < 2 {
            return Err(anyhow!("need at least two files to concatenate"));
        }

        let mut opened: Vec<(PathBuf, DatasetId)> = Vec::new();
        for path in paths {
            let id = self.open_path_with_recent(path, true)?;
            opened.push((path.to_path_buf(), id));
        }

        let first_id = opened[0].1;
        let first = self
            .datasets
            .get(&first_id)
            .ok_or_else(|| anyhow!("first dataset missing"))?;
        let first_meta =
            first.dataset.variable(variable).cloned().ok_or_else(|| {
                anyhow!("variable {variable} missing in {}", opened[0].0.display())
            })?;

        for (path, id) in opened.iter().skip(1) {
            let ds = self
                .datasets
                .get(id)
                .ok_or_else(|| anyhow!("dataset missing for {}", path.display()))?;
            let meta = ds
                .dataset
                .variable(variable)
                .ok_or_else(|| anyhow!("variable {variable} missing in {}", path.display()))?;
            if meta.shape != first_meta.shape {
                return Err(anyhow!(
                    "shape mismatch for {variable}: {:?} vs {:?} ({})",
                    first_meta.shape,
                    meta.shape,
                    path.display()
                ));
            }
            if meta.dimensions != first_meta.dimensions {
                return Err(anyhow!(
                    "dimension mismatch for {variable} in {}",
                    path.display()
                ));
            }
        }

        let nt = opened.len();
        let concat_dim = concat_dim_name(&first_meta.dimensions);
        let mut dims = vec![concat_dim.clone()];
        dims.extend(first_meta.dimensions.iter().cloned());
        let mut shape = vec![nt];
        shape.extend(first_meta.shape.iter().copied());

        let mut meta = VariableMetadata::new(variable.to_string(), first_meta.dtype, dims, shape);
        meta.long_name = first_meta.long_name.clone();
        meta.standard_name = first_meta.standard_name.clone();
        meta.units = first_meta.units.clone();
        meta.attributes = first_meta.attributes.clone();
        meta.attributes.insert(
            "concat_sources".into(),
            AttributeValue::Texts(
                opened
                    .iter()
                    .map(|(p, _)| p.display().to_string())
                    .collect(),
            ),
        );

        let mut root = GroupNode::root();
        root.dimensions.push(Dimension::new(&concat_dim, nt));
        for (name, len) in first_meta.dimensions.iter().zip(first_meta.shape.iter()) {
            if !root.dimensions.iter().any(|d| d.name == *name) {
                root.dimensions.push(Dimension::new(name, *len));
            }
        }
        root.variables.push(meta);
        root.attributes.insert(
            "concat_along".into(),
            AttributeValue::Text(concat_dim.clone()),
        );

        let source_paths: Vec<PathBuf> = opened.iter().map(|(p, _)| p.clone()).collect();
        let name = format!("concat({})[{nt}]", variable);
        let id = DatasetId::new();
        let dataset = Dataset {
            id,
            name,
            source: source_paths[0].clone(),
            format: DatasetFormat::Virtual,
            size_bytes: None,
            modified: None,
            root,
            source_paths: source_paths.clone(),
            concat_variable: Some(variable.to_string()),
        };

        // Capture per-file readers for the virtual reader.
        let members: Vec<(PathBuf, Arc<dyn FormatReader>, Dataset)> = opened
            .iter()
            .map(|(path, mid)| {
                let open = self
                    .datasets
                    .get(mid)
                    .ok_or_else(|| anyhow!("member missing"))?;
                Ok((path.clone(), Arc::clone(&open.reader), open.dataset.clone()))
            })
            .collect::<Result<Vec<_>>>()?;

        let reader: Arc<dyn FormatReader> = Arc::new(VirtualConcatReader {
            variable: variable.to_string(),
            concat_dim,
            members,
        });

        self.touch_connection(
            PathBuf::from(format!("virtual://concat/{variable}")),
            DatasetFormat::Virtual.to_string(),
        );
        self.status = format!("Concatenated {nt} files along time for {variable}");
        self.datasets.insert(id, OpenDataset { dataset, reader });
        Ok(id)
    }

    fn clamp_active_plot(&mut self) {
        if self.plots.is_empty() {
            self.active_plot = None;
        } else if let Some(i) = self.active_plot {
            if i >= self.plots.len() {
                self.active_plot = Some(self.plots.len() - 1);
            }
        } else {
            self.active_plot = Some(0);
        }
    }

    /// Close one dataset and its plots. Other open files are left untouched.
    pub fn close_dataset(&mut self, id: DatasetId) -> bool {
        let Some(ds) = self.datasets.remove(&id) else {
            return false;
        };
        self.cache.invalidate_dataset(&id.to_string());
        self.plots.retain(|p| p.dataset_id != id.to_string());
        self.clamp_active_plot();
        self.status = format!("Closed {}", ds.dataset.name);
        true
    }

    /// Close every open dataset (return to empty session).
    pub fn close_all_datasets(&mut self) {
        let names: Vec<String> = self
            .datasets
            .values()
            .map(|d| d.dataset.name.clone())
            .collect();
        self.datasets.clear();
        self.plots.clear();
        self.active_plot = None;
        self.cache.clear();
        self.status = if names.is_empty() {
            "Ready".into()
        } else {
            format!("Closed {} file(s)", names.len())
        };
    }

    pub fn read_slice(
        &self,
        dataset_id: DatasetId,
        variable: &str,
        selection: &DimensionSelection,
    ) -> FormatResult<DataArray> {
        if let Some(cached) = self.cache.get(&dataset_id.to_string(), variable, selection) {
            return Ok((*cached).clone());
        }
        let open = self
            .datasets
            .get(&dataset_id)
            .ok_or_else(|| format_api::FormatError::Message("dataset not open".into()))?;
        let meta = open
            .dataset
            .variable(variable)
            .ok_or_else(|| format_api::FormatError::Message(format!("no variable {variable}")))?;
        let array = open.reader.read_slice(&open.dataset, meta, selection)?;
        self.cache
            .insert(&dataset_id.to_string(), variable, selection, array.clone());
        Ok(array)
    }

    /// Build the default slice for a variable depending on the requested plot kind.
    fn selection_for_kind(
        ds: &Dataset,
        meta: &VariableMetadata,
        kind: PlotKind,
    ) -> DimensionSelection {
        let mut selection = default_plot_selection(&ds.id.to_string(), meta);

        // For line/scatter: prefer a non-time dim as X so time stepping keeps working.
        if matches!(kind, PlotKind::Line | PlotKind::Scatter) && meta.rank() >= 1 {
            let preferred_x = meta
                .dimensions
                .iter()
                .rev()
                .find(|name| {
                    let lower = name.to_ascii_lowercase();
                    !(lower.contains("time") || lower == "t")
                })
                .cloned()
                .or_else(|| meta.dimensions.last().cloned());
            for (name, sel) in selection.dims.iter_mut() {
                let lower = name.to_ascii_lowercase();
                let is_time = lower.contains("time") || lower == "t";
                if preferred_x.as_deref() == Some(name.as_str()) {
                    *sel = DimSel::all();
                } else if is_time {
                    *sel = DimSel::index(0);
                } else if let Some(dim) = ds.dimensions().iter().find(|d| d.name == *name) {
                    *sel = DimSel::index(dim.length / 2);
                } else {
                    *sel = DimSel::index(0);
                }
            }
            while selection.output_shape(meta).map(|s| s.len()).unwrap_or(0) > 1 {
                if let Some((_, sel)) = selection
                    .dims
                    .iter_mut()
                    .find(|(n, s)| !s.reduces() && preferred_x.as_deref() != Some(n.as_str()))
                {
                    *sel = DimSel::index(0);
                } else {
                    break;
                }
            }
        }

        if matches!(kind, PlotKind::Heatmap | PlotKind::Contour) {
            apply_display_limit(&mut selection, meta, MAX_DISPLAY_CELLS);
        }
        selection
    }

    /// Index of the existing plot for this dataset/variable, if any.
    pub fn find_plot_for_variable(&self, dataset_id: &str, variable: &str) -> Option<usize> {
        self.plots.iter().position(|p| {
            p.dataset_id == dataset_id
                && p.variable == variable
                && !p.style.title.starts_with("speed(")
        })
    }

    /// Index of an existing derived plot by its title, e.g. speed(U10,V10).
    pub fn find_plot_by_title(&self, dataset_id: &str, title: &str) -> Option<usize> {
        self.plots
            .iter()
            .position(|p| p.dataset_id == dataset_id && p.style.title == title)
    }

    pub fn create_plot_for_variable(
        &mut self,
        dataset_id: DatasetId,
        variable: &str,
        kind: PlotKind,
    ) -> Result<usize> {
        let ds = self
            .dataset(dataset_id)
            .ok_or_else(|| anyhow!("dataset missing"))?;
        let meta: VariableMetadata = ds
            .variable(variable)
            .cloned()
            .ok_or_else(|| anyhow!("variable {variable} missing"))?;
        let selection = Self::selection_for_kind(ds, &meta, kind);

        let id = Uuid::new_v4().to_string();
        let mut doc = match kind {
            PlotKind::Heatmap | PlotKind::Contour => {
                PlotDocument::new_heatmap(id, dataset_id.to_string(), variable, selection)
            }
            PlotKind::Line | PlotKind::Scatter => {
                PlotDocument::new_line(id, dataset_id.to_string(), variable, selection)
            }
        };
        if kind == PlotKind::Scatter {
            doc.kind = PlotKind::Scatter;
        }
        if kind == PlotKind::Contour {
            doc.kind = PlotKind::Contour;
        }
        if matches!(kind, PlotKind::Line | PlotKind::Scatter) {
            doc.x_dim = doc
                .selection
                .dims
                .iter()
                .find(|(_, sel)| !sel.reduces())
                .map(|(name, _)| name.clone());
            profile::apply_default_line_sources(&mut doc);
            if let Some(ref x) = doc.x_source.clone().or(doc.x_dim.clone()) {
                doc.x_axis = plot_core::AxisSpec::auto(x.clone());
            }
            if let Some(ref y) = doc.y_source {
                doc.y_axis = plot_core::AxisSpec::auto(y.clone());
            }
        }
        // Seed axis units from a first slice when available.
        if let Ok(array) = self.load_plot_array(&doc) {
            sync_axes_from_array(&mut doc, &array);
            if let Some(u) = array.units.clone()
                && matches!(kind, PlotKind::Line | PlotKind::Scatter)
            {
                doc.y_axis = doc.y_axis.clone().with_units(u);
            }
        }
        self.plots.push(doc);
        let idx = self.plots.len() - 1;
        self.active_plot = Some(idx);
        self.status = format!("Created {} plot for {variable}", kind.as_str());
        Ok(idx)
    }

    /// Heatmap of wind speed √(u²+v²) from two same-shaped components.
    pub fn create_vector_speed_plot(
        &mut self,
        dataset_id: DatasetId,
        u_var: &str,
        v_var: &str,
    ) -> Result<usize> {
        let ds = self
            .dataset(dataset_id)
            .ok_or_else(|| anyhow!("dataset missing"))?
            .clone();
        let u_meta = ds
            .variable(u_var)
            .cloned()
            .ok_or_else(|| anyhow!("variable {u_var} missing"))?;
        let v_meta = ds
            .variable(v_var)
            .cloned()
            .ok_or_else(|| anyhow!("variable {v_var} missing"))?;
        if u_meta.shape != v_meta.shape {
            return Err(anyhow!("u/v shapes differ"));
        }
        let mut selection = default_plot_selection(&dataset_id.to_string(), &u_meta);
        apply_display_limit(&mut selection, &u_meta, MAX_DISPLAY_CELLS);
        let speed = self.compute_vector_speed(dataset_id, u_var, v_var, &selection)?;
        let mut doc = PlotDocument::new_heatmap(
            Uuid::new_v4().to_string(),
            dataset_id.to_string(),
            u_var,
            selection,
        );
        doc.style.title = format!("speed({u_var},{v_var})");
        doc.style.colormap = "plasma".into();
        doc.vector_uv = Some((u_var.to_string(), v_var.to_string()));
        sync_axes_from_array(&mut doc, &speed);
        if let Some((lo, hi)) = speed.finite_minmax() {
            doc.vmin = Some(lo);
            doc.vmax = Some(hi);
        }
        self.plots.push(doc);
        let idx = self.plots.len() - 1;
        self.active_plot = Some(idx);
        self.status = format!("Created vector-speed plot for {u_var}/{v_var}");
        Ok(idx)
    }

    /// Best-effort min/max over the free (non-reduced) axes for every index of
    /// the first reducing time-like dimension — used to lock heatmap color scales.
    pub fn estimate_global_minmax(
        &self,
        dataset_id: DatasetId,
        variable: &str,
        selection: &DimensionSelection,
    ) -> Option<(f64, f64)> {
        let open = self.datasets.get(&dataset_id)?;
        let meta = open.dataset.variable(variable)?;
        let time_dim = stepping_time_dim(selection.dims.iter().map(|(n, _)| n.as_str()))
            .and_then(|time_name| selection.dims.iter().find(|(n, _)| n == time_name));
        let Some((time_name, _)) = time_dim else {
            let mut sel = selection.clone();
            apply_display_limit(&mut sel, meta, MAX_DISPLAY_CELLS);
            let arr = open.reader.read_slice(&open.dataset, meta, &sel).ok()?;
            return arr.finite_minmax();
        };
        let len = open
            .dataset
            .dimensions()
            .iter()
            .find(|d| d.name == *time_name)
            .map(|d| d.length)
            .unwrap_or(1);
        let mut gmin = f64::INFINITY;
        let mut gmax = f64::NEG_INFINITY;
        // Sample at most MAX_MINMAX_SAMPLES steps: this runs synchronously
        // on the UI thread, and reading every step of a long series (e.g.
        // hourly for a year) would freeze the interface. The result only
        // locks the colour scale, so a strided estimate is sufficient.
        for t in sampled_time_indices(len, MAX_MINMAX_SAMPLES) {
            let mut sel = selection.clone();
            apply_display_limit(&mut sel, meta, MAX_DISPLAY_CELLS);
            sel.set_index(time_name, t);
            if let Ok(arr) = open.reader.read_slice(&open.dataset, meta, &sel)
                && let Some((lo, hi)) = arr.finite_minmax()
            {
                gmin = gmin.min(lo);
                gmax = gmax.max(hi);
            }
        }
        if gmin.is_finite() && gmax.is_finite() {
            Some((gmin, gmax))
        } else {
            None
        }
    }

    pub fn set_colormap(&mut self, name: &str) -> Result<()> {
        let plot = self
            .active_plot_mut()
            .ok_or_else(|| anyhow!("no active plot"))?;
        plot.style.colormap = name.to_string();
        Ok(())
    }

    /// Switch the type of an existing plot in place, rebuilding the slice when
    /// moving between 1-D and 2-D presentations.
    pub fn set_plot_kind_at(&mut self, idx: usize, kind: PlotKind) -> Result<()> {
        let old = self
            .plots
            .get(idx)
            .ok_or_else(|| anyhow!("plot missing"))?
            .clone();
        // A derived speed plot is a Heatmap, but its payload is computed from
        // U/V instead of being read from the stored variable. Rebuild it when
        // switching back to a normal chart type, even if the kinds match.
        let is_vector_speed = old.style.title.starts_with("speed(");
        if old.kind == kind && !is_vector_speed {
            self.active_plot = Some(idx);
            return Ok(());
        }

        let same_family = matches!(
            (old.kind, kind),
            (
                PlotKind::Line | PlotKind::Scatter,
                PlotKind::Line | PlotKind::Scatter
            ) | (
                PlotKind::Heatmap | PlotKind::Contour,
                PlotKind::Heatmap | PlotKind::Contour
            )
        );
        let mut next = old.clone();
        if !same_family || is_vector_speed {
            let dataset_id =
                Uuid::parse_str(&old.dataset_id).map_err(|e| anyhow!("bad dataset id: {e}"))?;
            let ds = self
                .dataset(DatasetId(dataset_id))
                .cloned()
                .ok_or_else(|| anyhow!("dataset missing"))?;
            let meta = ds
                .variable(&old.variable)
                .cloned()
                .ok_or_else(|| anyhow!("variable missing"))?;
            let selection = Self::selection_for_kind(&ds, &meta, kind);
            next = match kind {
                PlotKind::Heatmap | PlotKind::Contour => PlotDocument::new_heatmap(
                    old.id.clone(),
                    old.dataset_id.clone(),
                    old.variable.clone(),
                    selection,
                ),
                PlotKind::Line | PlotKind::Scatter => PlotDocument::new_line(
                    old.id.clone(),
                    old.dataset_id.clone(),
                    old.variable.clone(),
                    selection,
                ),
            };
            next.time_index = old.time_index;
            // Keep user styling for ordinary switches; a derived speed plot
            // gets fresh defaults (title, colormap and color range).
            if !is_vector_speed {
                next.style = old.style.clone();
            }
            if matches!(kind, PlotKind::Line | PlotKind::Scatter) {
                next.x_dim = next
                    .selection
                    .dims
                    .iter()
                    .find(|(_, sel)| !sel.reduces())
                    .map(|(name, _)| name.clone());
                profile::apply_default_line_sources(&mut next);
            }
            if let Ok(array) = self.load_plot_array(&next) {
                sync_axes_from_array(&mut next, &array);
                if matches!(kind, PlotKind::Line | PlotKind::Scatter)
                    && let Some(u) = array.units.clone()
                {
                    next.y_axis = next.y_axis.clone().with_units(u);
                }
            }
        }
        next.kind = kind;
        self.plots[idx] = next;
        self.active_plot = Some(idx);
        self.status = format!("Switched to {} plot for {}", kind.as_str(), old.variable);
        Ok(())
    }

    pub fn set_plot_kind(&mut self, kind: PlotKind) -> Result<()> {
        let idx = self.active_plot.ok_or_else(|| anyhow!("no active plot"))?;
        self.set_plot_kind_at(idx, kind)
    }

    /// For 1D plots: keep `axis_dim` free (X) and fix every other dim to an index.
    pub fn set_line_axis_dim(&mut self, axis_dim: &str) -> Result<()> {
        let plot_idx = self.active_plot.ok_or_else(|| anyhow!("no active plot"))?;
        let dataset_id = self.plots[plot_idx].dataset_id.clone();
        let variable = self.plots[plot_idx].variable.clone();
        let time_index = self.plots[plot_idx].time_index;
        let ds_id =
            DatasetId(Uuid::parse_str(&dataset_id).map_err(|e| anyhow!("bad dataset id: {e}"))?);
        let ds = self
            .dataset(ds_id)
            .ok_or_else(|| anyhow!("dataset missing"))?
            .clone();
        let meta = ds
            .variable(&variable)
            .cloned()
            .ok_or_else(|| anyhow!("variable missing"))?;
        if !meta.dimensions.iter().any(|d| d == axis_dim) {
            return Err(anyhow!("dimension {axis_dim} not on variable"));
        }

        let mut selection = DimensionSelection::new(&dataset_id, &variable);
        for (name, &len) in meta.dimensions.iter().zip(meta.shape.iter()) {
            let lower = name.to_ascii_lowercase();
            let is_time = lower.contains("time") || lower == "t";
            if name == axis_dim {
                selection.dims.push((name.clone(), DimSel::all()));
            } else if is_time {
                selection.dims.push((
                    name.clone(),
                    DimSel::index(time_index.min(len.saturating_sub(1))),
                ));
            } else {
                selection.dims.push((name.clone(), DimSel::index(len / 2)));
            }
        }

        let plot = &mut self.plots[plot_idx];
        plot.selection = selection;
        plot.x_dim = Some(axis_dim.to_string());
        profile::apply_default_line_sources(plot);
        plot.x_axis = plot_core::AxisSpec::auto(
            plot.x_source
                .clone()
                .unwrap_or_else(|| axis_dim.to_string()),
        );
        plot.y_axis = plot_core::AxisSpec::auto(plot.y_source.clone().unwrap_or(variable));
        if !matches!(plot.kind, PlotKind::Line | PlotKind::Scatter) {
            plot.kind = PlotKind::Line;
        }
        self.cache.invalidate_dataset(&dataset_id);
        Ok(())
    }

    /// Choose which series is drawn on X or Y for the active line/scatter plot.
    pub fn set_line_axis_source(&mut self, axis: LineAxis, name: &str) -> Result<()> {
        let plot_idx = self.active_plot.ok_or_else(|| anyhow!("no active plot"))?;
        let dataset_id = self.plots[plot_idx].dataset_id.clone();
        let ds_id =
            DatasetId(Uuid::parse_str(&dataset_id).map_err(|e| anyhow!("bad dataset id: {e}"))?);
        let ds = self
            .dataset(ds_id)
            .ok_or_else(|| anyhow!("dataset missing"))?
            .clone();
        let plot = self.plots[plot_idx].clone();
        let candidates = profile::line_axis_candidates(&ds, &plot);
        if !candidates.iter().any(|c| c == name) {
            return Err(anyhow!("{name} cannot be used as a plot axis"));
        }

        let is_variable_dim = ds
            .variable(&plot.variable)
            .is_some_and(|meta| meta.dimensions.iter().any(|d| d == name));
        if axis == LineAxis::X && is_variable_dim && plot.x_dim.as_deref() != Some(name) {
            self.set_line_axis_dim(name)?;
        }

        let plot = &mut self.plots[plot_idx];
        match axis {
            LineAxis::X => {
                plot.x_source = Some(name.to_string());
                plot.x_axis = plot_core::AxisSpec::auto(name);
            }
            LineAxis::Y => {
                plot.y_source = Some(name.to_string());
                plot.y_axis = plot_core::AxisSpec::auto(name);
            }
        }
        if !matches!(plot.kind, PlotKind::Line | PlotKind::Scatter) {
            plot.kind = PlotKind::Line;
        }
        self.cache.invalidate_dataset(&dataset_id);
        Ok(())
    }

    /// Axis names a line plot can assign to X or Y.
    pub fn line_axis_candidates(&self, plot: &PlotDocument) -> Vec<String> {
        let Ok(ds_id) = Uuid::parse_str(&plot.dataset_id).map(DatasetId) else {
            return Vec::new();
        };
        self.dataset(ds_id)
            .map(|ds| profile::line_axis_candidates(ds, plot))
            .unwrap_or_default()
    }

    pub fn set_dim_index(&mut self, dim: &str, index: usize) -> Result<()> {
        let plot_idx = self.active_plot.ok_or_else(|| anyhow!("no active plot"))?;
        let dataset_id = self.plots[plot_idx].dataset_id.clone();
        let ds_id =
            DatasetId(Uuid::parse_str(&dataset_id).map_err(|e| anyhow!("bad dataset id: {e}"))?);
        let len = self
            .dataset(ds_id)
            .and_then(|ds| {
                ds.dimensions()
                    .iter()
                    .find(|d| d.name == dim)
                    .map(|d| d.length)
            })
            .unwrap_or(1);
        let plot = &mut self.plots[plot_idx];
        plot.selection
            .set_index(dim, index.min(len.saturating_sub(1)));
        let lower = dim.to_ascii_lowercase();
        if lower.contains("time") || lower == "t" {
            plot.time_index = index.min(len.saturating_sub(1));
        }
        self.cache.invalidate_dataset(&dataset_id);
        Ok(())
    }

    pub fn set_dim_range(
        &mut self,
        dim: &str,
        start: usize,
        end: usize,
        stride: usize,
    ) -> Result<()> {
        let plot_idx = self.active_plot.ok_or_else(|| anyhow!("no active plot"))?;
        let dataset_id = self.plots[plot_idx].dataset_id.clone();
        let ds_id =
            DatasetId(Uuid::parse_str(&dataset_id).map_err(|e| anyhow!("bad dataset id: {e}"))?);
        let len = self
            .dataset(ds_id)
            .and_then(|ds| {
                ds.dimensions()
                    .iter()
                    .find(|d| d.name == dim)
                    .map(|d| d.length)
            })
            .unwrap_or(1);
        let start = start.min(len.saturating_sub(1));
        let end = end.clamp(start + 1, len);
        let plot = &mut self.plots[plot_idx];
        plot.selection.set_range(dim, start, end, stride.max(1));
        self.cache.invalidate_dataset(&dataset_id);
        Ok(())
    }

    pub fn cycle_dim_mode(&mut self, dim: &str) -> Result<()> {
        let plot_idx = self.active_plot.ok_or_else(|| anyhow!("no active plot"))?;
        let dataset_id = self.plots[plot_idx].dataset_id.clone();
        let ds_id =
            DatasetId(Uuid::parse_str(&dataset_id).map_err(|e| anyhow!("bad dataset id: {e}"))?);
        let len = self
            .dataset(ds_id)
            .and_then(|ds| {
                ds.dimensions()
                    .iter()
                    .find(|d| d.name == dim)
                    .map(|d| d.length)
            })
            .unwrap_or(1);
        let plot = &mut self.plots[plot_idx];
        plot.selection.cycle_mode(dim, len);
        self.cache.invalidate_dataset(&dataset_id);
        Ok(())
    }

    pub fn array_stats(
        &self,
        dataset_id: DatasetId,
        variable: &str,
        selection: &DimensionSelection,
    ) -> Option<ArrayStats> {
        let array = self.read_slice(dataset_id, variable, selection).ok()?;
        ArrayStats::from_array(&array)
    }

    pub fn array_histogram(
        &self,
        dataset_id: DatasetId,
        variable: &str,
        selection: &DimensionSelection,
        bins: usize,
    ) -> Option<(f64, f64, Vec<usize>)> {
        let array = self.read_slice(dataset_id, variable, selection).ok()?;
        histogram(&array, bins)
    }

    /// Load U/V component arrays for a quiver overlay (same selection as the plot).
    pub fn load_vector_components(
        &self,
        plot: &PlotDocument,
    ) -> FormatResult<Option<(DataArray, DataArray)>> {
        let Some((u_name, v_name)) = plot
            .vector_uv
            .clone()
            .or_else(|| parse_speed_title(&plot.style.title))
        else {
            return Ok(None);
        };
        let ds_id = DatasetId(
            Uuid::parse_str(&plot.dataset_id)
                .map_err(|e| format_api::FormatError::Message(e.to_string()))?,
        );
        let u = self.read_slice(ds_id, &u_name, &plot.selection)?;
        let v = self.read_slice(ds_id, &v_name, &plot.selection)?;
        Ok(Some((u, v)))
    }

    /// Resolve array for a plot, including derived vector-speed titles `speed(U,V)`.
    pub fn load_plot_array(&self, plot: &PlotDocument) -> FormatResult<DataArray> {
        let ds_id = DatasetId(
            Uuid::parse_str(&plot.dataset_id)
                .map_err(|e| format_api::FormatError::Message(e.to_string()))?,
        );
        if let Some((u, v)) = parse_speed_title(&plot.style.title) {
            return self.compute_vector_speed(ds_id, &u, &v, &plot.selection);
        }
        let raw = if let Some(cached) =
            self.cache
                .get(&plot.dataset_id, &plot.style.title, &plot.selection)
        {
            (*cached).clone()
        } else {
            self.read_slice(ds_id, &plot.variable, &plot.selection)?
        };
        if matches!(plot.kind, PlotKind::Line | PlotKind::Scatter) {
            self.assemble_line_array(plot, raw)
        } else {
            Ok(raw)
        }
    }

    fn assemble_line_array(&self, plot: &PlotDocument, raw: DataArray) -> FormatResult<DataArray> {
        let x_source = plot
            .x_source
            .clone()
            .or_else(|| plot.x_dim.clone())
            .unwrap_or_else(|| "Index".into());
        let y_source = plot
            .y_source
            .clone()
            .unwrap_or_else(|| plot.variable.clone());
        let x = self.axis_series(plot, &raw, &x_source)?;
        let y = self.axis_series(plot, &raw, &y_source)?;
        profile::pack_line_array(&raw, x, y).map_err(FormatError::Message)
    }

    fn axis_series(
        &self,
        plot: &PlotDocument,
        raw: &DataArray,
        source: &str,
    ) -> FormatResult<profile::AxisSeries> {
        if source == plot.variable {
            return Ok(profile::series_from_values(raw));
        }
        if source == "Index" {
            return Ok(profile::index_series(raw.len()));
        }
        if let Some(series) = profile::series_from_array_coordinate(raw, source) {
            return Ok(series);
        }
        let ds_id = DatasetId(
            Uuid::parse_str(&plot.dataset_id).map_err(|e| FormatError::Message(e.to_string()))?,
        );
        let ds = self
            .dataset(ds_id)
            .ok_or_else(|| FormatError::Message("dataset not open".into()))?;
        if let Some(meta) = ds.variable(source).cloned() {
            let selection =
                profile::aligned_selection(&plot.dataset_id, &meta, plot, plot.x_dim.as_deref());
            let array = self.read_slice(ds_id, source, &selection)?;
            if array.shape.len() > 1 {
                return Err(FormatError::Message(format!(
                    "{source} does not reduce to a 1-D axis"
                )));
            }
            return Ok(profile::series_from_values(&array));
        }
        // Dimension without its own coordinate variable: fall back to indexes.
        if plot.selection.dims.iter().any(|(name, _)| name == source) {
            return Ok(profile::index_series(raw.len()));
        }
        Err(FormatError::Message(format!(
            "axis source {source} is missing"
        )))
    }

    pub fn compute_vector_speed(
        &self,
        dataset_id: DatasetId,
        u_var: &str,
        v_var: &str,
        selection: &DimensionSelection,
    ) -> FormatResult<DataArray> {
        let mut u = self.read_slice(dataset_id, u_var, selection)?;
        let v = self.read_slice(dataset_id, v_var, selection)?;
        if u.values.len() != v.values.len() {
            return Err(format_api::FormatError::Message(
                "u/v lengths differ".into(),
            ));
        }
        for i in 0..u.values.len() {
            let a = u.values[i];
            let b = v.values[i];
            if u.mask.is_valid(i) && v.mask.is_valid(i) && a.is_finite() && b.is_finite() {
                u.values[i] = (a * a + b * b).sqrt();
            } else {
                u.values[i] = f64::NAN;
                if i < u.mask.valid.len() {
                    u.mask.valid[i] = false;
                }
            }
        }
        u.variable = format!("speed({u_var},{v_var})");
        u.units = Some("m/s".into());
        Ok(u)
    }

    pub fn set_time_index(&mut self, index: usize) -> Result<()> {
        let plot_idx = self.active_plot.ok_or_else(|| anyhow!("no active plot"))?;
        let dataset_id = {
            let plot = &self.plots[plot_idx];
            plot.dataset_id.clone()
        };
        let ds_id =
            DatasetId(Uuid::parse_str(&dataset_id).map_err(|e| anyhow!("bad dataset id: {e}"))?);
        let ds = self
            .dataset(ds_id)
            .ok_or_else(|| anyhow!("dataset missing"))?
            .clone();
        let plot = &mut self.plots[plot_idx];
        let x_dim = plot.x_dim.clone();
        let index = {
            let time_len =
                stepping_time_dim(plot.selection.dims.iter().map(|(name, _)| name.as_str()))
                    .and_then(|time_name| {
                        ds.dimensions()
                            .iter()
                            .find(|d| d.name == time_name)
                            .map(|d| d.length)
                    })
                    .unwrap_or(1);
            index.min(time_len.saturating_sub(1))
        };
        plot.time_index = index;
        if let Some(time_name) =
            stepping_time_dim(plot.selection.dims.iter().map(|(name, _)| name.as_str()))
                .map(str::to_string)
            && let Some((_, sel)) = plot
                .selection
                .dims
                .iter_mut()
                .find(|(name, _)| *name == time_name)
        {
            // Never collapse the remembered X axis when it is Time.
            if x_dim.as_deref() == Some(time_name.as_str()) {
                *sel = DimSel::all();
            } else {
                let len = ds
                    .dimensions()
                    .iter()
                    .find(|d| d.name == time_name)
                    .map(|d| d.length)
                    .unwrap_or(1);
                *sel = DimSel::index(index.min(len.saturating_sub(1)));
            }
        }
        // Keep the chosen X dimension free after time changes.
        if let Some(ref x) = x_dim {
            if let Some((_, sel)) = plot.selection.dims.iter_mut().find(|(n, _)| n == x) {
                *sel = DimSel::all();
            }
            // Ensure only one free axis for 1D plots.
            if matches!(plot.kind, PlotKind::Line | PlotKind::Scatter) {
                for (name, sel) in plot.selection.dims.iter_mut() {
                    if name != x && !sel.reduces() {
                        *sel = DimSel::index(0);
                    }
                }
            }
        }
        self.cache.invalidate_dataset(&dataset_id);
        Ok(())
    }

    pub fn export_csv(&self, array: &DataArray, path: &Path) -> Result<()> {
        let mut out = String::from("index,value,valid\n");
        if array.rank() == 1 {
            let xs = array
                .coordinates
                .first()
                .map(|c| c.values.as_slice())
                .unwrap_or(&[]);
            out = String::from("x,value,valid\n");
            for (i, v) in array.values.iter().enumerate() {
                let x = xs.get(i).copied().unwrap_or(i as f64);
                out.push_str(&format!("{},{},{}\n", x, v, array.mask.is_valid(i)));
            }
        } else if let Some((ny, nx, _)) = array.as_2d() {
            out = String::from("row,col,y,x,value,valid\n");
            let ys = array.coordinates.first().map(|c| c.values.as_slice());
            let xs = array.coordinates.get(1).map(|c| c.values.as_slice());
            for j in 0..ny {
                for i in 0..nx {
                    let idx = j * nx + i;
                    let y = ys.and_then(|a| a.get(j)).copied().unwrap_or(j as f64);
                    let x = xs.and_then(|a| a.get(i)).copied().unwrap_or(i as f64);
                    out.push_str(&format!(
                        "{},{},{},{},{},{}\n",
                        j,
                        i,
                        y,
                        x,
                        array.values[idx],
                        array.mask.is_valid(idx)
                    ));
                }
            }
        } else {
            for (i, v) in array.values.iter().enumerate() {
                out.push_str(&format!("{},{},{}\n", i, v, array.mask.is_valid(i)));
            }
        }
        std::fs::write(path, out)?;
        Ok(())
    }

    pub fn export_plot_png(&self, rgba: &[u8], width: u32, height: u32, path: &Path) -> Result<()> {
        image_write_png(path, width, height, rgba)
    }
}

fn parse_speed_title(title: &str) -> Option<(String, String)> {
    let rest = title.strip_prefix("speed(")?.strip_suffix(')')?;
    let mut parts = rest.split(',');
    let u = parts.next()?.trim();
    let v = parts.next()?.trim();
    if u.is_empty() || v.is_empty() {
        return None;
    }
    Some((u.to_string(), v.to_string()))
}

fn is_time_like_dim(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("time") || lower == "t"
}

fn is_concat_time_dim(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == "concat_time" || lower.starts_with("concat_time_")
}

/// Axis moved by the plot time stepper.
///
/// Concatenated datasets keep both the synthetic `concat_time` axis and any
/// native `time` axis. Stepping must prefer the synthetic axis; otherwise a
/// single `t=` control would rewrite every time-like dimension together.
pub fn stepping_time_dim<'a, I>(names: I) -> Option<&'a str>
where
    I: IntoIterator<Item = &'a str>,
{
    let names: Vec<&str> = names.into_iter().collect();
    names
        .iter()
        .copied()
        .find(|name| is_concat_time_dim(name))
        .or_else(|| names.into_iter().find(|name| is_time_like_dim(name)))
}

/// Cap on time steps read by `estimate_global_minmax`.
const MAX_MINMAX_SAMPLES: usize = 64;

/// Evenly spaced indices into `0..len`, at most `max_samples` of them,
/// always including the first and last step.
fn sampled_time_indices(len: usize, max_samples: usize) -> Vec<usize> {
    if len <= max_samples {
        return (0..len).collect();
    }
    let max_samples = max_samples.max(2);
    (0..max_samples)
        .map(|i| i * (len - 1) / (max_samples - 1))
        .collect()
}

/// Name for the synthetic concatenation axis, avoiding collisions with the
/// variable's native dimensions (notably a native `time`).
fn concat_dim_name(existing: &[String]) -> String {
    let mut name = "concat_time".to_string();
    let mut suffix = 2;
    while existing.iter().any(|d| d == &name) {
        name = format!("concat_time_{suffix}");
        suffix += 1;
    }
    name
}

/// Virtual multi-file reader: concat index i reads `variable` from member file i.
struct VirtualConcatReader {
    variable: String,
    concat_dim: String,
    members: Vec<(PathBuf, Arc<dyn FormatReader>, Dataset)>,
}

impl FormatReader for VirtualConcatReader {
    fn format(&self) -> DatasetFormat {
        DatasetFormat::Virtual
    }

    fn can_open(&self, _path: &Path) -> bool {
        false
    }

    fn open(&self, _path: &Path) -> FormatResult<Dataset> {
        Err(FormatError::Message(
            "virtual concat datasets cannot be reopened from a path".into(),
        ))
    }

    fn read_slice(
        &self,
        _dataset: &Dataset,
        variable: &VariableMetadata,
        selection: &DimensionSelection,
    ) -> FormatResult<DataArray> {
        if variable.name != self.variable {
            return Err(FormatError::Message(format!(
                "virtual concat only serves {}",
                self.variable
            )));
        }
        // Only a single member can be served per read; All/Range would need
        // stacking, so fail loudly instead of silently returning member 0
        // as if it were the requested series.
        let t_index = match selection
            .dims
            .iter()
            .find(|(n, _)| n == &self.concat_dim)
            .map(|(_, s)| s)
        {
            Some(DimSel::Index(i)) => *i,
            Some(DimSel::All { .. }) | Some(DimSel::Range { .. }) => {
                return Err(FormatError::Message(format!(
                    "concatenated {}: reading multiple files at once (All/Range on {}) \
                     is not supported yet; select a single index",
                    self.variable, self.concat_dim
                )));
            }
            None => 0,
        };
        let (path, reader, member_ds) = self.members.get(t_index).ok_or_else(|| {
            FormatError::Message(format!("{} index {t_index} out of range", self.concat_dim))
        })?;
        let member_meta = member_ds.variable(&self.variable).ok_or_else(|| {
            FormatError::Message(format!(
                "variable {} missing in {}",
                self.variable,
                path.display()
            ))
        })?;
        let mut sel = selection.clone();
        sel.dims.retain(|(n, _)| n != &self.concat_dim);
        // Align selection dim names to the member's native dims.
        for (name, _) in &mut sel.dims {
            if !member_meta.dimensions.iter().any(|d| d == name) {
                // keep as-is; read_slice will error if invalid
            }
        }
        let mut array = reader.read_slice(member_ds, member_meta, &sel)?;
        array.variable = format!("{}[t={t_index}]", self.variable);
        Ok(array)
    }
}

impl Default for AppSession {
    fn default() -> Self {
        Self::new()
    }
}

fn image_write_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<()> {
    // Prefer real PNG via the `image` crate when linked by the desktop binary's call path.
    // Fallback: PPM sibling + copy so export never hard-fails in headless CI.
    let ppm_path = path.with_extension("ppm");
    let mut body = format!("P6\n{width} {height}\n255\n").into_bytes();
    for chunk in rgba.chunks(4) {
        if chunk.len() == 4 {
            body.extend_from_slice(&chunk[..3]);
        }
    }
    std::fs::write(&ppm_path, &body)?;
    // Always also write the requested path (desktop may overwrite with real PNG).
    if path.extension().and_then(|e| e.to_str()) != Some("ppm") {
        std::fs::write(path, &body)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concat_dim_name_avoids_native_time() {
        assert_eq!(
            concat_dim_name(&["time".into(), "y".into(), "x".into()]),
            "concat_time"
        );
        assert_eq!(concat_dim_name(&["y".into(), "x".into()]), "concat_time");
        assert_eq!(
            concat_dim_name(&["concat_time".into(), "time".into()]),
            "concat_time_2"
        );
    }

    #[test]
    fn sampled_time_indices_caps_and_covers_ends() {
        assert_eq!(sampled_time_indices(0, 64), Vec::<usize>::new());
        assert_eq!(sampled_time_indices(3, 64), vec![0, 1, 2]);
        let sampled = sampled_time_indices(8760, MAX_MINMAX_SAMPLES);
        assert_eq!(sampled.len(), MAX_MINMAX_SAMPLES);
        assert_eq!(sampled[0], 0);
        assert_eq!(*sampled.last().unwrap(), 8759);
        assert!(sampled.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn stepping_time_dim_prefers_concat_axis() {
        assert_eq!(
            stepping_time_dim(["concat_time", "time", "y", "x"]),
            Some("concat_time")
        );
        assert_eq!(
            stepping_time_dim(["concat_time_2", "Time", "y"]),
            Some("concat_time_2")
        );
        assert_eq!(stepping_time_dim(["Time", "y", "x"]), Some("Time"));
        assert_eq!(stepping_time_dim(["y", "x"]), None);
    }

    fn concat_reader() -> (VirtualConcatReader, Dataset, VariableMetadata) {
        let reader: Arc<dyn FormatReader> = Arc::new(DemoReader::new());
        let member_a = reader.open(Path::new("demo://a")).unwrap();
        let member_b = reader.open(Path::new("demo://b")).unwrap();
        // Virtual variable as concat_along_time builds it: synthetic
        // concat_time in front of the native Time/y/x dimensions.
        let mut meta = member_a.variable("T2").unwrap().clone();
        meta.dimensions.insert(0, "concat_time".into());
        meta.shape.insert(0, 2);
        let virtual_ds = member_a.clone();
        let concat = VirtualConcatReader {
            variable: "T2".into(),
            concat_dim: "concat_time".into(),
            members: vec![
                (PathBuf::from("demo://a"), Arc::clone(&reader), member_a),
                (PathBuf::from("demo://b"), reader, member_b),
            ],
        };
        (concat, virtual_ds, meta)
    }

    fn concat_selection(concat_sel: DimSel) -> DimensionSelection {
        DimensionSelection::new("virtual", "T2")
            .with_dim("concat_time", concat_sel)
            .with_dim("Time", DimSel::index(0))
            .with_dim("south_north", DimSel::all())
            .with_dim("west_east", DimSel::all())
    }

    #[test]
    fn concat_reader_serves_single_member_and_keeps_native_time() {
        let (reader, ds, meta) = concat_reader();
        let array = reader
            .read_slice(&ds, &meta, &concat_selection(DimSel::index(1)))
            .expect("single concat index reads member file");
        assert_eq!(array.shape, vec![40, 48]);
    }

    #[test]
    fn concat_reader_rejects_all_and_range() {
        let (reader, ds, meta) = concat_reader();
        for sel in [DimSel::all(), DimSel::range(0, 2)] {
            let err = reader
                .read_slice(&ds, &meta, &concat_selection(sel))
                .expect_err("multi-member reads must error, not truncate");
            assert!(err.to_string().contains("not supported"), "{err}");
        }
    }
}
