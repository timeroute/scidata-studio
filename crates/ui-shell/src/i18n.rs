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
    pub fn all() -> [Self; 3] {
        [Self::System, Self::English, Self::Chinese]
    }

    pub fn option_label(self, locale: Locale) -> &'static str {
        match (self, locale) {
            (Self::System, Locale::En) => "System",
            (Self::System, Locale::Zh) => "跟随系统",
            (Self::English, Locale::En) => "English",
            (Self::English, Locale::Zh) => "English",
            (Self::Chinese, Locale::En) => "Chinese",
            (Self::Chinese, Locale::Zh) => "中文",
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
    pub fn all() -> [Self; 3] {
        [Self::System, Self::Light, Self::Dark]
    }

    pub fn option_label(self, locale: Locale) -> &'static str {
        match (self, locale) {
            (Self::System, Locale::En) => "System",
            (Self::System, Locale::Zh) => "跟随系统",
            (Self::Light, Locale::En) => "Light",
            (Self::Light, Locale::Zh) => "日间",
            (Self::Dark, Locale::En) => "Dark",
            (Self::Dark, Locale::Zh) => "夜间",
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
        "action.demo" => "Load Demo",
        "action.heatmap" => "Heatmap",
        "action.line" => "Line",
        "action.export" => "Export",
        "action.settings" => "Settings",
        "action.close" => "Close",
        "menu.file" => "File",
        "menu.view" => "View",
        "panel.datasets" => "Datasets",
        "panel.variables" => "Variables",
        "panel.browse" => "Data",
        "panel.plot" => "Plot",
        "panel.inspector" => "Properties",
        "panel.slice" => "Dimension Slice",
        "panel.active_plot" => "Active Plot",
        "panel.dataset_info" => "Dataset",
        "panel.variable_info" => "Variable",
        "action.time_prev" => "◀ Time",
        "action.time_next" => "Time ▶",
        "browse.empty" => "Open a dataset to inspect variables and metadata.",
        "browse.hint" => "Select a variable to review attributes. Create a plot only when you need visualization.",
        "plot.empty" => "No plot yet. Choose Heatmap or Line after selecting a variable.",
        "plot.probe_hint" => "Create a plot to inspect values",
        "status.ready" => "Ready",
        "status.formats" => "NetCDF · HDF5 · GRIB",
        "error.select_dataset" => "Select a dataset first",
        "error.select_variable" => "Select a variable first",
        "error.no_plot" => "No active plot",
        "error.invalid_dataset" => "Invalid dataset id",
        "meta.name" => "Name",
        "meta.format" => "Format",
        "meta.path" => "Source",
        "meta.dtype" => "Type",
        "meta.shape" => "Shape",
        "meta.units" => "Units",
        "meta.dims" => "Dimensions",
        "meta.fill" => "Fill",
        "meta.scale" => "Scale",
        "meta.offset" => "Offset",
        "none" => "None",
        "slice.all" => "all",
        "slice.index" => "index",
        "status.opened" => "Opened",
        "status.closed" => "Closed",
        "status.created_plot" => "Created",
        "status.exported" => "Exported",
        "status.exported_plot" => "Exported plot",
        "plot.for" => "plot for",
        "settings.title" => "Settings",
        "settings.general" => "General",
        "settings.language" => "Language",
        "settings.theme" => "Theme",
        "settings.about" => "About",
        "settings.version" => "Version",
        "settings.license" => "License",
        "settings.formats" => "Supported formats",
        "settings.stack" => "Stack",
        other => other,
    }
}

fn zh(key: &str) -> &str {
    match key {
        "app.tagline" => "科学数据分析与可视化",
        "action.open" => "打开…",
        "action.demo" => "加载 Demo",
        "action.heatmap" => "热力图",
        "action.line" => "曲线",
        "action.export" => "导出",
        "action.settings" => "设置",
        "action.close" => "关闭",
        "menu.file" => "文件",
        "menu.view" => "视图",
        "panel.datasets" => "数据集",
        "panel.variables" => "变量",
        "panel.browse" => "数据",
        "panel.plot" => "绘图",
        "panel.inspector" => "属性",
        "panel.slice" => "维度切片",
        "panel.active_plot" => "当前图表",
        "panel.dataset_info" => "数据集",
        "panel.variable_info" => "变量",
        "action.time_prev" => "◀ 时次",
        "action.time_next" => "时次 ▶",
        "browse.empty" => "打开数据集以查看变量与元数据。",
        "browse.hint" => "选择变量可查看属性；需要可视化时再创建图表。",
        "plot.empty" => "尚无图表。选中变量后点击热力图或曲线即可创建。",
        "plot.probe_hint" => "创建图表后可查看取值",
        "status.ready" => "就绪",
        "status.formats" => "NetCDF · HDF5 · GRIB",
        "error.select_dataset" => "请先选择数据集",
        "error.select_variable" => "请先选择变量",
        "error.no_plot" => "没有活动图表",
        "error.invalid_dataset" => "无效的数据集 ID",
        "meta.name" => "名称",
        "meta.format" => "格式",
        "meta.path" => "来源",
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
        "settings.title" => "设置",
        "settings.general" => "常规",
        "settings.language" => "语言",
        "settings.theme" => "主题",
        "settings.about" => "关于",
        "settings.version" => "版本",
        "settings.license" => "许可",
        "settings.formats" => "支持格式",
        "settings.stack" => "技术栈",
        other => en(other),
    }
}
