//! The Fetch button: `git fetch --quiet --prune --no-tags
//! --no-auto-maintenance --no-recurse-submodules --refmap= origin
//! +refs/heads/*:refs/remotes/origin/*` (`core::policy::FETCH_ARGS`) for one
//! repository. The only command Overlook runs that updates anything
//! (decision 13): it writes only `refs/remotes/origin/*`, plus FETCH_HEAD
//! and the downloaded objects. No local branches, tags or submodules.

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

/// The quoted `….lock` path in Git's error output, if any.
fn lock_path(stderr: &str) -> Option<String> {
    stderr
        .split('\'')
        .find(|p| p.ends_with(".lock"))
        .map(str::to_string)
}

/// What a failed fetch's error output means.
pub fn classify_fetch_error(stderr: &str) -> FetchOutcome {
    let e = stderr.to_ascii_lowercase();
    if e.contains("'origin' does not appear") || e.contains("no such remote 'origin'") {
        failed(
            "This repository has no origin to fetch from",
            "Add one with `git remote add origin <url>` in a terminal, then press Fetch.",
        )
    } else if e.contains("returned error: 403") || e.contains("repository not found") {
        failed(
            "GitHub refused access to this repository",
            "Check that your account can open it on GitHub, then sign in again by running `git fetch origin` in a terminal (Git Credential Manager), and press Fetch.",
        )
    } else if e.contains("does not appear to be a git repository") {
        failed(
            "The origin address doesn't point to a repository",
            "Run `git remote -v` in this folder to check where origin points, then press Fetch.",
        )
    } else if e.contains("authentication failed")
        || e.contains("could not read username")
        || e.contains("terminal prompts disabled")
        || e.contains("permission denied (publickey)")
    {
        failed(
            "GitHub didn't accept this PC's sign-in for this repository",
            "Run `git fetch origin` in a terminal once to sign in (Git Credential Manager), then press Fetch.",
        )
    } else if e.contains(".lock") && (e.contains("file exists") || e.contains("unable to create")) {
        let action = match lock_path(stderr) {
            Some(path) => format!(
                "If no Git program is running, delete `{path}`, then press Fetch again."
            ),
            None => "If no Git program is running, delete the .lock file Git names in the repository's .git folder, then press Fetch again.".into(),
        };
        failed("A Git lock file is in the way", action)
    } else if e.contains("could not resolve host")
        || e.contains("unable to access")
        || e.contains("failed to connect")
        || e.contains("timed out")
    {
        failed(
            "Couldn't reach GitHub",
            "Check your connection, then press Fetch again.",
        )
    } else if e.contains("dubious ownership") {
        failed(
            "Git won't use this repository because another Windows user owns the folder",
            "If you trust it, run `git config --global --add safe.directory <this folder>` in a terminal, then press Fetch.",
        )
    } else if e.contains("permission denied") {
        failed(
            "Windows didn't let Git write in this repository's .git folder",
            "Check the folder isn't read-only or being synced, then press Fetch again.",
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
        let both = |stderr: &str| match classify_fetch_error(stderr) {
            FetchOutcome::Failed { title, action } => {
                assert!(!action.is_empty());
                (title, action)
            }
            FetchOutcome::Done => panic!("not a failure"),
        };
        let title = |stderr: &str| both(stderr).0;
        assert!(
            title("fatal: 'origin' does not appear to be a git repository").contains("no origin")
        );
        // Review of PR #48: a bad origin address isn't "no origin".
        assert!(
            title("fatal: 'C:/gone/origin.git' does not appear to be a git repository")
                .contains("doesn't point to a repository")
        );
        assert!(title("fatal: unable to access 'https://github.com/o/r.git/': The requested URL returned error: 403").contains("refused access"));
        assert!(title("remote: Repository not found.\nfatal: repository 'https://github.com/o/r.git/' not found").contains("refused access"));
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
        assert!(title("git@github.com: Permission denied (publickey).").contains("sign-in"));
        assert!(
            title("error: unable to write file .git/FETCH_HEAD: Permission denied")
                .contains("didn't let Git write")
        );
        assert!(title("fatal: unable to access 'https://github.com/o/r.git/': Could not resolve host: github.com").contains("reach GitHub"));
        let (t, a) = both(
            "error: cannot lock ref 'refs/remotes/origin/x': Unable to create 'C:/r/.git/refs/remotes/origin/x.lock': File exists.",
        );
        assert!(t.contains("lock file"));
        assert!(
            a.contains("delete `C:/r/.git/refs/remotes/origin/x.lock`"),
            "{a}"
        );
        assert!(title("fatal: something new").contains("something new"));
    }
}
