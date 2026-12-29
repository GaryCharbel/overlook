//! The commands the webview may call. Each one is listed in build.rs and
//! granted in capabilities/. Keep them thin: call a source, return typed data.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::sources::runner::Runner;
use crate::sources::settings::{
    FolderState, Settings, SettingsError, SettingsStore, folder_states,
};
use crate::sources::tools::{ToolsReport, check_tools};

pub type SharedRunner = Arc<dyn Runner>;
pub type SharedSettings = Arc<SettingsStore>;

/// What every failed command returns: what happened, and what to do.
#[derive(Debug, Clone, Serialize)]
pub struct CommandError {
    pub title: String,
    pub action: String,
}

impl From<SettingsError> for CommandError {
    fn from(e: SettingsError) -> Self {
        let (title, action) = e.message();
        Self { title, action }
    }
}

fn stopped(what: &str, e: impl std::fmt::Display) -> CommandError {
    CommandError {
        title: format!("{what} stopped unexpectedly ({e})"),
        action: "Try again. If it keeps happening, restart Overlook.".into(),
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderEntry {
    pub path: String,
    pub state: FolderState,
}

fn entries(settings: &Settings) -> Vec<FolderEntry> {
    settings
        .folders
        .iter()
        .zip(folder_states(&settings.folders))
        .map(|(p, state)| FolderEntry {
            path: p.display().to_string(),
            state,
        })
        .collect()
}

/// The folders Overlook looks in, each with whether it exists right now.
#[tauri::command]
pub async fn folders_list(
    store: State<'_, SharedSettings>,
) -> Result<Vec<FolderEntry>, CommandError> {
    let store = Arc::clone(&store);
    tauri::async_runtime::spawn_blocking(move || Ok(entries(&store.load()?)))
        .await
        .map_err(|e| stopped("Reading your folders", e))?
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderAdded {
    pub folders: Vec<FolderEntry>,
    /// The folder that was added; `None` when the picker was cancelled.
    pub added: Option<String>,
    /// Folders inside the new one, which it replaced.
    pub replaced: Vec<String>,
}

/// Shows the Windows folder picker and adds the chosen folder. The picker
/// runs here, so the window itself needs no file or dialog permission.
#[tauri::command]
pub async fn folders_add(
    app: AppHandle,
    window: WebviewWindow,
    store: State<'_, SharedSettings>,
) -> Result<FolderAdded, CommandError> {
    let store = Arc::clone(&store);
    tauri::async_runtime::spawn_blocking(move || {
        // Owned by the Overlook window, so the picker stays in front of it.
        let picked = app
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Choose a folder that holds your repositories")
            .blocking_pick_folder();
        let Some(picked) = picked else {
            return Ok(FolderAdded {
                folders: entries(&store.load()?),
                added: None,
                replaced: Vec::new(),
            });
        };
        let path: PathBuf = picked.into_path().map_err(|_| CommandError {
            title: "That location isn't a folder on this PC".into(),
            action: "Choose a folder on a local or mapped drive.".into(),
        })?;
        if path.to_str().is_none() {
            return Err(CommandError {
                title: "That folder's name has characters Overlook can't save".into(),
                action: "Rename the folder, or choose another one.".into(),
            });
        }
        let (settings, replaced) = store.add_folder(&path)?;
        Ok(FolderAdded {
            folders: entries(&settings),
            added: Some(path.display().to_string()),
            replaced: replaced.iter().map(|p| p.display().to_string()).collect(),
        })
    })
    .await
    .map_err(|e| stopped("Adding a folder", e))?
}

/// Stops looking in a folder. Only Overlook's own list changes.
#[tauri::command]
pub async fn folders_remove(
    path: String,
    store: State<'_, SharedSettings>,
) -> Result<Vec<FolderEntry>, CommandError> {
    let store = Arc::clone(&store);
    tauri::async_runtime::spawn_blocking(move || {
        Ok(entries(&store.remove_folder(&PathBuf::from(path))?))
    })
    .await
    .map_err(|e| stopped("Removing a folder", e))?
}

/// Checks git, gh and the gh sign-in. Runs off the UI thread.
#[tauri::command]
pub async fn tools_status(runner: State<'_, SharedRunner>) -> Result<ToolsReport, String> {
    let runner = Arc::clone(&runner);
    tauri::async_runtime::spawn_blocking(move || check_tools(runner.as_ref(), now_unix()))
        .await
        .map_err(|e| format!("The tools check stopped unexpectedly ({e}). Press Check again."))
}
