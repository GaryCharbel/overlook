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
/// `https://github.com/o/r(.git)`, `git@github.com:o/r(.git)` and
/// `ssh://git@github.com/o/r(.git)`. Anything else (other hosts, local
/// paths) is not GitHub.
pub fn parse_remote(url: &str) -> Option<GithubRepo> {
    let url = url.trim();
    let rest = if let Some(r) = url.strip_prefix("git@github.com:") {
        r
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
        host_and_path
            .strip_prefix("github.com/")
            .or_else(|| host_and_path.strip_prefix("www.github.com/"))?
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
    pub open: u32,
    pub drafts: u32,
    /// Pull requests with at least one failed check.
    pub failing: u32,
    /// Pull requests with no failed check but at least one still running.
    pub running: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PrJson {
    #[serde(default)]
    is_draft: bool,
    #[serde(default)]
    status_check_rollup: Vec<CheckJson>,
}

#[derive(Deserialize)]
struct CheckJson {
    // CheckRun
    status: Option<String>,
    conclusion: Option<String>,
    // StatusContext
    state: Option<String>,
}

#[derive(PartialEq, Eq)]
enum Verdict {
    Failed,
    Running,
    Fine,
}

fn verdict(c: &CheckJson) -> Verdict {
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
    } else {
        Verdict::Fine
    }
}

/// Reads `gh pr list --json number,isDraft,statusCheckRollup` output.
pub fn summarize_prs(stdout: &str) -> Result<PrSummary, String> {
    let prs: Vec<PrJson> = serde_json::from_str(stdout)
        .map_err(|e| format!("GitHub's answer wasn't in the expected form ({e})"))?;
    let mut s = PrSummary::default();
    for pr in &prs {
        s.open += 1;
        if pr.is_draft {
            s.drafts += 1;
        }
        let verdicts: Vec<Verdict> = pr.status_check_rollup.iter().map(verdict).collect();
        if verdicts.contains(&Verdict::Failed) {
            s.failing += 1;
        } else if verdicts.contains(&Verdict::Running) {
            s.running += 1;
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
        let line = stderr
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("");
        GhProblem::Other(line.chars().take(140).collect())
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
                drafts: 1,
                failing: 2,
                running: 1
            })
        );
        assert_eq!(summarize_prs("[]"), Ok(PrSummary::default()));
        assert!(summarize_prs("not json").is_err());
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
    }
}
