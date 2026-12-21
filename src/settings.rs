//! Portable application settings stored next to the executable.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    #[serde(rename = "DbFilePath", alias = "dbFilePath")]
    pub db_file_path: String,
    #[serde(rename = "StoragePath", alias = "storagePath")]
    pub storage_path: String,
    #[serde(rename = "SavesPath", alias = "savesPath")]
    pub saves_path: String,
    #[serde(rename = "Language", alias = "language")]
    pub language: String,
    #[serde(rename = "WindowX", alias = "windowX")]
    pub window_x: i32,
    #[serde(rename = "WindowY", alias = "windowY")]
    pub window_y: i32,
    #[serde(rename = "WindowWidth", alias = "windowWidth")]
    pub window_width: i32,
    #[serde(rename = "WindowHeight", alias = "windowHeight")]
    pub window_height: i32,
    #[serde(rename = "IsMaximized", alias = "isMaximized")]
    pub is_maximized: bool,
    #[serde(rename = "ConfirmActions", alias = "confirmActions")]
    pub confirm_actions: bool,
    #[serde(rename = "CenterOnStartup", alias = "centerOnStartup")]
    pub center_on_startup: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            db_file_path: String::new(),
            storage_path: String::new(),
            saves_path: String::new(),
            language: "ru".to_owned(),
            window_x: 0,
            window_y: 0,
            window_width: 0,
            window_height: 0,
            is_maximized: false,
            confirm_actions: true,
            center_on_startup: false,
        }
    }
}

impl AppSettings {
    pub fn load_or_default(path: impl AsRef<Path>) -> Self {
        let path = path.as_ref();
        let fallback = Self {
            language: crate::i18n::Language::system().code().to_owned(),
            ..Self::default()
        };
        fs::read_to_string(path)
            .ok()
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or(fallback)
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        let json = serde_json::to_string_pretty(self).context("cannot serialize settings")?;
        fs::write(path, json)
            .with_context(|| format!("cannot write settings {}", path.display()))?;
        Ok(())
    }
}

pub fn settings_file_path() -> Result<PathBuf> {
    let executable = std::env::current_exe().context("cannot locate executable")?;
    let directory = executable
        .parent()
        .context("executable has no parent directory")?;
    Ok(directory.join("settings.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_original_settings() {
        let settings = AppSettings::default();
        assert_eq!(settings.language, "ru");
        assert!(settings.confirm_actions);
        assert!(!settings.center_on_startup);
    }

    #[test]
    fn reads_original_pascal_case_json() {
        let settings: AppSettings = serde_json::from_str(
            r#"{"DbFilePath":"db.json","ConfirmActions":false,"Language":"en"}"#,
        )
        .expect("valid settings");
        assert_eq!(settings.db_file_path, "db.json");
        assert_eq!(settings.language, "en");
        assert!(!settings.confirm_actions);
        assert_eq!(settings.window_width, 0);
    }
}
