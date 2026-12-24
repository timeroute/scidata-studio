//! Persist Settings panel choices across launches.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::i18n::{LanguagePreference, ThemePreference};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct UserPreferences {
    #[serde(default)]
    pub language: LanguagePreference,
    #[serde(default)]
    pub theme: ThemePreference,
}

impl UserPreferences {
    pub fn load() -> Self {
        let Some(path) = preferences_path() else {
            return Self::default();
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        serde_json::from_str(&text).unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = preferences_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let Ok(text) = serde_json::to_string_pretty(self) else {
            return;
        };
        let _ = std::fs::write(path, text);
    }
}

fn preferences_path() -> Option<PathBuf> {
    Some(config_dir()?.join("preferences.json"))
}

/// Directory holding per-user state (preferences, connection history).
///
/// Single source of truth for every persisted file so they cannot drift
/// apart: `XDG_CONFIG_HOME` wins, then `HOME`, then `USERPROFILE`
/// (Windows usually has no `HOME`).
pub fn config_dir() -> Option<PathBuf> {
    resolve_config_dir(
        std::env::var_os("XDG_CONFIG_HOME"),
        std::env::var_os("HOME"),
        std::env::var_os("USERPROFILE"),
    )
}

fn resolve_config_dir(
    xdg_config_home: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
    userprofile: Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    if let Some(xdg) = xdg_config_home {
        if !xdg.is_empty() {
            return Some(PathBuf::from(xdg).join("scidata-studio"));
        }
    }
    let home = home.filter(|h| !h.is_empty()).or(userprofile)?;
    if home.is_empty() {
        return None;
    }
    Some(PathBuf::from(home).join(".config/scidata-studio"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_preferences_json() {
        let prefs = UserPreferences {
            language: LanguagePreference::Chinese,
            theme: ThemePreference::Dark,
        };
        let text = serde_json::to_string(&prefs).unwrap();
        let parsed: UserPreferences = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed, prefs);
    }

    #[test]
    fn resolve_config_dir_precedence() {
        use std::ffi::OsString;
        let os = |s: &str| Some(OsString::from(s));
        // XDG wins over HOME.
        assert_eq!(
            resolve_config_dir(os("/xdg"), os("/home/u"), os("C:\\Users\\u")),
            Some(PathBuf::from("/xdg/scidata-studio"))
        );
        // Empty XDG is ignored.
        assert_eq!(
            resolve_config_dir(os(""), os("/home/u"), None),
            Some(PathBuf::from("/home/u/.config/scidata-studio"))
        );
        // Windows: no HOME, fall back to USERPROFILE.
        assert_eq!(
            resolve_config_dir(None, None, os("C:\\Users\\u")),
            Some(PathBuf::from("C:\\Users\\u/.config/scidata-studio"))
        );
        // Nothing set: no config dir.
        assert_eq!(resolve_config_dir(None, None, None), None);
        assert_eq!(resolve_config_dir(os(""), os(""), os("")), None);
    }

    #[test]
    fn save_and_load_under_home() {
        let tmp = std::env::temp_dir().join(format!("scidata-prefs-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        // SAFETY: test-only env mutation for isolating preference files.
        unsafe {
            std::env::set_var("HOME", &tmp);
            std::env::remove_var("XDG_CONFIG_HOME");
        }
        let prefs = UserPreferences {
            language: LanguagePreference::English,
            theme: ThemePreference::Light,
        };
        prefs.save();
        let loaded = UserPreferences::load();
        assert_eq!(loaded, prefs);
        let path = tmp.join(".config/scidata-studio/preferences.json");
        assert!(path.is_file());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
