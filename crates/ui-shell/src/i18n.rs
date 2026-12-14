//! Minimal bilingual string table (English / 简体中文).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Locale {
    #[default]
    En,
    Zh,
}

impl Locale {
    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Zh => "zh-CN",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LanguagePreference {
    #[default]
    System,
    English,
    Chinese,
}

impl LanguagePreference {
    pub fn cycle(self) -> Self {
        match self {
            Self::System => Self::English,
            Self::English => Self::Chinese,
            Self::Chinese => Self::System,
        }
    }

    pub fn label(self, locale: Locale) -> &'static str {
        match (self, locale) {
            (Self::System, Locale::En) => "Language: System",
            (Self::System, Locale::Zh) => "语言：跟随系统",
            (Self::English, Locale::En) => "Language: English",
            (Self::English, Locale::Zh) => "语言：English",
            (Self::Chinese, Locale::En) => "Language: 中文",
            (Self::Chinese, Locale::Zh) => "语言：中文",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemePreference {
    pub fn cycle(self) -> Self {
        match self {
            Self::System => Self::Light,
            Self::Light => Self::Dark,
            Self::Dark => Self::System,
        }
    }

    pub fn label(self, locale: Locale) -> &'static str {
        match (self, locale) {
            (Self::System, Locale::En) => "Theme: System",
            (Self::System, Locale::Zh) => "主题：跟随系统",
            (Self::Light, Locale::En) => "Theme: Light",
            (Self::Light, Locale::Zh) => "主题：日间",
            (Self::Dark, Locale::En) => "Theme: Dark",
            (Self::Dark, Locale::Zh) => "主题：夜间",
        }
    }
}

/// Translate a UI key for the active locale.
pub fn t(key: &str, locale: Locale) -> String {
    match locale {
        Locale::En => en(key).to_string(),
        Locale::Zh => zh(key).to_string(),
    }
}

fn en(key: &str) -> &str {
    match key {
        "app.tagline" => "Scientific data analysis & visualization",
        "action.open" => "Open…",
        "action.demo" => "Load Demo WRF",
        "action.heatmap" => "Heatmap",
        "action.line" => "Line",
        "action.export" => "Export",
        "panel.datasets" => "Datasets",
        "panel.variables" => "Variables",
        "panel.plot" => "Plot Workspace",
        "panel.inspector" => "Inspector",
        "panel.slice" => "Dimension Slice",
        "panel.active_plot" => "Active Plot",
        "action.time_prev" => "◀ Time",
        "action.time_next" => "Time ▶",
        "plot.empty" => "Open a dataset and create a Heatmap or Line plot.",
        "plot.probe_hint" => "Move over the plot to probe values",
        "status.ready" => "Ready",
        "status.formats" => "NetCDF · HDF5 · GRIB · Demo",
        "error.select_dataset" => "Select a dataset first",
        "error.select_variable" => "Select a variable first",
        "error.no_plot" => "No active plot",
        "error.invalid_dataset" => "Invalid dataset id",
        "meta.name" => "name",
        "meta.dtype" => "dtype",
        "meta.shape" => "shape",
        "meta.units" => "units",
        "meta.dims" => "dims",
        "meta.fill" => "fill",
        "meta.scale" => "scale",
        "meta.offset" => "offset",
        "none" => "None",
        "slice.all" => "all",
        "slice.index" => "index",
        "status.opened" => "Opened",
        "status.closed" => "Closed",
        "status.created_plot" => "Created",
        "status.exported" => "Exported",
        "status.exported_plot" => "Exported plot",
        "plot.for" => "plot for",
        other => other,
    }
}

fn zh(key: &str) -> &str {
    match key {
        "app.tagline" => "科学数据分析与可视化",
        "action.open" => "打开…",
        "action.demo" => "加载 Demo WRF",
        "action.heatmap" => "热力图",
        "action.line" => "曲线",
        "action.export" => "导出",
        "panel.datasets" => "数据集",
        "panel.variables" => "变量",
        "panel.plot" => "绘图工作区",
        "panel.inspector" => "检查器",
        "panel.slice" => "维度切片",
        "panel.active_plot" => "当前图表",
        "action.time_prev" => "◀ 时次",
        "action.time_next" => "时次 ▶",
        "plot.empty" => "请打开数据集并创建热力图或曲线图。",
        "plot.probe_hint" => "在图上移动可查看取值",
        "status.ready" => "就绪",
        "status.formats" => "NetCDF · HDF5 · GRIB · Demo",
        "error.select_dataset" => "请先选择数据集",
        "error.select_variable" => "请先选择变量",
        "error.no_plot" => "没有活动图表",
        "error.invalid_dataset" => "无效的数据集 ID",
        "meta.name" => "名称",
        "meta.dtype" => "类型",
        "meta.shape" => "形状",
        "meta.units" => "单位",
        "meta.dims" => "维度",
        "meta.fill" => "缺测",
        "meta.scale" => "缩放",
        "meta.offset" => "偏移",
        "none" => "无",
        "slice.all" => "全部",
        "slice.index" => "索引",
        "status.opened" => "已打开",
        "status.closed" => "已关闭",
        "status.created_plot" => "已创建",
        "status.exported" => "已导出",
        "status.exported_plot" => "已导出图像",
        "plot.for" => "图表：",
        other => en(other),
    }
}
