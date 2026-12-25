# SciData Studio

[English](README.md) | [简体中文](README.zh-CN.md) | [官网](https://timeroute.github.io/scidata-studio/zh/)

跨平台科学数据分析与可视化桌面软件。面向气象与地球科学场景，聚焦 **NetCDF / HDF5 / GRIB** 读取、多维切片，以及独立的科学绘图引擎（一维曲线、二维色彩图）。

技术路线：**Rust + GPUI Kit + 独立 Plot Engine（CPU 渲染，预留 wgpu）**。

<p align="center">
  <img src="docs/screenshots/zh-light-home.png" alt="SciData Studio 欢迎页（中文 · 日间）" width="920">
</p>

## 界面截图

以下为中文界面。英文界面见 [README.md](README.md)。

### 欢迎页 — 日间 / 夜间

| 日间 | 夜间 |
| --- | --- |
| ![欢迎页日间](docs/screenshots/zh-light-home.png) | ![欢迎页夜间](docs/screenshots/zh-dark-home.png) |

### 工作流 — 数据、绘图与对比

| 数据标签 | 绘图标签 |
| --- | --- |
| ![数据标签](docs/screenshots/zh-light-data.png) | ![绘图标签](docs/screenshots/zh-light-plot.png) |

<p align="center">
  <img src="docs/screenshots/zh-light-compare.png" alt="对比标签左|右并排（中文 · 日间）" width="920">
</p>

### 设置 — 语言与主题

<p align="center">
  <img src="docs/screenshots/zh-dark-settings.png" alt="设置对话框（中文 · 夜间）" width="720">
</p>

## 当前能力

- 桌面工作台：侧栏连接管理、数据 / 绘图标签、绘图设置面板（类型、X/Y 轴、色标、切片、统计）；文件侧栏和绘图检查器可以拖动调整宽度
- 欢迎页提供打开，以及随后的查看与绘图；设置会立即应用语言和主题
- 双栏 **对比图**（可联动时次）；**拼接时次** 可将多文件合成虚拟时间序列
- 中英双语、日间/夜间主题（默认跟随系统）
- 工作流程：通过工具栏或拖入文件打开数据，不限制后缀 → 自动打开数据标签 → 在变量卡片上点击「绘图」打开绘图标签
- 格式：NetCDF（分组）、HDF5（真实维名/坐标）、GRIB（参数分组，有 lat/lon 时用地理维名）、Demo
- 可编辑切片：All / Index / Range（含步长）
- 绘图：曲线、散点、热力图、等值线；**风速** 热力图 + 矢量箭头；经纬度场叠加 **海岸线** 底图
- 滚轮缩放、Shift 拖拽平移、重置视图；色标刻度；光标探针；时次切换 / 播放
- 统计（min/max/mean/NaN）；侧栏持久化连接（关闭文件保留条目；移除才删除）
- 带坐标的 CSV 与 PNG 导出
- CPU 路径较轻（v0.1.0 release，样例 `wrfout_demo.nc`）：打开约 5 ms，热力图 960×640 约 58 ms，无界面峰值 RSS 约 19 MB；本 Linux/lavapipe 虚拟机上 GUI 打开图后约 186 MB — 见 [docs/metrics.md](docs/metrics.md)

## 性能

| 指标（release，Linux 虚拟机） | 典型值 |
| --- | --- |
| 打开样例 NetCDF | ~5 ms |
| 热力图渲染 960×640 | ~58 ms |
| 曲线渲染 960×640 | ~2 ms |
| 无界面峰值 RSS | ~19 MB |
| GUI RSS（空闲 → 打开 T2 图） | ~157 → ~186 MB |
| Release 二进制 | ~51 MB |

```bash
cargo run -p scidata-studio --release --bin scidata-bench-metrics -- tests/data/wrfout_demo.nc
```

## 下载安装

预编译安装包发布在 [GitHub Releases](https://github.com/timeroute/scidata-studio/releases)（自 **v0.1.0** 起）：

| 平台 | 架构 | 包格式 |
| --- | --- | --- |
| Linux | x86_64（`amd64`）、aarch64（`arm64`） | `.deb` 与 `.rpm` |
| macOS | Apple Silicon（`aarch64`）、Intel（`x86_64`） | `.dmg` |
| Windows | x86_64、ARM64 | 安装程序 `.exe` |

Linux 示例：

```bash
# Debian / Ubuntu（x86_64）
sudo apt install ./scidata-studio_*_amd64.deb

# Debian / Ubuntu（ARM64）
sudo apt install ./scidata-studio_*_arm64.deb

# Fedora / RHEL 系（x86_64）
sudo dnf install ./scidata-studio-*-1.x86_64.rpm

# Fedora / RHEL 系（ARM64）
sudo dnf install ./scidata-studio-*-1.aarch64.rpm
```

Linux `.deb` / `.rpm` 支持 **Ubuntu 24.04+** 与 **Fedora 40+**（以及兼容的
RHEL 9 / 衍生版）。两种格式都只把 NetCDF/HDF5 放进 `/usr/lib/scidata-studio`
（精简 NetCDF，无 libxml2/DAP），并且**不写硬性 Depends/Requires**（RPM 也关闭
了自动依赖扫描），避免新发行版 SONAME 改名导致 `apt`/`dnf` 装不上。Vulkan ICD
（如 `mesa-vulkan-drivers`）为推荐依赖。

安装后执行 `scidata-studio`。

### 国内镜像（Gitee）

镜像仓库：[gitee.com/chinesejar/scidata-studio](https://gitee.com/chinesejar/scidata-studio)。
Gitee 导入代码不会同步 GitHub Release 附件；本仓库用
`scripts/sync-release-to-gitee.sh` 在发版 CI 里把安装包挂到 Gitee Release。

在 GitHub 仓库 Settings → Secrets 中配置：

1. Secret：`GITEE_ACCESS_TOKEN`（Gitee 私人令牌，需对该仓库有 Releases 写权限）
2. 可选 Variables：`GITEE_OWNER` / `GITEE_REPO`（默认已是 `chinesejar` / `scidata-studio`）

本地一次性同步已有 tag（例如 v0.1.0）：

```bash
# 先从 GitHub Release 下好安装包到 packages/
export GITEE_ACCESS_TOKEN=...
export TAG=v0.1.2
export ASSET_DIR=packages
./scripts/sync-release-to-gitee.sh
```

## 依赖

### Rust

- Rust **1.85+**（推荐 1.100，见 `rust-toolchain.toml`）

默认 feature 会启用 **NetCDF** 与 **HDF5**（需要系统库）。Demo 与纯 Rust GRIB 始终可编。若跳过原生格式：

```bash
cargo build -p scidata-studio --no-default-features
```

### Linux

```bash
sudo apt-get install -y \
  build-essential pkg-config clang cmake \
  libfontconfig1-dev libfreetype6-dev \
  libxkbcommon-dev libxkbcommon-x11-dev \
  libxcb-xkb-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
  libwayland-dev \
  libnetcdf-dev libhdf5-dev \
  mesa-vulkan-drivers
```

Ubuntu 的 HDF5 头文件在 `/usr/include/hdf5/serial`。构建前：

```bash
./scripts/setup-hdf5-env.sh
source scripts/env.sh
```

### macOS

```bash
brew install netcdf hdf5 pkg-config
export HDF5_DIR="$(brew --prefix hdf5)"
export NETCDF_DIR="$(brew --prefix netcdf)"
export PKG_CONFIG_PATH="$NETCDF_DIR/lib/pkgconfig:$HDF5_DIR/lib/pkgconfig:${PKG_CONFIG_PATH:-}"
cargo build -p scidata-studio --release
```

### Windows

推荐用 [vcpkg](https://vcpkg.io/)（MSVC 工具链）：

```powershell
vcpkg install hdf5:x64-windows netcdf-c:x64-windows
$env:HDF5_DIR = "$env:VCPKG_ROOT\installed\x64-windows"
$env:NETCDF_DIR = "$env:VCPKG_ROOT\installed\x64-windows"
$env:PATH = "$env:HDF5_DIR\bin;$env:PATH"
# 安装 Vulkan SDK 供 GPUI 链接，然后：
cargo build -p scidata-studio --release
```

GitHub Actions 会在推送到 `main` 时编译 Linux / macOS / Windows（见 `.github/workflows/ci.yml`）。打 tag 后由 `.github/workflows/release.yml` 生成各平台安装包。

## 运行

```bash
source scripts/env.sh   # Linux：HDF5 前缀 + lavapipe + 按需会话 D-Bus
cargo run -p scidata-studio
```

无独立 GPU 的 Linux 下，`scripts/env.sh` 会自动指向 lavapipe ICD。文件对话框通过 `rfd` 调用系统原生接口（Windows / macOS 原生框；Linux 为 `xdg-desktop-portal`）。若系统选择器不可用，请将文件拖入窗口。

启动即显示工具栏、侧栏与工作台欢迎页。典型流程：

1. 用工具栏 **打开文件**，或将文件拖入窗口 — 不限制后缀，解析失败会提示。打开过的路径会保留在侧栏连接列表
2. 通过工具栏打开或拖入文件会自动打开 **数据** 标签；侧栏已保存连接也可双击 / 右键 **打开**。右键 **关闭文件** 卸载数据但保留记录；**移除** 删除侧栏条目
3. 在数据标签的变量卡片上点击 **绘图** 会打开 **绘图** 标签；绘图类型、X/Y 轴、色标、切片与统计位于该标签右侧的设置面板
4. 有图表后可用上一时次 / 下一时次切换时间步
5. **设置…** 中可改语言与主题
6. 用 **导出 ▾** 分别保存 CSV 或绘图 PNG

<p align="center">
  <img src="docs/screenshots/zh-light-plot.png" alt="热力图与标签内设置（中文 · 日间）" width="920">
</p>

### 生成样例 NetCDF

```bash
cargo run -p scidata-studio --bin scidata-gen-sample
# 写出 tests/data/wrfout_demo.nc
```

## 官网

静态站在 [`docs/`](docs/)（[English](docs/) + [中文](docs/zh/)），用于 **GitHub Pages** 托管：

- 首次推送后打开仓库 **Settings → Pages**
- 构建与部署选 **GitHub Actions**（工作流 [`.github/workflows/pages.yml`](.github/workflows/pages.yml)）
- 站点地址：https://timeroute.github.io/scidata-studio/zh/  
  英文：https://timeroute.github.io/scidata-studio/

## 工程结构

```text
apps/desktop          # GPUI Kit 桌面应用
docs/                 # GitHub Pages 官网与截图
crates/
  app-core            # 会话、打开文件、绘图文档
  data-core           # Dataset / Variable / Slice 模型
  data-processing     # 切片与降采样
  data-cache          # 切片缓存
  format-*            # NetCDF / HDF5 / GRIB / Demo 适配器
  plot-*              # 绘图核心、折线、热力图、交互状态
  render-*            # 渲染抽象与 CPU framebuffer
  ui-shell            # 品牌、语言、主题偏好
resources/colormaps   # 色标资源
```

## 测试

```bash
source scripts/env.sh
cargo test -p data-core -p data-processing -p plot-core
```

## 后续方向

- Dock 多面板布局持久化与多图联动
- wgpu GPU 加速热力图
- 更多真实 GRIB 网格语义；签名的 macOS / Windows 安装包

## 更新日志

见 [CHANGELOG.md](CHANGELOG.md)（[简体中文](CHANGELOG.zh-CN.md)）。

## 许可

Apache-2.0 — 见 [LICENSE](LICENSE)。
