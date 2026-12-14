use std::path::PathBuf;
use std::sync::Arc;

use app_core::AppSession;
use data_core::{DatasetId, DimSel};
use gpui_kit::component::{
    ActiveTheme, IconName, StyledExt as _, Theme, ThemeMode,
    button::{Button, ButtonVariants as _},
    label::Label,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use image::{Rgba, RgbaImage};
use plot_core::PlotKind;
use plot_heatmap::HeatmapPlot;
use plot_line::LinePlot;
use render_api::PlotRenderer;
use smallvec::smallvec;
use ui_shell::{
    APP_LICENSE, APP_NAME, APP_VERSION, LanguagePreference, Locale, ThemePreference, app_tagline,
    resolve_locale, t,
};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum MainTab {
    #[default]
    Data,
    Plot,
}

pub struct StudioApp {
    session: AppSession,
    selected_dataset: Option<DatasetId>,
    selected_variable: Option<String>,
    main_tab: MainTab,
    settings_open: bool,
    plot_image: Option<Arc<RenderImage>>,
    plot_size: (u32, u32),
    probe_text: SharedString,
    error: SharedString,
    language_pref: LanguagePreference,
    theme_pref: ThemePreference,
    locale: Locale,
    _appearance_sub: Option<Subscription>,
}

impl StudioApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let language_pref = LanguagePreference::System;
        let theme_pref = ThemePreference::System;
        let locale = resolve_locale(language_pref);

        let mut session = AppSession::new();
        session.set_status(t("status.ready", locale));

        let mut app = Self {
            session,
            selected_dataset: None,
            selected_variable: None,
            main_tab: MainTab::Data,
            settings_open: false,
            plot_image: None,
            plot_size: (960, 640),
            probe_text: t("plot.probe_hint", locale).into(),
            error: "".into(),
            language_pref,
            theme_pref,
            locale,
            _appearance_sub: None,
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
        self.session.set_status(t("status.ready", self.locale));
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
            [18, 22, 28, 255]
        } else {
            [248, 250, 252, 255]
        };
        plot.style.line_color = if dark {
            [79, 195, 247, 255]
        } else {
            [2, 132, 199, 255]
        };
        if let Some(active) = self.session.active_plot_mut() {
            active.style.background = plot.style.background;
            active.style.line_color = plot.style.line_color;
        }
    }

    fn rebuild_plot(&mut self, cx: &mut Context<Self>) {
        let Some(mut plot) = self.session.active_plot().cloned() else {
            self.plot_image = None;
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
        match self
            .session
            .read_slice(ds_id, &plot.variable, &plot.selection)
        {
            Ok(array) => {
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
                let (w, h) = self.plot_size;
                let rendered = match plot.kind {
                    PlotKind::Heatmap | PlotKind::Contour => {
                        HeatmapPlot::render(&plot, &array, w, h)
                    }
                    PlotKind::Line | PlotKind::Scatter => LinePlot::render(&plot, &array, w, h),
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
                let units = array.units.clone().unwrap_or_default();
                if let Some((ny, nx, _)) = array.as_2d() {
                    self.probe_text = format!(
                        "{} · {}×{} · {} · t={} · {}{}",
                        plot.variable,
                        ny,
                        nx,
                        plot.kind.as_str(),
                        plot.time_index,
                        if let (Some(a), Some(b)) = (plot.vmin, plot.vmax) {
                            format!("[{a:.2}, {b:.2}] ")
                        } else {
                            String::new()
                        },
                        units
                    )
                    .into();
                } else {
                    self.probe_text = format!(
                        "{} · len {} · {} · t={}",
                        plot.variable,
                        array.len(),
                        plot.kind.as_str(),
                        plot.time_index
                    )
                    .into();
                }
                self.session.set_status(format!(
                    "{} · {} · t={}",
                    plot.kind.as_str(),
                    plot.variable,
                    plot.time_index
                ));
            }
            Err(err) => {
                self.error = format!("{err}").into();
                self.plot_image = None;
            }
        }
        cx.notify();
    }

    fn open_file(&mut self, cx: &mut Context<Self>) {
        let path = rfd::FileDialog::new()
            .add_filter(
                "Scientific data",
                &["nc", "nc4", "h5", "hdf5", "grib", "grb", "grib2", "grb2"],
            )
            .pick_file();
        if let Some(path) = path {
            match self.session.open_path(&path) {
                Ok(id) => {
                    self.selected_dataset = Some(id);
                    self.selected_variable = self
                        .session
                        .dataset(id)
                        .and_then(|d| d.variables().first().map(|v| v.name.clone()));
                    self.main_tab = MainTab::Data;
                    self.plot_image = None;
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
    }

    fn plot_selected(&mut self, kind: PlotKind, cx: &mut Context<Self>) {
        let locale = self.locale();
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
            Ok(_) => {
                self.main_tab = MainTab::Plot;
                self.rebuild_plot(cx);
            }
            Err(err) => {
                self.error = format!("{err:#}").into();
                cx.notify();
            }
        }
    }

    fn step_time(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(plot) = self.session.active_plot() else {
            return;
        };
        let next = (plot.time_index as isize + delta).max(0) as usize;
        if let Err(err) = self.session.set_time_index(next) {
            self.error = format!("{err:#}").into();
            cx.notify();
            return;
        }
        self.rebuild_plot(cx);
    }

    fn export_active(&mut self, cx: &mut Context<Self>) {
        let locale = self.locale();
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
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name(format!("{}.csv", plot.variable))
            .save_file()
        {
            match self.session.export_csv(&array, &path) {
                Ok(()) => self
                    .session
                    .set_status(format!("{} {}", t("status.exported", locale), path.display())),
                Err(err) => self.error = format!("{err:#}").into(),
            }
        }
        if let (Some(render_img), Some(path)) = (
            self.plot_image.as_ref(),
            rfd::FileDialog::new()
                .set_file_name(format!("{}_plot.png", plot.variable))
                .save_file(),
        ) {
            if let Some(bytes) = render_img.as_bytes(0) {
                let size = render_img.size(0);
                let w = u32::from(size.width).max(1);
                let h = u32::from(size.height).max(1);
                if let Some(rgba) = RgbaImage::from_raw(w, h, bytes.to_vec()) {
                    let _ = rgba.save(&path);
                    self.session.set_status(format!(
                        "{} {}",
                        t("status.exported_plot", locale),
                        path.display()
                    ));
                } else {
                    let _ = self
                        .session
                        .export_plot_png(bytes, w, h, &PathBuf::from(&path));
                }
            }
        }
        cx.notify();
    }

    fn locale(&self) -> Locale {
        self.locale
    }
}

impl Render for StudioApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let locale = self.locale;
        let language_pref = self.language_pref;
        let theme_pref = self.theme_pref;
        let settings_open = self.settings_open;
        let main_tab = self.main_tab;
        let datasets: Vec<(DatasetId, String, String)> = self
            .session
            .datasets()
            .into_iter()
            .map(|d| (d.id, d.name.clone(), d.format.to_string()))
            .collect();
        let selected_ds = self.selected_dataset;
        let variables: Vec<(String, String, String)> = selected_ds
            .and_then(|id| self.session.dataset(id))
            .map(|d| {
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
            })
            .unwrap_or_default();
        let selected_var = self.selected_variable.clone();
        let plot_image = self.plot_image.clone();
        let status = self.session.status().to_string();
        let error = self.error.clone();
        let probe = self.probe_text.clone();
        let active_plot = self.session.active_plot().cloned();
        let plot_epoch = active_plot
            .as_ref()
            .map(|p| {
                format!(
                    "{}-{}-{}-{}",
                    p.kind.as_str(),
                    p.variable,
                    p.time_index,
                    if theme.is_dark() { "dark" } else { "light" }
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

        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(toolbar(locale, cx))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .child(sidebar(
                        locale,
                        &datasets,
                        &variables,
                        selected_ds,
                        selected_var.as_deref(),
                        cx,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .child(main_tabs(locale, main_tab, cx))
                            .child(match main_tab {
                                MainTab::Data => data_pane(
                                    locale,
                                    dataset_summary,
                                    variable_meta.as_ref(),
                                    cx,
                                )
                                .into_any_element(),
                                MainTab::Plot => plot_pane(
                                    locale,
                                    plot_image,
                                    plot_epoch,
                                    probe,
                                    error.clone(),
                                    cx,
                                )
                                .into_any_element(),
                            }),
                    )
                    .child(inspector(
                        locale,
                        variable_meta.as_ref(),
                        active_plot.as_ref(),
                        &dims,
                        cx,
                    )),
            )
            .child(status_bar(locale, &status, &error, cx))
            .when(settings_open, |el| {
                el.child(settings_overlay(locale, language_pref, theme_pref, cx))
            })
    }
}

fn toolbar(locale: Locale, cx: &mut Context<StudioApp>) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_3()
        .px_4()
        .py_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().sidebar)
        .child(
            div()
                .flex()
                .flex_col()
                .gap_0()
                .child(Label::new(APP_NAME).font_semibold())
                .child(
                    Label::new(app_tagline(locale))
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                ),
        )
        .child(div().w(px(12.)))
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    Label::new(t("menu.file", locale))
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                )
                .child(
                    Button::new("open")
                        .label(t("action.open", locale))
                        .icon(IconName::FolderOpen)
                        .primary()
                        .on_click(cx.listener(|this, _, _, cx| this.open_file(cx))),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    Label::new(t("menu.view", locale))
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                )
                .child(
                    Button::new("heatmap")
                        .label(t("action.heatmap", locale))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.plot_selected(PlotKind::Heatmap, cx)
                        })),
                )
                .child(
                    Button::new("line")
                        .label(t("action.line", locale))
                        .on_click(cx.listener(|this, _, _, cx| this.plot_selected(PlotKind::Line, cx))),
                )
                .child(
                    Button::new("export")
                        .label(t("action.export", locale))
                        .icon(IconName::HardDrive)
                        .on_click(cx.listener(|this, _, _, cx| this.export_active(cx))),
                ),
        )
        .child(div().flex_1())
        .child(
            Button::new("settings")
                .label(t("action.settings", locale))
                .icon(IconName::Settings)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings_open = true;
                    cx.notify();
                })),
        )
}

fn main_tabs(
    locale: Locale,
    active: MainTab,
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
    let tab = |id: &'static str, label: String, selected: bool, target: MainTab, cx: &mut Context<StudioApp>| {
        let accent = cx.theme().accent;
        Button::new(id)
            .label(label)
            .when(selected, |b| b.primary())
            .when(!selected, |b| b.ghost())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.main_tab = target;
                cx.notify();
            }))
            .border_b_2()
            .border_color(if selected {
                accent
            } else {
                gpui_kit::transparent_black()
            })
    };

    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_1()
        .px_3()
        .pt_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(tab(
            "tab-data",
            t("panel.browse", locale),
            active == MainTab::Data,
            MainTab::Data,
            cx,
        ))
        .child(tab(
            "tab-plot",
            t("panel.plot", locale),
            active == MainTab::Plot,
            MainTab::Plot,
            cx,
        ))
}

fn sidebar(
    locale: Locale,
    datasets: &[(DatasetId, String, String)],
    variables: &[(String, String, String)],
    selected_ds: Option<DatasetId>,
    selected_var: Option<&str>,
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .w(px(280.))
        .min_h_0()
        .border_r_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().sidebar)
        .child(section_header(t("panel.datasets", locale), cx))
        .child(
            div().flex().flex_col().p_2().gap_1().children(
                if datasets.is_empty() {
                    vec![Label::new(t("browse.empty", locale))
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .into_any_element()]
                } else {
                    datasets
                        .iter()
                        .map(|(id, name, format)| {
                            let id = *id;
                            let selected = selected_ds == Some(id);
                            let accent = cx.theme().accent.opacity(0.18);
                            let hover = cx.theme().accent.opacity(0.10);
                            div()
                                .id(ElementId::Name(format!("ds-{id}").into()))
                                .px_2()
                                .py_1p5()
                                .rounded_md()
                                .when(selected, |el| el.bg(accent))
                                .hover(|el| el.bg(hover))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.selected_dataset = Some(id);
                                    this.selected_variable = this
                                        .session
                                        .dataset(id)
                                        .and_then(|d| {
                                            d.variables().first().map(|v| v.name.clone())
                                        });
                                    this.main_tab = MainTab::Data;
                                    cx.notify();
                                }))
                                .child(Label::new(name.clone()))
                                .child(
                                    Label::new(format.clone())
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground),
                                )
                                .into_any_element()
                        })
                        .collect()
                },
            ),
        )
        .child(section_header(t("panel.variables", locale), cx))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .p_2()
                .gap_1()
                .overflow_hidden()
                .children(variables.iter().map(|(name, long, shape)| {
                    let selected = selected_var == Some(name.as_str());
                    let name_owned = name.clone();
                    let accent = cx.theme().accent.opacity(0.18);
                    let hover = cx.theme().accent.opacity(0.10);
                    div()
                        .id(ElementId::Name(format!("var-{name}").into()))
                        .px_2()
                        .py_1p5()
                        .rounded_md()
                        .when(selected, |el| el.bg(accent))
                        .hover(|el| el.bg(hover))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.selected_variable = Some(name_owned.clone());
                            this.main_tab = MainTab::Data;
                            cx.notify();
                        }))
                        .child(Label::new(long.clone()))
                        .child(
                            Label::new(format!("{name}  {shape}"))
                                .text_xs()
                                .text_color(cx.theme().muted_foreground),
                        )
                })),
        )
}

fn section_header(title: String, cx: &mut Context<StudioApp>) -> impl IntoElement {
    div()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            Label::new(title)
                .text_xs()
                .font_semibold()
                .text_color(cx.theme().muted_foreground),
        )
}

fn data_pane(
    locale: Locale,
    dataset: Option<(String, String, String, usize)>,
    variable: Option<&data_core::VariableMetadata>,
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .p_4()
        .gap_4()
        .child(
            Label::new(t("browse.hint", locale))
                .text_sm()
                .text_color(cx.theme().muted_foreground),
        )
        .child(match dataset {
            None => div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(
                    Label::new(t("browse.empty", locale))
                        .text_color(cx.theme().muted_foreground),
                )
                .into_any_element(),
            Some((name, format, source, n_vars)) => div()
                .flex()
                .flex_col()
                .gap_4()
                .child(info_card(
                    t("panel.dataset_info", locale),
                    vec![
                        (t("meta.name", locale), name),
                        (t("meta.format", locale), format),
                        (t("meta.path", locale), source),
                        (
                            t("panel.variables", locale),
                            n_vars.to_string(),
                        ),
                    ],
                    cx,
                ))
                .child(match variable {
                    Some(v) => info_card(
                        t("panel.variable_info", locale),
                        vec![
                            (t("meta.name", locale), v.name.clone()),
                            (t("meta.dtype", locale), v.dtype.to_string()),
                            (t("meta.shape", locale), format!("{:?}", v.shape)),
                            (
                                t("meta.units", locale),
                                v.units.clone().unwrap_or_else(|| "—".into()),
                            ),
                            (t("meta.dims", locale), v.dimensions.join(", ")),
                            (
                                t("meta.fill", locale),
                                format!("{:?}", v.fill_value),
                            ),
                            (
                                t("meta.scale", locale),
                                format!("{:?}", v.scale_factor),
                            ),
                            (
                                t("meta.offset", locale),
                                format!("{:?}", v.add_offset),
                            ),
                        ],
                        cx,
                    )
                    .into_any_element(),
                    None => div().into_any_element(),
                })
                .into_any_element(),
        })
}

fn info_card(
    title: String,
    rows: Vec<(String, String)>,
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded_lg()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().sidebar)
        .child(Label::new(title).font_semibold())
        .children(rows.into_iter().map(|(k, v)| {
            div()
                .flex()
                .flex_row()
                .gap_3()
                .child(
                    Label::new(k)
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .w(px(96.)),
                )
                .child(Label::new(v).text_sm())
        }))
}

fn plot_pane(
    locale: Locale,
    plot_image: Option<Arc<RenderImage>>,
    plot_epoch: String,
    probe: SharedString,
    error: SharedString,
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
    let has_error = !error.is_empty();
    let plot_bg = if cx.theme().is_dark() {
        rgb(0x0B0E12)
    } else {
        rgb(0xF4F7FB)
    };
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(div().flex_1())
                .child(
                    Button::new("time-prev")
                        .label(t("action.time_prev", locale))
                        .on_click(cx.listener(|this, _, _, cx| this.step_time(-1, cx))),
                )
                .child(
                    Button::new("time-next")
                        .label(t("action.time_next", locale))
                        .on_click(cx.listener(|this, _, _, cx| this.step_time(1, cx))),
                ),
        )
        .child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .items_center()
                .justify_center()
                .p_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .size_full()
                        .rounded_lg()
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(plot_bg)
                        .overflow_hidden()
                        .child(
                            div()
                                .id(ElementId::Name(format!("plot-frame-{plot_epoch}").into()))
                                .flex_1()
                                .min_h_0()
                                .p_2()
                                .child(match plot_image {
                                    Some(image) => gpui_kit::img(image)
                                        .object_fit(ObjectFit::Contain)
                                        .size_full()
                                        .into_any_element(),
                                    None => div()
                                        .flex()
                                        .size_full()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            Label::new(t("plot.empty", locale))
                                                .text_color(cx.theme().muted_foreground),
                                        )
                                        .into_any_element(),
                                }),
                        )
                        .child(
                            div()
                                .px_3()
                                .py_2()
                                .border_t_1()
                                .border_color(cx.theme().border)
                                .child(Label::new(probe).text_xs()),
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

fn inspector(
    locale: Locale,
    variable: Option<&data_core::VariableMetadata>,
    plot: Option<&plot_core::PlotDocument>,
    dims: &[(String, DimSel)],
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .w(px(300.))
        .min_h_0()
        .border_l_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().sidebar)
        .child(section_header(t("panel.inspector", locale), cx))
        .child(
            div().flex().flex_col().gap_1().p_3().children(
                variable
                    .map(|v| {
                        vec![
                            format!("{}: {}", t("meta.name", locale), v.name),
                            format!("{}: {}", t("meta.dtype", locale), v.dtype),
                            format!("{}: {:?}", t("meta.shape", locale), v.shape),
                            format!(
                                "{}: {}",
                                t("meta.units", locale),
                                v.units.clone().unwrap_or_else(|| "—".into())
                            ),
                            format!("{}: {}", t("meta.dims", locale), v.dimensions.join(", ")),
                        ]
                    })
                    .unwrap_or_else(|| vec![t("none", locale)])
                    .into_iter()
                    .map(|line| Label::new(line).text_xs()),
            ),
        )
        .child(section_header(t("panel.slice", locale), cx))
        .child(
            div().flex().flex_col().gap_1().p_3().children(
                if dims.is_empty() {
                    vec![Label::new(t("none", locale)).text_xs().into_any_element()]
                } else {
                    dims.iter()
                        .map(|(name, sel)| {
                            let text = match sel {
                                DimSel::All { stride } => {
                                    format!(
                                        "{name}: {} (stride {stride})",
                                        t("slice.all", locale)
                                    )
                                }
                                DimSel::Index(i) => {
                                    format!("{name}: {} {i}", t("slice.index", locale))
                                }
                                DimSel::Range { start, end, stride } => {
                                    format!("{name}: [{start},{end}) /{stride}")
                                }
                            };
                            Label::new(text).text_xs().into_any_element()
                        })
                        .collect()
                },
            ),
        )
        .child(section_header(t("panel.active_plot", locale), cx))
        .child(
            div().p_3().child(
                Label::new(
                    plot.map(|p| {
                        format!("{} · {} · t={}", p.kind.as_str(), p.variable, p.time_index)
                    })
                    .unwrap_or_else(|| t("none", locale)),
                )
                .text_xs(),
            ),
        )
}

fn status_bar(
    locale: Locale,
    status: &str,
    error: &SharedString,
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
        .bg(cx.theme().sidebar)
        .child(Label::new(status.to_string()).text_xs())
        .when(!error.is_empty(), |el| {
            el.child(div().w(px(12.))).child(
                Label::new(error.clone())
                    .text_xs()
                    .text_color(rgb(0xE11D48)),
            )
        })
        .child(div().flex_1())
        .child(
            Label::new(t("status.formats", locale))
                .text_xs()
                .text_color(cx.theme().muted_foreground),
        )
}

fn settings_overlay(
    locale: Locale,
    language_pref: LanguagePreference,
    theme_pref: ThemePreference,
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(hsla(0., 0., 0., 0.45))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.settings_open = false;
                cx.notify();
            }),
        )
        .child(
            div()
                .w(px(440.))
                .max_h(px(560.))
                .flex()
                .flex_col()
                .gap_3()
                .p_4()
                .rounded_xl()
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .shadow_lg()
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .child(Label::new(t("settings.title", locale)).font_semibold())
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
                .child(Label::new(t("settings.general", locale)).text_xs().font_semibold())
                .child(Label::new(t("settings.language", locale)).text_xs())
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
                .child(Label::new(t("settings.theme", locale)).text_xs())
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
                        .child(Label::new(t("settings.about", locale)).text_xs().font_semibold())
                        .child(
                            Label::new(format!(
                                "{}: {} {}",
                                t("settings.version", locale),
                                APP_NAME,
                                APP_VERSION
                            ))
                            .text_sm(),
                        )
                        .child(
                            Label::new(format!(
                                "{}: {}",
                                t("settings.license", locale),
                                APP_LICENSE
                            ))
                            .text_sm(),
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
                            .text_color(cx.theme().muted_foreground),
                        ),
                ),
        )
}
