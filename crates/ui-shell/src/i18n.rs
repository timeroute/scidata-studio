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
        "app.tagline" => "Scientific data inspection and visualization",
        "action.open" => "Open files",
        "action.heatmap" => "Heatmap",
        "action.line" => "Line",
        "action.scatter" => "Scatter",
        "action.export" => "Export",
        "action.copy" => "Copy",
        "action.copy_all" => "Copy all",
        "action.plot" => "Plot",
        "status.copied" => "Copied to clipboard",
        "action.contour" => "Contour",
        "action.vector" => "Vector speed",
        "action.compare" => "Compare plots",
        "action.reset_view" => "Reset view",
        "action.concat_time" => "Concat time",
        "error.concat_need_files" => "Open at least two files and select a shared variable",
        "compare.left" => "Left plot",
        "compare.right" => "Right plot",
        "compare.link_time_on" => "Link time: on",
        "compare.link_time_off" => "Link time: off",
        "action.play" => "Play",
        "action.pause" => "Pause",
        "action.close_file" => "Close file",
        "action.open_connection" => "Open",
        "action.reveal_location" => "Open file location",
        "action.remove_connection" => "Remove",
        "action.close_all" => "Close all",
        "status.reveal_location" => "Opened location",
        "error.reveal_location" => "Could not open file location",
        "panel.stats" => "Statistics",
        "stats.empty" => "No statistics. Create a plot to compute minimum, maximum, and mean.",
        "error.need_uv" => "U and V components are required (for example, U10 and V10)",
        "plot.collapsed_1d" => "Slice is one-dimensional; displaying a profile",
        "plot.colormap" => "Colorbar",
        "plot.type" => "Plot type",
        "plot.x_axis" => "X axis",
        "plot.y_axis" => "Y values",
        "export.csv" => "CSV…",
        "export.image" => "Image (PNG)…",
        "action.close" => "Close",
        "drop.hint" => "Drag .nc / .h5 / .grib2 files into the window to open them.",
        "error.dialog_unavailable" => "System file dialog is unavailable. Drag files into the window to open them.",
        "error.drop_unsupported" => "Dropped file type is not supported",
        "error.export_png" => "Failed to write plot PNG",
        "panel.connections" => "Connections",
        "connections.empty" => "No connections. Use Open files to add a dataset.",
        "connections.filter" => "Filter connections…",
        "connections.file" => "File",
        "home.toolbar_hint" => "Open files from the toolbar or drag them into the window. Double-click a connection to open its Data tab.",
        "home.kicker" => "Scientific workbench",
        "home.lead" => "Open NetCDF, HDF5, or GRIB files. Inspect fields first, then plot only when you need a figure.",
        "home.step1.title" => "Open",
        "home.step1.body" => "Load files from the toolbar or by drag-and-drop.",
        "home.step2.title" => "Inspect",
        "home.step2.body" => "Review variables, dimensions, and attributes in the Data tab.",
        "home.step3.title" => "Plot",
        "home.step3.body" => "Create a plot from a variable card; tune type and slice in-tab.",
        "meta.fields" => "fields",
        "panel.variables" => "Variables",
        "panel.groups" => "Groups",
        "panel.plot" => "Plot",
        "panel.inspector" => "Inspector",
        "panel.slice" => "Slice",
        "panel.active_plot" => "Active plot",
        "panel.dataset_info" => "Dataset",
        "tab.file" => "Data",
        "tab.plot" => "Plot",
        "tab.compare" => "Compare",
        "editor.empty" => "No tab open",
        "editor.empty.hint" => "Double-click a connection to open its Data tab.",
        "compare.picker" => "Select a plot from another open file",
        "compare.empty" => "No plots available. Open a Data tab and create a plot first.",
        "action.time_prev" => "◀ Previous step",
        "action.time_next" => "Next step ▶",
        "plot.time_label" => "Time step",
        "browse.empty" => "No dataset open",
        "browse.hint" => "Select a variable in the sidebar, then click Plot in the Data tab to open a plot tab.",
        "browse.sub" => "Inspect variables, dimensions, and attributes from NetCDF, HDF5, and GRIB files.",
        "error.connection_missing" => "Connection path no longer exists",
        "plot.empty" => "No plot",
        "plot.empty.hint" => "Select a variable and click Plot in the Data tab.",
        "plot.probe_hint" => "Move the cursor over the plot to probe values",
        "status.ready" => "Ready",
        "status.formats" => "NetCDF · HDF5 · GRIB",
        "error.select_dataset" => "Select a dataset first",
        "error.select_variable" => "Select a variable first",
        "error.plot_kind_mismatch" => "The plot type does not match the variable's dimensions",
        "error.no_plot" => "No active plot",
        "error.invalid_dataset" => "Invalid dataset id",
        "meta.name" => "Name",
        "meta.format" => "Format",
        "meta.path" => "Source",
        "meta.size" => "Size",
        "meta.modified" => "Modified",
        "meta.dtype" => "Type",
        "meta.shape" => "Shape",
        "meta.units" => "Units",
        "meta.dims" => "Dimensions",
        "meta.fill" => "Fill",
        "meta.scale" => "Scale",
        "meta.offset" => "Offset",
        "none" => "None",
        "slice.all" => "all",
        "status.opened" => "Opened",
        "status.exported" => "Exported",
        "status.exported_plot" => "Plot exported",
        "settings.title" => "Settings",
        "settings.language" => "Language",
        "settings.theme" => "Theme",
        "settings.about" => "About",
        "settings.version" => "Version",
        "settings.license" => "License",
        "settings.formats" => "Supported formats",
        "settings.stack" => "Libraries",
        other => other,
    }
}

fn zh(key: &str) -> &str {
    match key {
        "app.tagline" => "科学数据检查与可视化",
        "action.open" => "打开文件",
        "action.heatmap" => "热力图",
        "action.line" => "曲线",
        "action.scatter" => "散点",
        "action.export" => "导出",
        "action.copy" => "复制",
        "action.copy_all" => "全部复制",
        "action.plot" => "绘图",
        "status.copied" => "已复制到剪贴板",
        "action.contour" => "等值线",
        "action.vector" => "风速",
        "action.compare" => "对比图",
        "action.reset_view" => "重置视图",
        "action.concat_time" => "拼接时次",
        "error.concat_need_files" => "请至少打开两个文件并选择共有变量",
        "compare.left" => "左侧图",
        "compare.right" => "右侧图",
        "compare.link_time_on" => "联动时次：开",
        "compare.link_time_off" => "联动时次：关",
        "action.play" => "播放",
        "action.pause" => "暂停",
        "action.close_file" => "关闭文件",
        "action.open_connection" => "打开",
        "action.reveal_location" => "打开文件位置",
        "action.remove_connection" => "移除",
        "action.close_all" => "全部关闭",
        "status.reveal_location" => "已打开位置",
        "error.reveal_location" => "无法打开文件位置",
        "panel.stats" => "统计量",
        "stats.empty" => "无统计量；创建绘图后计算最小值、最大值与均值",
        "error.need_uv" => "缺少 U、V 分量（例如 U10、V10）",
        "plot.collapsed_1d" => "切片为一维，显示剖面曲线",
        "plot.colormap" => "色标",
        "plot.type" => "绘图类型",
        "plot.x_axis" => "X 轴",
        "plot.y_axis" => "Y 值",
        "export.csv" => "CSV…",
        "export.image" => "图片 (PNG)…",
        "action.close" => "关闭",
        "drop.hint" => "将 .nc / .h5 / .grib2 文件拖入窗口即可打开。",
        "error.dialog_unavailable" => "系统文件对话框不可用。请将文件拖入窗口以打开。",
        "error.drop_unsupported" => "不支持拖入的文件类型",
        "error.export_png" => "写入绘图 PNG 失败",
        "panel.connections" => "连接",
        "connections.empty" => "无连接。通过「打开文件」添加数据集。",
        "connections.filter" => "筛选连接…",
        "connections.file" => "文件",
        "home.toolbar_hint" => "通过工具栏打开文件，或将文件拖入窗口。双击连接可打开数据标签。",
        "home.kicker" => "科学数据工作台",
        "home.lead" => "打开 NetCDF、HDF5 或 GRIB 文件。先检查字段，需要时再绘图。",
        "home.step1.title" => "打开",
        "home.step1.body" => "用工具栏打开，或将文件拖入窗口。",
        "home.step2.title" => "检查",
        "home.step2.body" => "在数据标签中查看变量、维度与属性。",
        "home.step3.title" => "绘图",
        "home.step3.body" => "在变量卡片上创建图，类型与切片在标签内调整。",
        "meta.fields" => "字段",
        "panel.variables" => "变量",
        "panel.groups" => "分组",
        "panel.plot" => "绘图",
        "panel.inspector" => "检查器",
        "panel.slice" => "切片",
        "panel.active_plot" => "当前图",
        "panel.dataset_info" => "数据集",
        "tab.file" => "数据",
        "tab.plot" => "绘图",
        "tab.compare" => "对比",
        "editor.empty" => "无打开的标签",
        "editor.empty.hint" => "双击连接可打开数据标签。",
        "compare.picker" => "从其他已打开文件中选择绘图",
        "compare.empty" => "无可用绘图。请先打开数据标签并创建绘图。",
        "action.time_prev" => "◀ 上一时次",
        "action.time_next" => "下一时次 ▶",
        "plot.time_label" => "时次",
        "browse.empty" => "尚未打开数据集",
        "browse.hint" => "在侧栏选择变量，再于数据标签中点击「绘图」以打开绘图标签。",
        "browse.sub" => "检查 NetCDF、HDF5、GRIB 文件中的变量、维度与属性。",
        "error.connection_missing" => "连接路径已不存在",
        "plot.empty" => "无绘图",
        "plot.empty.hint" => "在侧栏选择变量，再于数据标签中点击「绘图」。",
        "plot.probe_hint" => "将光标移至绘图区以读取数值",
        "status.ready" => "就绪",
        "status.formats" => "NetCDF · HDF5 · GRIB",
        "error.select_dataset" => "请先选择数据集",
        "error.select_variable" => "请先选择变量",
        "error.plot_kind_mismatch" => "绘图类型与变量维度不匹配",
        "error.no_plot" => "没有活动图表",
        "error.invalid_dataset" => "无效的数据集 ID",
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
        "none" => "无",
        "slice.all" => "全部",
        "status.opened" => "已打开",
        "status.exported" => "已导出",
        "status.exported_plot" => "已导出绘图",
        "settings.title" => "设置",
        "settings.language" => "语言",
        "settings.theme" => "主题",
        "settings.about" => "关于",
        "settings.version" => "版本",
        "settings.license" => "许可",
        "settings.formats" => "支持格式",
        "settings.stack" => "依赖库",
        other => en(other),
    }
}
