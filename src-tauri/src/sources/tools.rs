//! The tools check: is git there, is gh there, is gh signed in to GitHub.
//! Turns runner results into states the UI shows, each with an actionable
//! message. Unknown stays unknown (master-prompt §3).

use serde::Serialize;

use crate::core::policy::Tool;
use crate::core::tools::{
    Auth, active_login, parse_auth_status, parse_gh_version, parse_git_version,
};
use crate::sources::runner::{Output, RunError, Runner};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Check {
    /// Working. `label` is shown as is, e.g. "Git 2.51.1".
    Ok { label: String },
    /// Could not be confirmed either way.
    Unknown { title: String, action: String },
    /// Not working, but local data still works.
    Warning { title: String, action: String },
    /// Not working, and Overlook can't read repositories without it.
    Failed { title: String, action: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolsReport {
    pub git: Check,
    pub gh: Check,
    pub sign_in: Check,
    /// The signed-in GitHub account's login, if gh knows it (also offline).
    /// Picks out your own pull requests.
    pub login: Option<String>,
    /// Unix seconds when the check ran.
    pub checked_at: u64,
}

fn msg(title: impl Into<String>, action: impl Into<String>) -> (String, String) {
    (title.into(), action.into())
}

pub fn check_tools(runner: &dyn Runner, now_unix: u64) -> ToolsReport {
    let git = check_git(runner.run(Tool::Git, None, &["--version"]));
    let gh_result = runner.run(Tool::Gh, None, &["--version"]);
    let gh_installed = matches!(&gh_result, Ok(o) if o.success());
    let gh = check_gh(gh_result);
    let mut login = None;
    let sign_in = if gh_installed {
        let result = runner.run(Tool::Gh, None, &["auth", "status", "--json", "hosts"]);
        if let Ok(out) = &result {
            login = active_login(&out.stdout);
        }
        check_sign_in(result)
    } else {
        let (title, action) = msg(
            "Can't check the GitHub sign-in without the GitHub CLI",
            "Install the GitHub CLI first. Local data works without it.",
        );
        Check::Unknown { title, action }
    };
    ToolsReport {
        git,
        gh,
        sign_in,
        login,
        checked_at: now_unix,
    }
}

fn check_git(result: Result<Output, RunError>) -> Check {
    let (title, action) = match result {
        Ok(out) if out.success() => match parse_git_version(&out.stdout) {
            Some(v) => {
                return Check::Ok {
                    label: format!("Git {}", short_version(&v)),
                };
            }
            None => msg(
                "Git answered with something Overlook doesn't recognise",
                "Make sure the `git` on PATH is Git for Windows, then press Check again.",
            ),
        },
        Ok(out) => msg(
            format!("Git failed to start (exit code {})", code(&out)),
            "Reinstall Git for Windows from git-scm.com, then press Check again.",
        ),
        Err(RunError::NotInstalled(_)) => msg(
            "Git isn't installed or isn't on PATH",
            "Install Git for Windows from git-scm.com, then press Check again.",
        ),
        Err(e) => msg(
            format!("Git couldn't be checked: {e}"),
            "Press Check again in a moment. If it keeps failing, restart Overlook.",
        ),
    };
    Check::Failed { title, action }
}

fn check_gh(result: Result<Output, RunError>) -> Check {
    let (title, action) = match result {
        Ok(out) if out.success() => match parse_gh_version(&out.stdout) {
            Some(v) => {
                return Check::Ok {
                    label: format!("GitHub CLI {v}"),
                };
            }
            None => msg(
                "The GitHub CLI answered with something Overlook doesn't recognise",
                "Update it (`winget upgrade GitHub.cli`), then press Check again.",
            ),
        },
        Ok(out) => msg(
            format!("The GitHub CLI failed to start (exit code {})", code(&out)),
            "Reinstall it from cli.github.com, then press Check again.",
        ),
        Err(RunError::NotInstalled(_)) => msg(
            "The GitHub CLI isn't installed",
            "Install it from cli.github.com and run `gh auth login`. Local data works without it.",
        ),
        Err(e) => msg(
            format!("The GitHub CLI couldn't be checked: {e}"),
            "Press Check again in a moment.",
        ),
    };
    Check::Warning { title, action }
}

fn check_sign_in(result: Result<Output, RunError>) -> Check {
    let out = match result {
        Ok(out) => out,
        Err(RunError::TimedOut { .. }) => {
            let (title, action) = msg(
                "The GitHub CLI took too long to confirm your sign-in",
                "Check your connection, then press Check again. Local data still works offline.",
            );
            return Check::Unknown { title, action };
        }
        Err(e) => {
            let (title, action) = msg(
                format!("Couldn't check the GitHub sign-in: {e}"),
                "Press Check again in a moment.",
            );
            return Check::Unknown { title, action };
        }
    };
    // `--json` makes gh exit 0 even when the sign-in has problems, so a
    // non-zero exit or non-JSON output means an old or broken gh.
    let parsed = if out.success() {
        parse_auth_status(&out.stdout)
    } else {
        Err(format!("exit code {}", code(&out)))
    };
    match parsed {
        Ok(Auth::SignedIn { login }) => Check::Ok {
            label: format!("Signed in as {login}"),
        },
        Ok(Auth::NotSignedIn) => Check::Warning {
            title: "The GitHub CLI isn't signed in to github.com".into(),
            action: "Run `gh auth login` in a terminal, then press Check again. Local data works without it.".into(),
        },
        Ok(Auth::Unconfirmed { .. }) => Check::Unknown {
            title: "Couldn't reach GitHub to confirm your sign-in".into(),
            action: "Check your connection, then press Check again. Local data still works offline.".into(),
        },
        Ok(Auth::Broken {
            detail,
            from_env: true,
        }) => Check::Warning {
            title: format!("{detail} (it comes from the GH_TOKEN or GITHUB_TOKEN environment variable)"),
            action: "Update or remove that environment variable, restart Overlook, then press Check again.".into(),
        },
        Ok(Auth::Broken { detail, .. }) => Check::Warning {
            title: format!("{detail}: your GitHub sign-in needs renewing"),
            action: "Run `gh auth login` in a terminal, then press Check again.".into(),
        },
        Err(_) => Check::Unknown {
            title: "Couldn't read the GitHub CLI's sign-in status".into(),
            action: "Update the GitHub CLI (`winget upgrade GitHub.cli`), then press Check again.".into(),
        },
    }
}

fn code(out: &Output) -> String {
    out.code.map_or_else(|| "none".into(), |c| c.to_string())
}

/// `2.51.1.windows.1` -> `2.51.1`
fn short_version(v: &str) -> String {
    v.split('.').take(3).collect::<Vec<_>>().join(".")
}
