/**
 * Prefer the browser / OS language for the docs site.
 * Manual EN / 中文 clicks set localStorage and stick across visits.
 */
(function () {
  var KEY = "scidata-site-lang";

  function readOverride() {
    try {
      var stored = localStorage.getItem(KEY);
      if (stored === "en" || stored === "zh") return stored;
    } catch (_) {}
    return null;
  }

  function detectSystemLang() {
    var list =
      navigator.languages && navigator.languages.length
        ? navigator.languages
        : [navigator.language || navigator.userLanguage || "en"];
    for (var i = 0; i < list.length; i++) {
      if (String(list[i]).toLowerCase().indexOf("zh") === 0) return "zh";
    }
    return "en";
  }

  function preferredLang() {
    return readOverride() || detectSystemLang();
  }

  function onZhPath(pathname) {
    return /\/zh(?:\/|$)/.test(pathname);
  }

  function toZhUrl(pathname) {
    if (/\/index\.html$/i.test(pathname)) {
      return pathname.replace(/\/index\.html$/i, "/zh/");
    }
    if (/\/$/.test(pathname)) return pathname + "zh/";
    return pathname + "/zh/";
  }

  function toEnUrl(pathname) {
    return pathname.replace(/\/zh(?:\/index\.html)?\/?$/i, "/");
  }

  function syncLangSwitch() {
    var links = document.querySelectorAll(".lang-switch a[data-lang]");
    if (!links.length) return;
    links.forEach(function (a) {
      a.addEventListener("click", function () {
        var lang = a.getAttribute("data-lang");
        if (lang !== "en" && lang !== "zh") return;
        try {
          localStorage.setItem(KEY, lang);
        } catch (_) {}
      });
    });
  }

  var path = location.pathname;
  var onZh = onZhPath(path);
  var want = preferredLang();

  if (want === "zh" && !onZh) {
    location.replace(toZhUrl(path) + location.search + location.hash);
    return;
  }
  if (want === "en" && onZh) {
    location.replace(toEnUrl(path) + location.search + location.hash);
    return;
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", syncLangSwitch);
  } else {
    syncLangSwitch();
  }

  // Expose for tests / debugging.
  window.SciDataSiteLang = {
    preferred: preferredLang,
    system: detectSystemLang,
    override: readOverride,
    key: KEY,
  };
})();
