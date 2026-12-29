//! Overlook: a read-only dashboard for Git repositories.
//!
//! `core` is pure (no IO), `sources` is the only place processes and files
//! are touched, `commands` is what the webview may call. See master-prompt §2.

pub mod commands;
pub mod core;
pub mod sources;

use std::sync::Arc;

use commands::SharedRunner;
use sources::runner::SystemRunner;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let runner: SharedRunner = Arc::new(SystemRunner::default());
    tauri::Builder::default()
        .manage(runner)
        .invoke_handler(tauri::generate_handler![commands::tools_status])
        .run(tauri::generate_context!())
        .expect("Overlook could not start its window");
}
