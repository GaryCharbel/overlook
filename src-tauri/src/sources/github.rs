//! Open pull requests and their checks, per repository, from the GitHub CLI
//! (`gh`), through the read-only runner. Uses the existing gh sign-in; never
//! touches a token.

use std::path::{Path, PathBuf};

use crate::core::github::{
    GhProblem, GithubRepo, PR_LIMIT, PrSummary, classify_gh_error, parse_remote,
};
use crate::core::policy::Tool;
use crate::core::pulls::{PR_FIELDS, PullRequest, parse_pulls, summarize};
use crate::core::text::first_line;
use crate::sources::pool;
use crate::sources::runner::{RunError, Runner};

/// How many `gh` calls may run at once.
pub const WORKERS: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GithubReading {
    /// No `origin`, or it isn't on github.com.
    NotGithub,
    Ok {
        repo: GithubRepo,
        /// The counts for the repository card.
        prs: PrSummary,
        /// The open pull requests themselves (at most `PR_LIMIT`), from the
        /// same reading, so GitHub is asked once.
        pulls: Vec<PullRequest>,
    },
    /// What happened and what to do. `offline` when GitHub couldn't be
    /// reached (the UI keeps showing older data as old, never as zero).
    Failed {
        title: String,
        action: String,
        offline: bool,
    },
}

fn failed(title: impl Into<String>, action: impl Into<String>, offline: bool) -> GithubReading {
    GithubReading::Failed {
        title: title.into(),
        action: action.into(),
        offline,
    }
}

/// Which GitHub repository a local one points to (its `origin`).
/// `Ok(None)`: no origin, or not a github.com address. `Err`: git couldn't
/// tell (timeout, ownership protection...), which is not the same as "not
/// on GitHub".
pub fn github_repo(runner: &dyn Runner, repo: &Path) -> Result<Option<GithubRepo>, GithubReading> {
    let cant = |detail: String| {
        failed(
            format!("Couldn't read this repository's origin ({detail})"),
            "Run `git remote -v` in this folder to see what's wrong, then press F5 to refresh.",
            false,
        )
    };
    let out = runner
        .run(Tool::Git, Some(repo), &["remote", "get-url", "origin"])
        .map_err(|e| cant(e.to_string()))?;
    if out.success() {
        return Ok(parse_remote(&out.stdout));
    }
    // git exits 2 when the remote doesn't exist.
    if out.code == Some(2) || out.stderr.to_ascii_lowercase().contains("no such remote") {
        return Ok(None);
    }
    Err(cant(first_line(&out.stderr, 120)))
}

pub fn read_github(runner: &dyn Runner, repo: &Path) -> GithubReading {
    let gh_repo = match github_repo(runner, repo) {
        Ok(Some(r)) => r,
        Ok(None) => return GithubReading::NotGithub,
        Err(reading) => return reading,
    };
    let limit = (PR_LIMIT + 1).to_string();
    let slug = gh_repo.slug();
    let args = [
        "pr",
        "list",
        "--repo",
        slug.as_str(),
        "--state",
        "open",
        "--limit",
        limit.as_str(),
        "--json",
        PR_FIELDS,
    ];
    let out = match runner.run(Tool::Gh, None, &args) {
        Ok(out) => out,
        Err(RunError::NotInstalled(_)) => {
            return failed(
                "The GitHub CLI isn't installed",
                "Install it from cli.github.com and run `gh auth login`. Everything on this PC still shows without it.",
                false,
            );
        }
        Err(RunError::TimedOut { .. }) => {
            return failed(
                "GitHub didn't answer in time",
                "Check your connection; Overlook tries again in a few minutes, or press F5 to refresh.",
                true,
            );
        }
        Err(e) => {
            return failed(
                format!("The GitHub CLI couldn't be started ({e})"),
                "Press F5 to refresh. If it keeps happening, restart Overlook.",
                false,
            );
        }
    };
    if !out.success() {
        return match classify_gh_error(&out.stderr) {
            GhProblem::NotFound => failed(
                format!("GitHub doesn't show {slug} to your account"),
                "It may be private to another account, renamed or deleted. Check the repository's origin remote.",
                false,
            ),
            GhProblem::NotSignedIn => failed(
                "The GitHub CLI isn't signed in",
                "Run `gh auth login` in a terminal, then press F5 to refresh.",
                false,
            ),
            GhProblem::Offline => failed(
                "Couldn't reach GitHub",
                "Check your connection; Overlook tries again in a few minutes, or press F5 to refresh.",
                true,
            ),
            GhProblem::RateLimited => failed(
                "GitHub's rate limit for your account was reached",
                "Wait a few minutes; Overlook tries again on its own.",
                true,
            ),
            GhProblem::Other(line) => failed(
                format!("The GitHub CLI reported a problem: {line}"),
                format!(
                    "Run `gh pr list --repo {slug}` in a terminal to see more, then press F5 to refresh."
                ),
                false,
            ),
        };
    }
    match parse_pulls(&out.stdout, &gh_repo) {
        Ok(list) => GithubReading::Ok {
            prs: summarize(&list),
            pulls: list.prs,
            repo: gh_repo,
        },
        Err(detail) => failed(
            detail,
            "Update the GitHub CLI (`winget upgrade GitHub.cli`), then press F5 to refresh.",
            false,
        ),
    }
}

/// Reads several repositories, `WORKERS` at a time, keeping their order.
pub fn read_github_all(runner: &dyn Runner, repos: &[PathBuf]) -> Vec<GithubReading> {
    pool::map(repos, WORKERS, |r| read_github(runner, r))
}
