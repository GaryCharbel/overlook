fn main() {
    // The webview may call only the app commands listed here (and granted in
    // capabilities/). Read-only rule: master-prompt §1.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "tools_status",
            "folders_list",
            "folders_add",
            "folders_remove",
            "repos_discover",
            "repos_status",
            "repos_github",
            "pull_open",
            "repo_branches",
            "repo_fetch",
            "repo_graph",
            "repo_set_working_branch",
        ]),
    ))
    .expect("tauri build script failed");
}
