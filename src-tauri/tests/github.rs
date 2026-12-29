//! The GitHub reader: real git on temporary repositories for the remote, a
//! fake gh (tests never call GitHub). The fake still applies the read-only
//! policy, so a test can't pass with a refused gh command.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;

use overlook_lib::core::github::PrSummary;
use overlook_lib::core::policy::{self, Tool};
use overlook_lib::core::pulls::{Blocker, PrState};
use overlook_lib::sources::github::{GithubReading, read_github, read_github_all};
use overlook_lib::sources::runner::{Output, RunError, Runner, SystemRunner};

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git must be installed to run these tests");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn repo_with_origin(origin: Option<&str>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    if let Some(url) = origin {
        git(dir.path(), &["remote", "add", "origin", url]);
    }
    dir
}

/// Real git; gh answers with `gh_reply`. Records the gh arguments.
struct FakeGh {
    real: SystemRunner,
    gh_reply: Result<Output, RunError>,
    gh_calls: Mutex<Vec<Vec<String>>>,
}

impl FakeGh {
    fn new(gh_reply: Result<Output, RunError>) -> Self {
        Self {
            real: SystemRunner::default(),
            gh_reply,
            gh_calls: Mutex::new(Vec::new()),
        }
    }
}

impl Runner for FakeGh {
    fn run(&self, tool: Tool, cwd: Option<&Path>, args: &[&str]) -> Result<Output, RunError> {
        match tool {
            Tool::Git => self.real.run(tool, cwd, args),
            Tool::Gh => {
                policy::check(tool, args)?;
                self.gh_calls
                    .lock()
                    .unwrap()
                    .push(args.iter().map(|s| s.to_string()).collect());
                self.gh_reply.clone()
            }
        }
    }
}

fn out(code: i32, stdout: &str, stderr: &str) -> Result<Output, RunError> {
    Ok(Output {
        code: Some(code),
        stdout: stdout.into(),
        stderr: stderr.into(),
    })
}

const TWO_PRS: &str = r#"[
  {"number":2,"title":"Try a thing","headRefName":"feature/try","baseRefName":"main",
   "author":{"login":"octocat","is_bot":false},"isDraft":true,"mergeable":"MERGEABLE",
   "mergeStateStatus":"DRAFT","reviewDecision":"","updatedAt":"2026-12-29T10:00:00Z",
   "statusCheckRollup":[{"__typename":"CheckRun","name":"ci","status":"COMPLETED","conclusion":"FAILURE"}]},
  {"number":1,"title":"Fix a bug","headRefName":"fix/bug","baseRefName":"main",
   "author":{"login":"octocat","is_bot":false},"isDraft":false,"mergeable":"MERGEABLE",
   "mergeStateStatus":"CLEAN","reviewDecision":"APPROVED","updatedAt":"2026-12-28T10:00:00Z",
   "statusCheckRollup":[{"__typename":"CheckRun","name":"ci","status":"COMPLETED","conclusion":"SUCCESS"}]}
]"#;

#[test]
fn reads_open_pull_requests_for_the_origin_repository() {
    let repo = repo_with_origin(Some("https://github.com/octo-org/sample.git"));
    let runner = FakeGh::new(out(0, TWO_PRS, ""));
    match read_github(&runner, repo.path()) {
        GithubReading::Ok {
            repo: gh,
            prs,
            pulls,
        } => {
            assert_eq!(gh.slug(), "octo-org/sample");
            // The pull requests come from the same reading as the counts.
            assert_eq!(pulls.len(), 2);
            assert_eq!(pulls[0].state, PrState::Draft);
            assert_eq!(
                pulls[0].blockers,
                vec![Blocker::Draft, Blocker::ChecksFailing]
            );
            assert_eq!(pulls[0].url, "https://github.com/octo-org/sample/pull/2");
            assert_eq!(pulls[1].state, PrState::Ready);
            assert_eq!(
                prs,
                PrSummary {
                    open: 2,
                    more: false,
                    drafts: 1,
                    failing: 1,
                    running: 0,
                    unknown: 0,
                }
            );
        }
        other => panic!("{other:?}"),
    }
    let calls = runner.gh_calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert!(
        calls[0]
            .windows(2)
            .any(|w| w == ["--repo", "octo-org/sample"]),
        "{calls:?}"
    );
    assert!(!calls[0].iter().any(|a| a.contains("token")), "{calls:?}");
    let fields = calls[0]
        .windows(2)
        .find(|w| w[0] == "--json")
        .map(|w| w[1].clone())
        .unwrap();
    for f in [
        "mergeable",
        "mergeStateStatus",
        "reviewDecision",
        "statusCheckRollup",
    ] {
        assert!(fields.split(',').any(|x| x == f), "{fields}");
    }
}

#[test]
fn a_token_in_the_remote_url_is_never_passed_on() {
    let repo = repo_with_origin(Some("https://ghp_FAKE123@github.com/octo-org/sample.git"));
    let runner = FakeGh::new(out(0, "[]", ""));
    assert!(matches!(
        read_github(&runner, repo.path()),
        GithubReading::Ok { .. }
    ));
    let calls = runner.gh_calls.lock().unwrap();
    assert!(
        !calls[0].iter().any(|a| a.contains("ghp_FAKE123")),
        "{calls:?}"
    );
}

#[test]
fn no_origin_or_another_host_is_not_github_and_gh_is_not_asked() {
    for origin in [
        None,
        Some("https://gitlab.com/o/r.git"),
        Some("C:/repos/local.git"),
    ] {
        let repo = repo_with_origin(origin);
        let runner = FakeGh::new(out(0, "[]", ""));
        assert_eq!(
            read_github(&runner, repo.path()),
            GithubReading::NotGithub,
            "{origin:?}"
        );
        assert!(runner.gh_calls.lock().unwrap().is_empty());
    }
}

/// Review finding on PR #21: a remote git couldn't read was called
/// "Not on GitHub". Now it's a failure that says what to do.
#[test]
fn an_origin_git_cannot_read_is_not_called_not_on_github() {
    struct GitTimesOut;
    impl Runner for GitTimesOut {
        fn run(&self, tool: Tool, _cwd: Option<&Path>, args: &[&str]) -> Result<Output, RunError> {
            policy::check(tool, args)?;
            match tool {
                Tool::Git => Err(RunError::TimedOut {
                    tool,
                    after: std::time::Duration::from_secs(20),
                }),
                Tool::Gh => panic!("gh must not be asked"),
            }
        }
    }
    let repo = repo_with_origin(Some("https://github.com/octo-org/sample.git"));
    match read_github(&GitTimesOut, repo.path()) {
        GithubReading::Failed { title, action, .. } => {
            assert!(
                title.contains("Couldn't read this repository's origin"),
                "{title}"
            );
            assert!(action.contains("git remote -v"), "{action}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn offline_is_marked_offline_never_zero() {
    let repo = repo_with_origin(Some("git@github.com:octo-org/sample.git"));
    let runner = FakeGh::new(out(1, "", "error connecting to api.github.com\n"));
    match read_github(&runner, repo.path()) {
        GithubReading::Failed { offline, title, .. } => {
            assert!(offline);
            assert!(title.contains("Couldn't reach GitHub"), "{title}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn not_found_not_signed_in_and_not_installed_say_what_to_do() {
    let repo = repo_with_origin(Some("https://github.com/octo-org/sample"));
    let cases: [(Result<Output, RunError>, &str); 3] = [
        (
            out(
                1,
                "",
                "GraphQL: Could not resolve to a Repository with the name 'octo-org/sample'.",
            ),
            "doesn't show octo-org/sample",
        ),
        (
            out(
                4,
                "",
                "To get started with GitHub CLI, please run:  gh auth login",
            ),
            "isn't signed in",
        ),
        (Err(RunError::NotInstalled(Tool::Gh)), "isn't installed"),
    ];
    for (reply, expect) in cases {
        let runner = FakeGh::new(reply);
        match read_github(&runner, repo.path()) {
            GithubReading::Failed {
                title,
                action,
                offline,
            } => {
                assert!(title.contains(expect), "{title}");
                assert!(!action.is_empty());
                assert!(!offline);
            }
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn many_repositories_keep_their_order() {
    let dirs: Vec<tempfile::TempDir> = (0..7)
        .map(|i| {
            repo_with_origin(if i % 2 == 0 {
                Some("https://github.com/octo-org/sample.git")
            } else {
                None
            })
        })
        .collect();
    let paths: Vec<_> = dirs.iter().map(|d| d.path().to_path_buf()).collect();
    let runner = FakeGh::new(out(0, "[]", ""));
    let readings = read_github_all(&runner, &paths);
    for (i, r) in readings.iter().enumerate() {
        assert_eq!(
            matches!(r, GithubReading::NotGithub),
            i % 2 == 1,
            "{i}: {r:?}"
        );
    }
    let _ = fs::metadata(&paths[0]);
}
