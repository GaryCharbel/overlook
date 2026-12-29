//! The commands the webview may call. Each one is listed in build.rs and
//! granted in capabilities/. Keep them thin: call a source, return typed data.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::State;

use crate::sources::runner::Runner;
use crate::sources::tools::{ToolsReport, check_tools};

pub type SharedRunner = Arc<dyn Runner>;

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Checks git, gh and the gh sign-in. Runs off the UI thread.
#[tauri::command]
pub async fn tools_status(runner: State<'_, SharedRunner>) -> Result<ToolsReport, String> {
    let runner = Arc::clone(&runner);
    tauri::async_runtime::spawn_blocking(move || check_tools(runner.as_ref(), now_unix()))
        .await
        .map_err(|e| format!("The tools check stopped unexpectedly ({e}). Press Check again."))
}
