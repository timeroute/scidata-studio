use std::any::Any;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use app_core::{AppSession, RecentEntry, RecentKind};
use data_core::{DataArray, DatasetId, DimSel, VariableMetadata};
use data_processing::ArrayStats;
use gpui_kit::component::{
    ActiveTheme, Disableable as _, IconName, StyledExt as _, Theme, ThemeMode,
    button::{Button, ButtonVariants as _},
    clipboard::Clipboard,
    input::{Input, InputEvent, InputState},
    label::Label,
    menu::{DropdownMenu as _, PopupMenuItem},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use image::{Rgba, RgbaImage};
use plot_core::{CURATED_COLORMAPS, PlotKind, packing_legend, sync_axes_from_array};
use plot_heatmap::HeatmapPlot;
use plot_interaction::{InteractionState, ViewTransform};
use plot_line::LinePlot;
use render_api::PlotRenderer;
use smallvec::smallvec;
use ui_shell::{
    APP_LICENSE, APP_NAME, APP_VERSION, LanguagePreference, Locale, ThemePreference, resolve_locale,
    t,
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
    /// Cross-file plot picker / compare surface.
    Compare,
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

pub struct StudioApp {
    session: AppSession,
    selected_dataset: Option<DatasetId>,
    selected_variable: Option<String>,
    /// Open editor tabs (file / plot / compare).
    tabs: Vec<ContentTab>,
    active_tab: Option<usize>,
    /// Expanded connection nodes in the sidebar tree.
    expanded_datasets: HashSet<DatasetId>,
    settings_open: bool,
    path_dialog_open: bool,
    path_input: Entity<InputState>,
    connection_filter: Entity<InputState>,
    plot_image: Option<Arc<RenderImage>>,
    plot_size: (u32, u32),
    last_array: Option<DataArray>,
    interaction: InteractionState,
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
        let language_pref = LanguagePreference::System;
        let theme_pref = ThemePreference::System;
        let locale = resolve_locale(language_pref);

        let mut session = AppSession::new();
        session.set_status(t("status.ready", locale));

        let path_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t("path.placeholder", locale))
        });
        let connection_filter = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t("connections.filter", locale))
        });

        let mut app = Self {
            session,
            selected_dataset: None,
            selected_variable: None,
            tabs: Vec::new(),
            active_tab: None,
            expanded_datasets: HashSet::new(),
            settings_open: false,
            path_dialog_open: false,
            path_input,
            connection_filter,
            plot_image: None,
            plot_size: (960, 640),
            last_array: None,
            interaction: InteractionState::default(),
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
        self.apply_theme(Some(window), cx);
        if self.session.active_plot().is_some() {
            self.rebuild_plot(cx);
        } else {
            cx.notify();
        }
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
                let rendered = if render_as_line {
                    // Keep document kind; temporarily render with line geometry.
                    let mut line_doc = plot.clone();
                    if collapsed_heatmap {
                        line_doc.kind = PlotKind::Line;
                    }
                    LinePlot::render_with_view(&line_doc, &array, w, h, view)
                } else {
                    HeatmapPlot::render_with_view(&plot, &array, w, h, view)
                };
                let fb = rendered.framebuffer();
                let mut imgbuf = RgbaImage::new(fb.width, fb.height);
                for (i, px) in fb.pixels.iter().enumerate() {
                    let x = (i as u32) % fb.width;
                    let y = (i as u32) / fb.width;
                    imgbuf.put_pixel(x, y, Rgba([px.r, px.g, px.b, px.a]));
                }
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
                if let Some((ny, nx, _)) = array.as_2d() {
                    self.probe_text = format!(
                        "{} · {}×{} · {} · t={} · {range}{units}{pack}",
                        plot.style.title,
                        ny,
                        nx,
                        plot.kind.as_str(),
                        plot.time_index,
                    )
                    .into();
                } else if collapsed_heatmap {
                    self.probe_text = format!(
                        "{} · {} · t={} · {} · {}{pack}",
                        plot.style.title,
                        t("plot.collapsed_1d", self.locale),
                        plot.time_index,
                        units,
                        format!("len {}", array.len()),
                    )
                    .into();
                } else {
                    self.probe_text = format!(
                        "{} · len {} · {} · t={} · {units}{pack}",
                        plot.style.title,
                        array.len(),
                        plot.kind.as_str(),
                        plot.time_index,
                    )
                    .into();
                }
                self.session.set_status(format!(
                    "{} · {} · t={}",
                    plot.kind.as_str(),
                    plot.style.title,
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
        self.rebuild_plot(cx);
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
        self.interaction.view = None;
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
        self.interaction.view = None;
        self.rebuild_plot(cx);
    }

    fn save_workspace(&mut self, cx: &mut Context<Self>) {
        let locale = self.locale;
        let Some(path) =
            file_pick::pick_save_file(&t("action.save_workspace", locale), "workspace.json")
        else {
            return;
        };
        let selected_path = self
            .selected_dataset
            .and_then(|id| self.session.dataset(id).map(|d| d.source.clone()));
        match self.session.save_workspace(
            &path,
            selected_path,
            self.selected_variable.clone(),
        ) {
            Ok(()) => self.session.set_status(format!(
                "{} {}",
                t("status.workspace_saved", locale),
                path.display()
            )),
            Err(err) => self.error = format!("{err:#}").into(),
        }
        cx.notify();
    }

    fn open_workspace(&mut self, cx: &mut Context<Self>) {
        let locale = self.locale;
        let Some(path) = file_pick::pick_workspace_file(&t("action.open_workspace", locale)) else {
            return;
        };
        self.open_workspace_path(&path, cx);
    }

    fn open_workspace_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        match self.session.load_workspace_file(path) {
            Ok((ds, var)) => {
                self.selected_dataset = ds;
                self.selected_variable = var;
                self.interaction = InteractionState::default();
                self.prune_tabs();
                // Open a file tab for the selected dataset; plot tabs for restored plots.
                if let Some(id) = ds {
                    self.open_file_tab(id, false, cx);
                }
                let plot_ids: Vec<String> =
                    self.session.plots().iter().map(|p| p.id.clone()).collect();
                for pid in plot_ids {
                    self.open_plot_tab(&pid, false, cx);
                }
                if self.session.active_plot().is_some() {
                    if let Some(p) = self.session.active_plot() {
                        let id = p.id.clone();
                        self.open_plot_tab(&id, true, cx);
                    } else {
                        self.rebuild_plot(cx);
                    }
                } else {
                    cx.notify();
                }
            }
            Err(err) => {
                self.error = format!("{err:#}").into();
                cx.notify();
            }
        }
    }

    fn open_recent(&mut self, entry: RecentEntry, window: &mut Window, cx: &mut Context<Self>) {
        match entry.kind {
            RecentKind::Workspace => self.open_workspace_path(&entry.path, cx),
            RecentKind::File => {
                if entry.path.exists() {
                    self.open_path(&entry.path, cx);
                } else {
                    self.error = format!(
                        "{}: {}",
                        t("error.recent_missing", self.locale),
                        entry.path.display()
                    )
                    .into();
                    let _ = window;
                    cx.notify();
                }
            }
        }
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
        self.expanded_datasets.insert(id);
        self.selected_variable = self
            .session
            .dataset(id)
            .and_then(|d| d.variables().first().map(|v| v.name.clone()));
        cx.notify();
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
        self.activate_tab_context(cx);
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
                    if let Some(p) = self.session.active_plot() {
                        if let Ok(u) = Uuid::parse_str(&p.dataset_id) {
                            self.selected_dataset = Some(DatasetId(u));
                            self.selected_variable = Some(p.variable.clone());
                        }
                    }
                    self.interaction.view = None;
                    self.rebuild_plot(cx);
                } else {
                    cx.notify();
                }
            }
            ContentTab::Compare => {
                if self.session.active_plot().is_some() {
                    self.rebuild_plot(cx);
                } else {
                    self.plot_image = None;
                    cx.notify();
                }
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
                .map(|p| format!("{} · {}", p.kind.as_str(), p.style.title))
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

    fn close_active_workspace(&mut self, cx: &mut Context<Self>) {
        if self.session.close_active_workspace() > 0 {
            self.after_close(cx);
        } else {
            self.error = t("error.no_workspace", self.locale).into();
            cx.notify();
        }
    }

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
        let vars: Vec<String> = self
            .session
            .dataset(ds)
            .map(|d| d.variables().into_iter().map(|v| v.name.clone()).collect())
            .unwrap_or_default();
        let u = vars
            .iter()
            .find(|n| {
                let l = n.to_ascii_lowercase();
                l.contains("u10") || l == "u" || l.ends_with("_u")
            })
            .cloned();
        let v = vars
            .iter()
            .find(|n| {
                let l = n.to_ascii_lowercase();
                l.contains("v10") || l == "v" || l.ends_with("_v")
            })
            .cloned();
        let (Some(u), Some(v)) = (u, v) else {
            self.error = t("error.need_uv", locale).into();
            cx.notify();
            return;
        };
        match self.session.create_vector_speed_plot(ds, &u, &v) {
            Ok(idx) => {
                let plot_id = self
                    .session
                    .plots()
                    .get(idx)
                    .map(|p| p.id.clone())
                    .unwrap_or_default();
                self.interaction.view = None;
                self.open_plot_tab(&plot_id, true, cx);
            }
            Err(err) => {
                self.error = format!("{err:#}").into();
                cx.notify();
            }
        }
    }

    fn open_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // One "Open file" action: dialog allows multi-select (no separate Open many).
        let title = t("action.open", self.locale);
        match file_pick::pick_open_files(&title) {
            PickOutcomeMulti::Paths(paths) => self.open_paths(&paths, cx),
            PickOutcomeMulti::Cancelled => {}
            PickOutcomeMulti::Unavailable(reason) => {
                tracing::warn!(%reason, "file dialog unavailable");
                self.error = t("error.dialog_unavailable", self.locale).into();
                self.show_path_dialog(window, cx);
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
            self.select_connection(id, cx);
            self.probe_text = t("plot.probe_hint", self.locale).into();
            self.error = "".into();
            // Connections appear in the sidebar; open an editor tab only on double-click.
        }
        if !errors.is_empty() {
            self.error = errors.join("\n").into();
        }
        cx.notify();
    }

    fn show_path_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.path_dialog_open = true;
        self.path_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
        });
        cx.notify();
    }

    fn open_path_from_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.path_input.read(cx).value().to_string();
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            self.error = t("error.empty_path", self.locale).into();
            cx.notify();
            return;
        }
        let path = PathBuf::from(trimmed);
        self.path_dialog_open = false;
        self.path_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
        });
        self.open_path(&path, cx);
    }

    fn open_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        match self.session.open_path(path) {
            Ok(id) => {
                self.select_connection(id, cx);
                self.path_dialog_open = false;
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
        match self.session.create_plot_for_variable(ds, &var, kind) {
            Ok(idx) => {
                let plot_id = self
                    .session
                    .plots()
                    .get(idx)
                    .map(|p| p.id.clone())
                    .unwrap_or_default();
                self.interaction.view = None;
                self.open_plot_tab(&plot_id, true, cx);
            }
            Err(err) => {
                self.error = format!("{err:#}").into();
                cx.notify();
            }
        }
    }

    fn step_time(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(plot) = self.session.active_plot().cloned() else {
            return;
        };
        let ds_id = Uuid::parse_str(&plot.dataset_id).ok().map(DatasetId);
        let time_len = ds_id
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
            .max(1);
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
        self.rebuild_plot(cx);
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
        let ok = if let Some(rgba) = RgbaImage::from_raw(w, h, bytes.to_vec()) {
            rgba.save(&path).is_ok()
        } else {
            self.session.export_plot_png(bytes, w, h, &path).is_ok()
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
        let path_dialog_open = self.path_dialog_open;
        let path_input = self.path_input.clone();
        let empty = self.session.datasets().is_empty();
        let recent: Vec<RecentEntry> = self.session.recent().to_vec();
        let has_workspace = self.session.active_workspace().is_some();
        let workspace_label = self
            .session
            .active_workspace()
            .and_then(|p| p.file_name().and_then(|s| s.to_str()).map(|s| s.to_string()));
        let tabs: Vec<(ContentTab, String)> = self
            .tabs
            .iter()
            .map(|tab| (tab.clone(), self.tab_title(tab)))
            .collect();
        let active_tab = self.active_tab;

        let selected_ds = self.selected_dataset;
        let selected_var = self.selected_variable.clone();
        let filter_q = self
            .connection_filter
            .read(cx)
            .value()
            .to_string()
            .to_ascii_lowercase();
        let connection_filter = self.connection_filter.clone();
        type ConnVar = (String, String, String);
        type ConnNode = (DatasetId, String, String, bool, Vec<ConnVar>);
        let connections: Vec<ConnNode> = self
            .session
            .datasets()
            .into_iter()
            .filter(|d| {
                filter_q.is_empty()
                    || d.name.to_ascii_lowercase().contains(&filter_q)
                    || d.format.to_string().to_ascii_lowercase().contains(&filter_q)
            })
            .map(|d| {
                let expanded = self.expanded_datasets.contains(&d.id);
                let vars = if expanded {
                    d.variables()
                        .into_iter()
                        .map(|v| {
                            (
                                v.name.clone(),
                                v.display_name().to_string(),
                                format!("{:?} {}", v.shape, v.units.clone().unwrap_or_default()),
                            )
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                (d.id, d.name.clone(), d.format.to_string(), expanded, vars)
            })
            .collect();
        let plot_image = self.plot_image.clone();
        let status = self.session.status().to_string();
        let error = self.error.clone();
        let probe = self.probe_text.clone();
        let axis_caption = self.axis_caption.clone();
        let stats_text = self.stats_text.clone();
        let playing = self.interaction.playing;
        let plot_titles: Vec<(String, String)> = self
            .session
            .plots()
            .iter()
            .map(|p| {
                let ds_name = Uuid::parse_str(&p.dataset_id)
                    .ok()
                    .map(DatasetId)
                    .and_then(|id| self.session.dataset(id).map(|d| d.name.clone()))
                    .unwrap_or_else(|| "…".into());
                (
                    p.id.clone(),
                    format!("{} · {} · {}", ds_name, p.kind.as_str(), p.style.title),
                )
            })
            .collect();
        let active_plot_index = self.session.active_plot_index();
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
            .child(chrome_bar(locale, empty, has_workspace, &colors, cx))
            .child(workbench(
                locale,
                &colors,
                &connections,
                connection_filter,
                selected_ds,
                selected_var.as_deref(),
                dataset_summary,
                variable_meta.as_ref(),
                plot_image,
                plot_epoch,
                probe,
                axis_caption,
                stats_text,
                playing,
                &tabs,
                active_tab,
                &plot_titles,
                active_plot_index,
                error.clone(),
                active_plot.as_ref(),
                &dims,
                has_workspace,
                workspace_label.as_deref(),
                &recent,
                empty,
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
            .when(path_dialog_open, |el| {
                el.child(path_overlay(locale, path_input, &colors, cx))
            })
    }
}

fn chrome_bar(
    locale: Locale,
    empty: bool,
    has_workspace: bool,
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
                .icon(IconName::Plus)
                .ghost()
                .on_click(cx.listener(|this, _, window, cx| this.open_file(window, cx))),
        )
        .child(
            Button::new("open-workspace")
                .label(t("action.open_workspace", locale))
                .icon(IconName::FolderOpen)
                .ghost()
                .on_click(cx.listener(|this, _, _, cx| this.open_workspace(cx))),
        )
        .child(
            Button::new("open-path")
                .label(t("action.path", locale))
                .ghost()
                .on_click(cx.listener(|this, _, window, cx| {
                    this.show_path_dialog(window, cx);
                })),
        )
        .when(!empty, |el| {
            el.child(
                Button::new("save-workspace")
                    .label(t("action.save_workspace", locale))
                    .icon(IconName::HardDrive)
                    .ghost()
                    .on_click(cx.listener(|this, _, _, cx| this.save_workspace(cx))),
            )
            .child(
                Button::new("close-all")
                    .label(t("action.close_all", locale))
                    .ghost()
                    .on_click(cx.listener(|this, _, _, cx| this.close_all(cx))),
            )
            .when(has_workspace, |el| {
                el.child(
                    Button::new("close-workspace")
                        .label(t("action.close_workspace", locale))
                        .ghost()
                        .on_click(cx.listener(|this, _, _, cx| this.close_active_workspace(cx))),
                )
            })
        })
        .child(div().flex_1())
        .child(
            Label::new(APP_NAME)
                .text_xs()
                .font_semibold()
                .text_color(ConsoleColors::to_rgb(colors.muted)),
        )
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

fn workbench(
    locale: Locale,
    colors: &ConsoleColors,
    connections: &[(DatasetId, String, String, bool, Vec<(String, String, String)>)],
    connection_filter: Entity<InputState>,
    selected_ds: Option<DatasetId>,
    selected_var: Option<&str>,
    dataset_summary: Option<(String, String, String, usize)>,
    variable_meta: Option<&VariableMetadata>,
    plot_image: Option<Arc<RenderImage>>,
    plot_epoch: String,
    probe: SharedString,
    axis_caption: SharedString,
    stats_text: SharedString,
    playing: bool,
    tabs: &[(ContentTab, String)],
    active_tab: Option<usize>,
    plot_titles: &[(String, String)],
    active_plot_index: Option<usize>,
    error: SharedString,
    active_plot: Option<&plot_core::PlotDocument>,
    dims: &[(String, DimSel)],
    has_workspace: bool,
    workspace_label: Option<&str>,
    recent: &[RecentEntry],
    empty_session: bool,
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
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
        Some(ContentTab::Plot { .. }) => active_plot.map(|p| {
            format!("{} · {} · {}", p.kind.as_str(), p.variable, p.style.title)
        }),
        Some(ContentTab::Compare) => Some(t("tab.compare", locale).to_string()),
        None => None,
    };
    div()
        .flex()
        .flex_row()
        .flex_1()
        .min_h_0()
        .child(catalog_rail(
            locale,
            colors,
            connections,
            connection_filter,
            selected_ds,
            selected_var,
            has_workspace,
            workspace_label,
            empty_session,
            cx,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .when(!empty_session, |el| {
                    el.child(content_tab_bar(locale, colors, tabs, active_tab, cx))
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
                    Some(ContentTab::File { .. }) => inspect_pane(
                        locale,
                        colors,
                        dataset_summary,
                        variable_meta,
                        cx,
                    )
                    .into_any_element(),
                    Some(ContentTab::Plot { .. }) => visualize_pane(
                        locale,
                        colors,
                        plot_image,
                        plot_epoch,
                        probe,
                        axis_caption,
                        playing,
                        false,
                        plot_titles,
                        active_plot_index,
                        error,
                        active_plot.map(|p| p.time_index).unwrap_or(0),
                        active_plot.map(|p| p.kind),
                        active_plot.is_some_and(|p| p.style.title.starts_with("speed(")),
                        cx,
                    )
                    .into_any_element(),
                    Some(ContentTab::Compare) => visualize_pane(
                        locale,
                        colors,
                        plot_image,
                        plot_epoch,
                        probe,
                        axis_caption,
                        playing,
                        true,
                        plot_titles,
                        active_plot_index,
                        error,
                        active_plot.map(|p| p.time_index).unwrap_or(0),
                        active_plot.map(|p| p.kind),
                        active_plot.is_some_and(|p| p.style.title.starts_with("speed(")),
                        cx,
                    )
                    .into_any_element(),
                    None if empty_session => home_pane(locale, recent, colors, cx).into_any_element(),
                    None => editor_empty(locale, colors).into_any_element(),
                }),
        )
        .when(!empty_session, |el| {
            el.child(inspector_rail(
                locale,
                colors,
                variable_meta,
                active_plot,
                dims,
                stats_text,
                cx,
            ))
        })
}

fn catalog_rail(
    locale: Locale,
    colors: &ConsoleColors,
    connections: &[(DatasetId, String, String, bool, Vec<(String, String, String)>)],
    connection_filter: Entity<InputState>,
    selected_ds: Option<DatasetId>,
    selected_var: Option<&str>,
    has_workspace: bool,
    workspace_label: Option<&str>,
    empty_session: bool,
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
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
                .child(div().flex_1())
                .child(
                    Button::new("rail-add")
                        .icon(IconName::Plus)
                        .ghost()
                        .tooltip(t("action.open", locale))
                        .on_click(cx.listener(|this, _, window, cx| this.open_file(window, cx))),
                )
                .when(selected_ds.is_some(), |el| {
                    el.child(
                        Button::new("rail-remove")
                            .icon(IconName::Delete)
                            .ghost()
                            .tooltip(t("action.close_file", locale))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(id) = this.selected_dataset {
                                    this.close_dataset_id(id, cx);
                                }
                            })),
                    )
                })
                .when(has_workspace, |el| {
                    el.child(
                        Button::new("rail-close-ws")
                            .icon(IconName::Close)
                            .ghost()
                            .tooltip(t("action.close_workspace", locale))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.close_active_workspace(cx)
                            })),
                    )
                }),
        )
        .child(
            div()
                .px_2()
                .py_1p5()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(Input::new(&connection_filter).w_full()),
        )
        .when(has_workspace, |el| {
            el.child(
                Label::new(format!(
                    "{} · {}",
                    t("recent.workspace", locale),
                    workspace_label.unwrap_or("…")
                ))
                .text_xs()
                .px_3()
                .py_1()
                .text_color(ConsoleColors::to_rgb(colors.muted)),
            )
        })
        .when(empty_session, |el| {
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
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .p_1()
                .gap_0p5()
                .overflow_hidden()
                .children(connections.iter().flat_map(|(id, name, format, expanded, vars)| {
                    let id = *id;
                    let expanded = *expanded;
                    let selected = selected_ds == Some(id);
                    let mut rows = Vec::new();
                    rows.push(
                        div()
                            .id(ElementId::Name(format!("ds-{id}").into()))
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
                            .child(
                                div()
                                    .id(ElementId::Name(format!("ds-expand-{id}").into()))
                                    .cursor_pointer()
                                    .p_0p5()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.toggle_connection_expand(id, cx);
                                    }))
                                    .child(if expanded {
                                        IconName::ChevronDown
                                    } else {
                                        IconName::ChevronRight
                                    }),
                            )
                            .child(
                                div()
                                    .id(ElementId::Name(format!("ds-select-{id}").into()))
                                    .flex()
                                    .flex_row()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap_1()
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                                        this.select_connection(id, cx);
                                        if event.click_count() == 2 {
                                            this.open_file_tab(id, true, cx);
                                        }
                                    }))
                                    .child(IconName::FolderClosed)
                                    .child(
                                        Label::new(name.clone())
                                            .text_sm()
                                            .font_semibold(),
                                    )
                                    .child(div().flex_1())
                                    .child(format_pill(format.clone(), colors)),
                            )
                            .child(
                                Button::new(format!("close-ds-{id}"))
                                    .icon(IconName::Close)
                                    .ghost()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.close_dataset_id(id, cx);
                                    })),
                            )
                            .into_any_element(),
                    );
                    if expanded {
                        for (vname, long, shape) in vars {
                            let selected_v = selected_var == Some(vname.as_str());
                            let name_owned = vname.clone();
                            let long = long.clone();
                            let shape = shape.clone();
                            let vname = vname.clone();
                            rows.push(
                                div()
                                    .id(ElementId::Name(
                                        format!("var-{id}-{vname}").into(),
                                    ))
                                    .ml_4()
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .when(selected_v, |el| {
                                        el.bg(ConsoleColors::to_rgb(colors.accent_soft))
                                            .border_l_2()
                                            .border_color(colors.accent_rgb())
                                    })
                                    .hover(|el| {
                                        el.bg(
                                            ConsoleColors::to_rgb(colors.accent_soft).opacity(0.45),
                                        )
                                    })
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                                        this.selected_dataset = Some(id);
                                        this.selected_variable = Some(name_owned.clone());
                                        if event.click_count() == 2 {
                                            this.open_file_tab(id, true, cx);
                                        } else {
                                            cx.notify();
                                        }
                                    }))
                                    .child(Label::new(long).text_sm())
                                    .child(
                                        Label::new(format!("{vname}  {shape}"))
                                            .text_xs()
                                            .font_family(SharedString::from("monospace"))
                                            .text_color(ConsoleColors::to_rgb(colors.muted)),
                                    )
                                    .into_any_element(),
                            );
                        }
                    }
                    rows
                })),
        )
}

fn format_pill(format: String, colors: &ConsoleColors) -> impl IntoElement {
    div()
        .px_1p5()
        .py_0p5()
        .rounded_sm()
        .bg(ConsoleColors::to_rgb(colors.accent_soft))
        .child(
            Label::new(format)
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
                .text_xs()
                .font_semibold()
                .text_color(ConsoleColors::to_rgb(colors.muted)),
        )
}

fn content_tab_bar(
    locale: Locale,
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
                .flex()
                .flex_row()
                .flex_1()
                .min_w_0()
                .gap_0()
                .overflow_hidden()
                .children(tabs.iter().enumerate().map(|(i, (tab, title))| {
                    let selected = active_tab == Some(i);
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
                        .cursor_pointer()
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
                            Label::new(title.clone())
                                .text_sm()
                                .when(selected, |l| l.font_semibold()),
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
        .child(
            Button::new("open-compare-tab")
                .label(t("action.compare", locale))
                .ghost()
                .on_click(cx.listener(|this, _, _, cx| this.open_compare_tab(cx))),
        )
}

fn home_pane(
    locale: Locale,
    recent: &[RecentEntry],
    colors: &ConsoleColors,
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
    let has_recent = !recent.is_empty();
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .bg(ConsoleColors::to_rgb(colors.canvas))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .p_8()
                .gap_5()
                .child(
                    Label::new(APP_NAME)
                        .text_3xl()
                        .font_semibold()
                        .text_color(ConsoleColors::to_rgb(colors.ink)),
                )
                .child(
                    Label::new(t("browse.sub", locale))
                        .text_base()
                        .text_color(ConsoleColors::to_rgb(colors.muted)),
                )
                .child(
                    Label::new(t("home.toolbar_hint", locale))
                        .text_sm()
                        .text_color(ConsoleColors::to_rgb(colors.muted)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .p_4()
                        .rounded_lg()
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(ConsoleColors::to_rgb(colors.panel))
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
                )
                .child(
                    Label::new(t("drop.hint", locale))
                        .text_sm()
                        .text_color(ConsoleColors::to_rgb(colors.muted)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            Label::new(t("recent.title", locale))
                                .text_xs()
                                .font_semibold()
                                .text_color(ConsoleColors::to_rgb(colors.muted)),
                        )
                        .when(has_recent, |el| {
                            el.children(recent.iter().take(8).enumerate().map(|(i, entry)| {
                                let entry = entry.clone();
                                let name = entry
                                    .path
                                    .file_name()
                                    .and_then(|s| s.to_str())
                                    .map(|s| s.to_string())
                                    .unwrap_or_else(|| entry.path.display().to_string());
                                let kind_label = match entry.kind {
                                    RecentKind::File => {
                                        if entry.label.is_empty() {
                                            t("recent.file", locale).to_string()
                                        } else {
                                            entry.label.clone()
                                        }
                                    }
                                    RecentKind::Workspace => {
                                        t("recent.workspace", locale).to_string()
                                    }
                                };
                                let path_display = entry.path.display().to_string();
                                div()
                                    .id(ElementId::Name(format!("recent-{i}").into()))
                                    .w_full()
                                    .px_2()
                                    .py_2()
                                    .rounded_md()
                                    .hover(|el| {
                                        el.bg(ConsoleColors::to_rgb(colors.accent_soft).opacity(0.7))
                                    })
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.open_recent(entry.clone(), window, cx);
                                    }))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .gap_2()
                                            .child(
                                                Label::new(name)
                                                    .text_sm()
                                                    .font_semibold()
                                                    .text_color(ConsoleColors::to_rgb(colors.ink)),
                                            )
                                            .child(
                                                Label::new(kind_label)
                                                    .text_xs()
                                                    .text_color(colors.accent_rgb()),
                                            ),
                                    )
                                    .child(
                                        Label::new(path_display)
                                            .text_xs()
                                            .text_color(ConsoleColors::to_rgb(colors.muted)),
                                    )
                            }))
                        })
                        .when(!has_recent, |el| {
                            el.child(
                                Label::new(t("recent.empty", locale))
                                    .text_sm()
                                    .text_color(ConsoleColors::to_rgb(colors.muted)),
                            )
                        }),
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
    dataset: Option<(String, String, String, usize)>,
    variable: Option<&VariableMetadata>,
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .bg(ConsoleColors::to_rgb(colors.canvas))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_1()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(cx.theme().border)
                .bg(ConsoleColors::to_rgb(colors.panel))
                .child(
                    Label::new(t("panel.plot", locale))
                        .text_xs()
                        .font_semibold()
                        .text_color(ConsoleColors::to_rgb(colors.muted)),
                )
                .child(
                    Button::new("file-heatmap")
                        .label(t("action.heatmap", locale))
                        .ghost()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.plot_selected(PlotKind::Heatmap, cx)
                        })),
                )
                .child(
                    Button::new("file-line")
                        .label(t("action.line", locale))
                        .ghost()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.plot_selected(PlotKind::Line, cx)
                        })),
                )
                .child(
                    Button::new("file-scatter")
                        .label(t("action.scatter", locale))
                        .ghost()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.plot_selected(PlotKind::Scatter, cx)
                        })),
                )
                .child(
                    Button::new("file-contour")
                        .label(t("action.contour", locale))
                        .ghost()
                        .on_click(cx.listener(|this, _, _, cx| this.plot_contour(cx))),
                )
                .child(
                    Button::new("file-vector")
                        .label(t("action.vector", locale))
                        .ghost()
                        .on_click(cx.listener(|this, _, _, cx| this.plot_vector_speed(cx))),
                )
                .child(
                    Button::new("file-compare")
                        .label(t("action.compare", locale))
                        .ghost()
                        .on_click(cx.listener(|this, _, _, cx| this.open_compare_tab(cx))),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .p_5()
                .gap_4()
                .child(
                    Label::new(t("browse.hint", locale))
                        .text_sm()
                        .text_color(ConsoleColors::to_rgb(colors.muted)),
                )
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
                .child(match variable {
                    Some(v) => meta_sheet(
                        t("panel.variable_info", locale),
                        vec![
                            (t("meta.name", locale), v.name.clone()),
                            (
                                t("meta.dtype", locale),
                                v.dtype.to_string(),
                            ),
                            (t("meta.shape", locale), format!("{:?}", v.shape)),
                            (
                                t("meta.units", locale),
                                v.units.clone().unwrap_or_else(|| "—".into()),
                            ),
                            (t("meta.dims", locale), v.dimensions.join(", ")),
                            (t("meta.fill", locale), format!("{:?}", v.fill_value)),
                            (t("meta.scale", locale), format!("{:?}", v.scale_factor)),
                            (t("meta.offset", locale), format!("{:?}", v.add_offset)),
                        ],
                        locale,
                        colors,
                        cx,
                    )
                    .into_any_element(),
                    None => div().into_any_element(),
                })
                .into_any_element(),
                }),
        )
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
        .children(rows.into_iter().enumerate().map(|(i, (k, v))| {
            let copy_value = v.clone();
            let row_id = format!("copy-row-{sheet_id}-{k}-{i}");
            let app = app.clone();
            let status = copied_status.clone();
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
                        .text_xs()
                        .w(px(110.))
                        .text_color(ConsoleColors::to_rgb(colors.muted)),
                )
                .child(
                    Label::new(v)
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
        }))
}

fn visualize_pane(
    locale: Locale,
    colors: &ConsoleColors,
    plot_image: Option<Arc<RenderImage>>,
    plot_epoch: String,
    probe: SharedString,
    axis_caption: SharedString,
    playing: bool,
    compare_mode: bool,
    plot_titles: &[(String, String)],
    active_plot_index: Option<usize>,
    error: SharedString,
    time_index: usize,
    active_kind: Option<PlotKind>,
    vector_selected: bool,
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
    let app = cx.entity();
    let has_error = !error.is_empty();
    let time_badge = format!("{} t={}", t("plot.time_label", locale), time_index);
    let play_label = if playing {
        t("action.pause", locale)
    } else {
        t("action.play", locale)
    };
    let kind_selected = |want: PlotKind| -> bool {
        !vector_selected && active_kind == Some(want)
    };
    let sel_heatmap = kind_selected(PlotKind::Heatmap);
    let sel_line = kind_selected(PlotKind::Line);
    let sel_scatter = kind_selected(PlotKind::Scatter);
    let sel_contour = kind_selected(PlotKind::Contour);
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .bg(ConsoleColors::to_rgb(colors.canvas))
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
                        .pt_2()
                        .pb_1()
                        .child(
                            Label::new(t("panel.plot", locale))
                                .text_xs()
                                .font_semibold()
                                .text_color(ConsoleColors::to_rgb(colors.muted)),
                        )
                        .child(
                            Button::new("heatmap")
                                .label(t("action.heatmap", locale))
                                .when(sel_heatmap, |b| b.primary())
                                .when(!sel_heatmap, |b| b.ghost())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.plot_selected(PlotKind::Heatmap, cx)
                                })),
                        )
                        .child(
                            Button::new("line")
                                .label(t("action.line", locale))
                                .when(sel_line, |b| b.primary())
                                .when(!sel_line, |b| b.ghost())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.plot_selected(PlotKind::Line, cx)
                                })),
                        )
                        .child(
                            Button::new("scatter")
                                .label(t("action.scatter", locale))
                                .when(sel_scatter, |b| b.primary())
                                .when(!sel_scatter, |b| b.ghost())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.plot_selected(PlotKind::Scatter, cx)
                                })),
                        )
                        .child(
                            Button::new("contour")
                                .label(t("action.contour", locale))
                                .when(sel_contour, |b| b.primary())
                                .when(!sel_contour, |b| b.ghost())
                                .on_click(cx.listener(|this, _, _, cx| this.plot_contour(cx))),
                        )
                        .child(
                            Button::new("vector")
                                .label(t("action.vector", locale))
                                .when(vector_selected, |b| b.primary())
                                .when(!vector_selected, |b| b.ghost())
                                .on_click(cx.listener(|this, _, _, cx| this.plot_vector_speed(cx))),
                        )
                        .child(
                            Button::new("compare")
                                .label(t("action.compare", locale))
                                .when(compare_mode, |b| b.primary())
                                .when(!compare_mode, |b| b.ghost())
                                .on_click(cx.listener(|this, _, _, cx| this.open_compare_tab(cx))),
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
                                        .item(
                                            PopupMenuItem::new(t("action.save_workspace", locale))
                                                .on_click({
                                                    let app = app.clone();
                                                    move |_, _, cx| {
                                                        app.update(cx, |this, cx| {
                                                            this.save_workspace(cx)
                                                        });
                                                    }
                                                }),
                                        )
                                    }
                                }),
                        ),
                )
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
                        ),
                ),
        )
        .when(compare_mode && !plot_titles.is_empty(), |el| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        Label::new(t("compare.picker", locale))
                            .text_xs()
                            .font_semibold()
                            .text_color(ConsoleColors::to_rgb(colors.muted)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap_1()
                            .children(plot_titles.iter().enumerate().map(|(i, (_id, title))| {
                                let selected = active_plot_index == Some(i);
                                Button::new(format!("compare-plot-{i}"))
                                    .label(title.clone())
                                    .when(selected, |b| b.primary())
                                    .when(!selected, |b| b.ghost())
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.session.set_active_plot(i);
                                        if let Some(p) = this.session.active_plot() {
                                            if let Ok(u) = Uuid::parse_str(&p.dataset_id) {
                                                this.selected_dataset = Some(DatasetId(u));
                                                this.selected_variable = Some(p.variable.clone());
                                            }
                                        }
                                        this.interaction.view = None;
                                        this.rebuild_plot(cx);
                                    }))
                            })),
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
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .size_full()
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
                                .id(ElementId::Name(format!("plot-frame-{plot_epoch}").into()))
                                .flex_1()
                                .min_h_0()
                                .p_3()
                                .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                                    let pos = event.position;
                                    let size = window.viewport_size();
                                    let u = (f32::from(pos.x) / f32::from(size.width).max(1.0))
                                        .clamp(0.0, 1.0);
                                    let v = (f32::from(pos.y) / f32::from(size.height).max(1.0))
                                        .clamp(0.0, 1.0);
                                    if event.dragging() {
                                        // Coarse pan while dragging with left button.
                                        this.pan_plot(-0.01, 0.01, cx);
                                    } else {
                                        this.probe_at_norm(u, v, cx);
                                    }
                                }))
                                .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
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
                                        this.zoom_plot(factor, 0.5, 0.5, cx);
                                    }
                                }))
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
                                        .gap_2()
                                        .child(
                                            Label::new(t("plot.empty", locale))
                                                .text_lg()
                                                .font_semibold()
                                                .text_color(ConsoleColors::to_rgb(colors.ink)),
                                        )
                                        .child(
                                            Label::new(t("plot.empty.hint", locale))
                                                .text_sm()
                                                .text_color(ConsoleColors::to_rgb(colors.muted)),
                                        )
                                        .into_any_element(),
                                }),
                        )
                        .child(
                            div()
                                .px_3()
                                .py_1()
                                .border_t_1()
                                .border_color(cx.theme().border)
                                .child(
                                    Label::new(axis_caption)
                                        .text_xs()
                                        .text_color(ConsoleColors::to_rgb(colors.muted)),
                                ),
                        )
                        .child(
                            div()
                                .px_3()
                                .py_2()
                                .border_t_1()
                                .border_color(cx.theme().border)
                                .child(
                                    Label::new(probe)
                                        .text_xs()
                                        .font_family(SharedString::from("monospace"))
                                        .text_color(ConsoleColors::to_rgb(colors.muted)),
                                ),
                        ),
                ),
        )
        .when(has_error, |el| {
            el.child(
                div()
                    .px_3()
                    .py_1()
                    .bg(rgb(0x3B1111))
                    .child(Label::new(error).text_xs().text_color(rgb(0xFFB4B4))),
            )
        })
}

fn inspector_rail(
    locale: Locale,
    colors: &ConsoleColors,
    variable: Option<&VariableMetadata>,
    plot: Option<&plot_core::PlotDocument>,
    dims: &[(String, DimSel)],
    stats_text: SharedString,
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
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
        .flex()
        .flex_col()
        .w(px(300.))
        .min_h_0()
        .overflow_hidden()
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
                    .map(|line| {
                        Label::new(line)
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
        .when(is_heatmap, |el| {
            el.child(rail_label(t("plot.colormap", locale), colors)).child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_1()
                    .p_3()
                    .children(CURATED_COLORMAPS.iter().map(|(id, label)| {
                        let id = (*id).to_string();
                        let selected = current_cmap == id;
                        Button::new(format!("cmap-{id}"))
                            .label(*label)
                            .when(selected, |b| b.primary())
                            .when(!selected, |b| b.ghost())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_colormap(&id, cx);
                            }))
                    })),
            )
        })
        .when(is_lineish, |el| {
            el.child(rail_label(t("plot.type", locale), colors))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_1()
                        .p_3()
                        .child(
                            Button::new("kind-line")
                                .label(t("action.line", locale))
                                .when(current_kind == Some(PlotKind::Line), |b| b.primary())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.set_plot_kind(PlotKind::Line, cx);
                                })),
                        )
                        .child(
                            Button::new("kind-scatter")
                                .label(t("action.scatter", locale))
                                .when(current_kind == Some(PlotKind::Scatter), |b| b.primary())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.set_plot_kind(PlotKind::Scatter, cx);
                                })),
                        ),
                )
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
                            "{} · {} · t={} · {}",
                            p.kind.as_str(),
                            p.style.title,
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

fn path_overlay(
    locale: Locale,
    path_input: Entity<InputState>,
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
                this.path_dialog_open = false;
                cx.notify();
            }),
        )
        .child(
            div()
                .w(px(520.))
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
                            Label::new(t("path.title", locale))
                                .font_semibold()
                                .text_lg(),
                        )
                        .child(div().flex_1())
                        .child(
                            Button::new("path-close")
                                .label(t("action.close", locale))
                                .ghost()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.path_dialog_open = false;
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    Label::new(t("path.hint", locale))
                        .text_sm()
                        .text_color(ConsoleColors::to_rgb(colors.muted)),
                )
                .child(Input::new(&path_input).w_full())
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap_2()
                        .child(
                            Button::new("path-cancel")
                                .label(t("action.close", locale))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.path_dialog_open = false;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("path-open")
                                .label(t("action.open_path", locale))
                                .primary()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_path_from_dialog(window, cx);
                                })),
                        ),
                ),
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
