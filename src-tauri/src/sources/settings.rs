//! Overlook's own settings file: the folders it looks in. The only file
//! Overlook writes, and never inside a repository.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::core::folders::{self, FolderError};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub folders: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsError {
    /// The file exists but isn't valid settings.
    Unreadable {
        path: PathBuf,
        detail: String,
    },
    /// The file couldn't be written.
    Unwritable {
        path: PathBuf,
        detail: String,
    },
    Folder(FolderError),
}

impl SettingsError {
    /// What happened and what to do, for the UI.
    pub fn message(&self) -> (String, String) {
        match self {
            SettingsError::Unreadable { path, detail } => (
                format!("Overlook couldn't read its settings file ({detail})"),
                format!(
                    "It only holds your folder list. Delete {} and restart Overlook to start over.",
                    path.display()
                ),
            ),
            SettingsError::Unwritable { path, detail } => (
                format!("Overlook couldn't save its settings ({detail})"),
                format!(
                    "Check that {} isn't read-only or open in another program, then try again.",
                    path.parent().unwrap_or(path).display()
                ),
            ),
            SettingsError::Folder(e) => e.message(),
        }
    }
}

pub struct SettingsStore {
    path: PathBuf,
    // One writer at a time: two quick clicks must not lose an update.
    lock: Mutex<()>,
}

impl SettingsStore {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            lock: Mutex::new(()),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> Result<Settings, SettingsError> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        self.read()
    }

    fn read(&self) -> Result<Settings, SettingsError> {
        match fs::read_to_string(&self.path) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| SettingsError::Unreadable {
                path: self.path.clone(),
                detail: e.to_string(),
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
            Err(e) => Err(SettingsError::Unreadable {
                path: self.path.clone(),
                detail: e.to_string(),
            }),
        }
    }

    /// Writes to a temporary file next to the real one, then renames it over,
    /// so a crash mid-write never leaves a half-written file.
    fn write(&self, settings: &Settings) -> Result<(), SettingsError> {
        let fail = |e: std::io::Error| SettingsError::Unwritable {
            path: self.path.clone(),
            detail: e.to_string(),
        };
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir).map_err(fail)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        let json = serde_json::to_vec_pretty(settings).expect("settings always serialize");
        let mut f = fs::File::create(&tmp).map_err(fail)?;
        f.write_all(&json).map_err(fail)?;
        f.sync_all().map_err(fail)?;
        drop(f);
        fs::rename(&tmp, &self.path).map_err(fail)
    }

    fn update(
        &self,
        change: impl FnOnce(&[PathBuf]) -> Result<Vec<PathBuf>, SettingsError>,
    ) -> Result<Settings, SettingsError> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut settings = self.read()?;
        settings.folders = change(&settings.folders)?;
        self.write(&settings)?;
        Ok(settings)
    }

    pub fn add_folder(&self, path: &Path) -> Result<Settings, SettingsError> {
        self.update(|list| folders::add(list, path).map_err(SettingsError::Folder))
    }

    pub fn remove_folder(&self, path: &Path) -> Result<Settings, SettingsError> {
        self.update(|list| Ok(folders::remove(list, path)))
    }
}

/// How a saved folder looks on disk right now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FolderState {
    Ok,
    Missing,
    NotAFolder,
}

pub fn folder_state(path: &Path) -> FolderState {
    match fs::metadata(path) {
        Ok(m) if m.is_dir() => FolderState::Ok,
        Ok(_) => FolderState::NotAFolder,
        Err(_) => FolderState::Missing,
    }
}
