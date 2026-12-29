//! Overlook: a read-only dashboard for Git repositories.
//!
//! `core` is pure (no IO), `sources` is the only place processes and files
//! are touched. See master-prompt §2.

pub mod core;
pub mod sources;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("Overlook could not start its window");
}
