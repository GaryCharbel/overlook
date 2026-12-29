//! Reads each repository's working state with
//! `git status --porcelain=v2 --branch -z --show-stash`, through the runner
//! (no optional locks, read-only policy). A few repositories at a time, so a
//! busy PC isn't flooded with git processes.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::core::policy::Tool;
use crate::core::status::{Status, parse_status};
use crate::sources::runner::{RunError, Runner};

/// How many `git status` processes may run at once.
pub const WORKERS: usize = 4;

const STATUS_ARGS: &[&str] = &["status", "--porcelain=v2", "--branch", "-z", "--show-stash"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reading {
    Ok(Status),
    /// What happened and what to do.
    Failed {
        title: String,
        action: String,
    },
}

fn failed(title: impl Into<String>, action: impl Into<String>) -> Reading {
    Reading::Failed {
        title: title.into(),
        action: action.into(),
    }
}

fn first_line(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let line = line.strip_prefix("fatal: ").unwrap_or(line);
    let mut short: String = line.chars().take(140).collect();
    if line.chars().count() > 140 {
        short.push('…');
    }
    short
}

/// Reads one repository.
pub fn read_status(runner: &dyn Runner, repo: &Path) -> Reading {
    // A folder deleted or moved since the scan: say so, instead of the
    // "couldn't be started" error starting git in it would give.
    if !repo.is_dir() {
        return failed(
            "This folder isn't there any more",
            "It may have been moved or deleted. Press Scan again to update the list.",
        );
    }
    let out = match runner.run(Tool::Git, Some(repo), STATUS_ARGS) {
        Ok(out) => out,
        Err(RunError::NotInstalled(_)) => {
            return failed(
                "Git isn't installed or isn't on PATH",
                "Install Git for Windows from git-scm.com, then press Scan again.",
            );
        }
        Err(RunError::TimedOut { after, .. }) => {
            return failed(
                format!(
                    "Git took longer than {} s to read this repository",
                    after.as_secs()
                ),
                "It may be very large or on a slow drive. Press Scan again; if it keeps happening, run `git status` there.",
            );
        }
        Err(e) => {
            return failed(
                format!("Git couldn't read this repository ({e})"),
                "Press Scan again. If it keeps happening, restart Overlook.",
            );
        }
    };
    if !out.success() {
        let stderr = out.stderr.to_ascii_lowercase();
        return if stderr.contains("not a git repository") && repo.join(".git").exists() {
            // There's a .git, but git doesn't recognise it (missing HEAD,
            // an interrupted clone, a damaged copy).
            failed(
                "This repository's .git folder looks damaged: Git doesn't recognise it",
                "Run `git status` in this folder to see what's wrong. If it can't be repaired, clone it again.",
            )
        } else if stderr.contains("not a git repository") {
            failed(
                "This folder isn't a Git repository any more",
                "It may have been moved or deleted. Press Scan again to update the list.",
            )
        } else if stderr.contains("dubious ownership") {
            failed(
                "Git won't read this repository because another Windows user owns the folder",
                "If you trust it, run `git config --global --add safe.directory <this folder>` in a terminal, then press Scan again.",
            )
        } else {
            failed(
                format!(
                    "Git couldn't read this repository: {}",
                    first_line(&out.stderr)
                ),
                "Run `git status` in this folder to see what's wrong, then press Scan again.",
            )
        };
    }
    match parse_status(out.stdout.as_bytes()) {
        Ok(status) => Reading::Ok(status),
        Err(advice) => failed(
            "Overlook couldn't understand Git's answer for this repository",
            advice,
        ),
    }
}

/// Reads several repositories, `WORKERS` at a time, keeping their order.
pub fn read_statuses(runner: &dyn Runner, repos: &[PathBuf]) -> Vec<Reading> {
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<Reading>>> = Mutex::new(vec![None; repos.len()]);
    std::thread::scope(|scope| {
        let work = || {
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(repo) = repos.get(i) else { break };
                let reading = read_status(runner, repo);
                results.lock().unwrap_or_else(|e| e.into_inner())[i] = Some(reading);
            }
        };
        let workers = WORKERS.min(repos.len()).max(1);
        let mut started = 0;
        for _ in 0..workers {
            if std::thread::Builder::new()
                .spawn_scoped(scope, work)
                .is_ok()
            {
                started += 1;
            }
        }
        // If no thread could start, do the work here.
        if started == 0 {
            work();
        }
    });
    results
        .into_inner()
        .unwrap_or_else(|e| e.into_inner())
        .into_iter()
        .map(|r| {
            r.unwrap_or_else(|| {
                failed(
                    "Reading this repository stopped unexpectedly",
                    "Press Scan again. If it keeps happening, restart Overlook.",
                )
            })
        })
        .collect()
}

/// A requested repository path after the folder-boundary check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Checked {
    /// Really inside a chosen folder; `real` is where git will run.
    Allowed { asked: String, real: PathBuf },
    /// Within the chosen folders by name, but it (or its drive or share)
    /// isn't there now: deleted, moved, unplugged. Git is never run for it.
    Missing { asked: String },
    /// Outside the chosen folders once junctions and links are resolved.
    /// Git is never run for it.
    Refused { asked: String },
}

/// Removes the verbatim prefix Windows puts on resolved paths:
/// `\\?\C:\x` becomes `C:\x`, `\\?\UNC\server\share` becomes
/// `\\server\share`. Anything else is returned unchanged.
pub fn strip_verbatim(text: &str) -> String {
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = text
        .strip_prefix(r"\\?\")
        .filter(|r| r.as_bytes().get(1) == Some(&b':'))
    {
        rest.to_string()
    } else {
        text.to_string()
    }
}

/// The real location of `path`, following junctions and links, without the
/// verbatim prefix (so git and comparisons see ordinary paths).
pub fn real_path(path: &Path) -> Option<PathBuf> {
    let resolved = std::fs::canonicalize(path).ok()?;
    Some(PathBuf::from(strip_verbatim(&resolved.to_string_lossy())))
}

/// Which requested paths really lie inside the chosen folders. Both sides
/// are resolved first, so a junction or link inside a chosen folder that
/// points elsewhere is refused. A path that can't be resolved is Missing if
/// its name is within the folders (gone, or its drive unplugged), otherwise
/// Refused. File-system checks only: no git.
pub fn check_paths(folders: &[PathBuf], asked: &[String]) -> Vec<Checked> {
    use crate::core::folders::covers;
    let roots: Vec<PathBuf> = folders.iter().filter_map(|f| real_path(f)).collect();
    asked
        .iter()
        .map(|a| {
            let asked = a.clone();
            match real_path(Path::new(a)) {
                Some(real) if covers(&roots, &real) => Checked::Allowed { asked, real },
                Some(_) => Checked::Refused { asked },
                None if covers(folders, Path::new(a)) => Checked::Missing { asked },
                None => Checked::Refused { asked },
            }
        })
        .collect()
}

/// Reads the requested repositories that pass `check_paths`, in request
/// order. `None` marks a refused path; git never ran for it, nor for a
/// missing one.
pub fn read_statuses_within(
    runner: &dyn Runner,
    folders: &[PathBuf],
    asked: &[String],
) -> Vec<(String, Option<Reading>)> {
    let checked = check_paths(folders, asked);
    let real: Vec<PathBuf> = checked
        .iter()
        .filter_map(|c| match c {
            Checked::Allowed { real, .. } => Some(real.clone()),
            Checked::Missing { .. } | Checked::Refused { .. } => None,
        })
        .collect();
    let mut readings = read_statuses(runner, &real).into_iter();
    checked
        .into_iter()
        .map(|c| match c {
            Checked::Allowed { asked, .. } => (asked, readings.next()),
            Checked::Missing { asked } => (
                asked,
                Some(failed(
                    "This folder isn't there any more",
                    "It may have been moved or deleted, or its drive isn't connected. Press Scan again to update the list.",
                )),
            ),
            Checked::Refused { asked } => (asked, None),
        })
        .collect()
}

#[cfg(test)]
mod path_tests {
    use super::strip_verbatim;

    #[test]
    fn strips_the_verbatim_prefix() {
        assert_eq!(strip_verbatim(r"\\?\C:\Users\app"), r"C:\Users\app");
        assert_eq!(
            strip_verbatim(r"\\?\UNC\server\share\repo"),
            r"\\server\share\repo"
        );
        // Other verbatim forms and ordinary paths are left alone.
        assert_eq!(strip_verbatim(r"\\?\Volume{1234}\x"), r"\\?\Volume{1234}\x");
        assert_eq!(strip_verbatim(r"C:\Users\app"), r"C:\Users\app");
        assert_eq!(strip_verbatim(r"\\server\share"), r"\\server\share");
    }
}
