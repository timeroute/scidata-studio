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
        "app.tagline" => "Read scientific arrays. Inspect. Plot when ready.",
        "action.open" => "Open files",
        "action.path" => "Enter path",
        "action.open_path" => "Open",
        "action.demo" => "Load Demo",
        "action.open.hint" => "Select one or more NetCDF / HDF5 / GRIB files",
        "action.heatmap" => "Heatmap",
        "action.line" => "Line",
        "action.scatter" => "Scatter",
        "action.export" => "Export",
        "action.copy" => "Copy",
        "action.copy_all" => "Copy all",
        "status.copied" => "Copied to clipboard",
        "action.contour" => "Contour",
        "action.vector" => "Vector speed",
        "action.compare" => "Compare plots",
        "action.play" => "Play",
        "action.pause" => "Pause",
        "action.reset_view" => "Reset view",
        "action.save_workspace" => "Save workspace…",
        "action.open_workspace" => "Open workspace",
        "action.close_file" => "Close file",
        "action.close_all" => "Close all",
        "action.close_workspace" => "Close workspace",
        "status.workspace_saved" => "Workspace saved",
        "error.no_workspace" => "No workspace session to close",
        "panel.stats" => "Stats",
        "stats.empty" => "No stats yet — create a plot",
        "error.need_uv" => "Need U/V components (e.g. U10 and V10)",
        "plot.collapsed_1d" => "slice is 1-D — showing profile",
        "plot.colormap" => "Colorbar",
        "plot.type" => "Chart type",
        "plot.x_axis" => "X axis",
        "plot.y_axis" => "Y values",
        "export.csv" => "CSV…",
        "export.image" => "Image (PNG)…",
        "action.settings" => "Settings",
        "action.close" => "Close",
        "path.title" => "Open by path",
        "path.hint" => "Paste or type an absolute path to a NetCDF, HDF5, or GRIB file.",
        "path.placeholder" => "/path/to/data.nc",
        "drop.hint" => "Or drag .nc / .h5 / .grib2 files into this window",
        "error.dialog_unavailable" => "System file dialog unavailable — enter a path or drag a file in",
        "error.empty_path" => "Enter a file path first",
        "error.drop_unsupported" => "Dropped file type is not supported",
        "error.export_png" => "Failed to write plot PNG",
        "menu.file" => "File",
        "menu.view" => "Plot",
        "panel.catalog" => "Catalog",
        "panel.datasets" => "Datasets",
        "panel.variables" => "Variables",
        "panel.browse" => "Inspect",
        "panel.plot" => "Visualize",
        "panel.inspector" => "Inspector",
        "panel.slice" => "Slice",
        "panel.active_plot" => "Active plot",
        "panel.dataset_info" => "Dataset",
        "panel.variable_info" => "Selected variable",
        "panel.workflow" => "Workflow",
        "action.time_prev" => "◀ Prev time",
        "action.time_next" => "Next time ▶",
        "plot.time_label" => "Time step",
        "browse.empty" => "No dataset open",
        "browse.hint" => "Pick a variable in the catalog to read attributes, shape, and units. Plotting is optional.",
        "browse.hero" => "SciData Studio",
        "browse.sub" => "Open data files, or restore a workspace. Inspect first; plot only when you need a figure.",
        "browse.step1" => "1 · Open",
        "browse.step2" => "2 · Inspect",
        "browse.step3" => "3 · Visualize",
        "browse.step1.desc" => "Open or drop a scientific file",
        "browse.step2.desc" => "Read fields & metadata",
        "browse.step3.desc" => "Heatmap or line on demand",
        "recent.title" => "Recent",
        "recent.empty" => "No recent files or workspaces yet",
        "recent.file" => "File",
        "recent.workspace" => "Workspace",
        "error.recent_missing" => "Recent path no longer exists",
        "plot.empty" => "No figure yet",
        "plot.empty.hint" => "Select a variable, then choose Heatmap or Line. The canvas stays quiet until you ask for ink.",
        "plot.probe_hint" => "No active figure",
        "status.ready" => "Ready — open a file or workspace to begin",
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
        "app.tagline" => "读取科学数组 · 先查看 · 再按需绘图",
        "action.open" => "打开文件",
        "action.path" => "输入路径",
        "action.open_path" => "打开",
        "action.demo" => "加载 Demo",
        "action.open.hint" => "可多选 NetCDF / HDF5 / GRIB 文件",
        "action.heatmap" => "热力图",
        "action.line" => "曲线",
        "action.scatter" => "散点",
        "action.export" => "导出",
        "action.copy" => "复制",
        "action.copy_all" => "全部复制",
        "status.copied" => "已复制到剪贴板",
        "action.contour" => "等值线",
        "action.vector" => "风速",
        "action.compare" => "对比图",
        "action.play" => "播放",
        "action.pause" => "暂停",
        "action.reset_view" => "重置视图",
        "action.save_workspace" => "保存工作区…",
        "action.open_workspace" => "打开工作区",
        "action.close_file" => "关闭文件",
        "action.close_all" => "全部关闭",
        "action.close_workspace" => "关闭工作区",
        "status.workspace_saved" => "工作区已保存",
        "error.no_workspace" => "当前没有可关闭的工作区会话",
        "panel.stats" => "统计",
        "stats.empty" => "尚无统计 — 先创建图",
        "error.need_uv" => "需要 U/V 分量（如 U10 与 V10）",
        "plot.collapsed_1d" => "切片为一维 — 显示剖面曲线",
        "plot.colormap" => "色标",
        "plot.type" => "图表类型",
        "plot.x_axis" => "X 轴",
        "plot.y_axis" => "Y 值",
        "export.csv" => "CSV…",
        "export.image" => "图片 (PNG)…",
        "action.settings" => "设置",
        "action.close" => "关闭",
        "path.title" => "通过路径打开",
        "path.hint" => "粘贴或输入 NetCDF / HDF5 / GRIB 文件的绝对路径。",
        "path.placeholder" => "/path/to/data.nc",
        "drop.hint" => "也可将 .nc / .h5 / .grib2 文件拖入此窗口（可多个）",
        "error.dialog_unavailable" => "系统文件对话框不可用 — 请输入路径或拖入文件",
        "error.empty_path" => "请先输入文件路径",
        "error.drop_unsupported" => "不支持拖入的文件类型",
        "error.export_png" => "写入绘图 PNG 失败",
        "menu.file" => "文件",
        "menu.view" => "绘图",
        "panel.catalog" => "目录",
        "panel.datasets" => "数据集",
        "panel.variables" => "变量",
        "panel.browse" => "查看",
        "panel.plot" => "可视化",
        "panel.inspector" => "检查器",
        "panel.slice" => "切片",
        "panel.active_plot" => "当前图",
        "panel.dataset_info" => "数据集",
        "panel.variable_info" => "当前变量",
        "panel.workflow" => "流程",
        "action.time_prev" => "◀ 上一时次",
        "action.time_next" => "下一时次 ▶",
        "plot.time_label" => "时次",
        "browse.empty" => "尚未打开数据集",
        "browse.hint" => "在目录中选择变量，查看属性、形状与单位；绘图是可选步骤。",
        "browse.hero" => "SciData Studio",
        "browse.sub" => "打开数据文件，或恢复工作区。先查看，需要时再绘图。",
        "browse.step1" => "1 · 打开",
        "browse.step2" => "2 · 查看",
        "browse.step3" => "3 · 可视化",
        "browse.step1.desc" => "打开或拖入科学数据文件",
        "browse.step2.desc" => "读取字段与元数据",
        "browse.step3.desc" => "按需热力图或曲线",
        "recent.title" => "最近打开",
        "recent.empty" => "还没有最近打开的文件或工作区",
        "recent.file" => "文件",
        "recent.workspace" => "工作区",
        "error.recent_missing" => "最近路径已不存在",
        "plot.empty" => "还没有图",
        "plot.empty.hint" => "先选变量，再点热力图或曲线。画布会保持安静，直到你主动要求渲染。",
        "plot.probe_hint" => "尚无活动图",
        "status.ready" => "就绪 — 打开文件或工作区以开始",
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
