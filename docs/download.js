/**
 * Point the hero Download button at the installer for this OS / CPU.
 * "Other platforms" jumps to #download with the full matrix.
 */
(function () {
  var VERSION = "0.1.2";
  var TAG = "v" + VERSION;
  var GH =
    "https://github.com/timeroute/scidata-studio/releases/download/" + TAG + "/";
  var Gitee =
    "https://gitee.com/chinesejar/scidata-studio/releases/download/" + TAG + "/";

  var ASSETS = {
    "linux-amd64-deb": {
      file: "scidata-studio_" + VERSION + "-1_amd64.deb",
      labelEn: "Linux .deb (amd64)",
      labelZh: "Linux .deb（amd64）",
      match: { os: "linux", arch: "x86_64", pkg: "deb" },
    },
    "linux-arm64-deb": {
      file: "scidata-studio_" + VERSION + "-1_arm64.deb",
      labelEn: "Linux .deb (arm64)",
      labelZh: "Linux .deb（arm64）",
      match: { os: "linux", arch: "arm64", pkg: "deb" },
    },
    "linux-x86_64-rpm": {
      file: "scidata-studio-" + VERSION + "-1.x86_64.rpm",
      labelEn: "Linux .rpm (x86_64)",
      labelZh: "Linux .rpm（x86_64）",
      match: { os: "linux", arch: "x86_64", pkg: "rpm" },
    },
    "linux-aarch64-rpm": {
      file: "scidata-studio-" + VERSION + "-1.aarch64.rpm",
      labelEn: "Linux .rpm (aarch64)",
      labelZh: "Linux .rpm（aarch64）",
      match: { os: "linux", arch: "arm64", pkg: "rpm" },
    },
    "macos-aarch64": {
      file: "scidata-studio-" + VERSION + "-macos-aarch64.dmg",
      labelEn: "macOS (Apple Silicon)",
      labelZh: "macOS（Apple Silicon）",
      match: { os: "macos", arch: "arm64" },
    },
    "macos-x86_64": {
      file: "scidata-studio-" + VERSION + "-macos-x86_64.dmg",
      labelEn: "macOS (Intel)",
      labelZh: "macOS（Intel）",
      match: { os: "macos", arch: "x86_64" },
    },
    "windows-x86_64": {
      file: "scidata-studio-" + VERSION + "-windows-x86_64-setup.exe",
      labelEn: "Windows (x86_64)",
      labelZh: "Windows（x86_64）",
      match: { os: "windows", arch: "x86_64" },
    },
    "windows-aarch64": {
      file: "scidata-studio-" + VERSION + "-windows-aarch64-setup.exe",
      labelEn: "Windows (ARM64)",
      labelZh: "Windows（ARM64）",
      match: { os: "windows", arch: "arm64" },
    },
  };

  function pageIsZh() {
    return (
      document.documentElement.lang.toLowerCase().indexOf("zh") === 0 ||
      /\/zh(?:\/|$)/.test(location.pathname)
    );
  }

  function preferGitee() {
    if (pageIsZh()) return true;
    try {
      var tz = Intl.DateTimeFormat().resolvedOptions().timeZone || "";
      if (/Shanghai|Chongqing|Urumqi|Hong_Kong|Taipei|Macau/i.test(tz)) {
        return true;
      }
    } catch (_) {}
    var langs = navigator.languages || [navigator.language || ""];
    for (var i = 0; i < langs.length; i++) {
      if (String(langs[i]).toLowerCase().indexOf("zh") === 0) return true;
    }
    return false;
  }

  function assetUrl(file) {
    return (preferGitee() ? Gitee : GH) + file;
  }

  function detectOs(ua, platform, uaPlatform) {
    var p = (uaPlatform || platform || "").toLowerCase();
    var u = (ua || "").toLowerCase();
    if (p.indexOf("win") === 0 || /windows/.test(u)) return "windows";
    if (p === "macos" || p.indexOf("mac") === 0 || /mac os|macintosh/.test(u)) {
      return "macos";
    }
    if (p.indexOf("linux") === 0 || (/linux/.test(u) && !/android/.test(u))) {
      return "linux";
    }
    if (/android/.test(u) || /iphone|ipad|ipod/.test(u)) return "other";
    return "other";
  }

  function detectArch(ua, platform, architecture) {
    var a = (architecture || "").toLowerCase();
    if (a === "arm" || a === "arm64" || a === "aarch64") return "arm64";
    if (a === "x86" || a === "x86_64" || a === "x64") return "x86_64";

    var blob = ((ua || "") + " " + (platform || "")).toLowerCase();
    if (/aarch64|arm64|apple silicon/.test(blob)) return "arm64";
    if (/armv[67]|arm\b/.test(blob) && !/darwin|mac/.test(blob)) return "arm64";
    return "x86_64";
  }

  function detectLinuxPkg(ua) {
    var u = (ua || "").toLowerCase();
    if (/fedora|rhel|centos|rocky|alma|suse|mandriva/.test(u)) return "rpm";
    return "deb";
  }

  function pickKey(os, arch, pkg) {
    if (os === "macos") {
      return arch === "arm64" ? "macos-aarch64" : "macos-x86_64";
    }
    if (os === "windows") {
      return arch === "arm64" ? "windows-aarch64" : "windows-x86_64";
    }
    if (os === "linux") {
      if (pkg === "rpm") {
        return arch === "arm64" ? "linux-aarch64-rpm" : "linux-x86_64-rpm";
      }
      return arch === "arm64" ? "linux-arm64-deb" : "linux-amd64-deb";
    }
    return null;
  }

  function detectPlatform() {
    var ua = navigator.userAgent || "";
    var platform = navigator.platform || "";
    var uaPlatform =
      navigator.userAgentData && navigator.userAgentData.platform
        ? navigator.userAgentData.platform
        : "";
    var os = detectOs(ua, platform, uaPlatform);
    var arch = detectArch(ua, platform, "");
    var pkg = os === "linux" ? detectLinuxPkg(ua) : null;

    function finish(architecture) {
      arch = detectArch(ua, platform, architecture || "");
      return {
        os: os,
        arch: arch,
        pkg: pkg,
        key: pickKey(os, arch, pkg),
      };
    }

    if (
      navigator.userAgentData &&
      typeof navigator.userAgentData.getHighEntropyValues === "function"
    ) {
      return navigator.userAgentData
        .getHighEntropyValues(["architecture", "bitness", "platform"])
        .then(function (hints) {
          if (hints.platform) {
            os = detectOs(ua, platform, hints.platform);
            pkg = os === "linux" ? detectLinuxPkg(ua) : null;
          }
          return finish(hints.architecture || "");
        })
        .catch(function () {
          return finish("");
        });
    }

    return Promise.resolve(finish(""));
  }

  function setText(el, text) {
    if (el) el.textContent = text;
  }

  function wireHero(info) {
    var primary = document.getElementById("hero-download");
    var other = document.getElementById("hero-other-platforms");
    var hint = document.getElementById("hero-download-hint");
    var zh = pageIsZh();
    if (!primary) return;

    var asset = info.key ? ASSETS[info.key] : null;
    if (!asset) {
      primary.setAttribute("href", "#download");
      setText(
        primary,
        zh ? "下载 v" + VERSION : "Download v" + VERSION
      );
      if (other) other.hidden = true;
      setText(
        hint,
        zh
          ? "未能识别当前平台，请从下方选择安装包。"
          : "Could not detect this platform — pick an installer below."
      );
      return;
    }

    primary.setAttribute("href", assetUrl(asset.file));
    setText(
      primary,
      zh
        ? "下载 " + asset.labelZh
        : "Download for " + asset.labelEn
    );

    if (other) {
      other.hidden = false;
      other.setAttribute("href", "#download");
      setText(other, zh ? "其他平台" : "Other platforms");
    }

    setText(
      hint,
      zh
        ? "已匹配当前系统 · 镜像：" + (preferGitee() ? "Gitee" : "GitHub")
        : "Matched to this device · mirror: " +
            (preferGitee() ? "Gitee" : "GitHub")
    );

    highlightDownloadItem(asset.file);
  }

  function highlightDownloadItem(file) {
    var items = document.querySelectorAll(".download-item");
    items.forEach(function (item) {
      item.classList.remove("is-detected");
      var links = item.querySelectorAll("a[href]");
      for (var i = 0; i < links.length; i++) {
        if (links[i].getAttribute("href").indexOf(file) !== -1) {
          item.classList.add("is-detected");
          break;
        }
      }
    });
  }

  function init() {
    detectPlatform().then(wireHero);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }

  window.SciDataDownload = {
    detect: detectPlatform,
    assets: ASSETS,
    version: VERSION,
  };
})();
