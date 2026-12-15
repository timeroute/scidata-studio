# 更新日志

[English](CHANGELOG.md) | [简体中文](CHANGELOG.zh-CN.md)

本文件记录 SciData Studio 的重要变更。

格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，
版本号遵循 [Semantic Versioning](https://semver.org/lang/zh-CN/)。

## [Unreleased]

### 新增

- 科学控制台界面：品牌空态、青绿仪器色板、目录 / 查看 / 可视化流程
- 设置对话框（语言、主题、版本）；打开 → 查看 → 按需绘图的渐进流程
- 可选 Cargo feature：`netcdf` / `hdf5`（默认开启）；Demo 与 GRIB 始终可用
- Windows / macOS 本地编译说明，以及 GitHub Actions CI（`ubuntu` / `macos` / `windows`，仅编译，暂不打版本）
- 项目文档双语化：默认英文的 `README.md` / `CHANGELOG.md`，并提供中文对照版本
- 支持拖放导入文件；系统选择器不可用时提供 **输入路径** 对话框
- 打开/保存走 `rfd`（系统原生 / xdg-desktop-portal）；`scripts/env.sh` 可在虚拟机上补会话 D-Bus
- 热力图色标选择（默认集：viridis / plasma / inferno / magma / cividis / turbo / coolwarm）
- 一维图可切换曲线/散点，并选择 X 轴维度；检查器可步进固定维索引
- 大二维场自动显示步进（约百万格点），NetCDF/HDF5 按 hyperslab 读取

### 新增

- 可关闭单个文件（目录 ×）、全部关闭、关闭工作区，且不影响其它已打开文件；打开工作区会合并进当前会话

### 修复

- 打开第二个文件时不再替换第一个（Demo 适配器共用了同一 dataset id / 路径匹配过宽）
- Visualize 图表类型按钮对当前图种显示选中（主色）状态

### 变更

- 空启动改为工作区优先：中心为打开文件 / 打开工作区，并显示可持久化的最近打开列表
- 「批量打开」并入「打开文件」（对话框可多选）；「打开工作区」专用于恢复会话
- 启动即类数据库 IDE 三栏：工具栏 + 侧栏 + 内容区；空内容显示版本/关于与最近列表；双击打开数据标签，绘图 / 对比各自新开标签
- 热力图 / 曲线 / 等值线等绘图操作不再放在全局顶栏
- 桌面端去掉自动加载 Demo 与工具栏「加载 Demo」按钮

### 修复

- 等值线改用 `contour` 库（d3-contour）、Chaikin 加密、Xiaolin Wu 抗锯齿描边，并过滤域边界段，避免锯齿外框
- Linux 无 portal/zenity 后端时，「打开文件」回退到输入路径，不再静默失败
- 「导出」改为下拉菜单，可分别选择 CSV 或 PNG，各自只弹一次保存框

## [0.1.0] - 2026-12-14

### 新增

- SciData Studio 桌面工作台初版（Rust + GPUI Kit）
- 数据集浏览器、变量检查器、绘图工作区与维度切片
- NetCDF / HDF5 / GRIB 以及内置 Demo WRF 格式适配器
- CPU 绘图引擎：折线图与带色标的热力图
- CSV 与绘图图像导出入口
- 中英双语界面（默认跟随系统语言）
- 日间 / 夜间主题（默认跟随系统外观，工具栏可循环切换）

### 修复

- 热力图色标锁定为整段时间序列的全局最小/最大值，保证各时次可比
