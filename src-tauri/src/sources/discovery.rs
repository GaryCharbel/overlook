//! Finds repositories under the chosen folders. Reads folder listings and
//! `.git` entries only: it never runs git and never writes anything.

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};

use crate::core::discovery::{
    MAX_DEPTH, MAX_VISITS, RepoKind, kind_from_git_file, should_descend, worktree_main,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundRepo {
    pub path: PathBuf,
    /// The repository folder's own name.
    pub name: String,
    pub kind: RepoKind,
    /// The chosen folder it was found under.
    pub folder: PathBuf,
    /// For a worktree: its main repository's folder (wherever it is).
    pub main: Option<PathBuf>,
    /// For a main repository: how many worktrees Git has registered for it
    /// (wherever they are, including ones whose folder was deleted).
    pub worktrees: u32,
}

/// A worktree's main repository, from its `.git` file.
fn main_of(dir: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(dir.join(".git")).ok()?;
    worktree_main(&text, &dir.to_string_lossy()).map(PathBuf::from)
}

/// How many worktrees a main repository has registered: the folders in
/// `.git/worktrees` (a folder listing, no git).
fn worktree_count(dir: &Path) -> u32 {
    fs::read_dir(dir.join(".git").join("worktrees")).map_or(0, |entries| {
        entries
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .count() as u32
    })
}

/// Something the scan couldn't read. Shown, never silently skipped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanProblem {
    pub path: PathBuf,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scan {
    pub repos: Vec<FoundRepo>,
    pub problems: Vec<ScanProblem>,
    /// Chosen folders that held so much that their scan stopped early.
    pub truncated: Vec<PathBuf>,
}

/// What a folder's `.git` entry says, if it has one.
fn repo_kind(dir: &Path) -> Result<Option<RepoKind>, std::io::Error> {
    let git = dir.join(".git");
    match fs::symlink_metadata(&git) {
        Ok(m) if m.is_dir() => Ok(Some(RepoKind::Main)),
        Ok(m) if m.is_file() => {
            let text = fs::read_to_string(&git)?;
            Ok(kind_from_git_file(&text))
        }
        // `.git` itself a link or junction: a repository whose git folder
        // lives elsewhere.
        Ok(m) if m.file_type().is_symlink() => Ok(Some(RepoKind::Linked)),
        Ok(_) => Ok(None),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// A bare repository (no working folder): `HEAD`, `objects/` and `refs/`
/// side by side. Not listed (there's nothing checked out to show), and its
/// object folders are never walked.
fn is_bare_repo(dir: &Path) -> bool {
    dir.join("HEAD").is_file() && dir.join("objects").is_dir() && dir.join("refs").is_dir()
}

/// Scans one chosen folder, breadth first, at most `MAX_DEPTH` levels down.
/// Doesn't look inside a repository once found, doesn't follow links or
/// junctions (no loops), and skips dependency and build folders.
pub fn scan_folder(folder: &Path) -> Scan {
    scan_folder_with(folder, MAX_VISITS)
}

/// `scan_folder` with a custom visit cap (tests use a small one).
pub fn scan_folder_with(folder: &Path, max_visits: usize) -> Scan {
    let mut scan = Scan::default();
    let mut queue = VecDeque::from([(folder.to_path_buf(), 0usize)]);
    let mut visits = 0usize;

    while let Some((dir, depth)) = queue.pop_front() {
        visits += 1;
        if visits > max_visits {
            scan.truncated.push(folder.to_path_buf());
            break;
        }
        match repo_kind(&dir) {
            Ok(Some(kind)) => {
                scan.repos.push(FoundRepo {
                    name: dir
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| dir.display().to_string()),
                    main: (kind == RepoKind::Worktree)
                        .then(|| main_of(&dir))
                        .flatten(),
                    worktrees: if kind == RepoKind::Main {
                        worktree_count(&dir)
                    } else {
                        0
                    },
                    path: dir,
                    kind,
                    folder: folder.to_path_buf(),
                });
                continue;
            }
            Ok(None) => {}
            Err(e) => {
                scan.problems.push(ScanProblem {
                    path: dir.join(".git"),
                    detail: e.to_string(),
                });
                continue;
            }
        }
        if depth >= MAX_DEPTH || is_bare_repo(&dir) {
            continue;
        }
        let at_drive_root = dir.parent().is_none();
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) => {
                scan.problems.push(ScanProblem {
                    path: dir.clone(),
                    detail: e.to_string(),
                });
                continue;
            }
        };
        let mut children: Vec<PathBuf> = Vec::new();
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => {
                    scan.problems.push(ScanProblem {
                        path: dir.clone(),
                        detail: e.to_string(),
                    });
                    continue;
                }
            };
            // file_type() doesn't follow links: links and junctions are
            // reported as symlinks and never entered.
            let ft = match entry.file_type() {
                Ok(ft) => ft,
                Err(e) => {
                    scan.problems.push(ScanProblem {
                        path: entry.path(),
                        detail: e.to_string(),
                    });
                    continue;
                }
            };
            if !ft.is_dir() || ft.is_symlink() {
                continue;
            }
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            // A repository is recorded whatever its name; the skip list only
            // stops the scan from searching inside other folders.
            if should_descend(&name, at_drive_root) || matches!(repo_kind(&path), Ok(Some(_))) {
                children.push(path);
            }
        }
        children.sort_by_key(|p| p.to_string_lossy().to_lowercase());
        queue.extend(children.into_iter().map(|p| (p, depth + 1)));
    }
    scan.repos
        .sort_by_key(|r| r.path.to_string_lossy().to_lowercase());
    link_worktrees(&mut scan.repos);
    scan
}

/// Scans every chosen folder (in parallel; each is independent).
pub fn scan_folders(folders: &[PathBuf]) -> Scan {
    let parts: Vec<Scan> = std::thread::scope(|scope| {
        let handles: Vec<_> = folders
            .iter()
            .map(|f| {
                std::thread::Builder::new()
                    .spawn_scoped(scope, move || scan_folder(f))
                    .map_err(|_| scan_folder(f))
            })
            .collect();
        handles
            .into_iter()
            .zip(folders)
            .map(|(h, f)| match h {
                // A crashed scan is reported, never shown as "no repositories".
                Ok(h) => h.join().unwrap_or_else(|_| Scan {
                    problems: vec![ScanProblem {
                        path: f.clone(),
                        detail: "the scan of this folder stopped unexpectedly".into(),
                    }],
                    ..Scan::default()
                }),
                Err(scan) => scan,
            })
            .collect()
    });
    let mut all = Scan::default();
    for part in parts {
        all.repos.extend(part.repos);
        all.problems.extend(part.problems);
        all.truncated.extend(part.truncated);
    }
    all.repos
        .sort_by_key(|r| r.path.to_string_lossy().to_lowercase());
    link_worktrees(&mut all.repos);
    all
}

/// Points each worktree's `main` at the scanned repository it belongs to,
/// in that repository's own spelling. Git records the main folder's full
/// path; the scan may reach the same folder by another spelling (an 8.3
/// short name like `RUNNER~1`, a junction, another letter case). Both are
/// resolved on disk to compare. A main that matches no scanned repository is
/// kept as Git wrote it.
fn link_worktrees(repos: &mut [FoundRepo]) {
    use crate::sources::status::real_path;
    let key = |p: &Path| real_path(p).map(|r| r.to_string_lossy().to_lowercase());
    let mains: Vec<(String, PathBuf)> = repos
        .iter()
        .filter(|r| r.kind == RepoKind::Main)
        .filter_map(|r| key(&r.path).map(|k| (k, r.path.clone())))
        .collect();
    for r in repos.iter_mut() {
        let Some(main) = &r.main else { continue };
        if let Some(k) = key(main)
            && let Some((_, path)) = mains.iter().find(|(mk, _)| *mk == k)
        {
            r.main = Some(path.clone());
        }
    }
}
