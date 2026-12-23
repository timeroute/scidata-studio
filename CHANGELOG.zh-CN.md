# 更新日志

[English](CHANGELOG.md) | [简体中文](CHANGELOG.zh-CN.md)

本文件记录 SciData Studio 的重要变更。

格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，
版本号遵循 [Semantic Versioning](https://semver.org/lang/zh-CN/)。

## [Unreleased]

## [0.1.1] - 2026-12-23

首个公开版本之后的工作台更新。

### 变更

- 工作台改用 GPUI Kit 主题色与标准组件：TabBar、StatusBar、设置对话框、DescriptionList 元数据、Tag 格式标签，以及选中态按钮
- 欢迎页保持品牌优先布局，并恢复安静的打开 / 查看 / 绘图步骤
- 绘图栅格底色与线条跟随当前浅色/深色主题
- 绘图和对比视图按可用区域渲染当前场
- 打开文件不再限制后缀；无法解析时提示错误
- 曲线和散点图用下拉菜单分别选择 X、Y 序列，廓线数据可以把高度放到 Y 轴
- 官网下载按钮按访客的系统和 CPU 架构选择安装包；站点语言跟随浏览器语言
- 官网 SEO：站点地图、结构化数据和 Search Console 验证

### 修复

- 设置中的语言和主题选项会立即生效
- 对比视图的时间步、绘图页脚和状态栏保持同一时次，左右栏使用同一张图时也只前进一步
- 数值范围较窄时，色标刻度仍能区分
- 侧栏连接列表中的文件元数据保持可读
- NetCDF 切片会保留所选轴上的最后一个点

## [0.1.0] - 2026-12-18

当前工作台的首个公开 GitHub Release。

### 修复

- Linux `.deb` / `.rpm` 以 Ubuntu 24.04+、Fedora 40+ 为基线；只把精简 NetCDF/HDF5（无 libxml2/DAP）打进 `/usr/lib/scidata-studio`，且无硬性 Depends/Requires（RPM 关闭 AutoReq）

### 新增

- 绘图滚轮缩放、Shift 拖拽平移、重置视图；色标刻度（对比度增强）
- 双栏对比图标签页，支持联动时次；Left|Right 选择器左右并排
- 经纬度热力图叠加海岸线底图
- 风速图（√(u²+v²)）并绘制矢量箭头
- GRIB 列表增强（最多 4096 条、按参数/层次合并为时间序列、lat/lon 维名）
- 多文件「拼接时次」虚拟数据集
- Apache-2.0 `LICENSE` 文件
- 应用图标（青绿 S / 数据格点标识），提供 `.icns` / `.ico` / hicolor PNG，并用于安装包与网站 favicon
- 通过 `.github/workflows/release.yml` 发布多平台安装包：
  - Linux：**`.deb` / `.rpm`**，覆盖 **x86_64（amd64）** 与 **aarch64（arm64）**
  - macOS：Apple Silicon / Intel 的 **`.dmg`**（内含 `.app`）
  - Windows：x86_64 / ARM64 的安装程序 **`.exe`**（Inno Setup）
- `docs/` 下的 GitHub Pages 官网（中/英）与产品截图
- `scidata-bench-metrics` 发布版基准工具，以及公开的 CPU / RSS 亮点
- 科学控制台界面：品牌空态、青绿仪器色板、目录 / 查看 / 可视化流程
- 设置对话框（语言、主题、版本）；打开 → 查看 → 按需绘图的渐进流程
- 可选 Cargo feature：`netcdf` / `hdf5`（默认开启）；Demo 与 GRIB 始终可用
- Windows / macOS 本地编译说明，以及 GitHub Actions CI（`ubuntu` / `macos` / `windows`）
- 项目文档双语化：默认英文的 `README.md` / `CHANGELOG.md`，并提供中文对照版本
- 支持拖放导入文件；系统选择器不可用时可拖入文件
- 打开/保存走 `rfd`（系统原生 / xdg-desktop-portal）；`scripts/env.sh` 可在虚拟机上补会话 D-Bus
- 热力图色标选择（默认集：viridis / plasma / inferno / magma / cividis / turbo / coolwarm）
- 一维图可切换曲线/散点，并选择 X 轴维度；检查器可步进固定维索引
- 大二维场自动显示步进（约百万格点），NetCDF/HDF5 按 hyperslab 读取

### 新增

- 可关闭单个文件（目录 ×）或全部关闭，且不影响其它已打开文件

### 修复

- 打开第二个文件时不再替换第一个（Demo 适配器共用了同一 dataset id / 路径匹配过宽）
- Visualize 图表类型按钮对当前图种显示选中（主色）状态

### 变更

- 去掉工作区保存/恢复概念；仅保留打开文件与侧栏连接
- 去掉「输入路径」；仅通过系统文件选择器或拖放打开
- 空启动为工具栏 + 侧栏 + 内容区；内容区仅显示版本/关于（无最近列表）
- 侧栏持久化所有打开过的文件连接；关闭文件保留条目，移除才删除；双击或右键打开加载文件
- 「批量打开」并入「打开文件」（对话框可多选）
- 启动即类数据库 IDE 三栏：工具栏 + 侧栏 + 内容区；空内容显示版本/关于；双击 / 打开打开数据标签，绘图 / 对比各自新开标签
- 热力图 / 曲线 / 等值线等绘图操作不再放在全局顶栏
- 桌面端去掉自动加载 Demo 与工具栏「加载 Demo」按钮

### 修复

- 等值线改用 `contour` 库（d3-contour）、Chaikin 加密、Xiaolin Wu 抗锯齿描边，并过滤域边界段，避免锯齿外框
- Linux 无 portal/zenity 后端时，「打开文件」给出明确错误并依赖拖放，不再静默失败
- 「导出」改为下拉菜单，可分别选择 CSV 或 PNG，各自只弹一次保存框
- SciData Studio 桌面工作台初版（Rust + GPUI Kit）、格式适配器、CPU 绘图引擎、中英双语与日夜间主题
- 热力图色标锁定为整段时间序列的全局最小/最大值，保证各时次可比
