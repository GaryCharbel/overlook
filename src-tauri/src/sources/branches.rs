//! Reads one repository's branches through the runner: which branches exist,
//! which are the working and main branches, one `git for-each-ref` with
//! everything the rules need, and (for GitHub repositories) the merged pull
//! requests that catch squash merges. Read-only, no optional locks.

use std::path::Path;
use std::time::UNIX_EPOCH;

use serde::Serialize;

use crate::core::branches::{
    BranchList, MERGED_PR_FIELDS, MergedPr, branch_format, choose_bases, missing_choice,
    parse_merged_prs, read_branches,
};
use crate::core::github::{GhProblem, classify_gh_error};
use crate::core::policy::Tool;
use crate::core::text::first_line;
use crate::sources::github::{GithubReading, github_repo};
use crate::sources::runner::{Output, RunError, Runner};

/// How many merged pull requests are looked at (newest first).
pub const MERGED_PR_LIMIT: usize = 200;

/// Whether the merged pull requests (for squash merges) could be read. Sent
/// to the screen as is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum MergedPrs {
    /// Read. `complete` is false when GitHub has more than were looked at:
    /// branches merged by an older pull request may show as not merged.
    Read { complete: bool },
    /// No origin on GitHub: only Git ancestry counts.
    NotGithub,
    /// Couldn't be read: squash-merged branches may show as not merged.
    Failed {
        title: String,
        action: String,
        offline: bool,
    },
}

/// When the repository last fetched. Sent to the screen as is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Fetched {
    /// Never: the GitHub side is as of the clone.
    Never,
    /// Unix seconds.
    At { at: u64 },
    /// Couldn't be told.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BranchesReading {
    Ok {
        list: BranchList,
        /// The GitHub side is as of this.
        fetched: Fetched,
        merged_prs: MergedPrs,
    },
    Failed {
        title: String,
        action: String,
    },
}

fn failed(title: impl Into<String>, action: impl Into<String>) -> BranchesReading {
    BranchesReading::Failed {
        title: title.into(),
        action: action.into(),
    }
}

fn git_failure(e: &RunError) -> BranchesReading {
    match e {
        RunError::NotInstalled(_) => failed(
            "Git isn't installed or isn't on PATH",
            "Install Git for Windows from git-scm.com, then press F5.",
        ),
        RunError::TimedOut { after, .. } => failed(
            format!(
                "Git took longer than {} s to list the branches",
                after.as_secs()
            ),
            "It may be very large or on a slow drive. Press F5 to try again.",
        ),
        other => failed(
            format!("Git couldn't list the branches ({other})"),
            "Press F5. If it keeps happening, restart Overlook.",
        ),
    }
}

/// Runs git in `repo`; a run that couldn't start becomes the reading to
/// return.
fn run_git(
    runner: &dyn Runner,
    repo: &Path,
    args: &[&str],
) -> Result<Output, Box<BranchesReading>> {
    runner
        .run(Tool::Git, Some(repo), args)
        .map_err(|e| Box::new(git_failure(&e)))
}

/// What git printed, or what its failure means.
fn classify(out: Output) -> Result<String, Box<BranchesReading>> {
    let err = out.stderr.to_ascii_lowercase();
    if out.success() {
        Ok(out.stdout)
    } else if err.contains("unknown field name") {
        // %(ahead-behind:...) and %(worktreepath) need a recent Git.
        Err(Box::new(failed(
            "This Git is too old to compare branches (Overlook needs Git 2.41 or newer)",
            "Update Git for Windows (`winget upgrade Git.Git`), then press F5.",
        )))
    } else if err.contains("dubious ownership") {
        Err(Box::new(failed(
            "Git won't read this repository because another Windows user owns the folder",
            "If you trust it, run `git config --global --add safe.directory <this folder>` in a terminal, then press F5.",
        )))
    } else {
        Err(Box::new(failed(
            format!(
                "Git couldn't list the branches: {}",
                first_line(&out.stderr, 140)
            ),
            "Run `git branch -a` in this folder to see what's wrong, then press F5.",
        )))
    }
}

fn git(runner: &dyn Runner, repo: &Path, args: &[&str]) -> Result<String, Box<BranchesReading>> {
    classify(run_git(runner, repo, args)?)
}

/// When the repository last fetched: FETCH_HEAD's time, in the shared git
/// folder (worktrees share it). No FETCH_HEAD means never fetched.
fn fetched(runner: &dyn Runner, repo: &Path) -> Fetched {
    let Some(out) = runner
        .run(Tool::Git, Some(repo), &["rev-parse", "--git-common-dir"])
        .ok()
        .filter(|o| o.success())
    else {
        return Fetched::Unknown;
    };
    let dir = out.stdout.trim();
    let dir = if Path::new(dir).is_absolute() {
        Path::new(dir).to_path_buf()
    } else {
        repo.join(dir)
    };
    match std::fs::metadata(dir.join("FETCH_HEAD")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Fetched::Never,
        Err(_) => Fetched::Unknown,
        Ok(meta) => meta
            .modified()
            .ok()
            .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
            .map_or(Fetched::Unknown, |d| Fetched::At { at: d.as_secs() }),
    }
}

fn merged_prs(runner: &dyn Runner, repo: &Path) -> (Vec<MergedPr>, MergedPrs) {
    let fail = |title: String, action: String, offline: bool| {
        (
            Vec::new(),
            MergedPrs::Failed {
                title,
                action,
                offline,
            },
        )
    };
    let gh_repo = match github_repo(runner, repo) {
        Ok(Some(r)) => r,
        Ok(None) => return (Vec::new(), MergedPrs::NotGithub),
        Err(GithubReading::Failed {
            title,
            action,
            offline,
        }) => return fail(title, action, offline),
        Err(_) => {
            return fail(
                "Couldn't read this repository's origin".into(),
                "Run `git remote -v` in this folder to see what's wrong, then press F5.".into(),
                false,
            );
        }
    };
    let slug = gh_repo.slug();
    // One more than looked at, to tell a list cut at the limit.
    let limit = (MERGED_PR_LIMIT + 1).to_string();
    let args = [
        "pr",
        "list",
        "--repo",
        slug.as_str(),
        "--state",
        "merged",
        "--limit",
        limit.as_str(),
        "--json",
        MERGED_PR_FIELDS,
    ];
    let retry = "Check your connection; press F5 to try again.".to_string();
    match runner.run(Tool::Gh, None, &args) {
        Ok(out) if out.success() => match parse_merged_prs(&out.stdout) {
            Ok((prs, sent)) => (
                prs,
                MergedPrs::Read {
                    complete: sent <= MERGED_PR_LIMIT,
                },
            ),
            Err(detail) => fail(
                detail,
                "Update the GitHub CLI (`winget upgrade GitHub.cli`), then press F5.".into(),
                false,
            ),
        },
        Ok(out) => match classify_gh_error(&out.stderr) {
            GhProblem::Offline => fail("Couldn't reach GitHub".into(), retry, true),
            GhProblem::RateLimited => fail(
                "GitHub's rate limit for your account was reached".into(),
                "Wait a few minutes, then press F5.".into(),
                true,
            ),
            GhProblem::NotSignedIn => fail(
                "The GitHub CLI isn't signed in".into(),
                "Run `gh auth login` in a terminal, then press F5.".into(),
                false,
            ),
            GhProblem::NotFound => fail(
                format!("GitHub doesn't show {slug} to your account"),
                "It may be private to another account, renamed or deleted. Check the repository's origin remote.".into(),
                false,
            ),
            GhProblem::Other(line) => fail(
                format!("The GitHub CLI reported a problem: {line}"),
                format!("Run `gh pr list --repo {slug} --state merged` in a terminal to see more, then press F5."),
                false,
            ),
        },
        Err(RunError::NotInstalled(_)) => fail(
            "The GitHub CLI isn't installed".into(),
            "Install it from cli.github.com and run `gh auth login`.".into(),
            false,
        ),
        Err(RunError::TimedOut { .. }) => fail("GitHub didn't answer in time".into(), retry, true),
        Err(e) => fail(
            format!("The GitHub CLI couldn't be started ({e})"),
            "Press F5. If it keeps happening, restart Overlook.".into(),
            false,
        ),
    }
}

/// The repository's branch names: this PC's (`refs/heads/*`) and its GitHub
/// copies (`refs/remotes/origin/*`, without `HEAD`), as short names.
pub struct BranchNames {
    pub local: Vec<String>,
    pub github: Vec<String>,
}

impl BranchNames {
    pub fn local(&self) -> Vec<&str> {
        self.local.iter().map(String::as_str).collect()
    }
    pub fn github(&self) -> Vec<&str> {
        self.github.iter().map(String::as_str).collect()
    }
}

/// Lists the repository's branch names. `repo` is already inside the chosen
/// folders (the caller checks). An error is what happened and what to do.
pub fn branch_names(runner: &dyn Runner, repo: &Path) -> Result<BranchNames, (String, String)> {
    let reason = |r: BranchesReading| match r {
        BranchesReading::Failed { title, action } => (title, action),
        // git() only returns failures; never panic in a release build.
        BranchesReading::Ok { .. } => (
            "Git couldn't list the branches".to_string(),
            "Press F5 to try again.".to_string(),
        ),
    };
    if !repo.is_dir() {
        return Err((
            "This folder isn't there any more".into(),
            "It may have been moved or deleted. Press F5 to update the list.".into(),
        ));
    }
    let names = git(
        runner,
        repo,
        &[
            "for-each-ref",
            "--format=%(refname)",
            "refs/heads",
            "refs/remotes/origin",
        ],
    )
    .map_err(|r| reason(*r))?;
    let local = names
        .lines()
        .filter_map(|l| l.trim().strip_prefix("refs/heads/"))
        .map(str::to_string)
        .collect();
    let github = names
        .lines()
        .filter_map(|l| l.trim().strip_prefix("refs/remotes/origin/"))
        .filter(|n| *n != "HEAD")
        .map(str::to_string)
        .collect();
    Ok(BranchNames { local, github })
}

/// Reads one repository's branches, compared with `preferred` when it is
/// one of them (the working branch chosen for this repository), else with
/// develop or the default branch. `repo` is already inside the chosen
/// folders (the command checks). If a branch it compares with disappears
/// between two git calls (a fetch pruning it), it reads once more.
pub fn read_repo_branches(
    runner: &dyn Runner,
    repo: &Path,
    preferred: Option<&str>,
) -> BranchesReading {
    match read_once(runner, repo, preferred) {
        Attempt::BaseVanished => match read_once(runner, repo, preferred) {
            Attempt::Done(reading) => *reading,
            Attempt::BaseVanished => failed(
                "A branch Overlook compares with changed while it was reading",
                "Press F5 to read the branches again.",
            ),
        },
        Attempt::Done(reading) => *reading,
    }
}

enum Attempt {
    Done(Box<BranchesReading>),
    /// `for-each-ref` couldn't find the working or main branch.
    BaseVanished,
}

fn read_once(runner: &dyn Runner, repo: &Path, preferred: Option<&str>) -> Attempt {
    let done = |r: BranchesReading| Attempt::Done(Box::new(r));
    let names = match branch_names(runner, repo) {
        Ok(n) => n,
        Err((title, action)) => return done(failed(title, action)),
    };
    let (local, github) = (names.local(), names.github());
    // origin/HEAD names GitHub's default branch, when the clone recorded it.
    let origin_head = runner
        .run(
            Tool::Git,
            Some(repo),
            &["symbolic-ref", "--quiet", "refs/remotes/origin/HEAD"],
        )
        .ok()
        .filter(|o| o.success())
        .map(|o| {
            o.stdout
                .trim()
                .trim_start_matches("refs/remotes/origin/")
                .to_string()
        });
    let Some(bases) = choose_bases(&local, &github, origin_head.as_deref(), preferred) else {
        return done(failed(
            "This repository has no main, master or develop branch to compare with",
            "Branches are compared with develop or the default branch. Create one, or fetch it with the Fetch button.",
        ));
    };
    let format = format!("--format={}", branch_format(&bases));
    let args = [
        "for-each-ref",
        format.as_str(),
        "refs/heads",
        "refs/remotes/origin",
    ];
    let out = match run_git(runner, repo, &args) {
        Ok(o) if !o.success() && o.stderr.to_ascii_lowercase().contains("failed to find") => {
            return Attempt::BaseVanished;
        }
        Ok(o) => match classify(o) {
            Ok(out) => out,
            Err(reading) => return Attempt::Done(reading),
        },
        Err(reading) => return Attempt::Done(reading),
    };
    let (prs, merged_prs) = merged_prs(runner, repo);
    // Git reports worktree folders by their full (long) path; compare with
    // this folder's, not a short 8.3 form such as `RUNNER~1`.
    let here = crate::sources::status::real_path(repo)
        .unwrap_or_else(|| repo.to_path_buf())
        .to_string_lossy()
        .into_owned();
    let mut list = read_branches(&out, &bases, &prs, &here);
    list.preferred_missing = missing_choice(preferred, &local, &github);
    // Git keeps listing a worktree whose folder was deleted by hand.
    for b in &mut list.branches {
        if let Some(folder) = &b.worktree {
            b.worktree_missing = !Path::new(folder).is_dir();
        }
    }
    done(BranchesReading::Ok {
        list,
        fetched: fetched(runner, repo),
        merged_prs,
    })
}
