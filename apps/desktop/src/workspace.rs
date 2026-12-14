use std::path::PathBuf;
use std::sync::Arc;

use app_core::AppSession;
use data_core::{DatasetId, DimSel};
use gpui_kit::component::{
    ActiveTheme, IconName, Theme, ThemeMode,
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
    APP_NAME, LanguagePreference, Locale, ThemePreference, app_tagline, resolve_locale, t,
};
use uuid::Uuid;

pub struct StudioApp {
    session: AppSession,
    selected_dataset: Option<DatasetId>,
    selected_variable: Option<String>,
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
        if let Err(err) = session.open_demo() {
            tracing::error!("demo open failed: {err:#}");
        }

        let selected_dataset = session.datasets().first().map(|d| d.id);
        let selected_variable = selected_dataset
            .and_then(|id| session.dataset(id))
            .and_then(|d| d.variable("T2").map(|v| v.name.clone()));

        let mut app = Self {
            session,
            selected_dataset,
            selected_variable,
            plot_image: None,
            plot_size: (960, 640),
            probe_text: t("plot.probe_hint", locale).into(),
            error: "".into(),
            language_pref,
            theme_pref,
            locale,
            _appearance_sub: None,
        };

        Theme::sync_system_appearance(Some(window), cx);

        if let (Some(ds), Some(var)) = (app.selected_dataset, app.selected_variable.clone()) {
            let _ = app
                .session
                .create_plot_for_variable(ds, &var, PlotKind::Heatmap);
            app.rebuild_plot(cx);
        }

        let appearance_sub = cx.observe_window_appearance(window, |this, window, cx| {
            if this.theme_pref == ThemePreference::System {
                Theme::sync_system_appearance(Some(window), cx);
                this.rebuild_plot(cx);
            }
        });
        app._appearance_sub = Some(appearance_sub);
        cx.notify();
        app
    }

    fn locale(&self) -> Locale {
        self.locale
    }

    fn cycle_language(&mut self, cx: &mut Context<Self>) {
        self.language_pref = self.language_pref.cycle();
        self.locale = resolve_locale(self.language_pref);
        if self.probe_text.is_empty()
            || self.probe_text == t("plot.probe_hint", Locale::En)
            || self.probe_text == t("plot.probe_hint", Locale::Zh)
        {
            self.probe_text = t("plot.probe_hint", self.locale).into();
        }
        cx.notify();
    }

    fn cycle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.theme_pref = self.theme_pref.cycle();
        self.apply_theme(Some(window), cx);
        self.rebuild_plot(cx);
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
                }
                Err(err) => self.error = format!("{err:#}").into(),
            }
        }
        cx.notify();
    }

    fn open_demo(&mut self, cx: &mut Context<Self>) {
        match self.session.open_demo() {
            Ok(id) => {
                self.selected_dataset = Some(id);
                self.selected_variable = Some("T2".into());
                let _ = self
                    .session
                    .create_plot_for_variable(id, "T2", PlotKind::Heatmap);
                self.rebuild_plot(cx);
            }
            Err(err) => {
                self.error = format!("{err:#}").into();
                cx.notify();
            }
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
            Ok(_) => self.rebuild_plot(cx),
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
        let cur = plot.time_index as isize;
        let next = (cur + delta).max(0) as usize;
        if let Err(err) = self.session.set_time_index(next) {
            self.error = format!("{err:#}").into();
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
}

impl Render for StudioApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let locale = self.locale;
        let language_pref = self.language_pref;
        let theme_pref = self.theme_pref;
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

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(toolbar(locale, language_pref, theme_pref, cx))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .child(sidebar(
                        locale,
                        datasets,
                        variables,
                        selected_ds,
                        selected_var,
                        cx,
                    ))
                    .child(plot_area(locale, plot_image, plot_epoch, probe, error, cx))
                    .child(inspector(locale, self, active_plot.as_ref(), &dims, cx)),
            )
            .child(status_bar(locale, &status, cx))
    }
}

fn toolbar(
    locale: Locale,
    language_pref: LanguagePreference,
    theme_pref: ThemePreference,
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .flex()
                .flex_col()
                .child(Label::new(APP_NAME).text_sm())
                .child(
                    Label::new(app_tagline(locale))
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                ),
        )
        .child(div().flex_1())
        .child(
            Button::new("open")
                .label(t("action.open", locale))
                .icon(IconName::FolderOpen)
                .on_click(cx.listener(|this, _, _, cx| this.open_file(cx))),
        )
        .child(
            Button::new("demo")
                .label(t("action.demo", locale))
                .primary()
                .on_click(cx.listener(|this, _, _, cx| this.open_demo(cx))),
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
        )
        .child(
            Button::new("lang")
                .label(language_pref.label(locale))
                .on_click(cx.listener(|this, _, _, cx| this.cycle_language(cx))),
        )
        .child(
            Button::new("theme")
                .label(theme_pref.label(locale))
                .icon(if matches!(theme_pref, ThemePreference::Light) {
                    IconName::Sun
                } else if matches!(theme_pref, ThemePreference::Dark) {
                    IconName::Moon
                } else {
                    IconName::Settings
                })
                .on_click(cx.listener(|this, _, window, cx| this.cycle_theme(window, cx))),
        )
}

fn sidebar(
    locale: Locale,
    datasets: Vec<(DatasetId, String, String)>,
    variables: Vec<(String, String, String)>,
    selected_ds: Option<DatasetId>,
    selected_var: Option<String>,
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
        .child(
            div()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(Label::new(t("panel.datasets", locale))),
        )
        .child(
            div().flex().flex_col().p_2().gap_1().children(
                datasets.into_iter().map(|(id, name, format)| {
                    let selected = selected_ds == Some(id);
                    let accent = cx.theme().accent.opacity(0.2);
                    let hover = cx.theme().accent.opacity(0.12);
                    div()
                        .id(ElementId::Name(format!("ds-{id}").into()))
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .when(selected, |el| el.bg(accent))
                        .hover(|el| el.bg(hover))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.selected_dataset = Some(id);
                            this.selected_variable = this
                                .session
                                .dataset(id)
                                .and_then(|d| d.variables().first().map(|v| v.name.clone()));
                            cx.notify();
                        }))
                        .child(Label::new(name))
                        .child(
                            Label::new(format)
                                .text_xs()
                                .text_color(cx.theme().muted_foreground),
                        )
                }),
            ),
        )
        .child(
            div()
                .px_3()
                .py_2()
                .border_y_1()
                .border_color(cx.theme().border)
                .child(Label::new(t("panel.variables", locale))),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .p_2()
                .gap_1()
                .overflow_hidden()
                .children(variables.into_iter().map(|(name, long, shape)| {
                    let selected = selected_var.as_deref() == Some(name.as_str());
                    let name_owned = name.clone();
                    let accent = cx.theme().accent.opacity(0.2);
                    let hover = cx.theme().accent.opacity(0.12);
                    div()
                        .id(ElementId::Name(format!("var-{name}").into()))
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .when(selected, |el| el.bg(accent))
                        .hover(|el| el.bg(hover))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.selected_variable = Some(name_owned.clone());
                            cx.notify();
                        }))
                        .child(Label::new(long))
                        .child(
                            Label::new(format!("{name}  {shape}"))
                                .text_xs()
                                .text_color(cx.theme().muted_foreground),
                        )
                })),
        )
}

fn plot_area(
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
        .min_w_0()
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
                .child(Label::new(t("panel.plot", locale)))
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
                                    None => Label::new(t("plot.empty", locale)).into_any_element(),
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
    app: &StudioApp,
    plot: Option<&plot_core::PlotDocument>,
    dims: &[(String, DimSel)],
    cx: &mut Context<StudioApp>,
) -> impl IntoElement {
    let meta = app
        .selected_dataset
        .and_then(|id| app.session.dataset(id))
        .and_then(|d| {
            app.selected_variable
                .as_ref()
                .and_then(|v| d.variable(v).cloned())
        });

    div()
        .flex()
        .flex_col()
        .w(px(300.))
        .min_h_0()
        .border_l_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().sidebar)
        .child(
            div()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(Label::new(t("panel.inspector", locale))),
        )
        .child(
            div().flex().flex_col().gap_2().p_3().children(meta.into_iter().map(|v| {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(Label::new(v.display_name().to_string()))
                    .child(
                        Label::new(format!("{}: {}", t("meta.name", locale), v.name)).text_xs(),
                    )
                    .child(
                        Label::new(format!("{}: {}", t("meta.dtype", locale), v.dtype)).text_xs(),
                    )
                    .child(
                        Label::new(format!("{}: {:?}", t("meta.shape", locale), v.shape)).text_xs(),
                    )
                    .child(
                        Label::new(format!(
                            "{}: {}",
                            t("meta.units", locale),
                            v.units.clone().unwrap_or_else(|| "—".into())
                        ))
                        .text_xs(),
                    )
                    .child(
                        Label::new(format!(
                            "{}: {}",
                            t("meta.dims", locale),
                            v.dimensions.join(", ")
                        ))
                        .text_xs(),
                    )
                    .child(
                        Label::new(format!(
                            "{}: {:?}  {}: {:?}  {}: {:?}",
                            t("meta.fill", locale),
                            v.fill_value,
                            t("meta.scale", locale),
                            v.scale_factor,
                            t("meta.offset", locale),
                            v.add_offset
                        ))
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                    )
            })),
        )
        .child(
            div()
                .px_3()
                .py_2()
                .border_y_1()
                .border_color(cx.theme().border)
                .child(Label::new(t("panel.slice", locale))),
        )
        .child(
            div().flex().flex_col().gap_1().p_3().children(dims.iter().map(|(name, sel)| {
                let text = match sel {
                    DimSel::All { stride } => {
                        format!("{name}: {} (stride {stride})", t("slice.all", locale))
                    }
                    DimSel::Index(i) => {
                        format!("{name}: {} {i}", t("slice.index", locale))
                    }
                    DimSel::Range { start, end, stride } => {
                        format!("{name}: [{start},{end}) /{stride}")
                    }
                };
                Label::new(text).text_xs()
            })),
        )
        .child(
            div()
                .px_3()
                .py_2()
                .border_t_1()
                .border_color(cx.theme().border)
                .child(Label::new(t("panel.active_plot", locale))),
        )
        .child(
            div().p_3().child(
                Label::new(
                    plot.map(|p| {
                        format!("{} · {} · t={}", p.kind.as_str(), p.variable, p.time_index)
                    })
                    .unwrap_or_else(|| t("none", locale).into()),
                )
                .text_xs(),
            ),
        )
}

fn status_bar(locale: Locale, status: &str, cx: &mut Context<StudioApp>) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .px_3()
        .py_1()
        .border_t_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .child(Label::new(status.to_string()).text_xs())
        .child(div().flex_1())
        .child(
            Label::new(t("status.formats", locale))
                .text_xs()
                .text_color(cx.theme().muted_foreground),
        )
}
