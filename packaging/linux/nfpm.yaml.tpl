name: scidata-studio
arch: __NFPM_ARCH__
platform: linux
version: __VERSION__
release: "1"
section: science
priority: optional
maintainer: SciData Studio Contributors <noreply@users.noreply.github.com>
description: |
  SciData Studio — cross-platform scientific data visualization desktop app.
  Open NetCDF / HDF5 / GRIB files, slice multidimensional variables, and plot
  line charts and heatmaps.
vendor: SciData Studio
homepage: https://github.com/timeroute/scidata-studio
license: Apache-2.0
contents:
  - src: __PKGROOT__/usr/bin/scidata-studio
    dst: /usr/bin/scidata-studio
    file_info:
      mode: 0755
  # Vendored NetCDF/HDF5 only (RPATH). Ubuntu 24.04+ / Fedora 40+.
  - src: __PKGROOT__/usr/lib/scidata-studio
    dst: /usr/lib/scidata-studio
    type: tree
  - src: __DESKTOP__
    dst: /usr/share/applications/scidata-studio.desktop
  - src: __PKGROOT__/usr/share/pixmaps/scidata-studio.png
    dst: /usr/share/pixmaps/scidata-studio.png
  - src: __PKGROOT__/usr/share/icons/hicolor/256x256/apps/scidata-studio.png
    dst: /usr/share/icons/hicolor/256x256/apps/scidata-studio.png
  - src: __PKGROOT__/usr/share/icons/hicolor/128x128/apps/scidata-studio.png
    dst: /usr/share/icons/hicolor/128x128/apps/scidata-studio.png
  - src: __PKGROOT__/usr/share/icons/hicolor/64x64/apps/scidata-studio.png
    dst: /usr/share/icons/hicolor/64x64/apps/scidata-studio.png
  - src: __PKGROOT__/usr/share/icons/hicolor/48x48/apps/scidata-studio.png
    dst: /usr/share/icons/hicolor/48x48/apps/scidata-studio.png
  - src: __PKGROOT__/usr/share/icons/hicolor/32x32/apps/scidata-studio.png
    dst: /usr/share/icons/hicolor/32x32/apps/scidata-studio.png
  - src: __README__
    dst: /usr/share/doc/scidata-studio/README.md
  - src: __README_ZH__
    dst: /usr/share/doc/scidata-studio/README.zh-CN.md
# No hard Depends/Requires on drifting SONAME packages. nfpm's RPM writer
# also disables AutoReqProv, so ELF NEEDED lines do not become Requires.
# Desktop libs and curl/ssl come from Ubuntu 24.04+ / Fedora 40+.
recommends:
  - xdg-desktop-portal
  - mesa-vulkan-drivers
rpm:
  compression: gzip
overrides:
  deb:
    depends: []
  rpm:
    depends: []
