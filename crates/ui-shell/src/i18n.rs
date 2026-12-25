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
        "app.tagline" => "NetCDF · HDF5 · GRIB",
        "action.open" => "Open",
        "action.open_files" => "Open…",
        "action.settings" => "Settings…",
        "file.open_title" => "Open",
        "action.heatmap" => "Heatmap",
        "action.line" => "Line",
        "action.scatter" => "Scatter",
        "action.export" => "Export",
        "action.copy" => "Copy",
        "action.copy_all" => "Copy all",
        "action.plot" => "Plot",
        "status.copied" => "Copied",
        "action.contour" => "Contour",
        "action.vector" => "Wind",
        "action.compare" => "Compare",
        "action.reset_view" => "Reset",
        "action.concat_time" => "Concat",
        "error.concat_need_files" => "Need two files and a shared variable",
        "compare.left" => "Left plot",
        "compare.right" => "Right plot",
        "compare.link_time_on" => "Link time",
        "compare.link_time_off" => "Unlink time",
        "action.play" => "Play",
        "action.pause" => "Pause",
        "action.close_file" => "Close",
        "action.open_connection" => "Open",
        "action.reveal_location" => "Show in folder",
        "action.remove_connection" => "Remove from list",
        "action.close_all" => "Close all",
        "status.reveal_location" => "Opened folder",
        "error.reveal_location" => "Could not open folder",
        "panel.stats" => "Stats",
        "stats.empty" => "—",
        "error.need_uv" => "Need U and V (e.g. U10, V10)",
        "plot.collapsed_1d" => "1-D slice",
        "plot.colormap" => "Colormap",
        "plot.type" => "Type",
        "plot.x_axis" => "X",
        "plot.y_axis" => "Y",
        "plot.color_scale" => "Color",
        "plot.color_all_times" => "all times",
        "export.csv" => "CSV…",
        "export.image" => "PNG…",
        "action.close" => "Close",
        "drop.hint" => "Drop a file",
        "error.dialog_unavailable" => "File dialog unavailable — drop files instead",
        "error.drop_unsupported" => "Unsupported file type",
        "error.export_png" => "PNG export failed",
        "panel.connections" => "Files",
        "connections.empty" => "No files",
        "connections.filter" => "Filter…",
        "connections.file" => "File",
        "home.lead" => "NetCDF, HDF5, and GRIB",
        "home.steps" => "Open a file, inspect fields, then plot",
        "meta.fields" => "fields",
        "panel.variables" => "Variables",
        "panel.groups" => "Groups",
        "panel.plot" => "Plot",
        "panel.inspector" => "Inspector",
        "panel.slice" => "Slice",
        "panel.active_plot" => "Plot",
        "panel.dataset_info" => "Dataset",
        "tab.file" => "Data",
        "tab.plot" => "Plot",
        "tab.compare" => "Compare",
        "editor.empty" => "No tab",
        "editor.empty.hint" => "Double-click a file",
        "compare.empty" => "No plots yet",
        "action.time_prev" => "Previous time",
        "action.time_next" => "Next time",
        "action.slice_prev" => "Previous index",
        "action.slice_next" => "Next index",
        "plot.time_label" => "t",
        "browse.empty" => "No dataset",
        "browse.hint" => "Select a variable, then Plot",
        "error.connection_missing" => "Path missing",
        "plot.empty" => "No plot",
        "plot.empty.hint" => "",
        "plot.probe_hint" => "",
        "status.ready" => "Ready",
        "status.formats" => "NetCDF · HDF5 · GRIB",
        "error.select_dataset" => "Select a dataset",
        "error.select_variable" => "Select a variable",
        "error.plot_kind_mismatch" => "Type does not match dimensions",
        "error.no_plot" => "No plot",
        "error.invalid_dataset" => "Invalid dataset",
        "meta.name" => "Name",
        "meta.format" => "Format",
        "meta.path" => "Source",
        "meta.size" => "Size",
        "meta.modified" => "Modified",
        "meta.dtype" => "Type",
        "meta.shape" => "Shape",
        "meta.units" => "Units",
        "meta.dims" => "Dims",
        "meta.fill" => "Fill",
        "meta.scale" => "Scale",
        "meta.offset" => "Offset",
        "none" => "—",
        "slice.all" => "all",
        "status.opened" => "Opened",
        "status.exported" => "Exported",
        "status.exported_plot" => "Exported",
        "settings.title" => "Settings",
        "settings.language" => "Language",
        "settings.theme" => "Theme",
        "settings.about" => "About",
        "settings.version" => "Version",
        "settings.license" => "License",
        "settings.formats" => "Formats",
        "settings.stack" => "Libraries",
        other => other,
    }
}

fn zh(key: &str) -> &str {
    match key {
        "app.tagline" => "NetCDF · HDF5 · GRIB",
        "action.open" => "打开",
        "action.open_files" => "打开…",
        "action.settings" => "设置…",
        "file.open_title" => "打开",
        "action.heatmap" => "热力图",
        "action.line" => "曲线",
        "action.scatter" => "散点",
        "action.export" => "导出",
        "action.copy" => "复制",
        "action.copy_all" => "全部复制",
        "action.plot" => "绘图",
        "status.copied" => "已复制",
        "action.contour" => "等值线",
        "action.vector" => "风速",
        "action.compare" => "对比",
        "action.reset_view" => "重置",
        "action.concat_time" => "拼接",
        "error.concat_need_files" => "需两个文件和共有变量",
        "compare.left" => "左侧图",
        "compare.right" => "右侧图",
        "compare.link_time_on" => "联动时次",
        "compare.link_time_off" => "取消联动",
        "action.play" => "播放",
        "action.pause" => "暂停",
        "action.close_file" => "关闭",
        "action.open_connection" => "打开",
        "action.reveal_location" => "打开位置",
        "action.remove_connection" => "从列表移除",
        "action.close_all" => "全部关闭",
        "status.reveal_location" => "已打开位置",
        "error.reveal_location" => "无法打开位置",
        "panel.stats" => "统计",
        "stats.empty" => "—",
        "error.need_uv" => "需要 U、V（如 U10、V10）",
        "plot.collapsed_1d" => "一维切片",
        "plot.colormap" => "色标",
        "plot.type" => "类型",
        "plot.x_axis" => "X",
        "plot.y_axis" => "Y",
        "plot.color_scale" => "色标",
        "plot.color_all_times" => "全部时次",
        "export.csv" => "CSV…",
        "export.image" => "PNG…",
        "action.close" => "关闭",
        "drop.hint" => "拖入文件",
        "error.dialog_unavailable" => "无法打开文件对话框，请拖入文件",
        "error.drop_unsupported" => "不支持的文件类型",
        "error.export_png" => "PNG 导出失败",
        "panel.connections" => "文件",
        "connections.empty" => "无文件",
        "connections.filter" => "筛选…",
        "connections.file" => "文件",
        "home.lead" => "NetCDF、HDF5、GRIB",
        "home.steps" => "打开文件，查看变量，再按需绘图",
        "meta.fields" => "字段",
        "panel.variables" => "变量",
        "panel.groups" => "分组",
        "panel.plot" => "绘图",
        "panel.inspector" => "检查器",
        "panel.slice" => "切片",
        "panel.active_plot" => "绘图",
        "panel.dataset_info" => "数据集",
        "tab.file" => "数据",
        "tab.plot" => "绘图",
        "tab.compare" => "对比",
        "editor.empty" => "无标签",
        "editor.empty.hint" => "双击文件打开",
        "compare.empty" => "暂无绘图",
        "action.time_prev" => "上一时次",
        "action.time_next" => "下一时次",
        "action.slice_prev" => "上一索引",
        "action.slice_next" => "下一索引",
        "plot.time_label" => "t",
        "browse.empty" => "无数据",
        "browse.hint" => "选择变量后绘图",
        "error.connection_missing" => "路径不存在",
        "plot.empty" => "无绘图",
        "plot.empty.hint" => "",
        "plot.probe_hint" => "",
        "status.ready" => "就绪",
        "status.formats" => "NetCDF · HDF5 · GRIB",
        "error.select_dataset" => "请选择数据集",
        "error.select_variable" => "请选择变量",
        "error.plot_kind_mismatch" => "类型与维度不匹配",
        "error.no_plot" => "无绘图",
        "error.invalid_dataset" => "无效数据集",
        "meta.name" => "名称",
        "meta.format" => "格式",
        "meta.path" => "来源",
        "meta.size" => "大小",
        "meta.modified" => "修改时间",
        "meta.dtype" => "类型",
        "meta.shape" => "形状",
        "meta.units" => "单位",
        "meta.dims" => "维度",
        "meta.fill" => "缺测",
        "meta.scale" => "缩放",
        "meta.offset" => "偏移",
        "none" => "—",
        "slice.all" => "全部",
        "status.opened" => "已打开",
        "status.exported" => "已导出",
        "status.exported_plot" => "已导出",
        "settings.title" => "设置",
        "settings.language" => "语言",
        "settings.theme" => "主题",
        "settings.about" => "关于",
        "settings.version" => "版本",
        "settings.license" => "许可",
        "settings.formats" => "格式",
        "settings.stack" => "依赖",
        other => en(other),
    }
}
