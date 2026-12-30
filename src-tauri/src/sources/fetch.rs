//! The Fetch button: `git fetch --quiet --prune --no-tags
//! --no-auto-maintenance origin` for one repository. The only command
//! Overlook runs that updates anything, and only GitHub's branches as
//! remote-tracking refs (decision 13). Nothing else in the repository
//! changes.

use std::path::Path;
use std::time::Duration;

use crate::core::policy::{FETCH_ARGS, Tool};
use crate::core::text::first_line;
use crate::sources::runner::{RunError, Runner};

/// How long a fetch may take: much longer than a read, so it is rarely
/// stopped mid-way (which could leave a ref lock file behind).
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchOutcome {
    Done,
    /// What happened and what to do.
    Failed {
        title: String,
        action: String,
    },
}

fn failed(title: impl Into<String>, action: impl Into<String>) -> FetchOutcome {
    FetchOutcome::Failed {
        title: title.into(),
        action: action.into(),
    }
}

/// What a failed fetch's error output means.
pub fn classify_fetch_error(stderr: &str) -> FetchOutcome {
    let e = stderr.to_ascii_lowercase();
    if e.contains("does not appear to be a git repository")
        || e.contains("no such remote")
        || e.contains("'origin' does not appear")
    {
        failed(
            "This repository has no origin to fetch from",
            "Add one with `git remote add origin <url>` in a terminal, then press Fetch.",
        )
    } else if e.contains("authentication failed")
        || e.contains("could not read username")
        || e.contains("permission denied")
        || e.contains("terminal prompts disabled")
    {
        failed(
            "GitHub didn't accept this PC's sign-in for this repository",
            "Run `git fetch origin` in a terminal once to sign in (Git Credential Manager), then press Fetch.",
        )
    } else if e.contains("could not resolve host")
        || e.contains("unable to access")
        || e.contains("failed to connect")
        || e.contains("timed out")
    {
        failed(
            "Couldn't reach GitHub",
            "Check your connection, then press Fetch again.",
        )
    } else if e.contains(".lock") && (e.contains("file exists") || e.contains("unable to create")) {
        failed(
            "Another Git process is using this repository",
            "Wait for it to finish (or close the program using it), then press Fetch again.",
        )
    } else if e.contains("dubious ownership") {
        failed(
            "Git won't use this repository because another Windows user owns the folder",
            "If you trust it, run `git config --global --add safe.directory <this folder>` in a terminal, then press Fetch.",
        )
    } else {
        failed(
            format!("The fetch failed: {}", first_line(stderr, 140)),
            "Run `git fetch origin` in a terminal to see more, then press Fetch again.",
        )
    }
}

/// Fetches one repository. `repo` is already inside the chosen folders (the
/// command checks).
pub fn fetch_repo(runner: &dyn Runner, repo: &Path) -> FetchOutcome {
    if !repo.is_dir() {
        return failed(
            "This folder isn't there any more",
            "It may have been moved or deleted. Press F5 to update the list.",
        );
    }
    let mut args = vec!["fetch"];
    args.extend_from_slice(FETCH_ARGS);
    match runner.run(Tool::Git, Some(repo), &args) {
        Ok(out) if out.success() => FetchOutcome::Done,
        Ok(out) => classify_fetch_error(&out.stderr),
        Err(RunError::NotInstalled(_)) => failed(
            "Git isn't installed or isn't on PATH",
            "Install Git for Windows from git-scm.com, then press Fetch.",
        ),
        Err(RunError::TimedOut { after, .. }) => failed(
            format!(
                "The fetch took longer than {} s and was stopped",
                after.as_secs()
            ),
            "Check your connection and press Fetch again. If Git later says a .lock file exists, delete that file in the repository's .git folder.",
        ),
        Err(e) => failed(
            format!("Git couldn't fetch ({e})"),
            "Press Fetch again. If it keeps happening, restart Overlook.",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fetch_errors_say_what_to_do() {
        let title = |stderr: &str| match classify_fetch_error(stderr) {
            FetchOutcome::Failed { title, action } => {
                assert!(!action.is_empty());
                title
            }
            FetchOutcome::Done => panic!("not a failure"),
        };
        assert!(
            title("fatal: 'origin' does not appear to be a git repository").contains("no origin")
        );
        assert!(
            title("fatal: Authentication failed for 'https://github.com/o/r.git/'")
                .contains("sign-in")
        );
        assert!(
            title(
                "fatal: could not read Username for 'https://github.com': terminal prompts disabled"
            )
            .contains("sign-in")
        );
        assert!(title("fatal: unable to access 'https://github.com/o/r.git/': Could not resolve host: github.com").contains("reach GitHub"));
        assert!(title("error: cannot lock ref 'refs/remotes/origin/x': Unable to create '.git/refs/remotes/origin/x.lock': File exists.").contains("Another Git"));
        assert!(title("fatal: something new").contains("something new"));
    }
}
