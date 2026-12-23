//! The viewer's own settings, kept in one JSON file in the app data folder.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const MAX_RECENT_FILES: usize = 10;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub recent_files: Vec<String>,
    pub ruler_unit: RulerUnit,
    pub snap: bool,
    pub language: Language,
    pub reports: BTreeMap<String, ReportSettings>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            recent_files: Vec::new(),
            ruler_unit: RulerUnit::default(),
            snap: true,
            language: Language::default(),
            reports: BTreeMap::new(),
        }
    }
}

/// The interface language; English unless the user picks another.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Vi,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RulerUnit {
    #[default]
    Cm,
    In,
}

/// What is remembered per report path.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReportSettings {
    pub xml_path: Option<String>,
    /// Last entered values per part label, then per parameter name, as typed.
    pub parameters: BTreeMap<String, BTreeMap<String, Vec<String>>>,
}

impl Settings {
    /// Loads the settings; a missing file gives defaults, a corrupt one gives defaults and a warning.
    pub fn load(path: &Path) -> (Settings, Option<String>) {
        let Ok(bytes) = std::fs::read(path) else {
            return (Settings::default(), None);
        };
        match serde_json::from_slice(&bytes) {
            Ok(settings) => (settings, None),
            Err(_) => (Settings::default(), Some("Settings were unreadable and have been reset.".into())),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let json = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        let temporary = temporary_path(path);
        std::fs::write(&temporary, json)?;
        std::fs::rename(&temporary, path)
    }

    pub fn add_recent_file(&mut self, file: &str) {
        self.recent_files.retain(|existing| existing != file);
        self.recent_files.insert(0, file.to_string());
        self.recent_files.truncate(MAX_RECENT_FILES);
    }

    pub fn remove_recent_file(&mut self, file: &str) {
        self.recent_files.retain(|existing| existing != file);
    }

    pub fn report(&mut self, file: &str) -> &mut ReportSettings {
        self.reports.entry(file.to_string()).or_default()
    }
}

fn temporary_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    path.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rpt-viewer-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn recent_files_are_capped_and_reordered() {
        let mut settings = Settings::default();
        for index in 0..12 {
            settings.add_recent_file(&format!("/r/{index}.rpt"));
        }
        assert_eq!(settings.recent_files.len(), MAX_RECENT_FILES);
        assert_eq!(settings.recent_files[0], "/r/11.rpt");
        settings.add_recent_file("/r/5.rpt");
        assert_eq!(settings.recent_files[0], "/r/5.rpt");
        assert_eq!(settings.recent_files.iter().filter(|f| *f == "/r/5.rpt").count(), 1);
    }

    #[test]
    fn save_and_load_roundtrip() {
        let path = temp_dir("roundtrip").join("settings.json");
        let mut settings = Settings::default();
        settings.add_recent_file("/a.rpt");
        settings.ruler_unit = RulerUnit::In;
        settings.language = Language::Vi;
        settings.report("/a.rpt").xml_path = Some("/data.xml".into());
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path), (settings, None));
    }

    #[test]
    fn snap_is_on_unless_saved_off() {
        let dir = temp_dir("snap");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, br#"{"rulerUnit":"in"}"#).unwrap();
        assert!(Settings::load(&path).0.snap);
        assert_eq!(Settings::load(&path).0.language, Language::En);
        std::fs::write(&path, br#"{"snap":false}"#).unwrap();
        assert!(!Settings::load(&path).0.snap);
    }

    #[test]
    fn corrupt_file_gives_defaults_and_warning() {
        let dir = temp_dir("corrupt");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, b"{not json").unwrap();
        let (settings, warning) = Settings::load(&path);
        assert_eq!(settings, Settings::default());
        assert!(warning.is_some());
    }
}
