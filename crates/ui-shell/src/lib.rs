//! Shared UI shell helpers: branding, locale, and theme preference.

mod i18n;
mod preferences;

pub use i18n::{LanguagePreference, Locale, ThemePreference, t};
pub use preferences::{UserPreferences, config_dir};

pub const APP_NAME: &str = "SciData Studio";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const APP_LICENSE: &str = "Apache-2.0";

pub fn app_tagline(locale: Locale) -> String {
    t("app.tagline", locale)
}

/// Resolve UI locale from preference + process environment.
pub fn resolve_locale(pref: LanguagePreference) -> Locale {
    match pref {
        LanguagePreference::English => Locale::En,
        LanguagePreference::Chinese => Locale::Zh,
        LanguagePreference::System => detect_system_locale(),
    }
}

fn detect_system_locale() -> Locale {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(key) {
            let lower = val.to_ascii_lowercase();
            if lower.starts_with("zh") {
                return Locale::Zh;
            }
            if !val.is_empty() && val != "C" && val != "POSIX" {
                return Locale::En;
            }
        }
    }
    Locale::En
}
