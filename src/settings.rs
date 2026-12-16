//! Persisted application settings.

use std::path::{Path, PathBuf};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Settings {
    pub dark: bool,
    pub wrap: bool,
    pub tab_spaces: bool,
    pub tab_width: usize,
    pub auto_indent: bool,
    pub font_size: f32,
    pub recent_files: Vec<PathBuf>,
    pub recent_limit: usize,
    pub window_size: Option<[f32; 2]>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            dark: true,
            wrap: true,
            tab_spaces: true,
            tab_width: 4,
            auto_indent: true,
            font_size: 15.0,
            recent_files: Vec::new(),
            recent_limit: 10,
            window_size: None,
        }
    }
}

impl Settings {
    pub fn config_path() -> Option<PathBuf> {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .map(|dir| dir.join("rust-text-editor").join("settings.json"))
    }

    pub fn load() -> Self {
        Self::config_path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = Self::config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }

    pub fn push_recent(&mut self, path: &Path) {
        let path = path.to_path_buf();
        self.recent_files.retain(|p| p != &path);
        self.recent_files.insert(0, path);
        self.recent_files.truncate(self.recent_limit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_files_are_deduped_and_ordered() {
        let mut settings = Settings {
            recent_limit: 2,
            ..Settings::default()
        };
        settings.push_recent(Path::new("a.txt"));
        settings.push_recent(Path::new("b.txt"));
        settings.push_recent(Path::new("a.txt"));
        let names: Vec<_> = settings
            .recent_files
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["a.txt", "b.txt"]);
    }

    #[test]
    fn settings_survive_json_round_trip() {
        let settings = Settings {
            dark: false,
            font_size: 21.0,
            recent_files: vec![PathBuf::from("notes.txt")],
            window_size: Some([800.0, 600.0]),
            ..Settings::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        let restored: Settings = serde_json::from_str(&json).unwrap();
        assert!(!restored.dark);
        assert_eq!(restored.font_size, 21.0);
        assert_eq!(restored.recent_files, settings.recent_files);
        assert_eq!(restored.window_size, Some([800.0, 600.0]));
    }

    #[test]
    fn missing_fields_use_defaults() {
        let restored: Settings = serde_json::from_str(r#"{"dark": false}"#).unwrap();
        assert!(!restored.dark);
        assert_eq!(restored.tab_width, Settings::default().tab_width);
    }
}
