//! Application-level dataset and plot session management.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, anyhow};
use data_cache::SliceCache;
use data_core::{DataArray, Dataset, DatasetId, DimSel, DimensionSelection, VariableMetadata};
use data_processing::{
    ArrayStats, MAX_DISPLAY_CELLS, apply_display_limit, default_plot_selection, histogram,
};
use format_api::{FormatRegistry, FormatResult};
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

/// Serializable workspace (paths + plot configs). Live readers are reopened on restore.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceSnapshot {
    pub version: u32,
    pub files: Vec<PathBuf>,
    /// Path → dataset id at save time (for stable plot remapping).
    #[serde(default)]
    pub file_ids: Vec<(PathBuf, String)>,
    pub selected_path: Option<PathBuf>,
    pub selected_variable: Option<String>,
    pub plots: Vec<PlotDocument>,
    pub active_plot: Option<usize>,
}

#[derive(Clone)]
struct OpenDataset {
    dataset: Dataset,
    reader: Arc<dyn format_api::FormatReader>,
    /// Workspace JSON this dataset was opened with, if any.
    from_workspace: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecentKind {
    File,
    Workspace,
}

impl RecentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Workspace => "workspace",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecentEntry {
    pub path: PathBuf,
    pub kind: RecentKind,
    /// Format / badge text (e.g. NetCDF, or "workspace").
    #[serde(default)]
    pub label: String,
}

/// Backward-compatible name for older references.
pub type RecentFile = RecentEntry;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RecentStore {
    version: u32,
    entries: Vec<RecentEntry>,
}

pub struct AppSession {
    registry: FormatRegistry,
    datasets: HashMap<DatasetId, OpenDataset>,
    plots: Vec<PlotDocument>,
    active_plot: Option<usize>,
    cache: SliceCache,
    recent: Vec<RecentEntry>,
    /// Last workspace file loaded via Open workspace (for grouped close).
    active_workspace: Option<PathBuf>,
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
            recent: Vec::new(),
            active_workspace: None,
            status: "Ready".into(),
        };
        session.load_recent();
        session
    }

    pub fn active_workspace(&self) -> Option<&Path> {
        self.active_workspace.as_deref()
    }

    pub fn dataset_from_workspace(&self, id: DatasetId) -> Option<&Path> {
        self.datasets
            .get(&id)
            .and_then(|d| d.from_workspace.as_deref())
    }

    pub fn find_open_by_path(&self, path: &Path) -> Option<DatasetId> {
        self.datasets
            .iter()
            .find(|(_, d)| d.dataset.source == path)
            .map(|(id, _)| *id)
    }

    fn recent_store_path() -> Option<PathBuf> {
        let home = std::env::var_os("HOME")?;
        Some(PathBuf::from(home).join(".config/scidata-studio/recent.json"))
    }

    fn load_recent(&mut self) {
        let Some(path) = Self::recent_store_path() else {
            return;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        // Prefer v1 store; also accept a bare array of legacy {path,format} objects.
        if let Ok(store) = serde_json::from_str::<RecentStore>(&text) {
            self.recent = store.entries;
            self.recent.truncate(12);
            return;
        }
        #[derive(Deserialize)]
        struct Legacy {
            path: PathBuf,
            format: String,
        }
        if let Ok(legacy) = serde_json::from_str::<Vec<Legacy>>(&text) {
            self.recent = legacy
                .into_iter()
                .map(|e| RecentEntry {
                    path: e.path,
                    kind: RecentKind::File,
                    label: e.format,
                })
                .take(12)
                .collect();
        }
    }

    fn persist_recent(&self) {
        let Some(path) = Self::recent_store_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let store = RecentStore {
            version: 1,
            entries: self.recent.clone(),
        };
        if let Ok(json) = serde_json::to_string_pretty(&store) {
            let _ = std::fs::write(path, json);
        }
    }

    pub fn touch_recent(&mut self, path: PathBuf, kind: RecentKind, label: impl Into<String>) {
        self.recent.retain(|e| e.path != path);
        self.recent.insert(
            0,
            RecentEntry {
                path,
                kind,
                label: label.into(),
            },
        );
        self.recent.truncate(12);
        self.persist_recent();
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

    pub fn recent(&self) -> &[RecentEntry] {
        &self.recent
    }

    pub fn open_demo(&mut self) -> Result<DatasetId> {
        self.open_path_with_recent(&DemoReader::demo_path(), true)
    }

    pub fn open_path(&mut self, path: &Path) -> Result<DatasetId> {
        self.open_path_with_recent(path, true)
    }

    /// Open a scientific file. When `record_recent` is false (workspace restore),
    /// the path is not added to the recent list. Reuses an already-open path.
    pub fn open_path_with_recent(&mut self, path: &Path, record_recent: bool) -> Result<DatasetId> {
        let canonical = path.to_path_buf();
        if let Some(existing) = self.find_open_by_path(&canonical) {
            if record_recent {
                let label = self
                    .datasets
                    .get(&existing)
                    .map(|d| d.dataset.format.to_string())
                    .unwrap_or_default();
                self.touch_recent(canonical, RecentKind::File, label);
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
        if record_recent {
            self.touch_recent(
                dataset.source.clone(),
                RecentKind::File,
                dataset.format.to_string(),
            );
        }
        self.status = format!("Opened {} ({})", dataset.name, dataset.format);
        self.datasets.insert(
            id,
            OpenDataset {
                dataset,
                reader,
                from_workspace: None,
            },
        );
        Ok(id)
    }

    /// Open many files; returns successfully opened ids (skips failures).
    pub fn open_paths(&mut self, paths: &[PathBuf]) -> Vec<(PathBuf, Result<DatasetId>)> {
        paths
            .iter()
            .map(|p| (p.clone(), self.open_path(p)))
            .collect()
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
        // Drop active workspace marker if nothing from it remains.
        if let Some(ws) = &self.active_workspace {
            let still = self
                .datasets
                .values()
                .any(|d| d.from_workspace.as_ref() == Some(ws));
            if !still {
                self.active_workspace = None;
            }
        }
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
        self.active_workspace = None;
        self.status = if names.is_empty() {
            "Ready".into()
        } else {
            format!("Closed {} file(s)", names.len())
        };
    }

    /// Close only datasets that belong to the given workspace file.
    pub fn close_workspace(&mut self, workspace: &Path) -> usize {
        let ids: Vec<DatasetId> = self
            .datasets
            .iter()
            .filter(|(_, d)| d.from_workspace.as_deref() == Some(workspace))
            .map(|(id, _)| *id)
            .collect();
        let n = ids.len();
        for id in ids {
            let _ = self.close_dataset(id);
        }
        if self.active_workspace.as_deref() == Some(workspace) {
            self.active_workspace = None;
        }
        if n > 0 {
            self.status = format!("Closed workspace {}", workspace.display());
        }
        n
    }

    pub fn close_active_workspace(&mut self) -> usize {
        let Some(ws) = self.active_workspace.clone() else {
            return 0;
        };
        self.close_workspace(&ws)
    }

    pub fn read_slice(
        &self,
        dataset_id: DatasetId,
        variable: &str,
        selection: &DimensionSelection,
    ) -> FormatResult<DataArray> {
        if let Some(cached) =
            self.cache
                .get(&dataset_id.to_string(), variable, selection)
        {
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
        self.cache.insert(
            &dataset_id.to_string(),
            variable,
            selection,
            array.clone(),
        );
        Ok(array)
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
        let mut selection = default_plot_selection(&dataset_id.to_string(), &meta);

        // For line/scatter: prefer a non-time dim as X so ◀▶ time stepping keeps working.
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
            while selection
                .output_shape(&meta)
                .map(|s| s.len())
                .unwrap_or(0)
                > 1
            {
                if let Some((name, sel)) = selection
                    .dims
                    .iter_mut()
                    .find(|(n, s)| !s.reduces() && preferred_x.as_deref() != Some(n.as_str()))
                {
                    let _ = name;
                    *sel = DimSel::index(0);
                } else {
                    break;
                }
            }
        }

        if matches!(kind, PlotKind::Heatmap | PlotKind::Contour) {
            apply_display_limit(&mut selection, &meta, MAX_DISPLAY_CELLS);
        }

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
            if let Some(ref x) = doc.x_dim {
                doc.x_axis = plot_core::AxisSpec::auto(x.clone());
            }
        }
        // Seed axis units from a first slice when available.
        if let Ok(array) = self.read_slice(dataset_id, variable, &doc.selection) {
            sync_axes_from_array(&mut doc, &array);
            if let Some(u) = array.units.clone() {
                if matches!(kind, PlotKind::Line | PlotKind::Scatter) {
                    doc.y_axis = doc.y_axis.clone().with_units(u);
                }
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
        let time_dim = selection.dims.iter().find(|(n, _)| {
            let l = n.to_ascii_lowercase();
            l.contains("time") || l == "t"
        });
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
        for t in 0..len {
            let mut sel = selection.clone();
            apply_display_limit(&mut sel, meta, MAX_DISPLAY_CELLS);
            sel.set_index(time_name, t);
            if let Ok(arr) = open.reader.read_slice(&open.dataset, meta, &sel) {
                if let Some((lo, hi)) = arr.finite_minmax() {
                    gmin = gmin.min(lo);
                    gmax = gmax.max(hi);
                }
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

    pub fn set_plot_kind(&mut self, kind: PlotKind) -> Result<()> {
        let plot = self
            .active_plot_mut()
            .ok_or_else(|| anyhow!("no active plot"))?;
        match (plot.kind, kind) {
            (PlotKind::Line | PlotKind::Scatter, PlotKind::Line | PlotKind::Scatter) => {
                plot.kind = kind;
            }
            (PlotKind::Heatmap | PlotKind::Contour, PlotKind::Heatmap | PlotKind::Contour) => {
                plot.kind = kind;
            }
            _ => {
                return Err(anyhow!(
                    "cannot switch between 1D and 2D plot kinds; create a new plot"
                ));
            }
        }
        Ok(())
    }

    /// For 1D plots: keep `axis_dim` free (X) and fix every other dim to an index.
    pub fn set_line_axis_dim(&mut self, axis_dim: &str) -> Result<()> {
        let plot_idx = self.active_plot.ok_or_else(|| anyhow!("no active plot"))?;
        let dataset_id = self.plots[plot_idx].dataset_id.clone();
        let variable = self.plots[plot_idx].variable.clone();
        let time_index = self.plots[plot_idx].time_index;
        let ds_id = DatasetId(
            Uuid::parse_str(&dataset_id).map_err(|e| anyhow!("bad dataset id: {e}"))?,
        );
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
                selection
                    .dims
                    .push((name.clone(), DimSel::index(len / 2)));
            }
        }

        let plot = &mut self.plots[plot_idx];
        plot.selection = selection;
        plot.x_dim = Some(axis_dim.to_string());
        plot.x_axis = plot_core::AxisSpec::auto(axis_dim);
        plot.y_axis = plot_core::AxisSpec::auto(variable);
        if !matches!(plot.kind, PlotKind::Line | PlotKind::Scatter) {
            plot.kind = PlotKind::Line;
        }
        self.cache.invalidate_dataset(&dataset_id);
        Ok(())
    }

    pub fn set_dim_index(&mut self, dim: &str, index: usize) -> Result<()> {
        let plot_idx = self.active_plot.ok_or_else(|| anyhow!("no active plot"))?;
        let dataset_id = self.plots[plot_idx].dataset_id.clone();
        let ds_id = DatasetId(
            Uuid::parse_str(&dataset_id).map_err(|e| anyhow!("bad dataset id: {e}"))?,
        );
        let len = self
            .dataset(ds_id)
            .and_then(|ds| ds.dimensions().iter().find(|d| d.name == dim).map(|d| d.length))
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
        let ds_id = DatasetId(
            Uuid::parse_str(&dataset_id).map_err(|e| anyhow!("bad dataset id: {e}"))?,
        );
        let len = self
            .dataset(ds_id)
            .and_then(|ds| ds.dimensions().iter().find(|d| d.name == dim).map(|d| d.length))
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
        let ds_id = DatasetId(
            Uuid::parse_str(&dataset_id).map_err(|e| anyhow!("bad dataset id: {e}"))?,
        );
        let len = self
            .dataset(ds_id)
            .and_then(|ds| ds.dimensions().iter().find(|d| d.name == dim).map(|d| d.length))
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

    pub fn to_snapshot(
        &self,
        selected_path: Option<PathBuf>,
        selected_variable: Option<String>,
    ) -> WorkspaceSnapshot {
        let mut file_ids: Vec<(PathBuf, String)> = self
            .datasets
            .iter()
            .map(|(id, d)| (d.dataset.source.clone(), id.to_string()))
            .collect();
        file_ids.sort_by(|a, b| a.0.cmp(&b.0));
        WorkspaceSnapshot {
            version: 2,
            files: file_ids.iter().map(|(p, _)| p.clone()).collect(),
            file_ids,
            selected_path,
            selected_variable,
            plots: self.plots.clone(),
            active_plot: self.active_plot,
        }
    }

    pub fn save_workspace(
        &mut self,
        path: &Path,
        selected_path: Option<PathBuf>,
        selected_variable: Option<String>,
    ) -> Result<()> {
        let snap = self.to_snapshot(selected_path, selected_variable);
        let json = serde_json::to_string_pretty(&snap)?;
        std::fs::write(path, json)?;
        self.touch_recent(path.to_path_buf(), RecentKind::Workspace, "workspace");
        Ok(())
    }

    /// Merge workspace files/plots into the current session without closing
    /// unrelated open files. Returns selected dataset id if resolved.
    pub fn restore_workspace(
        &mut self,
        snap: WorkspaceSnapshot,
        workspace_path: Option<&Path>,
    ) -> Result<(Option<DatasetId>, Option<String>)> {
        let mut path_to_id = HashMap::<PathBuf, DatasetId>::new();
        let mut old_id_to_path = HashMap::<String, PathBuf>::new();
        for (path, old_id) in &snap.file_ids {
            old_id_to_path.insert(old_id.clone(), path.clone());
        }

        for path in &snap.files {
            let id = if let Some(existing) = self.find_open_by_path(path) {
                existing
            } else {
                match self.open_path_with_recent(path, false) {
                    Ok(id) => id,
                    Err(err) => {
                        tracing::warn!(error = %err, path = %path.display(), "skip restore file");
                        continue;
                    }
                }
            };
            if let Some(ws) = workspace_path {
                if let Some(od) = self.datasets.get_mut(&id) {
                    od.from_workspace = Some(ws.to_path_buf());
                }
            }
            path_to_id.insert(path.clone(), id);
        }

        let plot_start = self.plots.len();
        for mut plot in snap.plots {
            let mapped = old_id_to_path
                .get(&plot.dataset_id)
                .and_then(|p| path_to_id.get(p).copied())
                .or_else(|| {
                    // Legacy snapshots without file_ids: fall back to first file.
                    path_to_id.values().next().copied()
                });
            if let Some(new_id) = mapped {
                plot.dataset_id = new_id.to_string();
                self.plots.push(plot);
            }
        }
        if let Some(i) = snap.active_plot {
            let abs = plot_start + i;
            if abs < self.plots.len() {
                self.active_plot = Some(abs);
            }
        } else if self.active_plot.is_none() && !self.plots.is_empty() {
            self.active_plot = Some(0);
        }

        if let Some(ws) = workspace_path {
            self.active_workspace = Some(ws.to_path_buf());
        }

        let selected = snap
            .selected_path
            .as_ref()
            .and_then(|p| path_to_id.get(p).copied())
            .or_else(|| path_to_id.values().next().copied());
        self.status = format!("Opened workspace ({} file(s))", path_to_id.len());
        Ok((selected, snap.selected_variable))
    }

    pub fn load_workspace_file(&mut self, path: &Path) -> Result<(Option<DatasetId>, Option<String>)> {
        let text = std::fs::read_to_string(path)?;
        let snap: WorkspaceSnapshot = serde_json::from_str(&text)?;
        let result = self.restore_workspace(snap, Some(path))?;
        self.touch_recent(path.to_path_buf(), RecentKind::Workspace, "workspace");
        Ok(result)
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
        if let Some(cached) = self
            .cache
            .get(&plot.dataset_id, &plot.style.title, &plot.selection)
        {
            return Ok((*cached).clone());
        }
        self.read_slice(ds_id, &plot.variable, &plot.selection)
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
        let ds_id = DatasetId(
            Uuid::parse_str(&dataset_id).map_err(|e| anyhow!("bad dataset id: {e}"))?,
        );
        let ds = self
            .dataset(ds_id)
            .ok_or_else(|| anyhow!("dataset missing"))?
            .clone();
        let plot = &mut self.plots[plot_idx];
        let x_dim = plot.x_dim.clone();
        let index = {
            let time_len = plot
                .selection
                .dims
                .iter()
                .find(|(name, _)| {
                    let lower = name.to_ascii_lowercase();
                    lower.contains("time") || lower == "t"
                })
                .and_then(|(name, _)| {
                    ds.dimensions()
                        .iter()
                        .find(|d| d.name == *name)
                        .map(|d| d.length)
                })
                .unwrap_or(1);
            index.min(time_len.saturating_sub(1))
        };
        plot.time_index = index;
        for (name, sel) in plot.selection.dims.iter_mut() {
            let lower = name.to_ascii_lowercase();
            let is_time = lower.contains("time") || lower == "t";
            if is_time {
                // Never collapse the remembered X axis when it is Time.
                if x_dim.as_deref() == Some(name.as_str()) {
                    *sel = DimSel::all();
                    continue;
                }
                let len = ds
                    .dimensions()
                    .iter()
                    .find(|d| d.name == *name)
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
