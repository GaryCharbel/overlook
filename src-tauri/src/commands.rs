//! The commands the webview may call. Each one is listed in build.rs and
//! granted in capabilities/. Keep them thin: call a source, return typed data.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::core::branches::{BranchList, is_branch_choice};
use crate::core::discovery::RepoKind;
use crate::core::github::{GithubRepo, PrSummary};
use crate::core::graph::Graph;
use crate::core::pulls::{PullRequest, is_pull_url};
use crate::core::status::{Head, Upstream};
use crate::sources::branches::{
    BranchesReading, Fetched, MergedPrs, branch_names, read_repo_branches,
};
use crate::sources::discovery::scan_folders;
use crate::sources::fetch::{FETCH_TIMEOUT, FetchOutcome, fetch_repo};
use crate::sources::github::{GithubReading, read_github_all};
use crate::sources::graph::{GraphReading, read_graph};
use crate::sources::runner::Runner;
use crate::sources::settings::{
    FolderState, Settings, SettingsError, SettingsStore, folder_states,
};
use crate::sources::status::{Checked, Reading, check_paths, read_statuses_within};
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoEntry {
    pub path: String,
    pub name: String,
    pub kind: RepoKind,
    pub folder: String,
    /// For a worktree: its main repository's folder.
    pub main: Option<String>,
    /// For a main repository: how many worktrees it has registered.
    pub worktrees: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProblemEntry {
    pub path: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoverResult {
    pub repos: Vec<RepoEntry>,
    /// Folders or `.git` entries that couldn't be read.
    pub problems: Vec<ProblemEntry>,
    /// Chosen folders whose scan stopped early because they held too much.
    pub truncated: Vec<String>,
    /// How many chosen folders were scanned.
    pub folders: usize,
    /// Unix seconds.
    pub scanned_at: u64,
}

/// One scan at a time. A request that waited for a running scan reuses its
/// result when that scan finished after the request arrived and used the
/// same folder list; otherwise it scans. Pressing F5 repeatedly can't stack
/// up full scans of every folder.
static SCAN: std::sync::Mutex<Option<LastScan>> = std::sync::Mutex::new(None);

struct LastScan {
    finished: std::time::Instant,
    folders: Vec<PathBuf>,
    result: DiscoverResult,
}

/// Finds the repositories under the chosen folders. Reads folder listings
/// and `.git` entries only; runs off the UI thread.
#[tauri::command]
pub async fn repos_discover(
    store: State<'_, SharedSettings>,
) -> Result<DiscoverResult, CommandError> {
    let store = Arc::clone(&store);
    tauri::async_runtime::spawn_blocking(move || {
        let asked = std::time::Instant::now();
        let mut last = SCAN.lock().unwrap_or_else(|e| e.into_inner());
        let folders = store.load()?.folders;
        if let Some(prev) = last.as_ref()
            && prev.finished > asked
            && prev.folders == folders
        {
            return Ok(prev.result.clone());
        }
        let scan = scan_folders(&folders);
        let s = |p: &std::path::Path| p.display().to_string();
        let result = DiscoverResult {
            repos: scan
                .repos
                .iter()
                .map(|r| RepoEntry {
                    path: s(&r.path),
                    name: r.name.clone(),
                    kind: r.kind,
                    folder: s(&r.folder),
                    main: r.main.as_deref().map(s),
                    worktrees: r.worktrees,
                })
                .collect(),
            problems: scan
                .problems
                .iter()
                .map(|p| ProblemEntry {
                    path: s(&p.path),
                    detail: p.detail.clone(),
                })
                .collect(),
            truncated: scan.truncated.iter().map(|p| s(p)).collect(),
            folders: folders.len(),
            scanned_at: now_unix(),
        };
        *last = Some(LastScan {
            finished: std::time::Instant::now(),
            folders,
            result: result.clone(),
        });
        Ok(result)
    })
    .await
    .map_err(|e| stopped("Looking for repositories", e))?
}

/// One repository's working state, for the UI. Only counts: no file names.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusSummary {
    pub head: Head,
    pub upstream: Option<Upstream>,
    /// Tracked files with any change, each counted once.
    pub changed_entries: u32,
    pub staged: u32,
    pub unstaged: u32,
    pub untracked_items: u32,
    pub conflicted: u32,
    pub stashes: u32,
    /// False when git printed something Overlook didn't understand: the
    /// counts may be wrong and are shown as unreliable.
    pub reliable: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum StatusReading {
    Ok { status: StatusSummary },
    Failed { title: String, action: String },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoStatus {
    pub path: String,
    pub reading: StatusReading,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusResult {
    pub repos: Vec<RepoStatus>,
    /// Unix seconds.
    pub checked_at: u64,
}

/// One status read at a time, so pressing Scan again while slow
/// repositories are still being read can't stack up git processes.
static STATUS: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Reads branch, upstream and change counts for the given repositories.
/// Paths outside the chosen folders are refused without running git.
#[tauri::command]
pub async fn repos_status(
    paths: Vec<String>,
    store: State<'_, SharedSettings>,
    runner: State<'_, SharedRunner>,
) -> Result<StatusResult, CommandError> {
    let store = Arc::clone(&store);
    let runner = Arc::clone(&runner);
    tauri::async_runtime::spawn_blocking(move || {
        let _one_at_a_time = STATUS.lock().unwrap_or_else(|e| e.into_inner());
        let folders = store.load()?.folders;
        // Junctions and links are resolved before the boundary check, and
        // git runs on the resolved path: nothing outside the chosen folders
        // is ever read, whatever path the window sends.
        let repos: Vec<RepoStatus> = read_statuses_within(runner.as_ref(), &folders, &paths)
            .into_iter()
            .map(|(path, reading)| RepoStatus {
                path,
                reading: match reading {
                    Some(Reading::Ok(s)) => StatusReading::Ok {
                        status: StatusSummary {
                            reliable: s.is_reliable(),
                            head: s.head,
                            upstream: s.upstream,
                            changed_entries: s.changed_entries,
                            staged: s.staged,
                            unstaged: s.unstaged,
                            untracked_items: s.untracked_items,
                            conflicted: s.conflicted,
                            stashes: s.stashes,
                        },
                    },
                    Some(Reading::Failed { title, action }) => {
                        StatusReading::Failed { title, action }
                    }
                    None => StatusReading::Failed {
                        title: "This folder isn't inside your chosen folders".into(),
                        action: "Press Scan again to update the list.".into(),
                    },
                },
            })
            .collect();
        Ok(StatusResult {
            repos,
            checked_at: now_unix(),
        })
    })
    .await
    .map_err(|e| stopped("Reading repository status", e))?
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum GithubInfo {
    /// No origin, or it isn't on github.com.
    NotGithub,
    Ok {
        repo: GithubRepo,
        prs: PrSummary,
        pulls: Vec<PullRequest>,
    },
    Failed {
        title: String,
        action: String,
        offline: bool,
    },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoGithub {
    pub path: String,
    pub github: GithubInfo,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubResult {
    pub repos: Vec<RepoGithub>,
    /// Unix seconds.
    pub fetched_at: u64,
}

/// One GitHub read at a time (each reads every repository).
static GITHUB: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Open pull requests (with their checks and blockers) and the card counts
/// for the given repositories, from the GitHub CLI. Same folder boundary as repos_status: paths outside the
/// chosen folders are refused without running git or gh.
#[tauri::command]
pub async fn repos_github(
    paths: Vec<String>,
    store: State<'_, SharedSettings>,
    runner: State<'_, SharedRunner>,
) -> Result<GithubResult, CommandError> {
    let store = Arc::clone(&store);
    let runner = Arc::clone(&runner);
    tauri::async_runtime::spawn_blocking(move || {
        let _one_at_a_time = GITHUB.lock().unwrap_or_else(|e| e.into_inner());
        let folders = store.load()?.folders;
        let checked = check_paths(&folders, &paths);
        let real: Vec<PathBuf> = checked
            .iter()
            .filter_map(|c| match c {
                Checked::Allowed { real, .. } => Some(real.clone()),
                _ => None,
            })
            .collect();
        let mut readings = read_github_all(runner.as_ref(), &real).into_iter();
        let repos = checked
            .into_iter()
            .map(|c| match c {
                Checked::Allowed { asked, .. } => RepoGithub {
                    path: asked,
                    github: match readings.next() {
                        Some(GithubReading::Ok { repo, prs, pulls }) => {
                            GithubInfo::Ok { repo, prs, pulls }
                        }
                        Some(GithubReading::NotGithub) => GithubInfo::NotGithub,
                        Some(GithubReading::Failed {
                            title,
                            action,
                            offline,
                        }) => GithubInfo::Failed {
                            title,
                            action,
                            offline,
                        },
                        None => GithubInfo::Failed {
                            title: "This repository wasn't read".into(),
                            action: "Press F5 to refresh.".into(),
                            offline: false,
                        },
                    },
                },
                Checked::Missing { asked } | Checked::Refused { asked } => RepoGithub {
                    path: asked,
                    github: GithubInfo::Failed {
                        title: "This folder isn't there any more, or isn't in your folders".into(),
                        action: "Press F5 to refresh the list.".into(),
                        offline: false,
                    },
                },
            })
            .collect();
        Ok(GithubResult {
            repos,
            fetched_at: now_unix(),
        })
    })
    .await
    .map_err(|e| stopped("Reading GitHub", e))?
}

/// Checks git, gh and the gh sign-in. Runs off the UI thread.
#[tauri::command]
pub async fn tools_status(runner: State<'_, SharedRunner>) -> Result<ToolsReport, String> {
    let runner = Arc::clone(&runner);
    tauri::async_runtime::spawn_blocking(move || check_tools(runner.as_ref(), now_unix()))
        .await
        .map_err(|e| format!("The tools check stopped unexpectedly ({e}). Press Check again."))
}

/// Opens a pull request's page on GitHub in the default browser. Only exact
/// github.com pull request links are opened (`core::pulls::is_pull_url`);
/// the webview has no other way to open anything.
#[tauri::command]
pub async fn pull_open(url: String, app: tauri::AppHandle) -> Result<(), CommandError> {
    use tauri_plugin_opener::OpenerExt;
    if !is_pull_url(&url) {
        return Err(CommandError {
            title: "That isn't a GitHub pull request link, so Overlook didn't open it".into(),
            action: "This is a bug in Overlook. Restart the app; if it keeps happening, report it."
                .into(),
        });
    }
    app.opener()
        .open_url(&url, None::<&str>)
        .map_err(|e| CommandError {
            title: format!("Windows couldn't open the browser ({e})"),
            action: "Check that a default browser is set in Windows Settings > Apps > Default apps, then try again.".into(),
        })
}

/// A repository's branches, as the screen gets them. Field names are
/// camelCase in every variant (`rename_all` alone only renames variants).
#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum BranchesInfo {
    Ok {
        // Boxed: a reading is far larger than a failure.
        list: Box<BranchList>,
        fetched: Fetched,
        merged_prs: MergedPrs,
        /// The working branch chosen for this repository, or None for the
        /// default (develop, else the default branch).
        working_choice: Option<String>,
        /// Unix seconds of this reading.
        read_at: u64,
    },
    Failed {
        title: String,
        action: String,
    },
}

/// One branch read at a time: each reads one repository through git and gh.
static BRANCHES: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The branches of one repository. Same folder boundary as repos_status: a
/// path outside the chosen folders is refused without running git or gh.
#[tauri::command]
pub async fn repo_branches(
    path: String,
    store: State<'_, SharedSettings>,
    runner: State<'_, SharedRunner>,
) -> Result<BranchesInfo, CommandError> {
    let store = Arc::clone(&store);
    let runner = Arc::clone(&runner);
    tauri::async_runtime::spawn_blocking(move || {
        let _one_at_a_time = BRANCHES.lock().unwrap_or_else(|e| e.into_inner());
        let settings = store.load()?;
        let checked = check_paths(&settings.folders, std::slice::from_ref(&path));
        let Some(Checked::Allowed { real, .. }) = checked.into_iter().next() else {
            return Ok(BranchesInfo::Failed {
                title: "This folder isn't there any more, or isn't in your folders".into(),
                action: "Press F5 to refresh the list.".into(),
            });
        };
        let preferred = settings.working_branch_for(&real);
        Ok(
            match read_repo_branches(runner.as_ref(), &real, preferred) {
                BranchesReading::Ok {
                    list,
                    fetched,
                    merged_prs,
                } => BranchesInfo::Ok {
                    list: Box::new(list),
                    fetched,
                    merged_prs,
                    working_choice: preferred.map(str::to_string),
                    read_at: now_unix(),
                },
                BranchesReading::Failed { title, action } => BranchesInfo::Failed { title, action },
            },
        )
    })
    .await
    .map_err(|e| stopped("Reading the branches", e))?
}

/// Remembers the branch Branches compares this repository with (None goes
/// back to develop, else the default branch). Writes only Overlook's own
/// settings file, never the repository. Same folder boundary as the
/// readers; the branch must be one the repository has.
#[tauri::command]
pub async fn repo_set_working_branch(
    path: String,
    branch: Option<String>,
    store: State<'_, SharedSettings>,
    runner: State<'_, SharedRunner>,
) -> Result<(), CommandError> {
    let store = Arc::clone(&store);
    let runner = Arc::clone(&runner);
    tauri::async_runtime::spawn_blocking(move || {
        let _one_at_a_time = BRANCHES.lock().unwrap_or_else(|e| e.into_inner());
        set_working_branch(&store, runner.as_ref(), &path, branch.as_deref())
    })
    .await
    .map_err(|e| stopped("Saving the branch to compare with", e))?
}

/// The work of `repo_set_working_branch`, without Tauri.
fn set_working_branch(
    store: &SettingsStore,
    runner: &dyn Runner,
    path: &str,
    branch: Option<&str>,
) -> Result<(), CommandError> {
    let folders = store.load()?.folders;
    let checked = check_paths(&folders, &[path.to_string()]);
    let Some(Checked::Allowed { real, .. }) = checked.into_iter().next() else {
        return Err(CommandError {
            title: "This folder isn't there any more, or isn't in your folders".into(),
            action: "Press F5 to refresh the list.".into(),
        });
    };
    if let Some(b) = branch {
        let names = branch_names(runner, &real)
            .map_err(|(title, action)| CommandError { title, action })?;
        if !is_branch_choice(b, &names.local(), &names.github()) {
            let shown: String = b.chars().filter(|c| !c.is_control()).take(80).collect();
            return Err(CommandError {
                title: format!("This repository has no branch called \"{shown}\""),
                action: "It may have been deleted or pruned. Press F5, then choose again.".into(),
            });
        }
    }
    store.set_working_branch(&real, branch)?;
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum FetchInfo {
    Done,
    Failed { title: String, action: String },
}

/// One fetch at a time.
static FETCH: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The Fetch button: updates one repository's copies of its GitHub
/// branches (`core::policy::FETCH_ARGS`, pinned to
/// `+refs/heads/*:refs/remotes/origin/*`). The only command that changes
/// anything: `refs/remotes/origin/*`, plus FETCH_HEAD and objects.
/// Same folder boundary as the readers.
#[tauri::command]
pub async fn repo_fetch(
    path: String,
    store: State<'_, SharedSettings>,
) -> Result<FetchInfo, CommandError> {
    let store = Arc::clone(&store);
    tauri::async_runtime::spawn_blocking(move || {
        let _one_at_a_time = FETCH.lock().unwrap_or_else(|e| e.into_inner());
        // Branch reads aren't held up (a fetch can take minutes, and reads of
        // other repositories mustn't wait on it). A read of this repository
        // that lands mid-fetch can see it half-updated; the screen reads it
        // again as soon as the fetch ends.
        let folders = store.load()?.folders;
        let checked = check_paths(&folders, std::slice::from_ref(&path));
        let Some(Checked::Allowed { real, .. }) = checked.into_iter().next() else {
            return Ok(FetchInfo::Failed {
                title: "This folder isn't there any more, or isn't in your folders".into(),
                action: "Press F5 to refresh the list.".into(),
            });
        };
        // A longer time limit than reads: a fetch stopped mid-way could
        // leave a ref lock behind.
        let runner = crate::sources::runner::SystemRunner::default().with_timeout(FETCH_TIMEOUT);
        Ok(match fetch_repo(&runner, &real) {
            FetchOutcome::Done => FetchInfo::Done,
            FetchOutcome::Failed { title, action } => FetchInfo::Failed { title, action },
        })
    })
    .await
    .map_err(|e| stopped("Fetching", e))?
}

/// A repository's commit graph, as the screen gets it.
#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum GraphInfo {
    Ok {
        graph: Graph,
        /// Unix seconds of this reading.
        read_at: u64,
    },
    Failed {
        title: String,
        action: String,
    },
}

/// One graph read at a time.
static GRAPH: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The most commits one read may ask for: "Show more" grows 300 at a time,
/// and a cap keeps a single read (and its layout) bounded.
/// Mirrored as GRAPH_MAX in src/api/graph.ts (the screen stops offering
/// "Show more" there): change both together.
const GRAPH_MAX: usize = 3000;

/// The newest `limit` commits of one repository, laid out in lanes. Same
/// folder boundary as the other readers: a path outside the chosen folders
/// is refused without running git.
#[tauri::command]
pub async fn repo_graph(
    path: String,
    limit: usize,
    store: State<'_, SharedSettings>,
    runner: State<'_, SharedRunner>,
) -> Result<GraphInfo, CommandError> {
    let store = Arc::clone(&store);
    let runner = Arc::clone(&runner);
    let limit = limit.clamp(1, GRAPH_MAX);
    tauri::async_runtime::spawn_blocking(move || {
        let _one_at_a_time = GRAPH.lock().unwrap_or_else(|e| e.into_inner());
        let folders = store.load()?.folders;
        let checked = check_paths(&folders, std::slice::from_ref(&path));
        let Some(Checked::Allowed { real, .. }) = checked.into_iter().next() else {
            return Ok(GraphInfo::Failed {
                title: "This folder isn't there any more, or isn't in your folders".into(),
                action: "Press F5 to refresh the list.".into(),
            });
        };
        Ok(match read_graph(runner.as_ref(), &real, limit) {
            GraphReading::Ok(graph) => GraphInfo::Ok {
                graph,
                read_at: now_unix(),
            },
            GraphReading::Failed { title, action } => GraphInfo::Failed { title, action },
        })
    })
    .await
    .map_err(|e| stopped("Reading the history", e))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::branches::{Bases, BranchList};

    #[test]
    fn graph_reply_uses_the_screens_field_names() {
        let reply = GraphInfo::Ok {
            graph: Graph {
                commits: vec![],
                width: 0,
                more: false,
                unparsed: 0,
            },
            read_at: 7,
        };
        let v = serde_json::to_value(&reply).unwrap();
        assert_eq!(v["state"], "ok");
        assert_eq!(v["readAt"], 7);
        assert_eq!(v["graph"]["more"], false);
        assert_eq!(v["graph"]["unparsed"], 0);
        let v = serde_json::to_value(GraphInfo::Failed {
            title: "t".into(),
            action: "a".into(),
        })
        .unwrap();
        assert_eq!(
            v,
            serde_json::json!({"state": "failed", "title": "t", "action": "a"})
        );
    }

    /// Review finding on PR #42: field names inside the variants must be
    /// camelCase, as the screen reads them.
    #[test]
    fn branches_reply_uses_the_screens_field_names() {
        let reply = BranchesInfo::Ok {
            list: Box::new(BranchList {
                bases: Bases {
                    working_name: "develop".into(),
                    working_ref: "refs/remotes/origin/develop".into(),
                    main_name: "main".into(),
                    main_ref: "refs/remotes/origin/main".into(),
                },
                branches: vec![],
                unparsed: 0,
                github_known: true,
                preferred_missing: Some("next".into()),
            }),
            fetched: Fetched::At { at: 5 },
            merged_prs: MergedPrs::Failed {
                title: "t".into(),
                action: "a".into(),
                offline: true,
            },
            working_choice: Some("next".into()),
            read_at: 9,
        };
        let v = serde_json::to_value(&reply).unwrap();
        assert_eq!(v["state"], "ok");
        assert_eq!(v["readAt"], 9);
        assert_eq!(v["fetched"], serde_json::json!({"kind": "at", "at": 5}));
        assert_eq!(
            v["mergedPrs"],
            serde_json::json!({"state": "failed", "title": "t", "action": "a", "offline": true})
        );
        assert_eq!(v["list"]["githubKnown"], true);
        assert_eq!(v["list"]["preferredMissing"], "next");
        assert_eq!(v["workingChoice"], "next");
        let v = serde_json::to_value(MergedPrs::Read { complete: false }).unwrap();
        assert_eq!(v, serde_json::json!({"state": "read", "complete": false}));
        let v = serde_json::to_value(Fetched::Never).unwrap();
        assert_eq!(v, serde_json::json!({"kind": "never"}));
    }

    fn git(dir: &std::path::Path, args: &[&str]) {
        let ok = std::process::Command::new("git")
            .args([
                "-c",
                "user.name=Octo Cat",
                "-c",
                "user.email=octo@example.com",
            ])
            .args(args)
            .current_dir(dir)
            .status()
            .expect("git must be installed to run these tests")
            .success();
        assert!(ok, "git {args:?}");
    }

    /// A folder chosen in the settings, holding a repository with main and
    /// next, and a settings store in another temporary folder.
    fn chosen_repo() -> (tempfile::TempDir, std::path::PathBuf, SettingsStore) {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("code");
        let repo = folder.join("app");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "first"]);
        git(&repo, &["branch", "next"]);
        let store = SettingsStore::new(root.path().join("config").join("settings.json"));
        store.add_folder(&folder).unwrap();
        (root, repo, store)
    }

    #[test]
    fn set_working_branch_saves_only_an_existing_branch() {
        let (_root, repo, store) = chosen_repo();
        let runner = crate::sources::runner::SystemRunner::default();
        let path = repo.to_string_lossy().into_owned();
        set_working_branch(&store, &runner, &path, Some("next")).unwrap();
        let real = crate::sources::status::real_path(&repo).unwrap();
        assert_eq!(
            store.load().unwrap().working_branch_for(&real),
            Some("next")
        );

        for bad in ["gone", "HEAD", "refs/heads/next", ""] {
            let err = set_working_branch(&store, &runner, &path, Some(bad)).unwrap_err();
            assert!(
                err.title.contains("no branch called"),
                "{bad:?}: {}",
                err.title
            );
        }
        // A refused choice leaves the saved one alone.
        assert_eq!(
            store.load().unwrap().working_branch_for(&real),
            Some("next")
        );

        set_working_branch(&store, &runner, &path, None).unwrap();
        assert_eq!(store.load().unwrap().working_branch_for(&real), None);
    }

    #[test]
    fn set_working_branch_refuses_a_folder_outside_the_chosen_ones() {
        let (_root, _repo, store) = chosen_repo();
        let outside = tempfile::tempdir().unwrap();
        git(outside.path(), &["init", "-q", "-b", "main"]);
        let runner = crate::sources::runner::SystemRunner::default();
        let path = outside.path().to_string_lossy().into_owned();
        let err = set_working_branch(&store, &runner, &path, Some("main")).unwrap_err();
        assert!(err.title.contains("isn't in your folders"), "{}", err.title);
        let err = set_working_branch(&store, &runner, &path, None).unwrap_err();
        assert!(err.title.contains("isn't in your folders"), "{}", err.title);
        assert!(store.load().unwrap().working_branch.is_empty());
    }
}
