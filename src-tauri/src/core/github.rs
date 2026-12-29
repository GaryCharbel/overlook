//! GitHub-side rules. Pure: reads a remote URL and what
//! `gh pr list --json number,isDraft,statusCheckRollup` prints.

use serde::{Deserialize, Serialize};

/// `owner/name` of a repository on github.com.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GithubRepo {
    pub owner: String,
    pub name: String,
}

impl GithubRepo {
    /// The `owner/name` form `gh --repo` takes.
    pub fn slug(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }
}

fn valid_part(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// The github.com repository a remote URL points to, if any. Accepts
/// `https://github.com/o/r(.git)`, `git@github.com:o/r(.git)`,
/// `ssh://git@github.com/o/r(.git)` and GitHub's port-443 SSH address
/// (`ssh.github.com:443`), with the host in any letter case. Anything else
/// (other hosts, SSH host aliases, local paths) isn't recognised.
pub fn parse_remote(url: &str) -> Option<GithubRepo> {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    let rest = if lower.starts_with("git@github.com:") {
        &url["git@github.com:".len()..]
    } else {
        let after_scheme = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"))
            .or_else(|| url.strip_prefix("ssh://"))
            .or_else(|| url.strip_prefix("git://"))?;
        // Drop any user part (`git@`, or credentials already removed).
        let host_and_path = after_scheme
            .rsplit_once('@')
            .map_or(after_scheme, |(_, h)| h);
        let (host, path) = host_and_path.split_once('/')?;
        // Host in any case, with an optional port (GitHub's SSH also listens
        // on ssh.github.com:443).
        let host = host.to_ascii_lowercase();
        let host = host.split(':').next().unwrap_or("");
        if !matches!(host, "github.com" | "www.github.com" | "ssh.github.com") {
            return None;
        }
        path
    };
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let mut parts = rest.split('/');
    let (owner, name) = (parts.next()?, parts.next()?);
    if parts.next().is_some() || !valid_part(owner) || !valid_part(name) {
        return None;
    }
    Some(GithubRepo {
        owner: owner.to_string(),
        name: name.to_string(),
    })
}

/// Open pull requests of one repository, summarised.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrSummary {
    /// Open pull requests counted (at most `PR_LIMIT`).
    pub open: u32,
    /// More open pull requests exist than were counted.
    pub more: bool,
    pub drafts: u32,
    /// Pull requests with at least one failed check.
    pub failing: u32,
    /// Pull requests with no failed check but at least one still running.
    pub running: u32,
    /// Pull requests with a check in a state Overlook doesn't recognise (and
    /// none failed or running): shown as unknown, never as fine.
    pub unknown: u32,
}

/// How many open pull requests are counted per repository.
pub const PR_LIMIT: usize = 100;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PrJson {
    #[serde(default)]
    is_draft: bool,
    #[serde(default)]
    status_check_rollup: Vec<CheckJson>,
}

/// One entry of `statusCheckRollup`: a CheckRun (`name`, `status`,
/// `conclusion`) or a StatusContext (`context`, `state`).
#[derive(Deserialize)]
pub(crate) struct CheckJson {
    // CheckRun
    pub(crate) name: Option<String>,
    pub(crate) status: Option<String>,
    pub(crate) conclusion: Option<String>,
    // StatusContext
    pub(crate) context: Option<String>,
    pub(crate) state: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Failed,
    Running,
    Unknown,
    Fine,
}

pub(crate) fn verdict(c: &CheckJson) -> Verdict {
    const FAILED: &[&str] = &[
        "FAILURE",
        "TIMED_OUT",
        "CANCELLED",
        "ACTION_REQUIRED",
        "STARTUP_FAILURE",
        "ERROR",
    ];
    let up = |s: &Option<String>| s.as_deref().unwrap_or("").to_ascii_uppercase();
    let (status, conclusion, state) = (up(&c.status), up(&c.conclusion), up(&c.state));
    if FAILED.contains(&conclusion.as_str()) || FAILED.contains(&state.as_str()) {
        Verdict::Failed
    } else if (!status.is_empty() && status != "COMPLETED")
        || matches!(state.as_str(), "PENDING" | "EXPECTED")
    {
        Verdict::Running
    } else if (status == "COMPLETED"
        && matches!(conclusion.as_str(), "SUCCESS" | "NEUTRAL" | "SKIPPED"))
        || state == "SUCCESS"
    {
        Verdict::Fine
    } else {
        // Completed without a known conclusion, STALE, a value GitHub adds
        // later, or an entry with neither status nor state.
        Verdict::Unknown
    }
}

/// Reads `gh pr list --json number,isDraft,statusCheckRollup` output.
pub fn summarize_prs(stdout: &str) -> Result<PrSummary, String> {
    let prs: Vec<PrJson> = serde_json::from_str(stdout)
        .map_err(|e| format!("GitHub's answer wasn't in the expected form ({e})"))?;
    let mut s = PrSummary {
        more: prs.len() > PR_LIMIT,
        ..PrSummary::default()
    };
    for pr in prs.iter().take(PR_LIMIT) {
        s.open += 1;
        if pr.is_draft {
            s.drafts += 1;
        }
        let verdicts: Vec<Verdict> = pr.status_check_rollup.iter().map(verdict).collect();
        if verdicts.contains(&Verdict::Failed) {
            s.failing += 1;
        } else if verdicts.contains(&Verdict::Running) {
            s.running += 1;
        } else if verdicts.contains(&Verdict::Unknown) {
            s.unknown += 1;
        }
    }
    Ok(s)
}

/// What a failed `gh` call means, from its error output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GhProblem {
    /// The repository doesn't exist or this account can't see it.
    NotFound,
    /// No sign-in, or it was rejected.
    NotSignedIn,
    /// GitHub couldn't be reached.
    Offline,
    /// Rate limit reached.
    RateLimited,
    /// Something else: the first line of the error.
    Other(String),
}

pub fn classify_gh_error(stderr: &str) -> GhProblem {
    let e = stderr.to_ascii_lowercase();
    if e.contains("could not resolve to a repository") || e.contains("http 404") {
        GhProblem::NotFound
    } else if e.contains("gh auth login")
        || e.contains("http 401")
        || e.contains("bad credentials")
        || e.contains("authentication")
    {
        GhProblem::NotSignedIn
    } else if e.contains("rate limit") {
        GhProblem::RateLimited
    } else if [
        "error connecting to",
        "dial tcp",
        "no such host",
        "timeout",
        "timed out",
        "connection refused",
        "network is unreachable",
        "could not resolve host",
    ]
    .iter()
    .any(|n| e.contains(n))
    {
        GhProblem::Offline
    } else {
        GhProblem::Other(crate::core::text::first_line(stderr, 140))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gh(owner: &str, name: &str) -> Option<GithubRepo> {
        Some(GithubRepo {
            owner: owner.into(),
            name: name.into(),
        })
    }

    #[test]
    fn github_remotes_in_every_form() {
        for url in [
            "https://github.com/octo-org/sample.repo.git",
            "https://github.com/octo-org/sample.repo",
            "https://github.com/octo-org/sample.repo/",
            "git@github.com:octo-org/sample.repo.git",
            "ssh://git@github.com/octo-org/sample.repo.git",
            "https://www.github.com/octo-org/sample.repo",
            "  https://github.com/octo-org/sample.repo.git\n",
            "https://GitHub.com/octo-org/sample.repo",
            "GIT@GITHUB.COM:octo-org/sample.repo.git",
            "ssh://git@ssh.github.com:443/octo-org/sample.repo.git",
            "https://github.com:443/octo-org/sample.repo",
        ] {
            assert_eq!(parse_remote(url), gh("octo-org", "sample.repo"), "{url}");
        }
    }

    #[test]
    fn other_remotes_are_not_github() {
        for url in [
            "https://gitlab.com/o/r.git",
            "https://github.example.com/o/r.git",
            "https://notgithub.com/o/r",
            "C:/repos/local.git",
            "../other",
            "https://github.com/onlyowner",
            "https://github.com/o/r/extra",
            "https://github.com/../r",
            "git@github.com-work:octo-org/r.git",
            "",
        ] {
            assert_eq!(parse_remote(url), None, "{url}");
        }
    }

    #[test]
    fn summarizes_pull_requests_and_checks() {
        // Shape gh 2.92 prints.
        let out = r#"[
          {"number":5,"isDraft":false,"statusCheckRollup":[
            {"__typename":"CheckRun","name":"ci","status":"COMPLETED","conclusion":"SUCCESS"},
            {"__typename":"CheckRun","name":"installer","status":"COMPLETED","conclusion":"SKIPPED"}]},
          {"number":4,"isDraft":true,"statusCheckRollup":[
            {"__typename":"CheckRun","name":"ci","status":"COMPLETED","conclusion":"FAILURE"},
            {"__typename":"CheckRun","name":"lint","status":"IN_PROGRESS","conclusion":""}]},
          {"number":3,"isDraft":false,"statusCheckRollup":[
            {"__typename":"CheckRun","name":"ci","status":"QUEUED","conclusion":null}]},
          {"number":2,"isDraft":false,"statusCheckRollup":[
            {"__typename":"StatusContext","context":"deploy","state":"ERROR"}]},
          {"number":1,"isDraft":false,"statusCheckRollup":[]}
        ]"#;
        assert_eq!(
            summarize_prs(out),
            Ok(PrSummary {
                open: 5,
                more: false,
                drafts: 1,
                failing: 2,
                running: 1,
                unknown: 0,
            })
        );
        assert_eq!(summarize_prs("[]"), Ok(PrSummary::default()));
        assert!(summarize_prs("not json").is_err());
    }

    #[test]
    fn check_states_that_arent_clearly_fine_are_not_called_fine() {
        let one = |check: &str| {
            summarize_prs(&format!(
                r#"[{{"isDraft":false,"statusCheckRollup":[{check}]}}]"#
            ))
            .unwrap()
        };
        let fine = |c: &str| {
            one(c)
                == PrSummary {
                    open: 1,
                    ..PrSummary::default()
                }
        };
        assert!(fine(r#"{"status":"COMPLETED","conclusion":"NEUTRAL"}"#));
        assert!(fine(r#"{"status":"COMPLETED","conclusion":"SKIPPED"}"#));
        assert!(fine(r#"{"state":"SUCCESS"}"#));
        for c in [
            r#"{"status":"COMPLETED","conclusion":""}"#,
            r#"{"status":"COMPLETED","conclusion":null}"#,
            r#"{"status":"COMPLETED","conclusion":"STALE"}"#,
            r#"{"status":"COMPLETED","conclusion":"SOMETHING_NEW"}"#,
            r#"{}"#,
        ] {
            assert_eq!(one(c).unknown, 1, "{c}");
        }
        for c in [
            r#"{"state":"PENDING"}"#,
            r#"{"state":"EXPECTED"}"#,
            r#"{"status":"WAITING"}"#,
        ] {
            assert_eq!(one(c).running, 1, "{c}");
        }
    }

    #[test]
    fn more_than_the_limit_is_flagged() {
        let many: Vec<String> = (0..PR_LIMIT + 1)
            .map(|_| r#"{"isDraft":false,"statusCheckRollup":[]}"#.to_string())
            .collect();
        let s = summarize_prs(&format!("[{}]", many.join(","))).unwrap();
        assert_eq!((s.open as usize, s.more), (PR_LIMIT, true));
    }

    #[test]
    fn classifies_gh_errors() {
        assert_eq!(
            classify_gh_error(
                "GraphQL: Could not resolve to a Repository with the name 'o/r'. (repository)"
            ),
            GhProblem::NotFound
        );
        assert_eq!(
            classify_gh_error("To get started with GitHub CLI, please run:  gh auth login"),
            GhProblem::NotSignedIn
        );
        assert_eq!(
            classify_gh_error("error connecting to api.github.com\ncheck your internet connection"),
            GhProblem::Offline
        );
        assert_eq!(
            classify_gh_error("GraphQL: API rate limit exceeded for user"),
            GhProblem::RateLimited
        );
        assert_eq!(
            classify_gh_error("\nsomething odd happened\nmore"),
            GhProblem::Other("something odd happened".into())
        );
        // The shown line drops git's "fatal: " and is cut with an ellipsis.
        let long = format!("fatal: {}", "x".repeat(200));
        match classify_gh_error(&long) {
            GhProblem::Other(line) => {
                assert!(!line.starts_with("fatal"), "{line}");
                assert_eq!(line.chars().count(), 141, "{line}");
                assert!(line.ends_with('…'));
            }
            other => panic!("{other:?}"),
        }
    }
}
