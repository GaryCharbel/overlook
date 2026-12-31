//! Overlook's own settings file: the folders it looks in, and the working
//! branch chosen for a repository. The only file Overlook writes, and never
//! inside a repository.

use std::collections::BTreeMap;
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
    /// The branch Branches compares with, per repository: its folder (as
    /// resolved on disk) to a branch's short name. A repository not listed
    /// uses develop, else its default branch.
    #[serde(
        default,
        rename = "workingBranch",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub working_branch: BTreeMap<String, String>,
}

/// Windows folder names ignore case.
fn same_key(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

impl Settings {
    /// The working branch chosen for the repository in `repo`, if any.
    pub fn working_branch_for(&self, repo: &Path) -> Option<&str> {
        let key = repo.to_string_lossy();
        self.working_branch
            .iter()
            .find(|(k, _)| same_key(k, &key))
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsError {
    /// The file exists but isn't valid settings.
    Broken {
        path: PathBuf,
        detail: String,
    },
    /// The file couldn't be opened (permissions, locked by another program).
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
            SettingsError::Broken { path, detail } => (
                format!("Overlook couldn't read its settings file ({detail})"),
                format!(
                    "It only holds your folder list and the branch chosen for each repository's comparison. Delete {} and press Try again to start over.",
                    path.display()
                ),
            ),
            SettingsError::Unreadable { path, detail } => (
                format!("Overlook couldn't open its settings file ({detail})"),
                format!(
                    "Check that {} isn't open in another program or blocked, then press Try again.",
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
            Ok(text) => serde_json::from_str(&text).map_err(|e| SettingsError::Broken {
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
        // A path that isn't valid Unicode can't be stored as JSON: report it,
        // never panic (release builds abort on a panic).
        let json = serde_json::to_vec_pretty(settings).map_err(|e| SettingsError::Unwritable {
            path: self.path.clone(),
            detail: e.to_string(),
        })?;
        let tmp = self.path.with_extension("json.tmp");
        let written = (|| {
            let mut f = fs::File::create(&tmp)?;
            f.write_all(&json)?;
            f.sync_all()?;
            drop(f);
            fs::rename(&tmp, &self.path)
        })();
        if let Err(e) = written {
            let _ = fs::remove_file(&tmp);
            return Err(fail(e));
        }
        Ok(())
    }

    /// Reads, changes and writes the file under the lock, so an update never
    /// loses another one (or the parts it doesn't touch).
    fn modify(
        &self,
        change: impl FnOnce(&mut Settings) -> Result<(), SettingsError>,
    ) -> Result<Settings, SettingsError> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut settings = self.read()?;
        change(&mut settings)?;
        self.write(&settings)?;
        Ok(settings)
    }

    fn update(
        &self,
        change: impl FnOnce(&[PathBuf]) -> Result<Vec<PathBuf>, SettingsError>,
    ) -> Result<Settings, SettingsError> {
        self.modify(|s| {
            s.folders = change(&s.folders)?;
            Ok(())
        })
    }

    /// Remembers the working branch for the repository in `repo` (None goes
    /// back to the default). The caller checks that the branch exists.
    pub fn set_working_branch(
        &self,
        repo: &Path,
        branch: Option<&str>,
    ) -> Result<Settings, SettingsError> {
        let key = repo.to_string_lossy().into_owned();
        self.modify(|s| {
            s.working_branch.retain(|k, _| !same_key(k, &key));
            if let Some(b) = branch {
                s.working_branch.insert(key, b.to_string());
            }
            Ok(())
        })
    }

    /// Adds a folder; also returns the folders it replaced (ones inside it).
    pub fn add_folder(&self, path: &Path) -> Result<(Settings, Vec<PathBuf>), SettingsError> {
        let mut replaced = Vec::new();
        let settings = self.update(|list| {
            let added = folders::add(list, path).map_err(SettingsError::Folder)?;
            replaced = added.replaced;
            Ok(added.folders)
        })?;
        Ok((settings, replaced))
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
    /// Windows says it doesn't exist.
    Missing,
    NotAFolder,
    /// It may exist but can't be reached now (offline share, sleeping
    /// drive, access denied). Never shown as missing.
    Unreachable,
}

pub fn folder_state(path: &Path) -> FolderState {
    match fs::metadata(path) {
        Ok(m) if m.is_dir() => FolderState::Ok,
        Ok(_) => FolderState::NotAFolder,
        // Only "file not found" (2) and "path not found" (3) mean gone.
        // Windows also reports an unreachable network host (53, 67) as
        // not found, and a drive that isn't ready (21) or access denied (5)
        // differently: all of those are unreachable, not missing.
        Err(e) => match e.raw_os_error() {
            Some(2) | Some(3) => FolderState::Missing,
            None if e.kind() == std::io::ErrorKind::NotFound => FolderState::Missing,
            _ => FolderState::Unreachable,
        },
    }
}

/// States for several folders at once, checked in parallel so one slow
/// network share doesn't hold up the rest.
pub fn folder_states(paths: &[PathBuf]) -> Vec<FolderState> {
    std::thread::scope(|scope| {
        // If Windows can't start a thread, check that folder right here
        // instead (spawn would panic, and release builds abort on panic).
        let handles: Vec<_> = paths
            .iter()
            .map(|p| {
                std::thread::Builder::new()
                    .spawn_scoped(scope, move || folder_state(p))
                    .map_err(|_| folder_state(p))
            })
            .collect();
        handles
            .into_iter()
            .map(|h| match h {
                Ok(h) => h.join().unwrap_or(FolderState::Unreachable),
                Err(state) => state,
            })
            .collect()
    })
}
