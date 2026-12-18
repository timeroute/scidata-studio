use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use app_core::AppSession;
use data_core::{
    DataArray, DatasetFormat, DatasetId, DimSel, GroupNode, SliceResultKind, VariableMetadata,
};
use data_processing::{ArrayStats, default_plot_selection};
use gpui_kit::component::{
    ActiveTheme, Disableable as _, IconName, StyledExt as _, Theme, ThemeMode, TitleBar,
    button::{Button, ButtonVariants as _},
    clipboard::Clipboard,
    input::{Input, InputEvent, InputState},
    label::Label,
    menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenuItem},
    tooltip::Tooltip,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use image::RgbaImage;
use plot_core::{CURATED_COLORMAPS, PlotKind, packing_legend, sync_axes_from_array};
use plot_heatmap::HeatmapPlot;
use plot_interaction::{InteractionState, ViewTransform};
use plot_line::LinePlot;
use render_api::PlotRenderer;
use smallvec::smallvec;
use ui_shell::{
    APP_LICENSE, APP_NAME, APP_VERSION, LanguagePreference, Locale, ThemePreference,
    UserPreferences, resolve_locale, t,
};
use uuid::Uuid;

use crate::file_pick::{self, PickOutcomeMulti};

/// Editor tabs in the main content area (database-IDE style).
#[derive(Debug, Clone, PartialEq, Eq)]
enum ContentTab {
    /// Dataset browser / metadata for one open file (connection).
    File { dataset_id: DatasetId },
    /// One plot document rendered in its own tab.
    Plot { plot_id: String },
    /// Dual-pane compare surface with linked time stepping.
    Compare,
}

/// Left/right plot ids for the Compare tab.
#[derive(Debug, Clone, Default)]
struct CompareState {
    left_plot_id: Option<String>,
    right_plot_id: Option<String>,
    link_time: bool,
}

/// Instrument-console palette (teal / slate — not purple). Hex RGB values for `rgb()`.
struct ConsoleColors {
    accent: u32,
    accent_soft: u32,
    ink: u32,
    muted: u32,
    panel: u32,
    canvas: u32,
    hero_a: u32,
}

impl ConsoleColors {
    fn for_theme(dark: bool) -> Self {
        if dark {
            Self {
                accent: 0x2dd4bf,
                accent_soft: 0x134e4a,
                ink: 0xe2e8f0,
                muted: 0x94a3b8,
                panel: 0x0f172a,
                canvas: 0x080c16,
                hero_a: 0x08121c,
            }
        } else {
            Self {
                accent: 0x0d9488,
                accent_soft: 0xccfbf1,
                ink: 0x0f172a,
                muted: 0x64748b,
                panel: 0xf8fafc,
                canvas: 0xf1f5f9,
                hero_a: 0xecfdf5,
            }
        }
    }

    fn accent_rgb(&self) -> gpui_kit::Rgba {
        rgb(self.accent)
    }

    fn to_rgb(c: u32) -> gpui_kit::Rgba {
        rgb(c)
    }
}

/// Chart types that fit the selected variable's dimensionality.
#[derive(Clone, Copy, Default)]
struct PlotCapability {
    one_d: bool,
    two_d: bool,
    vector: bool,
}

impl PlotCapability {
    fn allows(self, kind: PlotKind) -> bool {
        match kind {
            PlotKind::Line | PlotKind::Scatter => self.one_d,
            PlotKind::Heatmap | PlotKind::Contour => self.two_d,
        }
    }
}

/// path, display name, format badge, open dataset id, expanded, meta rows
type ConnNode = (PathBuf, String, String, Option<DatasetId>, bool, Vec<(String, String)>);

struct CatalogModel<'a> {
    locale: Locale,
    colors: &'a ConsoleColors,
    connections: &'a [ConnNode],
    filter: Entity<InputState>,
    selected_ds: Option<DatasetId>,
    selected_path: Option<&'a Path>,
    connections_empty: bool,
}

struct FilePaneModel<'a> {
    dataset: Option<(String, String, String, usize)>,
    file_ds: Option<DatasetId>,
    groups: &'a [String],
    selected_group: Option<String>,
    variables: &'a [VariableMetadata],
}

struct PlotPaneModel<'a> {
    image: Option<Arc<RenderImage>>,
    image_right: Option<Arc<RenderImage>>,
    epoch: String,
    probe: SharedString,
    axis_caption: SharedString,
    playing: bool,
    compare_mode: bool,
    compare_left_id: Option<String>,
    compare_right_id: Option<String>,
    compare_link_time: bool,
    plot_titles: &'a [(String, String)],
    error: SharedString,
    time_index: usize,
}

struct InspectorModel<'a> {
    variable: Option<&'a VariableMetadata>,
    plot: Option<&'a plot_core::PlotDocument>,
    capability: PlotCapability,
    dims: &'a [(String, DimSel)],
    stats_text: SharedString,
}

struct WorkbenchModel<'a> {
    locale: Locale,
    colors: &'a ConsoleColors,
    catalog: CatalogModel<'a>,
    file: FilePaneModel<'a>,
    plot: PlotPaneModel<'a>,
    inspector: InspectorModel<'a>,
    tabs: &'a [(ContentTab, String)],
    active_tab: Option<usize>,
    dataset_summary: Option<(String, String, String, usize)>,
    active_plot: Option<&'a plot_core::PlotDocument>,
    empty_session: bool,
}

pub struct StudioApp {
    session: AppSession,
    selected_dataset: Option<DatasetId>,
    /// Selected sidebar connection path (saved even when the file is closed).
    selected_connection_path: Option<PathBuf>,
    selected_variable: Option<String>,
    /// Open editor tabs (file / plot / compare).
    tabs: Vec<ContentTab>,
    active_tab: Option<usize>,
    /// Expanded connection nodes in the sidebar tree.
    expanded_datasets: HashSet<DatasetId>,
    /// Group selected in the File tab for datasets that have HDF5/NetCDF groups.
    file_group_selection: HashMap<DatasetId, String>,
    settings_open: bool,
    connection_filter: Entity<InputState>,
    plot_image: Option<Arc<RenderImage>>,
    /// Second surface for Compare tab (right pane).
    plot_image_right: Option<Arc<RenderImage>>,
    plot_size: (u32, u32),
    last_array: Option<DataArray>,
    interaction: InteractionState,
    /// Middle-button / Shift pan tracking (normalized last position).
    pan_last: Option<(f32, f32)>,
    compare: CompareState,
    axis_caption: SharedString,
    stats_text: SharedString,
    probe_text: SharedString,
    error: SharedString,
    language_pref: LanguagePreference,
    theme_pref: ThemePreference,
    locale: Locale,
    _appearance_sub: Option<Subscription>,
    _filter_sub: Option<Subscription>,
    _play_task: Option<Task<()>>,
}

impl StudioApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let prefs = UserPreferences::load();
        let language_pref = prefs.language;
        let theme_pref = prefs.theme;
        let locale = resolve_locale(language_pref);

        let mut session = AppSession::new();
        session.set_status(t("status.ready", locale));

        let connection_filter = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t("connections.filter", locale))
        });

        let mut app = Self {
            session,
            selected_dataset: None,
            selected_connection_path: None,
            selected_variable: None,
            tabs: Vec::new(),
            active_tab: None,
            expanded_datasets: HashSet::new(),
            file_group_selection: HashMap::new(),
            settings_open: false,
            connection_filter,
            plot_image: None,
            plot_image_right: None,
            plot_size: (960, 640),
            last_array: None,
            interaction: InteractionState::default(),
            pan_last: None,
            compare: CompareState {
                left_plot_id: None,
                right_plot_id: None,
                link_time: true,
            },
            axis_caption: "".into(),
            stats_text: "".into(),
            probe_text: t("plot.probe_hint", locale).into(),
            error: "".into(),
            language_pref,
            theme_pref,
            locale,
            _appearance_sub: None,
            _filter_sub: None,
            _play_task: None,
        };

        app.apply_theme(Some(window), cx);

        let appearance_sub = cx.observe_window_appearance(window, |this, window, cx| {
            if this.theme_pref == ThemePreference::System {
                Theme::sync_system_appearance(Some(window), cx);
                if this.session.active_plot().is_some() {
                    this.rebuild_plot(cx);
                }
            }
        });
        app._appearance_sub = Some(appearance_sub);

        let filter_entity = app.connection_filter.clone();
        app._filter_sub = Some(cx.subscribe(&filter_entity, |_, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        }));

        cx.notify();
        app
    }

    fn set_language(&mut self, pref: LanguagePreference, cx: &mut Context<Self>) {
        self.language_pref = pref;
        self.locale = resolve_locale(pref);
        self.persist_preferences();
        if self.probe_text.is_empty()
            || self.probe_text == t("plot.probe_hint", Locale::En)
            || self.probe_text == t("plot.probe_hint", Locale::Zh)
        {
            self.probe_text = t("plot.probe_hint", self.locale).into();
        }
        if self.session.datasets().is_empty() {
            self.session.set_status(t("status.ready", self.locale));
        }
        cx.notify();
    }

    fn set_theme(&mut self, pref: ThemePreference, window: &mut Window, cx: &mut Context<Self>) {
        self.theme_pref = pref;
        self.persist_preferences();
        self.apply_theme(Some(window), cx);
        if self.session.active_plot().is_some() {
            self.rebuild_plot(cx);
        } else {
            cx.notify();
        }
    }

    fn persist_preferences(&self) {
        UserPreferences {
            language: self.language_pref,
            theme: self.theme_pref,
        }
        .save();
    }

    fn apply_theme(&self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        match self.theme_pref {
            ThemePreference::System => Theme::sync_system_appearance(window, cx),
            ThemePreference::Light => Theme::change(ThemeMode::Light, window, cx),
            ThemePreference::Dark => Theme::change(ThemeMode::Dark, window, cx),
        }
    }

    fn sync_plot_chrome(&mut self, plot: &mut plot_core::PlotDocument, cx: &App) {
        let dark = cx.theme().is_dark();
        plot.style.background = if dark {
            [8, 12, 22, 255]
        } else {
            [248, 250, 252, 255]
        };
        plot.style.line_color = if dark {
            [45, 212, 191, 255]
        } else {
            [13, 148, 136, 255]
        };
        if let Some(active) = self.session.active_plot_mut() {
            active.style.background = plot.style.background;
            active.style.line_color = plot.style.line_color;
        }
    }

    fn rebuild_plot(&mut self, cx: &mut Context<Self>) {
        let Some(mut plot) = self.session.active_plot().cloned() else {
            self.plot_image = None;
            self.last_array = None;
            self.axis_caption = "".into();
            self.stats_text = "".into();
            cx.notify();
            return;
        };
        self.sync_plot_chrome(&mut plot, cx);

        let ds_id = match Uuid::parse_str(&plot.dataset_id) {
            Ok(u) => DatasetId(u),
            Err(_) => {
                self.error = t("error.invalid_dataset", self.locale).into();
                cx.notify();
                return;
            }
        };

        match self.session.load_plot_array(&plot) {
            Ok(array) => {
                sync_axes_from_array(&mut plot, &array);
                if let Some(active) = self.session.active_plot_mut() {
                    active.x_axis = plot.x_axis.clone();
                    active.y_axis = plot.y_axis.clone();
                }

                if matches!(plot.kind, PlotKind::Heatmap | PlotKind::Contour)
                    && (plot.vmin.is_none() || plot.vmax.is_none())
                {
                    let (lo, hi) = self
                        .session
                        .estimate_global_minmax(ds_id, &plot.variable, &plot.selection)
                        .or_else(|| array.finite_minmax())
                        .unwrap_or((0.0, 1.0));
                    if let Some(active) = self.session.active_plot_mut() {
                        active.vmin = Some(lo);
                        active.vmax = Some(hi);
                    }
                    plot.vmin = Some(lo);
                    plot.vmax = Some(hi);
                }

                // Heatmap/contour need 2-D; a collapsed slice falls back to a profile line.
                let render_as_line = matches!(plot.kind, PlotKind::Line | PlotKind::Scatter)
                    || (matches!(plot.kind, PlotKind::Heatmap | PlotKind::Contour)
                        && array.rank() < 2);
                let collapsed_heatmap = matches!(plot.kind, PlotKind::Heatmap | PlotKind::Contour)
                    && array.rank() < 2;

                if self.interaction.view.is_none() {
                    self.seed_view_from_axes(&plot, &array);
                } else if collapsed_heatmap {
                    // Drop a stale 2-D view window when the field collapses to 1-D.
                    self.interaction.view = None;
                    self.seed_view_from_axes(&plot, &array);
                }

                let (w, h) = self.plot_size;
                let view = self.interaction.view.as_ref();
                let mut rendered = if render_as_line {
                    // Keep document kind; temporarily render with line geometry.
                    let mut line_doc = plot.clone();
                    if collapsed_heatmap {
                        line_doc.kind = PlotKind::Line;
                    }
                    LinePlot::render_with_view(&line_doc, &array, w, h, view)
                } else {
                    HeatmapPlot::render_with_view(&plot, &array, w, h, view)
                };
                if !render_as_line
                    && let Ok(Some((u_arr, v_arr))) = self.session.load_vector_components(&plot)
                {
                    HeatmapPlot::overlay_vectors(&mut rendered, &u_arr, &v_arr, view);
                }
                let fb = rendered.framebuffer();
                // GPUI expects BGRA bytes for RenderImage; feed it B/G/R/A so
                // the on-screen colors match the framebuffer's intended RGB.
                let mut bgra = Vec::with_capacity(fb.pixels.len() * 4);
                for px in &fb.pixels {
                    bgra.extend_from_slice(&[px.b, px.g, px.r, px.a]);
                }
                let imgbuf = RgbaImage::from_raw(fb.width, fb.height, bgra)
                    .unwrap_or_else(|| RgbaImage::new(fb.width, fb.height));
                let frame = image::Frame::new(imgbuf);
                self.plot_image = Some(Arc::new(RenderImage::new(smallvec![frame])));
                self.error = "".into();
                self.last_array = Some(array.clone());
                self.axis_caption = format!(
                    "X: {} · Y: {}",
                    plot.x_axis.title(),
                    plot.y_axis.title()
                )
                .into();

                let packing = self
                    .session
                    .dataset(ds_id)
                    .and_then(|d| d.variable(&plot.variable))
                    .map(|v| packing_legend(v.fill_value, v.scale_factor, v.add_offset))
                    .unwrap_or_default();
                if let Some(stats) = ArrayStats::from_array(&array) {
                    self.stats_text = format!(
                        "n={} finite={} nan={} min={:.4} max={:.4} mean={:.4}",
                        stats.count,
                        stats.finite,
                        stats.nan_or_masked,
                        stats.min,
                        stats.max,
                        stats.mean
                    )
                    .into();
                } else {
                    self.stats_text = t("stats.empty", self.locale).into();
                }

                let units = array.units.clone().unwrap_or_default();
                let range = if let (Some(a), Some(b)) = (plot.vmin, plot.vmax) {
                    format!("[{a:.3}, {b:.3}] ")
                } else {
                    String::new()
                };
                let pack = if packing.is_empty() {
                    String::new()
                } else {
                    format!(" · {packing}")
                };
                let kind_label = plot_kind_label(&plot, self.locale);
                if let Some((ny, nx, _)) = array.as_2d() {
                    self.probe_text = format!(
                        "{} · {}×{} · {} · t={} · {range}{units}{pack}",
                        plot.style.title,
                        ny,
                        nx,
                        kind_label,
                        plot.time_index,
                    )
                    .into();
                } else if collapsed_heatmap {
                    self.probe_text = format!(
                        "{} · {} · t={} · {} · len {}{pack}",
                        plot.style.title,
                        t("plot.collapsed_1d", self.locale),
                        plot.time_index,
                        units,
                        array.len(),
                    )
                    .into();
                } else {
                    self.probe_text = format!(
                        "{} · len {} · {} · t={} · {units}{pack}",
                        plot.style.title,
                        array.len(),
                        kind_label,
                        plot.time_index,
                    )
                    .into();
                }
                self.session.set_status(format!(
                    "{} · t={}",
                    plot_tab_label(&plot, self.locale),
                    plot.time_index
                ));
            }
            Err(err) => {
                self.error = format!("{err}").into();
                self.plot_image = None;
                self.last_array = None;
            }
        }
        cx.notify();
    }

    fn seed_view_from_axes(&mut self, plot: &plot_core::PlotDocument, array: &DataArray) {
        let pad = |lo: f64, hi: f64| -> (f64, f64) {
            if (hi - lo).abs() < f64::EPSILON {
                (lo - 1.0, hi + 1.0)
            } else {
                let pad = (hi - lo).abs() * 0.05;
                (lo - pad, hi + pad)
            }
        };

        let profile = matches!(plot.kind, PlotKind::Line | PlotKind::Scatter) || array.rank() < 2;
        let (xmin, xmax) = match (plot.x_axis.min, plot.x_axis.max) {
            (Some(a), Some(b)) => (a, b),
            _ => array
                .coordinates
                .first()
                .filter(|_| profile)
                .or_else(|| array.coordinates.get(1))
                .or_else(|| array.coordinates.first())
                .and_then(|c| {
                    Some((
                        c.values.iter().copied().reduce(f64::min)?,
                        c.values.iter().copied().reduce(f64::max)?,
                    ))
                })
                .unwrap_or((0.0, 1.0)),
        };
        let (ymin, ymax) = if profile {
            array.finite_minmax().unwrap_or((0.0, 1.0))
        } else {
            match (plot.y_axis.min, plot.y_axis.max) {
                (Some(a), Some(b)) => (a, b),
                _ => array
                    .coordinates
                    .first()
                    .and_then(|c| {
                        Some((
                            c.values.iter().copied().reduce(f64::min)?,
                            c.values.iter().copied().reduce(f64::max)?,
                        ))
                    })
                    .unwrap_or((0.0, 1.0)),
            }
        };
        let (xmin, xmax) = pad(xmin, xmax);
        let (ymin, ymax) = pad(ymin, ymax);
        self.interaction.view = Some(ViewTransform::from_range(xmin, xmax, ymin, ymax));
    }

    fn probe_at_norm(&mut self, u: f32, v: f32, cx: &mut Context<Self>) {
        let Some(plot) = self.session.active_plot().cloned() else {
            return;
        };
        let Some(array) = self.last_array.as_ref() else {
            return;
        };
        let view = self.interaction.view.as_ref();
        let units = array.units.clone().unwrap_or_default();
        let label = if matches!(plot.kind, PlotKind::Heatmap | PlotKind::Contour)
            && array.as_2d().is_some()
        {
            HeatmapPlot::probe_with_view(array, u, v, view).map(|p| {
                format!(
                    "probe x={:.4} y={:.4} [{}:{},{}] val={:.6} {units}",
                    p.x, p.y, plot.x_axis.label, p.col, p.row, p.value
                )
            })
        } else {
            let mut line_doc = plot.clone();
            line_doc.kind = PlotKind::Line;
            LinePlot::probe(&line_doc, array, u).map(|p| {
                format!(
                    "probe {}={:.4} val={:.6} {units} [i={}]",
                    plot.x_axis.label, p.x, p.value, p.index
                )
            })
        };
        if let Some(text) = label {
            self.interaction.probe.active = true;
            self.interaction.probe.u = u;
            self.interaction.probe.v = v;
            self.interaction.probe.label = text.clone();
            self.probe_text = text.into();
            cx.notify();
        }
    }

    fn zoom_plot(&mut self, factor: f64, fx: f64, fy: f64, cx: &mut Context<Self>) {
        if let Some(view) = self.interaction.view.as_mut() {
            view.zoom_at(fx, fy, factor);
        }
        self.rebuild_plot(cx);
    }

    fn pan_plot(&mut self, dx: f64, dy: f64, cx: &mut Context<Self>) {
        if let Some(view) = self.interaction.view.as_mut() {
            view.pan(dx, dy);
        }
        self.rebuild_plot(cx);
    }

    fn reset_view(&mut self, cx: &mut Context<Self>) {
        self.interaction.view = None;
        self.pan_last = None;
        let in_compare = self
            .active_tab
            .and_then(|i| self.tabs.get(i))
            .is_some_and(|t| matches!(t, ContentTab::Compare));
        if in_compare {
            self.rebuild_compare(cx);
        } else {
            self.rebuild_plot(cx);
        }
    }

    fn toggle_play(&mut self, cx: &mut Context<Self>) {
        self.interaction.playing = !self.interaction.playing;
        if !self.interaction.playing {
            self._play_task = None;
            cx.notify();
            return;
        }
        let fps = self.interaction.play_fps.max(0.5);
        self._play_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs_f32(1.0 / fps))
                    .await;
                let cont = this
                    .update(cx, |this, cx| {
                        if !this.interaction.playing {
                            return false;
                        }
                        this.step_time(1, cx);
                        true
                    })
                    .unwrap_or(false);
                if !cont {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn cycle_dim(&mut self, dim: &str, cx: &mut Context<Self>) {
        if let Err(err) = self.session.cycle_dim_mode(dim) {
            self.error = format!("{err:#}").into();
            cx.notify();
            return;
        }
        self.rebuild_plot(cx);
    }

    fn nudge_range(
        &mut self,
        dim: &str,
        which: &'static str,
        delta: isize,
        cx: &mut Context<Self>,
    ) {
        let Some(plot) = self.session.active_plot() else {
            return;
        };
        let Some((_, sel)) = plot.selection.dims.iter().find(|(n, _)| n == dim) else {
            return;
        };
        let DimSel::Range {
            start,
            end,
            stride,
        } = *sel
        else {
            return;
        };
        let ds_id = Uuid::parse_str(&plot.dataset_id).ok().map(DatasetId);
        let len = ds_id
            .and_then(|id| self.session.dataset(id))
            .and_then(|ds| ds.dimensions().iter().find(|d| d.name == dim).map(|d| d.length))
            .unwrap_or(end.max(1));
        let (start, end) = match which {
            "start" => {
                let s = (start as isize + delta).clamp(0, (end as isize) - 1) as usize;
                (s, end)
            }
            "end" => {
                let e = (end as isize + delta).clamp((start as isize) + 1, len as isize) as usize;
                (start, e)
            }
            "stride" => {
                let s = (stride as isize + delta).clamp(1, 64) as usize;
                return self.set_dim_range(dim, start, end, s, cx);
            }
            _ => return,
        };
        self.set_dim_range(dim, start, end, stride, cx);
    }

    fn set_dim_range(
        &mut self,
        dim: &str,
        start: usize,
        end: usize,
        stride: usize,
        cx: &mut Context<Self>,
    ) {
        if let Err(err) = self.session.set_dim_range(dim, start, end, stride) {
            self.error = format!("{err:#}").into();
            cx.notify();
            return;
        }
        self.rebuild_plot(cx);
    }

    /// Double-click / context Open: load the file if needed, then open its data tab.
    fn open_connection_path(
        &mut self,
        path: &Path,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !path.exists() {
            self.error = format!(
                "{}: {}",
                t("error.connection_missing", self.locale),
                path.display()
            )
            .into();
            cx.notify();
            return;
        }
        self.selected_connection_path = Some(path.to_path_buf());
        if let Some(id) = self.session.find_open_by_path(path) {
            self.select_connection(id, cx);
            self.open_file_tab(id, true, cx);
            return;
        }
        self.open_path(path, cx);
        if let Some(id) = self.session.find_open_by_path(path) {
            self.open_file_tab(id, true, cx);
        }
    }

    fn remove_connection_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        if let Some(id) = self.session.find_open_by_path(path) {
            let _ = self.session.close_dataset(id);
        }
        self.session.remove_connection(path);
        if self.selected_connection_path.as_deref() == Some(path) {
            self.selected_connection_path = None;
        }
        self.after_close(cx);
    }

    fn reveal_connection_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        match file_pick::reveal_in_file_manager(path) {
            Ok(()) => {
                self.session.set_status(format!(
                    "{} {}",
                    t("status.reveal_location", self.locale),
                    path.display()
                ));
                self.error = "".into();
            }
            Err(err) => {
                self.error = format!("{}: {err}", t("error.reveal_location", self.locale)).into();
            }
        }
        cx.notify();
    }

    fn after_close(&mut self, cx: &mut Context<Self>) {
        self.expanded_datasets
            .retain(|id| self.session.dataset(*id).is_some());
        self.prune_tabs();
        if self.session.datasets().is_empty() {
            self.selected_dataset = None;
            self.selected_variable = None;
            self.plot_image = None;
            self.last_array = None;
            self.tabs.clear();
            self.active_tab = None;
            self.expanded_datasets.clear();
            self.interaction = InteractionState::default();
            self.probe_text = t("plot.probe_hint", self.locale).into();
            self.axis_caption = "".into();
            self.stats_text = "".into();
            cx.notify();
            return;
        }
        if self
            .selected_dataset
            .is_some_and(|id| self.session.dataset(id).is_none())
        {
            let next = self.session.datasets().first().map(|d| d.id);
            self.selected_dataset = next;
            if let Some(id) = next
                && let Some(d) = self.session.dataset(id)
            {
                self.selected_connection_path = Some(d.source.clone());
            }
            self.selected_variable = next.and_then(|id| {
                self.session
                    .dataset(id)
                    .and_then(|d| d.variables().first().map(|v| v.name.clone()))
            });
        }
        self.activate_tab_context(cx);
    }

    fn prune_tabs(&mut self) {
        let plot_ids: std::collections::HashSet<String> =
            self.session.plots().iter().map(|p| p.id.clone()).collect();
        self.tabs.retain(|tab| match tab {
            ContentTab::File { dataset_id } => self.session.dataset(*dataset_id).is_some(),
            ContentTab::Plot { plot_id } => plot_ids.contains(plot_id),
            ContentTab::Compare => true,
        });
        if let Some(i) = self.active_tab {
            if i >= self.tabs.len() {
                self.active_tab = self.tabs.len().checked_sub(1);
            }
        } else if !self.tabs.is_empty() {
            self.active_tab = Some(0);
        }
    }

    fn select_connection(&mut self, id: DatasetId, cx: &mut Context<Self>) {
        self.selected_dataset = Some(id);
        if let Some(d) = self.session.dataset(id) {
            self.selected_connection_path = Some(d.source.clone());
        }
        self.expanded_datasets.insert(id);
        self.selected_variable = self
            .session
            .dataset(id)
            .and_then(|d| d.variables().first().map(|v| v.name.clone()));
        cx.notify();
    }

    fn select_saved_connection(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.selected_connection_path = Some(path.clone());
        if let Some(id) = self.session.find_open_by_path(&path) {
            self.select_connection(id, cx);
        } else {
            self.selected_dataset = None;
            self.selected_variable = None;
            cx.notify();
        }
    }

    fn toggle_connection_expand(&mut self, id: DatasetId, cx: &mut Context<Self>) {
        if !self.expanded_datasets.remove(&id) {
            self.expanded_datasets.insert(id);
        }
        cx.notify();
    }

    fn open_file_tab(&mut self, id: DatasetId, activate: bool, cx: &mut Context<Self>) {
        self.select_connection(id, cx);
        if let Some(ix) = self.tabs.iter().position(|t| {
            matches!(t, ContentTab::File { dataset_id } if *dataset_id == id)
        }) {
            if activate {
                self.active_tab = Some(ix);
                self.activate_tab_context(cx);
            }
            return;
        }
        self.tabs.push(ContentTab::File { dataset_id: id });
        if activate {
            self.active_tab = Some(self.tabs.len() - 1);
            self.activate_tab_context(cx);
        } else {
            cx.notify();
        }
    }

    fn open_plot_tab(&mut self, plot_id: &str, activate: bool, cx: &mut Context<Self>) {
        if let Some(ix) = self
            .tabs
            .iter()
            .position(|t| matches!(t, ContentTab::Plot { plot_id: pid } if pid == plot_id))
        {
            if activate {
                self.active_tab = Some(ix);
                self.activate_tab_context(cx);
            }
            return;
        }
        self.tabs.push(ContentTab::Plot {
            plot_id: plot_id.to_string(),
        });
        if activate {
            self.active_tab = Some(self.tabs.len() - 1);
            self.activate_tab_context(cx);
        } else {
            cx.notify();
        }
    }

    fn open_compare_tab(&mut self, cx: &mut Context<Self>) {
        if let Some(ix) = self.tabs.iter().position(|t| matches!(t, ContentTab::Compare)) {
            self.active_tab = Some(ix);
        } else {
            self.tabs.push(ContentTab::Compare);
            self.active_tab = Some(self.tabs.len() - 1);
        }
        // Seed left/right from the first two plots when empty.
        let ids: Vec<String> = self.session.plots().iter().map(|p| p.id.clone()).collect();
        if self.compare.left_plot_id.is_none() {
            self.compare.left_plot_id = ids.first().cloned();
        }
        if self.compare.right_plot_id.is_none() {
            self.compare.right_plot_id = ids.get(1).cloned().or_else(|| ids.first().cloned());
        }
        self.rebuild_compare(cx);
    }

    fn close_tab_at(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            self.active_tab = None;
            self.plot_image = None;
            cx.notify();
            return;
        }
        let next = index.min(self.tabs.len() - 1);
        self.active_tab = Some(next);
        self.activate_tab_context(cx);
    }

    fn activate_tab_at(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.tabs.len() {
            self.active_tab = Some(index);
            self.activate_tab_context(cx);
        }
    }

    fn activate_tab_context(&mut self, cx: &mut Context<Self>) {
        let Some(ix) = self.active_tab else {
            cx.notify();
            return;
        };
        let Some(tab) = self.tabs.get(ix).cloned() else {
            cx.notify();
            return;
        };
        match tab {
            ContentTab::File { dataset_id } => {
                self.select_connection(dataset_id, cx);
                self.plot_image = None;
                cx.notify();
            }
            ContentTab::Plot { plot_id } => {
                if let Some(i) = self.session.plots().iter().position(|p| p.id == plot_id) {
                    self.session.set_active_plot(i);
                    if let Some(p) = self.session.active_plot()
                        && let Ok(u) = Uuid::parse_str(&p.dataset_id)
                    {
                        self.selected_dataset = Some(DatasetId(u));
                        self.selected_variable = Some(p.variable.clone());
                    }
                    self.interaction.view = None;
                    self.rebuild_plot(cx);
                } else {
                    cx.notify();
                }
            }
            ContentTab::Compare => {
                self.rebuild_compare(cx);
            }
        }
    }

    fn tab_title(&self, tab: &ContentTab) -> String {
        match tab {
            ContentTab::File { dataset_id } => self
                .session
                .dataset(*dataset_id)
                .map(|d| d.name.clone())
                .unwrap_or_else(|| t("tab.file", self.locale).to_string()),
            ContentTab::Plot { plot_id } => self
                .session
                .plots()
                .iter()
                .find(|p| p.id == *plot_id)
                .map(|p| plot_tab_label(p, self.locale))
                .unwrap_or_else(|| t("tab.plot", self.locale).to_string()),
            ContentTab::Compare => t("tab.compare", self.locale).to_string(),
        }
    }

    fn close_dataset_id(&mut self, id: DatasetId, cx: &mut Context<Self>) {
        if self.session.close_dataset(id) {
            self.after_close(cx);
        }
    }

    fn close_all(&mut self, cx: &mut Context<Self>) {
        self.session.close_all_datasets();
        self.after_close(cx);
    }

    #[allow(dead_code)]
    fn plot_contour(&mut self, cx: &mut Context<Self>) {
        self.plot_selected(PlotKind::Contour, cx);
    }

    fn plot_vector_speed(&mut self, cx: &mut Context<Self>) {
        let locale = self.locale;
        let Some(ds) = self.selected_dataset else {
            self.error = t("error.select_dataset", locale).into();
            cx.notify();
            return;
        };
        let capability = self.selected_plot_capability();
        if !capability.vector {
            self.error = if capability.two_d {
                t("error.need_uv", locale).into()
            } else {
                t("error.plot_kind_mismatch", locale).into()
            };
            cx.notify();
            return;
        }
        let Some((u, v)) = self.find_uv(ds) else {
            self.error = t("error.need_uv", locale).into();
            cx.notify();
            return;
        };
        let ds_key = ds.to_string();
        let speed_title = format!("speed({u},{v})");
        if let Some(idx) = self.session.find_plot_by_title(&ds_key, &speed_title) {
            self.session.set_active_plot(idx);
            let plot_id = self.session.plots()[idx].id.clone();
            self.open_plot_tab(&plot_id, true, cx);
            return;
        }
        match self.session.create_vector_speed_plot(ds, &u, &v) {
            Ok(idx) => {
                let plot_id = self
                    .session
                    .plots()
                    .get(idx)
                    .map(|p| p.id.clone())
                    .unwrap_or_default();
                self.open_plot_tab(&plot_id, true, cx);
            }
            Err(err) => {
                self.error = format!("{err:#}").into();
                cx.notify();
            }
        }
    }

    fn open_file(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        // One "Open file" action: dialog allows multi-select (no separate Open many).
        let title = t("action.open", self.locale);
        match file_pick::pick_open_files(&title) {
            PickOutcomeMulti::Paths(paths) => self.open_paths(&paths, cx),
            PickOutcomeMulti::Cancelled => {}
            PickOutcomeMulti::Unavailable(reason) => {
                tracing::warn!(%reason, "file dialog unavailable");
                self.error = t("error.dialog_unavailable", self.locale).into();
                cx.notify();
            }
        }
    }

    fn open_paths(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let mut last = None;
        let mut errors = Vec::new();
        for path in paths {
            match self.session.open_path(path) {
                Ok(id) => last = Some(id),
                Err(err) => errors.push(format!("{}: {err:#}", path.display())),
            }
        }
        if let Some(id) = last {
            // Opening a file (including via drag-and-drop) also opens its Data tab.
            self.open_file_tab(id, true, cx);
            self.probe_text = t("plot.probe_hint", self.locale).into();
            self.error = "".into();
        }
        if !errors.is_empty() {
            self.error = errors.join("\n").into();
        }
        cx.notify();
    }

    /// Concatenate the selected variable across all currently open files along time.
    fn concat_selected_along_time(&mut self, cx: &mut Context<Self>) {
        let locale = self.locale;
        let Some(var) = self.selected_variable.clone() else {
            self.error = t("error.select_variable", locale).into();
            cx.notify();
            return;
        };
        let mut paths: Vec<PathBuf> = self
            .session
            .datasets()
            .into_iter()
            .filter(|ds| ds.format != DatasetFormat::Virtual)
            .map(|ds| ds.source.clone())
            .filter(|p| !p.as_os_str().is_empty())
            .collect();
        paths.sort();
        paths.dedup();
        if paths.len() < 2 {
            self.error = t("error.concat_need_files", locale).into();
            cx.notify();
            return;
        }
        match self.session.concat_along_time(&paths, &var) {
            Ok(id) => {
                self.open_file_tab(id, true, cx);
                self.selected_variable = Some(var);
                self.error = "".into();
            }
            Err(err) => {
                self.error = format!("{err:#}").into();
                cx.notify();
            }
        }
    }

    fn open_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        match self.session.open_path(path) {
            Ok(id) => {
                self.select_connection(id, cx);
                self.probe_text = t("plot.probe_hint", self.locale).into();
                self.error = "".into();
                self.session.set_status(format!(
                    "{} {}",
                    t("status.opened", self.locale),
                    path.display()
                ));
            }
            Err(err) => self.error = format!("{err:#}").into(),
        }
        cx.notify();
    }

    fn open_dropped_paths(&mut self, paths: &ExternalPaths, cx: &mut Context<Self>) {
        let files: Vec<PathBuf> = paths
            .paths()
            .iter()
            .filter(|p| p.is_file())
            .cloned()
            .collect();
        if files.is_empty() {
            self.error = t("error.drop_unsupported", self.locale).into();
            cx.notify();
            return;
        }
        self.open_paths(&files, cx);
    }

    /// Find U/V component variables for the vector-speed plot.
    fn find_uv(&self, dataset_id: DatasetId) -> Option<(String, String)> {
        let vars: Vec<String> = self
            .session
            .dataset(dataset_id)
            .map(|d| d.variables().into_iter().map(|v| v.name.clone()).collect())
            .unwrap_or_default();
        let u = vars
            .iter()
            .find(|n| {
                let l = n.to_ascii_lowercase();
                l.contains("u10") || l == "u" || l.ends_with("_u")
            })
            .cloned()?;
        let v = vars
            .iter()
            .find(|n| {
                let l = n.to_ascii_lowercase();
                l.contains("v10") || l == "v" || l.ends_with("_v")
            })
            .cloned()?;
        Some((u, v))
    }

    /// Which chart types fit this variable, based on the default slice shape.
    fn plot_capability_for(&self, dataset_id: DatasetId, variable: &str) -> PlotCapability {
        let Some(ds) = self.session.dataset(dataset_id) else {
            return PlotCapability::default();
        };
        let Some(meta) = ds.variable(variable) else {
            return PlotCapability::default();
        };
        let selection = default_plot_selection(&dataset_id.to_string(), meta);
        let result = selection.result_kind(meta).ok();
        let one_d = result == Some(SliceResultKind::Series1D);
        let two_d = matches!(
            result,
            Some(SliceResultKind::Field2D | SliceResultKind::VolumeND)
        );
        // Vector speed depends on the U/V components, not on the selected
        // variable, so check their slice shape independently.
        let vector = self.find_uv(dataset_id).is_some_and(|(u, _)| {
            ds.variable(&u).is_some_and(|um| {
                let sel = default_plot_selection(&dataset_id.to_string(), um);
                matches!(
                    sel.result_kind(um).ok(),
                    Some(SliceResultKind::Field2D | SliceResultKind::VolumeND)
                )
            })
        });
        PlotCapability {
            one_d,
            two_d,
            vector,
        }
    }

    fn selected_plot_capability(&self) -> PlotCapability {
        match (self.selected_dataset, self.selected_variable.as_deref()) {
            (Some(ds), Some(var)) => self.plot_capability_for(ds, var),
            _ => PlotCapability::default(),
        }
    }

    /// Open (or focus) a dedicated plot tab for a variable card.
    fn plot_variable(
        &mut self,
        ds: DatasetId,
        variable: String,
        kind: PlotKind,
        cx: &mut Context<Self>,
    ) {
        self.selected_dataset = Some(ds);
        self.selected_variable = Some(variable);
        self.plot_selected(kind, cx);
    }

    fn plot_selected(&mut self, kind: PlotKind, cx: &mut Context<Self>) {
        let locale = self.locale;
        let Some(ds) = self.selected_dataset else {
            self.error = t("error.select_dataset", locale).into();
            cx.notify();
            return;
        };
        let Some(var) = self.selected_variable.clone() else {
            self.error = t("error.select_variable", locale).into();
            cx.notify();
            return;
        };
        let ds_key = ds.to_string();
        // One plot tab per dataset + variable: reuse it and switch the type in place.
        if let Some(idx) = self.session.find_plot_for_variable(&ds_key, &var) {
            if let Err(err) = self.session.set_plot_kind_at(idx, kind) {
                self.error = format!("{err:#}").into();
                cx.notify();
                return;
            }
            self.session.set_active_plot(idx);
            let plot_id = self.session.plots()[idx].id.clone();
            self.open_plot_tab(&plot_id, true, cx);
            return;
        }
        if !self.selected_plot_capability().allows(kind) {
            self.error = t("error.plot_kind_mismatch", self.locale).into();
            cx.notify();
            return;
        }
        match self.session.create_plot_for_variable(ds, &var, kind) {
            Ok(idx) => {
                let plot_id = self
                    .session
                    .plots()
                    .get(idx)
                    .map(|p| p.id.clone())
                    .unwrap_or_default();
                self.open_plot_tab(&plot_id, true, cx);
            }
            Err(err) => {
                self.error = format!("{err:#}").into();
                cx.notify();
            }
        }
    }

    fn time_len_for_plot(&self, plot: &plot_core::PlotDocument) -> usize {
        let ds_id = Uuid::parse_str(&plot.dataset_id).ok().map(DatasetId);
        ds_id
            .and_then(|id| self.session.dataset(id))
            .and_then(|ds| {
                plot.selection
                    .dims
                    .iter()
                    .find(|(n, _)| {
                        let l = n.to_ascii_lowercase();
                        l.contains("time") || l == "t"
                    })
                    .and_then(|(n, _)| {
                        ds.dimensions()
                            .iter()
                            .find(|d| d.name == *n)
                            .map(|d| d.length)
                    })
            })
            .unwrap_or(1)
            .max(1)
    }

    fn step_time(&mut self, delta: isize, cx: &mut Context<Self>) {
        let in_compare = self
            .active_tab
            .and_then(|i| self.tabs.get(i))
            .is_some_and(|t| matches!(t, ContentTab::Compare));

        if in_compare && self.compare.link_time {
            let ids = [
                self.compare.left_plot_id.clone(),
                self.compare.right_plot_id.clone(),
            ];
            for id in ids.into_iter().flatten() {
                if let Some(idx) = self.session.plots().iter().position(|p| p.id == id) {
                    self.session.set_active_plot(idx);
                    if let Some(plot) = self.session.active_plot().cloned() {
                        let time_len = self.time_len_for_plot(&plot);
                        let next = {
                            let n = plot.time_index as isize + delta;
                            if n < 0 {
                                (time_len - 1) as isize
                            } else if n as usize >= time_len {
                                0
                            } else {
                                n
                            }
                        } as usize;
                        let _ = self.session.set_time_index(next);
                    }
                }
            }
            self.rebuild_compare(cx);
            return;
        }

        let Some(plot) = self.session.active_plot().cloned() else {
            return;
        };
        let time_len = self.time_len_for_plot(&plot);
        let next = {
            let n = plot.time_index as isize + delta;
            if n < 0 {
                (time_len - 1) as isize
            } else if n as usize >= time_len {
                0
            } else {
                n
            }
        } as usize;
        if let Err(err) = self.session.set_time_index(next) {
            self.error = format!("{err:#}").into();
            cx.notify();
            return;
        }
        if in_compare {
            self.rebuild_compare(cx);
        } else {
            self.rebuild_plot(cx);
        }
    }

    fn render_plot_framebuffer(
        &mut self,
        plot: &mut plot_core::PlotDocument,
        seed_view: bool,
    ) -> anyhow::Result<(Arc<RenderImage>, DataArray)> {
        let array = self.session.load_plot_array(plot)?;
        sync_axes_from_array(plot, &array);
        if matches!(plot.kind, PlotKind::Heatmap | PlotKind::Contour)
            && (plot.vmin.is_none() || plot.vmax.is_none())
        {
            let ds_id = Uuid::parse_str(&plot.dataset_id).ok().map(DatasetId);
            let (lo, hi) = ds_id
                .and_then(|id| {
                    self.session
                        .estimate_global_minmax(id, &plot.variable, &plot.selection)
                })
                .or_else(|| array.finite_minmax())
                .unwrap_or((0.0, 1.0));
            plot.vmin = Some(lo);
            plot.vmax = Some(hi);
        }
        let render_as_line = matches!(plot.kind, PlotKind::Line | PlotKind::Scatter)
            || (matches!(plot.kind, PlotKind::Heatmap | PlotKind::Contour) && array.rank() < 2);
        let collapsed_heatmap =
            matches!(plot.kind, PlotKind::Heatmap | PlotKind::Contour) && array.rank() < 2;
        if seed_view {
            if self.interaction.view.is_none() || collapsed_heatmap {
                self.interaction.view = None;
                self.seed_view_from_axes(plot, &array);
            }
        }
        let (w, h) = self.plot_size;
        let view = if seed_view {
            self.interaction.view.as_ref()
        } else {
            None
        };
        let mut rendered = if render_as_line {
            let mut line_doc = plot.clone();
            if collapsed_heatmap {
                line_doc.kind = PlotKind::Line;
            }
            LinePlot::render_with_view(&line_doc, &array, w, h, view)
        } else {
            HeatmapPlot::render_with_view(plot, &array, w, h, view)
        };
        if !render_as_line
            && let Ok(Some((u_arr, v_arr))) = self.session.load_vector_components(plot)
        {
            HeatmapPlot::overlay_vectors(&mut rendered, &u_arr, &v_arr, view);
        }
        let fb = rendered.framebuffer();
        let mut bgra = Vec::with_capacity(fb.pixels.len() * 4);
        for px in &fb.pixels {
            bgra.extend_from_slice(&[px.b, px.g, px.r, px.a]);
        }
        let imgbuf = RgbaImage::from_raw(fb.width, fb.height, bgra)
            .unwrap_or_else(|| RgbaImage::new(fb.width, fb.height));
        let frame = image::Frame::new(imgbuf);
        Ok((Arc::new(RenderImage::new(smallvec![frame])), array))
    }

    fn rebuild_compare(&mut self, cx: &mut Context<Self>) {
        self.plot_image = None;
        self.plot_image_right = None;
        let left_id = self.compare.left_plot_id.clone();
        let right_id = self.compare.right_plot_id.clone();

        if let Some(id) = left_id.as_ref()
            && let Some(idx) = self.session.plots().iter().position(|p| p.id == *id)
        {
            self.session.set_active_plot(idx);
            if let Some(mut plot) = self.session.active_plot().cloned() {
                match self.render_plot_framebuffer(&mut plot, true) {
                    Ok((img, array)) => {
                        if let Some(active) = self.session.active_plot_mut() {
                            active.x_axis = plot.x_axis.clone();
                            active.y_axis = plot.y_axis.clone();
                            active.vmin = plot.vmin;
                            active.vmax = plot.vmax;
                        }
                        self.plot_image = Some(img);
                        self.last_array = Some(array);
                        self.error = "".into();
                    }
                    Err(err) => {
                        self.error = format!("{err:#}").into();
                    }
                }
            }
        }

        if let Some(id) = right_id.as_ref()
            && let Some(idx) = self.session.plots().iter().position(|p| p.id == *id)
        {
            let prev = self.session.active_plot_index();
            self.session.set_active_plot(idx);
            if let Some(mut plot) = self.session.active_plot().cloned() {
                match self.render_plot_framebuffer(&mut plot, false) {
                    Ok((img, _)) => {
                        self.plot_image_right = Some(img);
                    }
                    Err(err) => {
                        if self.error.is_empty() {
                            self.error = format!("{err:#}").into();
                        }
                    }
                }
            }
            if let Some(p) = prev {
                self.session.set_active_plot(p);
            } else if let Some(id) = left_id.as_ref()
                && let Some(idx) = self.session.plots().iter().position(|p| p.id == *id)
            {
                self.session.set_active_plot(idx);
            }
        }
        cx.notify();
    }

    fn set_colormap(&mut self, name: &str, cx: &mut Context<Self>) {
        if let Err(err) = self.session.set_colormap(name) {
            self.error = format!("{err:#}").into();
            cx.notify();
            return;
        }
        self.rebuild_plot(cx);
    }

    fn set_plot_kind(&mut self, kind: PlotKind, cx: &mut Context<Self>) {
        if let Some(plot) = self.session.active_plot().cloned()
            && let Ok(id) = Uuid::parse_str(&plot.dataset_id)
            && !self.plot_capability_for(DatasetId(id), &plot.variable).allows(kind)
        {
            self.error = t("error.plot_kind_mismatch", self.locale).into();
            cx.notify();
            return;
        }
        if let Err(err) = self.session.set_plot_kind(kind) {
            self.error = format!("{err:#}").into();
            cx.notify();
            return;
        }
        self.rebuild_plot(cx);
    }

    fn set_line_axis_dim(&mut self, dim: &str, cx: &mut Context<Self>) {
        if let Err(err) = self.session.set_line_axis_dim(dim) {
            self.error = format!("{err:#}").into();
            cx.notify();
            return;
        }
        self.rebuild_plot(cx);
    }

    fn set_dim_index(&mut self, dim: &str, index: usize, cx: &mut Context<Self>) {
        if let Err(err) = self.session.set_dim_index(dim, index) {
            self.error = format!("{err:#}").into();
            cx.notify();
            return;
        }
        self.rebuild_plot(cx);
    }

    fn export_csv(&mut self, cx: &mut Context<Self>) {
        let locale = self.locale;
        let Some(plot) = self.session.active_plot().cloned() else {
            self.error = t("error.no_plot", locale).into();
            cx.notify();
            return;
        };
        let Ok(ds_id) = Uuid::parse_str(&plot.dataset_id).map(DatasetId) else {
            self.error = t("error.invalid_dataset", locale).into();
            cx.notify();
            return;
        };
        let Ok(array) = self
            .session
            .read_slice(ds_id, &plot.variable, &plot.selection)
        else {
            return;
        };
        let Some(path) = file_pick::pick_save_file(
            &t("export.csv", locale),
            &format!("{}.csv", plot.variable),
        ) else {
            return;
        };
        match self.session.export_csv(&array, &path) {
            Ok(()) => self
                .session
                .set_status(format!("{} {}", t("status.exported", locale), path.display())),
            Err(err) => self.error = format!("{err:#}").into(),
        }
        cx.notify();
    }

    fn export_png(&mut self, cx: &mut Context<Self>) {
        let locale = self.locale;
        let Some(plot) = self.session.active_plot().cloned() else {
            self.error = t("error.no_plot", locale).into();
            cx.notify();
            return;
        };
        let Some(render_img) = self.plot_image.clone() else {
            self.error = t("error.no_plot", locale).into();
            cx.notify();
            return;
        };
        let Some(path) = file_pick::pick_save_file(
            &t("export.image", locale),
            &format!("{}.png", plot.variable),
        ) else {
            return;
        };
        let Some(bytes) = render_img.as_bytes(0) else {
            self.error = t("error.export_png", locale).into();
            cx.notify();
            return;
        };
        let size = render_img.size(0);
        let w = u32::from(size.width).max(1);
        let h = u32::from(size.height).max(1);
        // RenderImage bytes are BGRA; PNG needs RGBA.
        let mut rgba_bytes = Vec::with_capacity(bytes.len());
        for pixel in bytes.as_chunks::<4>().0 {
            rgba_bytes.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
        let ok = if let Some(rgba) = RgbaImage::from_raw(w, h, rgba_bytes.clone()) {
            rgba.save(&path).is_ok()
        } else {
            self.session.export_plot_png(&rgba_bytes, w, h, &path).is_ok()
        };
        if ok {
            self.session.set_status(format!(
                "{} {}",
                t("status.exported_plot", locale),
                path.display()
            ));
        } else {
            self.error = t("error.export_png", locale).into();
        }
        cx.notify();
    }
}

impl Render for StudioApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = ConsoleColors::for_theme(cx.theme().is_dark());
        let locale = self.locale;
        let language_pref = self.language_pref;
        let theme_pref = self.theme_pref;
        let settings_open = self.settings_open;
        let empty = self.session.datasets().is_empty();
        let tabs: Vec<(ContentTab, String)> = self
            .tabs
            .iter()
            .map(|tab| (tab.clone(), self.tab_title(tab)))
            .collect();
        let active_tab = self.active_tab;

        let selected_ds = self.selected_dataset;
        let selected_path = self.selected_connection_path.clone();
        let selected_var = self.selected_variable.clone();
        let filter_q = self
            .connection_filter
            .read(cx)
            .value()
            .to_string()
            .to_ascii_lowercase();
        let connection_filter = self.connection_filter.clone();
        let connections: Vec<ConnNode> = self
            .session
            .connections()
            .iter()
            .filter(|entry| {
                let name = entry
                    .path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let path_l = entry.path.display().to_string().to_ascii_lowercase();
                let label_l = entry.label.to_ascii_lowercase();
                filter_q.is_empty()
                    || name.contains(&filter_q)
                    || path_l.contains(&filter_q)
                    || label_l.contains(&filter_q)
            })
            .map(|entry| {
                let open_id = self.session.find_open_by_path(&entry.path);
                let (name, format) = if let Some(id) = open_id {
                    self.session
                        .dataset(id)
                        .map(|d| (d.name.clone(), d.format.to_string()))
                        .unwrap_or_else(|| {
                            (
                                entry
                                    .path
                                    .file_name()
                                    .and_then(|s| s.to_str())
                                    .map(|s| s.to_string())
                                    .unwrap_or_else(|| entry.path.display().to_string()),
                                entry.label.clone(),
                            )
                        })
                } else {
                    (
                        entry
                            .path
                            .file_name()
                            .and_then(|s| s.to_str())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| entry.path.display().to_string()),
                        if entry.label.is_empty() {
                            t("connections.file", self.locale).to_string()
                        } else {
                            entry.label.clone()
                        },
                    )
                };
                let expanded = open_id
                    .map(|id| self.expanded_datasets.contains(&id))
                    .unwrap_or(false);
                let meta_rows = if let Some(id) = open_id {
                    if expanded {
                        self.session.dataset(id).map(|d| {
                            let mut rows = vec![
                                (t("meta.format", self.locale), d.format.to_string()),
                                (t("panel.variables", self.locale), d.variables().len().to_string()),
                            ];
                            if let Some(bytes) = d.size_bytes {
                                rows.push((t("meta.size", self.locale), format_size(bytes)));
                            }
                            if let Some(modified) = &d.modified {
                                rows.push((t("meta.modified", self.locale), modified.clone()));
                            }
                            for dim in d.dimensions() {
                                rows.push((dim.name.clone(), dim.length.to_string()));
                            }
                            for (key, value) in d.attributes() {
                                rows.push((key.clone(), value.as_display()));
                            }
                            rows
                        }).unwrap_or_default()
                    } else {
                        Vec::new()
                    }
                } else {
                    Vec::new()
                };
                (entry.path.clone(), name, format, open_id, expanded, meta_rows)
            })
            .collect();
        let connections_empty = connections.is_empty();
        // The right-hand chart selector acts on the active plot, so derive its
        // options from that plot's variable rather than the sidebar selection.
        let plot_capability = self
            .active_tab
            .and_then(|i| self.tabs.get(i))
            .and_then(|tab| match tab {
                ContentTab::Plot { plot_id } => self
                    .session
                    .plots()
                    .iter()
                    .find(|p| p.id == *plot_id)
                    .and_then(|p| {
                        Uuid::parse_str(&p.dataset_id)
                            .ok()
                            .map(|u| self.plot_capability_for(DatasetId(u), &p.variable))
                    }),
                _ => None,
            })
            .unwrap_or_else(|| self.selected_plot_capability());
        let file_ds = self
            .active_tab
            .and_then(|i| self.tabs.get(i))
            .and_then(|tab| match tab {
                ContentTab::File { dataset_id } => Some(*dataset_id),
                _ => None,
            });
        let mut file_groups: Vec<String> = Vec::new();
        let mut file_vars: Vec<VariableMetadata> = Vec::new();
        let mut file_group: Option<String> = None;
        if let Some(id) = file_ds
            && let Some(ds) = self.session.dataset(id)
        {
            collect_group_paths(&ds.root, "", &mut file_groups);
            if file_groups.is_empty() {
                file_vars = ds.root.variables.clone();
            } else {
                let mut chosen = self
                    .file_group_selection
                    .get(&id)
                    .cloned()
                    .unwrap_or_default();
                if !file_groups.contains(&chosen) {
                    chosen = file_groups.first().cloned().unwrap_or_default();
                }
                file_vars = find_group_by_path(&ds.root, &chosen)
                    .map(|g| g.variables.clone())
                    .unwrap_or_default();
                file_group = Some(chosen);
            }
        }
        let plot_image = self.plot_image.clone();
        let plot_image_right = self.plot_image_right.clone();
        let compare_left_id = self.compare.left_plot_id.clone();
        let compare_right_id = self.compare.right_plot_id.clone();
        let compare_link_time = self.compare.link_time;
        let status = self.session.status().to_string();
        let error = self.error.clone();
        let probe = self.probe_text.clone();
        let axis_caption = self.axis_caption.clone();
        let stats_text = self.stats_text.clone();
        let playing = self.interaction.playing;
        // Compare picker stays compact so Left|Right can sit side-by-side;
        // full dataset names live on the plot tabs themselves.
        let multi_dataset = {
            let mut ids = self
                .session
                .plots()
                .iter()
                .map(|p| p.dataset_id.as_str())
                .collect::<Vec<_>>();
            ids.sort_unstable();
            ids.dedup();
            ids.len() > 1
        };
        let plot_titles: Vec<(String, String)> = self
            .session
            .plots()
            .iter()
            .map(|p| {
                let label = plot_tab_label(p, self.locale);
                let title = if multi_dataset {
                    let ds_name = Uuid::parse_str(&p.dataset_id)
                        .ok()
                        .map(DatasetId)
                        .and_then(|id| self.session.dataset(id).map(|d| d.name.clone()))
                        .unwrap_or_else(|| "…".into());
                    format!("{ds_name} · {label}")
                } else {
                    label
                };
                (p.id.clone(), title)
            })
            .collect();
        let active_plot = self.session.active_plot().cloned();
        let plot_epoch = active_plot
            .as_ref()
            .map(|p| {
                format!(
                    "{}-{}-{}-{}",
                    p.kind.as_str(),
                    p.variable,
                    p.time_index,
                    if cx.theme().is_dark() { "d" } else { "l" }
                )
            })
            .unwrap_or_else(|| "none".into());
        let dims = active_plot
            .as_ref()
            .map(|p| p.selection.dims.clone())
            .unwrap_or_default();
        let dataset_summary = selected_ds.and_then(|id| {
            self.session.dataset(id).map(|d| {
                (
                    d.name.clone(),
                    d.format.to_string(),
                    d.source.display().to_string(),
                    d.variables().len(),
                )
            })
        });
        let variable_meta = selected_ds.and_then(|id| {
            self.session.dataset(id).and_then(|d| {
                selected_var
                    .as_ref()
                    .and_then(|name| d.variable(name).cloned())
            })
        });

        let drop_accent = colors.accent_rgb();
        let drop_soft = ConsoleColors::to_rgb(colors.accent_soft);

        div()
            .id("studio-root")
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(ConsoleColors::to_rgb(colors.canvas))
            .text_color(ConsoleColors::to_rgb(colors.ink))
            .can_drop(|data: &dyn Any, _, _| data.is::<ExternalPaths>())
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.open_dropped_paths(paths, cx);
            }))
            .drag_over::<ExternalPaths>(move |style, _, _, _| {
                style.border_2().border_color(drop_accent).bg(drop_soft)
            })
            // Client-side titlebar: drag region + min/max/close on Linux Wayland.
            .child(
                TitleBar::new().child(
                    Label::new(APP_NAME)
                        .text_sm()
                        .font_semibold()
                        .text_color(ConsoleColors::to_rgb(colors.ink)),
                ),
            )
            .child(chrome_bar(locale, empty, &colors, cx))
            .child(workbench(
                WorkbenchModel {
                    locale,
                    colors: &colors,
                    catalog: CatalogModel {
                        locale,
                        colors: &colors,
                        connections: &connections,
                        filter: connection_filter,
                        selected_ds,
                        selected_path: selected_path.as_deref(),
                        connections_empty,
                    },
                    file: FilePaneModel {
                        dataset: dataset_summary.clone(),
                        file_ds,
                        groups: &file_groups,
                        selected_group: file_group.clone(),
                        variables: &file_vars,
                    },
                    plot: PlotPaneModel {
                        image: plot_image,
                        image_right: plot_image_right,
                        epoch: plot_epoch,
                        probe,
                        axis_caption,
                        playing,
                        compare_mode: active_tab
                            .and_then(|i| tabs.get(i))
                            .is_some_and(|(tab, _)| matches!(tab, ContentTab::Compare)),
                        compare_left_id,
                        compare_right_id,
                        compare_link_time,
                        plot_titles: &plot_titles,
                        error: error.clone(),
                        time_index: active_plot.as_ref().map(|p| p.time_index).unwrap_or(0),
                    },
                    inspector: InspectorModel {
                        variable: variable_meta.as_ref(),
                        plot: active_plot.as_ref(),
                        capability: plot_capability,
                        dims: &dims,
                        stats_text: stats_text.clone(),
                    },
                    tabs: &tabs,
                    active_tab,
                    dataset_summary,
                    active_plot: active_plot.as_ref(),
                    empty_session: empty,
                },
                cx,
            ))
            .child(status_bar(locale, &status, &error, &colors, cx))
            .when(settings_open, |el| {
                el.child(settings_overlay(
                    locale,
                    language_pref,
                    theme_pref,
                    &colors,
                    cx,
                ))
            })
    }
}

fn chrome_bar(
    locale: Locale,
    empty: bool,
    colors: &ConsoleColors,
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
    // DBX-style toolbar: primary actions on the left, utilities on the right.
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_1()
        .px_3()
        .py_1p5()
        .border_b_1()
        .border_color(cx.theme().border)
        .bg(ConsoleColors::to_rgb(colors.panel))
        .child(
            Button::new("open")
                .label(t("action.open", locale))
                .icon(IconName::FolderOpen)
                .ghost()
                .on_click(cx.listener(|this, _, window, cx| this.open_file(window, cx))),
        )
        .when(!empty, |el| {
            el            .child(
                Button::new("compare")
                    .label(t("action.compare", locale))
                    .ghost()
                    .on_click(cx.listener(|this, _, _, cx| this.open_compare_tab(cx))),
            )
            .child(
                Button::new("concat-time")
                    .label(t("action.concat_time", locale))
                    .ghost()
                    .on_click(cx.listener(|this, _, _, cx| this.concat_selected_along_time(cx))),
            )
            .child(
                Button::new("close-all")
                    .label(t("action.close_all", locale))
                    .ghost()
                    .on_click(cx.listener(|this, _, _, cx| this.close_all(cx))),
            )
        })
        .child(div().flex_1())
        .child(
            Button::new("settings")
                .icon(IconName::Settings)
                .ghost()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings_open = true;
                    cx.notify();
                })),
        )
}

fn workbench(model: WorkbenchModel<'_>, cx: &mut Context<StudioApp>) -> impl IntoElement {
    let WorkbenchModel {
        locale,
        colors,
        catalog,
        file,
        plot,
        inspector,
        tabs,
        active_tab,
        dataset_summary,
        active_plot,
        empty_session,
    } = model;
    let active = active_tab.and_then(|i| tabs.get(i).map(|(tab, _)| tab.clone()));
    let crumb = match &active {
        Some(ContentTab::File { .. }) => dataset_summary.as_ref().map(|(name, format, _, n)| {
            format!(
                "{} · {} · {} {}",
                name,
                format,
                n,
                t("meta.fields", locale)
            )
        }),
        Some(ContentTab::Plot { .. }) => active_plot.map(|p| plot_tab_label(p, locale)),
        Some(ContentTab::Compare) => Some(t("tab.compare", locale).to_string()),
        None => None,
    };
    div()
        .flex()
        .flex_row()
        .flex_1()
        .min_h_0()
        .child(catalog_rail(catalog, cx))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .when(!empty_session, |el| {
                    el.child(content_tab_bar(colors, tabs, active_tab, cx))
                        .when_some(crumb, |el, text| {
                            el.child(
                                div()
                                    .px_3()
                                    .py_1()
                                    .border_b_1()
                                    .border_color(cx.theme().border)
                                    .bg(ConsoleColors::to_rgb(colors.panel))
                                    .child(
                                        Label::new(text)
                                            .text_xs()
                                            .text_color(ConsoleColors::to_rgb(colors.muted)),
                                    ),
                            )
                        })
                })
                .child(match active {
                    Some(ContentTab::File { .. }) => {
                        inspect_pane(locale, colors, file, cx).into_any_element()
                    }
                    Some(ContentTab::Plot { .. }) | Some(ContentTab::Compare) => {
                        visualize_pane(locale, colors, plot, inspector, cx).into_any_element()
                    }
                    None if empty_session => home_pane(locale, colors, cx).into_any_element(),
                    None => editor_empty(locale, colors).into_any_element(),
                }),
        )
}

fn catalog_rail(model: CatalogModel<'_>, cx: &mut Context<StudioApp>) -> impl IntoElement {
    let CatalogModel {
        locale,
        colors,
        connections,
        filter: connection_filter,
        selected_ds,
        selected_path,
        connections_empty,
    } = model;
    let app = cx.entity();
    div()
        .flex()
        .flex_col()
        .w(px(280.))
        .min_h_0()
        .border_r_1()
        .border_color(cx.theme().border)
        .bg(ConsoleColors::to_rgb(colors.panel))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .px_2()
                .py_1p5()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    Label::new(t("panel.connections", locale))
                        .text_xs()
                        .font_semibold()
                        .text_color(ConsoleColors::to_rgb(colors.muted)),
                )
        )
        .child(
            div()
                .px_2()
                .py_1p5()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(Input::new(&connection_filter).w_full()),
        )
        .when(connections_empty, |el| {
            el.child(
                Label::new(t("connections.empty", locale))
                    .text_sm()
                    .px_3()
                    .py_3()
                    .text_color(ConsoleColors::to_rgb(colors.muted)),
            )
        })
        .child(
            div()
                .id("connection-list")
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .p_1()
                .gap_0p5()
                .overflow_y_scroll()
                .overflow_x_hidden()
                .children(connections.iter().flat_map(
                    |(path, name, format, open_id, expanded, meta_rows)| {
                        let path = path.clone();
                        let open_id = *open_id;
                        let expanded = *expanded;
                        let is_open = open_id.is_some();
                        let selected = selected_path == Some(path.as_path())
                            || open_id.is_some_and(|id| selected_ds == Some(id));
                        let row_key = path.display().to_string();
                        let mut rows = Vec::new();
                        rows.push(
                            div()
                                .id(ElementId::Name(format!("conn-{row_key}").into()))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1()
                                .px_1()
                                .py_1()
                                .rounded_md()
                                .when(selected, |el| {
                                    el.bg(ConsoleColors::to_rgb(colors.accent_soft))
                                })
                                .hover(|el| {
                                    el.bg(ConsoleColors::to_rgb(colors.accent_soft).opacity(0.55))
                                })
                                .context_menu({
                                    let app = app.clone();
                                    let path = path.clone();
                                    let open_label = t("action.open_connection", locale);
                                    let close_label = t("action.close_file", locale);
                                    let reveal_label = t("action.reveal_location", locale);
                                    let remove_label = t("action.remove_connection", locale);
                                    move |menu, _, _| {
                                        menu.item(
                                            PopupMenuItem::new(open_label.clone()).on_click({
                                                let app = app.clone();
                                                let path = path.clone();
                                                move |_, window, cx| {
                                                    app.update(cx, |this, cx| {
                                                        this.open_connection_path(
                                                            &path, window, cx,
                                                        );
                                                    });
                                                }
                                            }),
                                        )
                                        .item(
                                            PopupMenuItem::new(close_label.clone())
                                                .disabled(!is_open)
                                                .on_click({
                                                    let app = app.clone();
                                                    move |_, _, cx| {
                                                        if let Some(id) = open_id {
                                                            app.update(cx, |this, cx| {
                                                                this.close_dataset_id(id, cx);
                                                            });
                                                        }
                                                    }
                                                }),
                                        )
                                        .item(
                                            PopupMenuItem::new(reveal_label.clone()).on_click({
                                                let app = app.clone();
                                                let path = path.clone();
                                                move |_, _, cx| {
                                                    app.update(cx, |this, cx| {
                                                        this.reveal_connection_path(&path, cx);
                                                    });
                                                }
                                            }),
                                        )
                                        .separator()
                                        .item(
                                            PopupMenuItem::new(remove_label.clone())
                                                .danger()
                                                .on_click({
                                                    let app = app.clone();
                                                    let path = path.clone();
                                                    move |_, _, cx| {
                                                        app.update(cx, |this, cx| {
                                                            this.remove_connection_path(
                                                                &path, cx,
                                                            );
                                                        });
                                                    }
                                                }),
                                        )
                                    }
                                })
                                .child(
                                    div()
                                        .id(ElementId::Name(
                                            format!("conn-expand-{row_key}").into(),
                                        ))
                                        .cursor_pointer()
                                        .p_0p5()
                                        .opacity(if is_open { 1. } else { 0.35 })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(id) = open_id {
                                                this.toggle_connection_expand(id, cx);
                                            }
                                        }))
                                        .child(if expanded {
                                            IconName::ChevronDown
                                        } else {
                                            IconName::ChevronRight
                                        }),
                                )
                                .child(
                                    div()
                                        .id(ElementId::Name(
                                            format!("conn-select-{row_key}").into(),
                                        ))
                                        .flex()
                                        .flex_row()
                                        .flex_1()
                                        .min_w_0()
                                        .items_center()
                                        .gap_1()
                                        .cursor_pointer()
                                        .on_click(cx.listener({
                                            let path = path.clone();
                                            move |this, event: &ClickEvent, window, cx| {
                                                this.select_saved_connection(path.clone(), cx);
                                                if event.click_count() == 2 {
                                                    this.open_connection_path(
                                                        &path, window, cx,
                                                    );
                                                }
                                            }
                                        }))
                                        .child(if is_open {
                                            IconName::FolderOpen
                                        } else {
                                            IconName::FolderClosed
                                        })
                                        .child(
                                            Label::new(name.clone())
                                                .id(ElementId::Name(format!("conn-name-{row_key}").into()))
                                                .text_sm()
                                                .font_semibold()
                                                .text_color(if is_open {
                                                    ConsoleColors::to_rgb(colors.ink)
                                                } else {
                                                    ConsoleColors::to_rgb(colors.muted)
                                                }),
                                        )
                                        .child(div().flex_1())
                                        .child(format_pill(format.clone(), colors, &row_key)),
                                )
                                .into_any_element(),
                        );
                        if expanded && open_id.is_some() && !meta_rows.is_empty() {
                            rows.push(
                                div()
                                    .ml_4()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .py_1()
                                    .children(meta_rows.iter().enumerate().map(|(i, (key, value))| {
                                        div()
                                            .flex()
                                            .flex_row()
                                            .gap_1()
                                            .px_1()
                                            .child(
                                                Label::new(format!("{key}:"))
                                                    .id(ElementId::Name(format!("conn-meta-k-{row_key}-{i}").into()))
                                                    .text_xs()
                                                    .text_color(ConsoleColors::to_rgb(colors.muted)),
                                            )
                                            .child(
                                                Label::new(value.clone())
                                                    .id(ElementId::Name(format!("conn-meta-v-{row_key}-{i}").into()))
                                                    .text_xs()
                                                    .text_color(ConsoleColors::to_rgb(colors.ink)),
                                            )
                                    }))
                                    .into_any_element(),
                            );
                        }
                        rows
                    },
                )),
        )
}

fn format_pill(format: String, colors: &ConsoleColors, id: &str) -> impl IntoElement {
    div()
        .px_1p5()
        .py_0p5()
        .rounded_sm()
        .bg(ConsoleColors::to_rgb(colors.accent_soft))
        .child(
            Label::new(format)
                .id(ElementId::Name(format!("pill-{id}").into()))
                .text_xs()
                .font_semibold()
                .text_color(colors.accent_rgb()),
        )
}

fn rail_label(title: String, colors: &ConsoleColors) -> impl IntoElement {
    div()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(rgb(0x000000).opacity(0.06))
        .child(
            Label::new(title.to_ascii_uppercase())
                .id(ElementId::Name(format!("rail-title-{title}").into()))
                .text_xs()
                .font_semibold()
                .text_color(ConsoleColors::to_rgb(colors.muted)),
        )
}

/// Keep tab labels short; the full text is available through the tooltip.
fn compact_tab_label(title: &str) -> String {
    const MAX_CHARS: usize = 18;
    if title.chars().count() <= MAX_CHARS {
        return title.to_string();
    }
    let mut short: String = title.chars().take(MAX_CHARS - 1).collect();
    short.push('…');
    short
}

fn content_tab_bar(
    colors: &ConsoleColors,
    tabs: &[(ContentTab, String)],
    active_tab: Option<usize>,
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_0()
        .px_1()
        .pt_1()
        .border_b_1()
        .border_color(cx.theme().border)
        .bg(ConsoleColors::to_rgb(colors.canvas))
        .child(
            div()
                .id("content-tab-strip")
                .flex()
                .flex_row()
                .flex_1()
                .min_w_0()
                .gap_0()
                .overflow_x_scroll()
                .overflow_y_hidden()
                .children(tabs.iter().enumerate().map(|(i, (tab, title))| {
                    let selected = active_tab == Some(i);
                    let full_title = title.clone();
                    let short_title = compact_tab_label(title);
                    let icon = match tab {
                        ContentTab::File { .. } => IconName::File,
                        ContentTab::Plot { .. } => IconName::HardDrive,
                        ContentTab::Compare => IconName::ArrowRight,
                    };
                    div()
                        .id(ElementId::Name(format!("content-tab-{i}").into()))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .px_3()
                        .py_1p5()
                        .max_w(px(240.))
                        .flex_shrink_0()
                        .cursor_pointer()
                        .tooltip(move |window, cx| {
                            Tooltip::new(full_title.clone()).build(window, cx)
                        })
                        .border_r_1()
                        .border_color(cx.theme().border)
                        .when(selected, |el| {
                            el.bg(ConsoleColors::to_rgb(colors.panel))
                                .border_t_2()
                                .border_color(colors.accent_rgb())
                        })
                        .when(!selected, |el| {
                            el.hover(|el| {
                                el.bg(ConsoleColors::to_rgb(colors.panel).opacity(0.7))
                            })
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.activate_tab_at(i, cx);
                        }))
                        .child(icon)
                        .child(
                            div()
                                .min_w_0()
                                .max_w(px(180.))
                                .overflow_hidden()
                                .child(
                                    Label::new(short_title)
                                        .id(ElementId::Name(format!("tab-label-{i}").into()))
                                        .text_sm()
                                        .when(selected, |l| l.font_semibold()),
                                ),
                        )
                        .child(
                            Button::new(format!("close-tab-{i}"))
                                .icon(IconName::Close)
                                .ghost()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.close_tab_at(i, cx);
                                })),
                        )
                })),
        )
}

fn home_pane(
    locale: Locale,
    colors: &ConsoleColors,
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
    // Brand-first welcome: product name, one short line, one CTA.
    let formats = t("status.formats", locale);
    div()
        .id("home-pane")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .bg(ConsoleColors::to_rgb(colors.hero_a))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .justify_center()
                .px_10()
                .py_8()
                .gap_6()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .max_w(px(480.))
                        .child(
                            Label::new(APP_NAME)
                                .text_3xl()
                                .font_semibold()
                                .text_color(ConsoleColors::to_rgb(colors.ink)),
                        )
                        .child(
                            Label::new(t("home.lead", locale))
                                .text_sm()
                                .text_color(ConsoleColors::to_rgb(colors.muted)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .child(
                            Button::new("home-open")
                                .label(t("action.open", locale))
                                .icon(IconName::FolderOpen)
                                .primary()
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.open_file(window, cx)),
                                ),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_3()
                .px_10()
                .py_3()
                .border_t_1()
                .border_color(cx.theme().border)
                .bg(ConsoleColors::to_rgb(colors.panel).opacity(0.55))
                .child(
                    Label::new(format!("v{APP_VERSION}"))
                        .text_xs()
                        .font_family(SharedString::from("monospace"))
                        .text_color(ConsoleColors::to_rgb(colors.muted)),
                )
                .child(
                    Label::new("·")
                        .text_xs()
                        .text_color(ConsoleColors::to_rgb(colors.muted)),
                )
                .child(
                    Label::new(formats)
                        .text_xs()
                        .text_color(ConsoleColors::to_rgb(colors.muted)),
                )
                .child(
                    Label::new("·")
                        .text_xs()
                        .text_color(ConsoleColors::to_rgb(colors.muted)),
                )
                .child(
                    Label::new(APP_LICENSE)
                        .text_xs()
                        .font_family(SharedString::from("monospace"))
                        .text_color(ConsoleColors::to_rgb(colors.muted)),
                ),
        )
}

fn editor_empty(locale: Locale, colors: &ConsoleColors) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .items_center()
        .justify_center()
        .gap_2()
        .bg(ConsoleColors::to_rgb(colors.canvas))
        .child(
            Label::new(t("editor.empty", locale))
                .text_lg()
                .font_semibold()
                .text_color(ConsoleColors::to_rgb(colors.ink)),
        )
        .child(
            Label::new(t("editor.empty.hint", locale))
                .text_sm()
                .text_color(ConsoleColors::to_rgb(colors.muted)),
        )
}

fn inspect_pane(
    locale: Locale,
    colors: &ConsoleColors,
    model: FilePaneModel<'_>,
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
    let FilePaneModel {
        dataset,
        file_ds,
        groups,
        selected_group,
        variables,
    } = model;
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .bg(ConsoleColors::to_rgb(colors.canvas))
        .child(
            div()
                .id("file-tab-scroll")
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .overflow_x_hidden()
                .p_5()
                .gap_4()
                .child(match dataset {
                    None => div()
                        .flex()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .child(
                            Label::new(t("browse.empty", locale))
                                .text_color(ConsoleColors::to_rgb(colors.muted)),
                        )
                        .into_any_element(),
                    Some((name, format, source, n_vars)) => div()
                        .flex()
                        .flex_col()
                        .gap_4()
                        .child(meta_sheet(
                            t("panel.dataset_info", locale),
                            vec![
                                (t("meta.name", locale), name),
                                (t("meta.format", locale), format),
                                (t("meta.path", locale), source),
                                (t("panel.variables", locale), n_vars.to_string()),
                            ],
                            locale,
                            colors,
                            cx,
                        ))
                        .when(!groups.is_empty(), |el| {
                            el.child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Label::new(t("panel.groups", locale))
                                            .text_xs()
                                            .font_semibold()
                                            .text_color(ConsoleColors::to_rgb(colors.muted)),
                                    )
                                    .children(groups.iter().map(|group| {
                                        let group = group.clone();
                                        let active = selected_group.as_deref() == Some(group.as_str());
                                        Button::new(format!("file-group-{group}"))
                                            .label(group.clone())
                                            .when(active, |b| b.primary())
                                            .when(!active, |b| b.ghost())
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if let Some(ds) = file_ds {
                                                    this.file_group_selection
                                                        .insert(ds, group.clone());
                                                    cx.notify();
                                                }
                                            }))
                                    })),
                            )
                        })
                        .children(variables.iter().map(|var| {
                            variable_card(var, file_ds, locale, colors, cx)
                        }))
                        .into_any_element(),
                }),
        )
}

fn collect_group_paths(group: &GroupNode, prefix: &str, out: &mut Vec<String>) {
    for child in &group.groups {
        let path = if prefix.is_empty() {
            child.name.clone()
        } else {
            format!("{prefix}/{}", child.name)
        };
        out.push(path.clone());
        collect_group_paths(child, &path, out);
    }
}

fn find_group_by_path<'a>(group: &'a GroupNode, path: &str) -> Option<&'a GroupNode> {
    if path.is_empty() {
        return Some(group);
    }
    let (head, rest) = path.split_once('/').unwrap_or((path, ""));
    let child = group.groups.iter().find(|g| g.name == head)?;
    if rest.is_empty() {
        Some(child)
    } else {
        find_group_by_path(child, rest)
    }
}

fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// One card per variable in the File tab, with copy-all and a plot action.
fn copyable_rows(
    rows: Vec<(String, String)>,
    id_prefix: &str,
    locale: Locale,
    colors: &ConsoleColors,
    cx: &mut Context<StudioApp>,
) -> Vec<AnyElement> {
    let app = cx.entity();
    let status = t("status.copied", locale);
    rows.into_iter()
        .enumerate()
        .map(|(i, (k, v))| {
            let copy_value = v.clone();
            let row_id = format!("{id_prefix}-{i}");
            let app = app.clone();
            let status = status.clone();
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .px_4()
                .py_2()
                .when(i % 2 == 1, |el| {
                    el.bg(ConsoleColors::to_rgb(colors.canvas).opacity(0.55))
                })
                .child(
                    Label::new(k)
                        .id(ElementId::Name(format!("{id_prefix}-k-{i}").into()))
                        .text_xs()
                        .w(px(110.))
                        .text_color(ConsoleColors::to_rgb(colors.muted)),
                )
                .child(
                    Label::new(v)
                        .id(ElementId::Name(format!("{id_prefix}-v-{i}").into()))
                        .text_sm()
                        .font_family(SharedString::from("monospace"))
                        .flex_1(),
                )
                .child(
                    Clipboard::new(row_id)
                        .value(copy_value)
                        .tooltip(t("action.copy", locale))
                        .on_copied(move |_, _, cx| {
                            app.update(cx, |this, cx| {
                                this.session.set_status(status.clone());
                                cx.notify();
                            });
                        }),
                )
                .into_any_element()
        })
        .collect()
}

fn variable_card(
    var: &VariableMetadata,
    file_ds: Option<DatasetId>,
    locale: Locale,
    colors: &ConsoleColors,
    cx: &mut Context<StudioApp>,
) -> AnyElement {
    let rows: Vec<(String, String)> = vec![
        (t("meta.name", locale), var.name.clone()),
        (t("meta.dtype", locale), var.dtype.to_string()),
        (t("meta.shape", locale), format!("{:?}", var.shape)),
        (
            t("meta.units", locale),
            var.units.clone().unwrap_or_else(|| "—".into()),
        ),
        (t("meta.dims", locale), var.dimensions.join(", ")),
        (t("meta.fill", locale), format!("{:?}", var.fill_value)),
        (t("meta.scale", locale), format!("{:?}", var.scale_factor)),
        (t("meta.offset", locale), format!("{:?}", var.add_offset)),
    ];
    let all_text = rows
        .iter()
        .map(|(k, v)| format!("{k}: {v}"))
        .collect::<Vec<_>>()
        .join("\n");
    let app = cx.entity();
    let status = t("status.copied", locale);
    let var_name = var.name.clone();
    let card_id = var.name.clone();

    let ds_key = file_ds.map(|d| d.to_string()).unwrap_or_default();
    let selection = default_plot_selection(&ds_key, var);
    let result = selection.result_kind(var).ok();
    let (kind, can_plot) = match result {
        Some(SliceResultKind::Series1D) => (PlotKind::Line, true),
        Some(SliceResultKind::Field2D | SliceResultKind::VolumeND) => (PlotKind::Heatmap, true),
        _ => (PlotKind::Line, false),
    };

    div()
        .flex()
        .flex_col()
        .rounded_xl()
        .border_1()
        .border_color(cx.theme().border)
        .bg(ConsoleColors::to_rgb(colors.panel))
        .overflow_hidden()
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .px_4()
                .py_2()
                .border_b_1()
                .border_color(cx.theme().border)
                .bg(ConsoleColors::to_rgb(colors.accent_soft).opacity(0.45))
                .child(
                    Label::new(var.display_name().to_string())
                        .id(ElementId::Name(format!("var-title-{card_id}").into()))
                        .text_sm()
                        .font_semibold()
                        .text_color(colors.accent_rgb()),
                )
                .child(div().flex_1())
                .child({
                    let app = app.clone();
                    let status = status.clone();
                    Clipboard::new(format!("copy-all-var-{card_id}"))
                        .label(t("action.copy_all", locale))
                        .tooltip(t("action.copy_all", locale))
                        .value(all_text)
                        .on_copied(move |_, _, cx| {
                            app.update(cx, |this, cx| {
                                this.session.set_status(status.clone());
                                cx.notify();
                            });
                        })
                })
                .child({
                    let var_name = var_name.clone();
                    Button::new(format!("plot-var-{card_id}"))
                        .label(t("action.plot", locale))
                        .primary()
                        .disabled(!can_plot)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(ds) = file_ds {
                                this.plot_variable(ds, var_name.clone(), kind, cx);
                            }
                        }))
                }),
        )
        .children(copyable_rows(
            rows,
            &format!("copy-row-var-{card_id}"),
            locale,
            colors,
            cx,
        ))
        .into_any_element()
}

fn meta_sheet(
    title: String,
    rows: Vec<(String, String)>,
    locale: Locale,
    colors: &ConsoleColors,
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
    let all_text = rows
        .iter()
        .map(|(k, v)| format!("{k}: {v}"))
        .collect::<Vec<_>>()
        .join("\n");
    let sheet_id = title.clone();
    let app = cx.entity();
    let copied_status = t("status.copied", locale);

    div()
        .flex()
        .flex_col()
        .gap_0()
        .rounded_xl()
        .border_1()
        .border_color(cx.theme().border)
        .bg(ConsoleColors::to_rgb(colors.panel))
        .overflow_hidden()
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .px_4()
                .py_2()
                .border_b_1()
                .border_color(cx.theme().border)
                .bg(ConsoleColors::to_rgb(colors.accent_soft).opacity(0.45))
                .child(
                    Label::new(title.clone())
                        .text_sm()
                        .font_semibold()
                        .text_color(colors.accent_rgb()),
                )
                .child(div().flex_1())
                .child({
                    let app = app.clone();
                    let status = copied_status.clone();
                    Clipboard::new(format!("copy-all-{sheet_id}"))
                        .label(t("action.copy_all", locale))
                        .tooltip(t("action.copy_all", locale))
                        .value(all_text)
                        .on_copied(move |_, _, cx| {
                            app.update(cx, |this, cx| {
                                this.session.set_status(status.clone());
                                cx.notify();
                            });
                        })
                }),
        )
        .children(copyable_rows(
            rows,
            &format!("copy-row-{sheet_id}"),
            locale,
            colors,
            cx,
        ))
}

fn visualize_pane(
    locale: Locale,
    colors: &ConsoleColors,
    model: PlotPaneModel<'_>,
    inspector: InspectorModel<'_>,
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
    let PlotPaneModel {
        image: plot_image,
        image_right: plot_image_right,
        epoch: plot_epoch,
        probe,
        axis_caption,
        playing,
        compare_mode,
        compare_left_id,
        compare_right_id,
        compare_link_time,
        plot_titles,
        error,
        time_index,
    } = model;
    let has_plot = inspector.plot.is_some();
    let app = cx.entity();
    let has_error = !error.is_empty();
    let time_badge = format!("{} t={}", t("plot.time_label", locale), time_index);
    let play_label = if playing {
        t("action.pause", locale)
    } else {
        t("action.play", locale)
    };
    div()
        .flex()
        .flex_row()
        .flex_1()
        .min_h_0()
        .bg(ConsoleColors::to_rgb(colors.canvas))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .child(
            div()
                .flex()
                .flex_col()
                .border_b_1()
                .border_color(cx.theme().border)
                .bg(ConsoleColors::to_rgb(colors.panel))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_1()
                        .px_3()
                        .pt_1()
                        .pb_2()
                        .child(
                            Button::new("view-reset")
                                .label(t("action.reset_view", locale))
                                .ghost()
                                .on_click(cx.listener(|this, _, _, cx| this.reset_view(cx))),
                        )
                        .child(div().flex_1())
                        .child(
                            Button::new("time-prev")
                                .label(t("action.time_prev", locale))
                                .on_click(cx.listener(|this, _, _, cx| this.step_time(-1, cx))),
                        )
                        .child(
                            Label::new(time_badge)
                                .text_xs()
                                .font_family(SharedString::from("monospace"))
                                .text_color(ConsoleColors::to_rgb(colors.muted)),
                        )
                        .child(
                            Button::new("time-next")
                                .label(t("action.time_next", locale))
                                .on_click(cx.listener(|this, _, _, cx| this.step_time(1, cx))),
                        )
                        .child(
                            Button::new("time-play")
                                .label(play_label)
                                .when(playing, |b| b.primary())
                                .on_click(cx.listener(|this, _, _, cx| this.toggle_play(cx))),
                        )
                        .child(
                            Button::new("export")
                                .label(t("action.export", locale))
                                .icon(IconName::HardDrive)
                                .dropdown_caret(true)
                                .dropdown_menu({
                                    let app = app.clone();
                                    move |menu, _, _| {
                                        menu.item(
                                            PopupMenuItem::new(t("export.csv", locale)).on_click({
                                                let app = app.clone();
                                                move |_, _, cx| {
                                                    app.update(cx, |this, cx| this.export_csv(cx));
                                                }
                                            }),
                                        )
                                        .item(
                                            PopupMenuItem::new(t("export.image", locale)).on_click({
                                                let app = app.clone();
                                                move |_, _, cx| {
                                                    app.update(cx, |this, cx| this.export_png(cx));
                                                }
                                            }),
                                        )
                                    }
                                }),
                        ),
                ),
        )
        .when(compare_mode && !plot_titles.is_empty(), |el| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(div().flex_1())
                            .child(
                                Button::new("compare-link-time")
                                    .label(if compare_link_time {
                                        t("compare.link_time_on", locale)
                                    } else {
                                        t("compare.link_time_off", locale)
                                    })
                                    .when(compare_link_time, |b| b.primary())
                                    .when(!compare_link_time, |b| b.ghost())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.compare.link_time = !this.compare.link_time;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        // Left | Right side-by-side; only picker buttons wrap inside each column.
                        div()
                            .flex()
                            .flex_row()
                            .flex_nowrap()
                            .items_start()
                            .gap_3()
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_start()
                                    .gap_2()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .flex_none()
                                            .whitespace_nowrap()
                                            .pt_1()
                                            .child(
                                                Label::new(t("compare.left", locale))
                                                    .text_xs()
                                                    .font_semibold()
                                                    .text_color(ConsoleColors::to_rgb(
                                                        colors.muted,
                                                    )),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .flex_wrap()
                                            .gap_1()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .children(plot_titles.iter().map(|(id, title)| {
                                                let selected =
                                                    compare_left_id.as_ref() == Some(id);
                                                let id = id.clone();
                                                Button::new(format!("compare-left-{id}"))
                                                    .label(title.clone())
                                                    .when(selected, |b| b.primary())
                                                    .when(!selected, |b| b.ghost())
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.compare.left_plot_id =
                                                            Some(id.clone());
                                                        this.interaction.view = None;
                                                        this.rebuild_compare(cx);
                                                    }))
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_start()
                                    .gap_2()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .flex_none()
                                            .whitespace_nowrap()
                                            .pt_1()
                                            .child(
                                                Label::new(t("compare.right", locale))
                                                    .text_xs()
                                                    .font_semibold()
                                                    .text_color(ConsoleColors::to_rgb(
                                                        colors.muted,
                                                    )),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .flex_wrap()
                                            .gap_1()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .children(plot_titles.iter().map(|(id, title)| {
                                                let selected =
                                                    compare_right_id.as_ref() == Some(id);
                                                let id = id.clone();
                                                Button::new(format!("compare-right-{id}"))
                                                    .label(title.clone())
                                                    .when(selected, |b| b.primary())
                                                    .when(!selected, |b| b.ghost())
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.compare.right_plot_id =
                                                            Some(id.clone());
                                                        this.rebuild_compare(cx);
                                                    }))
                                            })),
                                    ),
                            ),
                    ),
            )
        })
        .when(compare_mode && plot_titles.is_empty(), |el| {
            el.child(
                div()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        Label::new(t("compare.empty", locale))
                            .text_sm()
                            .text_color(ConsoleColors::to_rgb(colors.muted)),
                    ),
            )
        })
        .child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .p_4()
                .gap_3()
                .child(plot_surface(
                    locale,
                    colors,
                    &format!("plot-frame-{plot_epoch}"),
                    plot_image,
                    true,
                    cx,
                ))
                .when(compare_mode, |el| {
                    el.child(plot_surface(
                        locale,
                        colors,
                        &format!("plot-frame-right-{plot_epoch}"),
                        plot_image_right,
                        false,
                        cx,
                    ))
                })
        )
        .when(!axis_caption.is_empty() || !probe.is_empty(), |el| {
            el.child(
                div()
                    .px_4()
                    .pb_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .rounded_lg()
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(ConsoleColors::to_rgb(if cx.theme().is_dark() {
                                colors.hero_a
                            } else {
                                colors.panel
                            }))
                            .when(!axis_caption.is_empty(), |box_| {
                                box_.child(
                                    div()
                                        .px_3()
                                        .py_1()
                                        .when(!probe.is_empty(), |r| {
                                            r.border_b_1().border_color(cx.theme().border)
                                        })
                                        .child(
                                            Label::new(axis_caption)
                                                .text_xs()
                                                .text_color(ConsoleColors::to_rgb(colors.muted)),
                                        ),
                                )
                            })
                            .when(!probe.is_empty(), |box_| {
                                box_.child(
                                    div()
                                        .h(px(28.))
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .px_3()
                                        .child(
                                            Label::new(probe)
                                                .text_xs()
                                                .font_family(SharedString::from("monospace"))
                                                .text_color(ConsoleColors::to_rgb(colors.muted)),
                                        ),
                                )
                            }),
                    ),
            )
        })
        .when(has_error, |el| {
            el.child(
                div()
                    .px_3()
                    .py_1()
                    .bg(rgb(0x3B1111))
                    .child(Label::new(error).text_xs().text_color(rgb(0xFFB4B4))),
            )
        }),
        )
        .when(!compare_mode && has_plot, |el| {
            el.child(plot_inspector_panel(locale, colors, inspector, cx))
        })
}

fn plot_surface(
    locale: Locale,
    colors: &ConsoleColors,
    frame_id: &str,
    plot_image: Option<Arc<RenderImage>>,
    interactive: bool,
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
    let frame_id = frame_id.to_string();
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .rounded_xl()
        .border_1()
        .border_color(cx.theme().border)
        .bg(ConsoleColors::to_rgb(if cx.theme().is_dark() {
            colors.hero_a
        } else {
            colors.panel
        }))
        .overflow_hidden()
        .child(
            div()
                .id(ElementId::Name(frame_id.into()))
                .flex_1()
                .min_h_0()
                .p_3()
                .when(interactive, |el| {
                    el.on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                        let pos = event.position;
                        let size = window.viewport_size();
                        let u = (f32::from(pos.x) / f32::from(size.width).max(1.0)).clamp(0.0, 1.0);
                        let v = (f32::from(pos.y) / f32::from(size.height).max(1.0)).clamp(0.0, 1.0);
                        // Shift+drag pans; otherwise hover/left-drag probes only.
                        if event.modifiers.shift && event.dragging() {
                            if let Some((lu, lv)) = this.pan_last {
                                this.pan_plot((u - lu) as f64, (lv - v) as f64, cx);
                            }
                            this.pan_last = Some((u, v));
                        } else {
                            this.pan_last = None;
                            this.probe_at_norm(u, v, cx);
                        }
                    }))
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                        let dy = match event.delta {
                            ScrollDelta::Pixels(p) => f32::from(p.y),
                            ScrollDelta::Lines(l) => l.y,
                        };
                        let factor: f64 = if dy < 0.0 {
                            0.9
                        } else if dy > 0.0 {
                            1.1
                        } else {
                            1.0
                        };
                        if (factor - 1.0).abs() > f64::EPSILON {
                            let pos = event.position;
                            let size = window.viewport_size();
                            let fx = (f32::from(pos.x) / f32::from(size.width).max(1.0)).clamp(0.0, 1.0)
                                as f64;
                            let fy = (f32::from(pos.y) / f32::from(size.height).max(1.0)).clamp(0.0, 1.0)
                                as f64;
                            this.zoom_plot(factor, fx, fy, cx);
                        }
                    }))
                })
                .child(match plot_image {
                    Some(image) => gpui_kit::img(image)
                        .object_fit(ObjectFit::Contain)
                        .size_full()
                        .into_any_element(),
                    None => div()
                        .flex()
                        .flex_col()
                        .size_full()
                        .items_center()
                        .justify_center()
                        .child(
                            Label::new(t("plot.empty", locale))
                                .text_sm()
                                .text_color(ConsoleColors::to_rgb(colors.muted)),
                        )
                        .into_any_element(),
                }),
        )
}

fn plot_kind_label(plot: &plot_core::PlotDocument, locale: Locale) -> String {
    if plot.vector_uv.is_some() || plot.style.title.starts_with("speed(") {
        return t("action.vector", locale);
    }
    match plot.kind {
        PlotKind::Line => t("action.line", locale),
        PlotKind::Scatter => t("action.scatter", locale),
        PlotKind::Heatmap => t("action.heatmap", locale),
        PlotKind::Contour => t("action.contour", locale),
    }
}

fn plot_tab_label(plot: &plot_core::PlotDocument, locale: Locale) -> String {
    let kind = plot_kind_label(plot, locale);
    let title = if plot.style.title.is_empty() {
        plot.variable.as_str()
    } else {
        plot.style.title.as_str()
    };
    format!("{kind} · {title}")
}

fn plot_inspector_panel(
    locale: Locale,
    colors: &ConsoleColors,
    model: InspectorModel<'_>,
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
    let InspectorModel {
        variable,
        plot,
        capability: plot_capability,
        dims,
        stats_text,
    } = model;
    let dim_lens: Vec<(String, usize)> = variable
        .map(|v| {
            v.dimensions
                .iter()
                .cloned()
                .zip(v.shape.iter().copied())
                .collect()
        })
        .unwrap_or_default();
    let is_heatmap = plot.is_some_and(|p| matches!(p.kind, PlotKind::Heatmap | PlotKind::Contour));
    let is_lineish = plot.is_some_and(|p| matches!(p.kind, PlotKind::Line | PlotKind::Scatter));
    let current_cmap = plot
        .map(|p| p.style.colormap.clone())
        .unwrap_or_else(|| "viridis".into());
    let current_kind = plot.map(|p| p.kind);
    let is_vector = plot.is_some_and(|p| p.style.title.starts_with("speed("));
    let app = cx.entity();
    let type_label = if is_vector {
        t("action.vector", locale)
    } else {
        match current_kind {
            Some(PlotKind::Line) => t("action.line", locale),
            Some(PlotKind::Scatter) => t("action.scatter", locale),
            Some(PlotKind::Heatmap) => t("action.heatmap", locale),
            Some(PlotKind::Contour) => t("action.contour", locale),
            None => t("plot.type", locale),
        }
    };
    let cmap_label = CURATED_COLORMAPS
        .iter()
        .find(|(id, _)| *id == current_cmap)
        .map(|(_, label)| (*label).to_string())
        .unwrap_or_else(|| current_cmap.clone());
    let free_axis = plot
        .and_then(|p| p.x_dim.clone())
        .or_else(|| {
            dims.iter()
                .find(|(_, s)| !s.reduces())
                .map(|(n, _)| n.clone())
        });
    let y_label = format!(
        "{} · {}",
        t("plot.y_axis", locale),
        plot.map(|p| p.variable.as_str()).unwrap_or("—")
    );

    div()
        .id("inspector-rail")
        .flex()
        .flex_col()
        .w(px(300.))
        .min_h_0()
        .overflow_y_scroll()
        .overflow_x_hidden()
        .border_l_1()
        .border_color(cx.theme().border)
        .bg(ConsoleColors::to_rgb(colors.panel))
        .child(rail_label(t("panel.inspector", locale), colors))
        .child(
            div().flex().flex_col().gap_1().p_3().children(
                variable
                    .map(|v| {
                        vec![
                            format!("{}  {}", t("meta.name", locale), v.name),
                            format!("{}  {}", t("meta.dtype", locale), v.dtype),
                            format!("{}  {:?}", t("meta.shape", locale), v.shape),
                            format!(
                                "{}  {}",
                                t("meta.units", locale),
                                v.units.clone().unwrap_or_else(|| "—".into())
                            ),
                            format!("{}  {:?}", t("meta.fill", locale), v.fill_value),
                            format!("{}  {:?}", t("meta.scale", locale), v.scale_factor),
                            format!("{}  {:?}", t("meta.offset", locale), v.add_offset),
                        ]
                    })
                    .unwrap_or_else(|| vec![t("none", locale)])
                    .into_iter()
                    .enumerate()
                    .map(|(i, line)| {
                        Label::new(line)
                            .id(ElementId::Name(format!("inspector-meta-{i}").into()))
                            .text_xs()
                            .font_family(SharedString::from("monospace"))
                    }),
            ),
        )
        .child(rail_label(t("panel.stats", locale), colors))
        .child(
            div().p_3().child(
                Label::new(if stats_text.is_empty() {
                    t("stats.empty", locale)
                } else {
                    stats_text.to_string()
                })
                .text_xs()
                .font_family(SharedString::from("monospace"))
                .text_color(ConsoleColors::to_rgb(colors.muted)),
            ),
        )
        .when(plot.is_some(), |el| {
            el.child(rail_label(t("panel.plot", locale), colors)).child(
                div().p_3().child(
                    Button::new("chart-type")
                        .label(type_label.clone())
                        .dropdown_caret(true)
                        .dropdown_menu({
                            let app = app.clone();
                            move |menu, _, _| {
                                let mut menu = menu;
                                if plot_capability.one_d {
                                    menu = menu
                                        .item(
                                            PopupMenuItem::new(t("action.line", locale)).on_click({
                                                let app = app.clone();
                                                move |_, _, cx| {
                                                    app.update(cx, |this, cx| {
                                                        this.set_plot_kind(PlotKind::Line, cx);
                                                    });
                                                }
                                            }),
                                        )
                                        .item(
                                            PopupMenuItem::new(t("action.scatter", locale))
                                                .on_click({
                                                    let app = app.clone();
                                                    move |_, _, cx| {
                                                        app.update(cx, |this, cx| {
                                                            this.set_plot_kind(PlotKind::Scatter, cx);
                                                        });
                                                    }
                                                }),
                                        );
                                }
                                if plot_capability.two_d {
                                    menu = menu
                                        .item(
                                            PopupMenuItem::new(t("action.heatmap", locale))
                                                .on_click({
                                                    let app = app.clone();
                                                    move |_, _, cx| {
                                                        app.update(cx, |this, cx| {
                                                            this.set_plot_kind(PlotKind::Heatmap, cx);
                                                        });
                                                    }
                                                }),
                                        )
                                        .item(
                                            PopupMenuItem::new(t("action.contour", locale))
                                                .on_click({
                                                    let app = app.clone();
                                                    move |_, _, cx| {
                                                        app.update(cx, |this, cx| {
                                                            this.set_plot_kind(PlotKind::Contour, cx);
                                                        });
                                                    }
                                                }),
                                        );
                                }
                                if plot_capability.vector {
                                    menu = menu.item(
                                        PopupMenuItem::new(t("action.vector", locale)).on_click({
                                            let app = app.clone();
                                            move |_, _, cx| {
                                                app.update(cx, |this, cx| {
                                                    this.plot_vector_speed(cx);
                                                });
                                            }
                                        }),
                                    );
                                }
                                menu
                            }
                        }),
                ),
            )
        })
        .when(is_heatmap, |el| {
            el.child(rail_label(t("plot.colormap", locale), colors)).child(
                div().p_3().child(
                    Button::new("colormap-select")
                        .label(cmap_label.clone())
                        .dropdown_caret(true)
                        .dropdown_menu({
                            let app = app.clone();
                            move |menu, _, _| {
                                let mut menu = menu;
                                for (id, label) in CURATED_COLORMAPS {
                                    let id = (*id).to_string();
                                    let label = *label;
                                    let app = app.clone();
                                    menu = menu.item(PopupMenuItem::new(label).on_click(
                                        move |_, _, cx| {
                                            app.update(cx, |this, cx| {
                                                this.set_colormap(&id, cx);
                                            });
                                        },
                                    ));
                                }
                                menu
                            }
                        }),
                ),
            )
        })
        .when(is_lineish, |el| {
            el
                .child(rail_label(t("plot.x_axis", locale), colors))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .p_3()
                        .children(dim_lens.iter().map(|(name, _)| {
                            let name = name.clone();
                            let selected = free_axis.as_deref() == Some(name.as_str());
                            Button::new(format!("xaxis-{name}"))
                                .label(name.clone())
                                .when(selected, |b| b.primary())
                                .when(!selected, |b| b.ghost())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_line_axis_dim(&name, cx);
                                }))
                        })),
                )
                .child(
                    div().px_3().pb_2().child(
                        Label::new(y_label)
                            .text_xs()
                            .text_color(ConsoleColors::to_rgb(colors.muted)),
                    ),
                )
        })
        .child(rail_label(t("panel.slice", locale), colors))
        .child(
            div().flex().flex_col().gap_1().p_3().children(
                if dims.is_empty() {
                    vec![Label::new(t("none", locale)).text_xs().into_any_element()]
                } else {
                    dims.iter()
                        .map(|(name, sel)| {
                            let len = dim_lens
                                .iter()
                                .find(|(n, _)| n == name)
                                .map(|(_, l)| *l)
                                .unwrap_or(1);
                            match sel {
                                DimSel::All { stride } => {
                                    let dim = name.clone();
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap_1()
                                        .px_2()
                                        .py_1()
                                        .rounded_md()
                                        .bg(ConsoleColors::to_rgb(colors.canvas))
                                        .child(
                                            Button::new(format!("dim-mode-{name}"))
                                                .label(format!(
                                                    "{name}: {} /{stride}",
                                                    t("slice.all", locale)
                                                ))
                                                .ghost()
                                                .on_click({
                                                    let dim = dim.clone();
                                                    cx.listener(move |this, _, _, cx| {
                                                        this.cycle_dim(&dim, cx);
                                                    })
                                                }),
                                        )
                                        .into_any_element()
                                }
                                DimSel::Index(i) => {
                                    let dim = name.clone();
                                    let idx = *i;
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap_1()
                                        .px_2()
                                        .py_1()
                                        .rounded_md()
                                        .bg(ConsoleColors::to_rgb(colors.canvas))
                                        .child(
                                            Button::new(format!("dim-mode-{name}"))
                                                .label(format!("{name}:"))
                                                .ghost()
                                                .on_click({
                                                    let dim = dim.clone();
                                                    cx.listener(move |this, _, _, cx| {
                                                        this.cycle_dim(&dim, cx);
                                                    })
                                                }),
                                        )
                                        .child(
                                            Button::new(format!("dim-prev-{name}"))
                                                .label("◀")
                                                .ghost()
                                                .disabled(idx == 0)
                                                .on_click({
                                                    let dim = dim.clone();
                                                    cx.listener(move |this, _, _, cx| {
                                                        this.set_dim_index(
                                                            &dim,
                                                            idx.saturating_sub(1),
                                                            cx,
                                                        );
                                                    })
                                                }),
                                        )
                                        .child(
                                            Label::new(format!("{idx}/{len}"))
                                                .id(ElementId::Name(format!("slice-idx-{name}").into()))
                                                .text_xs()
                                                .font_family(SharedString::from("monospace")),
                                        )
                                        .child(
                                            Button::new(format!("dim-next-{name}"))
                                                .label("▶")
                                                .ghost()
                                                .disabled(idx + 1 >= len)
                                                .on_click({
                                                    let dim = dim.clone();
                                                    cx.listener(move |this, _, _, cx| {
                                                        this.set_dim_index(&dim, idx + 1, cx);
                                                    })
                                                }),
                                        )
                                        .into_any_element()
                                }
                                DimSel::Range { start, end, stride } => {
                                    let dim = name.clone();
                                    let start = *start;
                                    let end = *end;
                                    let stride = *stride;
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .px_2()
                                        .py_1()
                                        .rounded_md()
                                        .bg(ConsoleColors::to_rgb(colors.canvas))
                                        .child(
                                            Button::new(format!("dim-mode-{name}"))
                                                .label(format!(
                                                    "{name}: [{start},{end}) /{stride}"
                                                ))
                                                .ghost()
                                                .on_click({
                                                    let dim = dim.clone();
                                                    cx.listener(move |this, _, _, cx| {
                                                        this.cycle_dim(&dim, cx);
                                                    })
                                                }),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_row()
                                                .gap_1()
                                                .child(
                                                    Button::new(format!("rng-s-{name}"))
                                                        .label("s◀")
                                                        .ghost()
                                                        .on_click({
                                                            let dim = dim.clone();
                                                            cx.listener(move |this, _, _, cx| {
                                                                this.nudge_range(
                                                                    &dim, "start", -1, cx,
                                                                );
                                                            })
                                                        }),
                                                )
                                                .child(
                                                    Button::new(format!("rng-s2-{name}"))
                                                        .label("s▶")
                                                        .ghost()
                                                        .on_click({
                                                            let dim = dim.clone();
                                                            cx.listener(move |this, _, _, cx| {
                                                                this.nudge_range(
                                                                    &dim, "start", 1, cx,
                                                                );
                                                            })
                                                        }),
                                                )
                                                .child(
                                                    Button::new(format!("rng-e-{name}"))
                                                        .label("e◀")
                                                        .ghost()
                                                        .on_click({
                                                            let dim = dim.clone();
                                                            cx.listener(move |this, _, _, cx| {
                                                                this.nudge_range(
                                                                    &dim, "end", -1, cx,
                                                                );
                                                            })
                                                        }),
                                                )
                                                .child(
                                                    Button::new(format!("rng-e2-{name}"))
                                                        .label("e▶")
                                                        .ghost()
                                                        .on_click({
                                                            let dim = dim.clone();
                                                            cx.listener(move |this, _, _, cx| {
                                                                this.nudge_range(
                                                                    &dim, "end", 1, cx,
                                                                );
                                                            })
                                                        }),
                                                )
                                                .child(
                                                    Button::new(format!("rng-st-{name}"))
                                                        .label("str+")
                                                        .ghost()
                                                        .on_click({
                                                            let dim = dim.clone();
                                                            cx.listener(move |this, _, _, cx| {
                                                                this.nudge_range(
                                                                    &dim, "stride", 1, cx,
                                                                );
                                                            })
                                                        }),
                                                ),
                                        )
                                        .into_any_element()
                                }
                            }
                        })
                        .collect()
                },
            ),
        )
        .child(rail_label(t("panel.active_plot", locale), colors))
        .child(
            div().p_3().child(
                Label::new(
                    plot.map(|p| {
                        format!(
                            "{} · t={} · {}",
                            plot_tab_label(p, locale),
                            p.time_index,
                            p.style.colormap
                        )
                    })
                    .unwrap_or_else(|| t("none", locale)),
                )
                .text_xs()
                .font_family(SharedString::from("monospace")),
            ),
        )
}

fn status_bar(
    locale: Locale,
    status: &str,
    error: &SharedString,
    colors: &ConsoleColors,
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .px_3()
        .py_1()
        .border_t_1()
        .border_color(cx.theme().border)
        .bg(ConsoleColors::to_rgb(colors.panel))
        .child(
            div()
                .w(px(7.))
                .h(px(7.))
                .rounded_full()
                .bg(colors.accent_rgb())
                .mr_2(),
        )
        .child(Label::new(status.to_string()).text_xs())
        .when(!error.is_empty(), |el| {
            el.child(div().w(px(10.))).child(
                Label::new(error.clone())
                    .text_xs()
                    .text_color(rgb(0xE11D48)),
            )
        })
        .child(div().flex_1())
        .child(
            Label::new(t("status.formats", locale))
                .text_xs()
                .font_family(SharedString::from("monospace"))
                .text_color(ConsoleColors::to_rgb(colors.muted)),
        )
}

fn settings_overlay(
    locale: Locale,
    language_pref: LanguagePreference,
    theme_pref: ThemePreference,
    colors: &ConsoleColors,
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(hsla(0., 0., 0., 0.5))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.settings_open = false;
                cx.notify();
            }),
        )
        .child(
            div()
                .w(px(460.))
                .flex()
                .flex_col()
                .gap_3()
                .p_5()
                .rounded_xl()
                .border_1()
                .border_color(cx.theme().border)
                .bg(ConsoleColors::to_rgb(colors.panel))
                .shadow_lg()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .child(
                            Label::new(t("settings.title", locale))
                                .font_semibold()
                                .text_lg(),
                        )
                        .child(div().flex_1())
                        .child(
                            Button::new("settings-close")
                                .label(t("action.close", locale))
                                .ghost()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.settings_open = false;
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    Label::new(t("settings.language", locale))
                        .text_xs()
                        .font_semibold()
                        .text_color(ConsoleColors::to_rgb(colors.muted)),
                )
                .child(
                    div().flex().flex_row().gap_2().children(
                        LanguagePreference::all().into_iter().map(|pref| {
                            let selected = language_pref == pref;
                            Button::new(format!("lang-{pref:?}"))
                                .label(pref.option_label(locale))
                                .when(selected, |b| b.primary())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_language(pref, cx);
                                }))
                        }),
                    ),
                )
                .child(
                    Label::new(t("settings.theme", locale))
                        .text_xs()
                        .font_semibold()
                        .text_color(ConsoleColors::to_rgb(colors.muted)),
                )
                .child(
                    div().flex().flex_row().gap_2().children(
                        ThemePreference::all().into_iter().map(|pref| {
                            let selected = theme_pref == pref;
                            Button::new(format!("theme-{pref:?}"))
                                .label(pref.option_label(locale))
                                .when(selected, |b| b.primary())
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.set_theme(pref, window, cx);
                                }))
                        }),
                    ),
                )
                .child(
                    div()
                        .mt_2()
                        .pt_3()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            Label::new(t("settings.about", locale))
                                .text_xs()
                                .font_semibold()
                                .text_color(colors.accent_rgb()),
                        )
                        .child(
                            Label::new(format!(
                                "{}: {} {}",
                                t("settings.version", locale),
                                APP_NAME,
                                APP_VERSION
                            ))
                            .text_sm()
                            .font_family(SharedString::from("monospace")),
                        )
                        .child(
                            Label::new(format!(
                                "{}: {}",
                                t("settings.license", locale),
                                APP_LICENSE
                            ))
                            .text_sm()
                            .font_family(SharedString::from("monospace")),
                        )
                        .child(
                            Label::new(format!(
                                "{}: {}",
                                t("settings.formats", locale),
                                t("status.formats", locale)
                            ))
                            .text_sm(),
                        )
                        .child(
                            Label::new(format!(
                                "{}: Rust · GPUI Kit · Plot Engine",
                                t("settings.stack", locale)
                            ))
                            .text_sm()
                            .text_color(ConsoleColors::to_rgb(colors.muted)),
                        ),
                ),
        )
}
