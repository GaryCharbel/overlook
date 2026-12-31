//! Reads one repository's commit graph through the runner: one `git log` of
//! every local and remote-tracking branch (`core::graph::log_args`), laid out
//! in lanes by `core::graph`. Read-only, no optional locks.

use std::path::Path;

use crate::core::graph::{Graph, build_graph, log_args};
use crate::core::policy::Tool;
use crate::core::text::first_line;
use crate::sources::runner::{RunError, Runner};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraphReading {
    Ok(Graph),
    /// What happened and what to do.
    Failed {
        title: String,
        action: String,
    },
}

fn failed(title: impl Into<String>, action: impl Into<String>) -> GraphReading {
    GraphReading::Failed {
        title: title.into(),
        action: action.into(),
    }
}

const TIMED_OUT_ACTION: &str = "It may be very large or on a slow drive. Press F5 to try again; if it keeps happening, view this history in a terminal Git tool.";

fn timed_out(after: std::time::Duration) -> GraphReading {
    failed(
        format!(
            "Git took longer than {} s to read the history",
            after.as_secs()
        ),
        TIMED_OUT_ACTION,
    )
}

/// A full commit hash (SHA-1 or SHA-256), as `rev-parse` prints it.
fn is_commit_hash(s: &str) -> bool {
    matches!(s.len(), 40 | 64) && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// Reads the newest `limit` commits of `repo`. `repo` is already inside the
/// chosen folders (the command checks).
pub fn read_graph(runner: &dyn Runner, repo: &Path, limit: usize) -> GraphReading {
    if !repo.is_dir() {
        return failed(
            "This folder isn't there any more",
            "It may have been moved or deleted. Press F5 to update the list.",
        );
    }
    // HEAD is drawn too (work committed on a detached HEAD belongs to no
    // branch), by its commit hash: the word HEAD would be ambiguous with a
    // top-level file or folder named `head`, and the hash can't change
    // between the two calls. No commit (an empty repository, or HEAD naming
    // something that isn't a commit): only the branches are drawn.
    let head = match runner.run(
        Tool::Git,
        Some(repo),
        &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"],
    ) {
        Ok(out) if out.success() => {
            let oid = out.stdout.trim().to_string();
            is_commit_hash(&oid).then_some(oid)
        }
        Ok(_) => None,
        // Don't spend a second time limit on `git log` after the first.
        Err(RunError::TimedOut { after, .. }) => return timed_out(after),
        Err(RunError::NotInstalled(_)) => {
            return failed(
                "Git isn't installed or isn't on PATH",
                "Install Git for Windows from git-scm.com, then press F5.",
            );
        }
        Err(_) => None,
    };
    let args = log_args(limit, head.as_deref());
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = match runner.run(Tool::Git, Some(repo), &args) {
        Ok(out) => out,
        Err(RunError::NotInstalled(_)) => {
            return failed(
                "Git isn't installed or isn't on PATH",
                "Install Git for Windows from git-scm.com, then press F5.",
            );
        }
        Err(RunError::TimedOut { after, .. }) => return timed_out(after),
        Err(e) => {
            return failed(
                format!("Git couldn't read the history ({e})"),
                "Press F5. If it keeps happening, restart Overlook.",
            );
        }
    };
    if !out.success() {
        // A repository with no commits yet isn't a failure: `git log
        // --branches --remotes` prints nothing and succeeds (tested).
        let err = out.stderr.to_ascii_lowercase();
        if err.contains("dubious ownership") {
            return failed(
                "Git won't read this repository because another Windows user owns the folder",
                "If you trust it, run `git config --global --add safe.directory <this folder>` in a terminal, then press F5.",
            );
        }
        return failed(
            format!(
                "Git couldn't read the history: {}",
                first_line(&out.stderr, 140)
            ),
            "Run `git log` in this folder to see what's wrong, then press F5.",
        );
    }
    match build_graph(&out.stdout, limit) {
        Ok(graph) => GraphReading::Ok(graph),
        // A guard: unreadable lines are counted, not errors, today.
        Err(detail) => failed(
            format!("Overlook couldn't understand Git's history ({detail})"),
            "Run `git log` in this folder to see what's wrong, then press F5.",
        ),
    }
}
