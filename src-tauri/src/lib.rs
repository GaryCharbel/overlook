//! Overlook: a read-only dashboard for Git repositories.
//!
//! `core` is pure (no IO), `sources` is the only place processes and files
//! are touched, `commands` is what the webview may call. See master-prompt §2.

pub mod commands;
pub mod core;
pub mod sources;

use std::sync::Arc;

use commands::{SharedRunner, SharedSettings};
use sources::runner::SystemRunner;
use sources::settings::SettingsStore;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let runner: SharedRunner = Arc::new(SystemRunner::default());
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        // Used only from Rust by pull_open; no opener permission is granted
        // to the webview, and its link-click script is off so the page can't
        // even try to open links itself.
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
        .manage(runner)
        .setup(|app| {
            // %APPDATA%\dev.overlook.app\settings.json: Overlook's only file.
            let dir = app.path().app_config_dir()?;
            let store: SharedSettings = Arc::new(SettingsStore::new(dir.join("settings.json")));
            app.manage(store);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::tools_status,
            commands::folders_list,
            commands::folders_add,
            commands::folders_remove,
            commands::repos_discover,
            commands::repos_status,
            commands::repos_github,
            commands::pull_open,
            commands::repo_branches,
            commands::repo_fetch,
            commands::repo_graph,
            commands::repo_set_working_branch,
        ])
        .run(tauri::generate_context!())
        .expect("Overlook could not start its window");
}
