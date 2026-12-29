//! What the app remembers between runs.

use std::path::{Path, PathBuf};
use std::{fs, io};

use diffract_core::table::ArrayId;
use diffract_core::Side;
use eframe::egui::ThemePreference;
use serde::{Deserialize, Serialize};

use crate::model::{FilterMode, ListMode, OptionSettings, View};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub options: OptionSettings,
    pub view: View,
    pub filter_mode: FilterMode,
    pub list_mode: ListMode,
    /// `None` follows the system.
    pub theme: Option<ThemeChoice>,
    pub sidebar_width: f32,
    /// The array last shown in the table view.
    pub table_array: Option<TableArray>,
    /// The field that identifies records of large files.
    pub record_key: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    Dark,
    Light,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableArray {
    in_modified: bool,
    path: String,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            options: OptionSettings::default(),
            view: View::default(),
            filter_mode: FilterMode::default(),
            list_mode: ListMode::default(),
            theme: None,
            sidebar_width: 340.0,
            table_array: None,
            record_key: "id".into(),
        }
    }
}

impl Settings {
    pub fn theme_preference(&self) -> ThemePreference {
        match self.theme {
            None => ThemePreference::System,
            Some(ThemeChoice::Dark) => ThemePreference::Dark,
            Some(ThemeChoice::Light) => ThemePreference::Light,
        }
    }
}

impl From<&ArrayId> for TableArray {
    fn from(id: &ArrayId) -> TableArray {
        TableArray {
            in_modified: id.side == Side::Right,
            path: id.path.clone(),
        }
    }
}

impl From<&TableArray> for ArrayId {
    fn from(array: &TableArray) -> ArrayId {
        ArrayId {
            side: if array.in_modified {
                Side::Right
            } else {
                Side::Left
            },
            path: array.path.clone(),
        }
    }
}

/// The settings file.
pub struct SettingsFile {
    path: PathBuf,
    saved: Settings,
    /// Not when an unreadable file is still there: saving would replace it.
    can_save: bool,
}

impl SettingsFile {
    pub fn default_path() -> Option<PathBuf> {
        Some(dirs::config_dir()?.join("Diffract").join("settings.json"))
    }

    /// Read the settings. A file that cannot be understood is kept under
    /// another name, and the message says so.
    pub fn load(path: PathBuf) -> (SettingsFile, Option<String>) {
        let mut can_save = true;
        let (saved, problem) = match read(&path) {
            Ok(settings) => (settings, None),
            Err(error) => {
                let message = match set_aside(&path) {
                    Ok(kept) => format!(
                        "The settings could not be read ({error}), so the defaults are used. The old file is kept as {}",
                        kept.display()
                    ),
                    Err(_) => {
                        can_save = false;
                        format!("The settings could not be read ({error}), so the defaults are used, and changes will not be saved")
                    }
                };
                (Settings::default(), Some(message))
            }
        };
        let file = SettingsFile {
            path,
            saved,
            can_save,
        };
        (file, problem)
    }

    pub fn settings(&self) -> &Settings {
        &self.saved
    }

    /// Write the settings if they changed.
    pub fn save(&mut self, settings: &Settings) -> io::Result<()> {
        if !self.can_save || *settings == self.saved {
            return Ok(());
        }
        // Whatever happens, don't try again until something changes.
        self.saved = settings.clone();
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder)?;
        }
        // Replace the file in one step, so that a crash cannot leave half.
        let new = self.path.with_extension("json.new");
        fs::write(&new, serde_json::to_vec_pretty(settings)?)?;
        fs::rename(&new, &self.path)
    }
}

fn read(path: &Path) -> io::Result<Settings> {
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(error) => Err(error),
    }
}

fn set_aside(path: &Path) -> io::Result<PathBuf> {
    let free = (1..)
        .map(|n| path.with_extension(format!("unreadable-{n}.json")))
        .find(|name| !name.exists())
        .unwrap_or_else(|| path.with_extension("unreadable.json"));
    fs::rename(path, &free)?;
    Ok(free)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("diffract-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        folder.join("settings.json")
    }

    #[test]
    fn settings_survive_a_restart() {
        let path = temp_file("kept");
        let (mut file, problem) = SettingsFile::load(path.clone());
        assert_eq!((file.settings(), problem), (&Settings::default(), None));
        let changed = Settings {
            theme: Some(ThemeChoice::Light),
            record_key: "sku".into(),
            view: View::Table,
            ..Settings::default()
        };
        file.save(&changed).unwrap();
        assert_eq!(SettingsFile::load(path.clone()).0.settings(), &changed);
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn unreadable_settings_are_kept_aside() {
        let path = temp_file("broken");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{ not json").unwrap();
        let (file, problem) = SettingsFile::load(path.clone());
        assert_eq!(file.settings(), &Settings::default());
        assert!(problem.unwrap().contains("unreadable-1.json"));
        let kept = path.with_extension("unreadable-1.json");
        assert_eq!(fs::read_to_string(kept).unwrap(), "{ not json");
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// Another program may have the file open just now.
    #[cfg(windows)]
    #[test]
    fn settings_that_are_in_use_are_not_replaced() {
        use std::os::windows::fs::OpenOptionsExt;
        let path = temp_file("in-use");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, r#"{"record_key":"sku"}"#).unwrap();
        let in_use = fs::OpenOptions::new().read(true).share_mode(0).open(&path);
        let (mut file, problem) = SettingsFile::load(path.clone());
        drop(in_use);
        assert!(problem.unwrap().contains("not be saved"));
        let changed = Settings {
            view: View::Table,
            ..Settings::default()
        };
        file.save(&changed).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text, r#"{"record_key":"sku"}"#);
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
