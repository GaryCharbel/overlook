//! Parses what `git --version`, `gh --version` and
//! `gh auth status --json hosts` print. Pure: no processes here.

use serde::Deserialize;

/// `git version 2.51.1.windows.1` -> `2.51.1.windows.1`
pub fn parse_git_version(stdout: &str) -> Option<String> {
    let line = stdout.lines().next()?.trim();
    let v = line.strip_prefix("git version ")?.trim();
    (!v.is_empty()).then(|| v.to_string())
}

/// `gh version 2.92.0 (2026-04-28)` -> `2.92.0`
pub fn parse_gh_version(stdout: &str) -> Option<String> {
    let line = stdout.lines().next()?.trim();
    let v = line
        .strip_prefix("gh version ")?
        .split_whitespace()
        .next()?;
    (!v.is_empty()).then(|| v.to_string())
}

/// The GitHub sign-in state as gh reports it, for github.com only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Auth {
    SignedIn {
        login: String,
    },
    /// gh has no github.com account.
    NotSignedIn,
    /// gh could not reach GitHub to confirm the sign-in (offline, timeout).
    Unconfirmed {
        detail: String,
    },
    /// gh reached GitHub and the sign-in is broken (expired, revoked).
    Broken {
        detail: String,
    },
}

#[derive(Deserialize)]
struct StatusJson {
    #[serde(default)]
    hosts: std::collections::HashMap<String, Vec<Account>>,
}

#[derive(Deserialize)]
struct Account {
    #[serde(default)]
    state: String,
    #[serde(default)]
    active: bool,
    #[serde(default)]
    login: String,
    #[serde(default)]
    error: String,
}

/// Reads `gh auth status --json hosts`. Only the active github.com account
/// counts. Fields the app doesn't need (scopes, token source) are ignored;
/// gh never prints the token in this form.
pub fn parse_auth_status(stdout: &str) -> Result<Auth, String> {
    let parsed: StatusJson =
        serde_json::from_str(stdout).map_err(|e| format!("unexpected gh output: {e}"))?;
    let accounts = parsed
        .hosts
        .get("github.com")
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let Some(acc) = accounts.iter().find(|a| a.active).or(accounts.first()) else {
        return Ok(Auth::NotSignedIn);
    };
    let detail = || {
        if acc.error.is_empty() {
            acc.state.clone()
        } else {
            acc.error.clone()
        }
    };
    Ok(match acc.state.as_str() {
        "success" => Auth::SignedIn {
            login: acc.login.clone(),
        },
        "timeout" => Auth::Unconfirmed { detail: detail() },
        _ if looks_offline(&acc.error) => Auth::Unconfirmed { detail: detail() },
        _ => Auth::Broken { detail: detail() },
    })
}

fn looks_offline(error: &str) -> bool {
    let e = error.to_ascii_lowercase();
    [
        "timeout",
        "timed out",
        "no such host",
        "dial tcp",
        "connection refused",
        "network is unreachable",
        "could not resolve",
    ]
    .iter()
    .any(|needle| e.contains(needle))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_version() {
        assert_eq!(
            parse_git_version("git version 2.51.1.windows.1\n").as_deref(),
            Some("2.51.1.windows.1")
        );
        assert_eq!(
            parse_git_version("git version 2.43.0").as_deref(),
            Some("2.43.0")
        );
        assert_eq!(parse_git_version(""), None);
        assert_eq!(parse_git_version("something else"), None);
    }

    #[test]
    fn gh_version() {
        let out =
            "gh version 2.92.0 (2026-04-28)\nhttps://github.com/cli/cli/releases/tag/v2.92.0\n";
        assert_eq!(parse_gh_version(out).as_deref(), Some("2.92.0"));
        assert_eq!(parse_gh_version("gh version"), None);
        assert_eq!(parse_gh_version(""), None);
    }

    #[test]
    fn signed_in() {
        let out = r#"{"hosts":{"github.com":[{"state":"success","active":true,"host":"github.com","login":"octo-sample","tokenSource":"keyring","scopes":"repo","gitProtocol":"https"}]}}"#;
        assert_eq!(
            parse_auth_status(out),
            Ok(Auth::SignedIn {
                login: "octo-sample".into()
            })
        );
    }

    #[test]
    fn active_account_wins() {
        let out = r#"{"hosts":{"github.com":[
            {"state":"error","active":false,"login":"old","error":"bad credentials"},
            {"state":"success","active":true,"login":"current"}]}}"#;
        assert_eq!(
            parse_auth_status(out),
            Ok(Auth::SignedIn {
                login: "current".into()
            })
        );
    }

    #[test]
    fn not_signed_in() {
        assert_eq!(parse_auth_status(r#"{"hosts":{}}"#), Ok(Auth::NotSignedIn));
        assert_eq!(
            parse_auth_status(
                r#"{"hosts":{"ghe.example.com":[{"state":"success","active":true,"login":"x"}]}}"#
            ),
            Ok(Auth::NotSignedIn)
        );
    }

    #[test]
    fn offline_is_unconfirmed_not_broken() {
        let timeout = r#"{"hosts":{"github.com":[{"state":"timeout","active":true,"login":"x"}]}}"#;
        assert!(matches!(
            parse_auth_status(timeout),
            Ok(Auth::Unconfirmed { .. })
        ));
        let dns = r#"{"hosts":{"github.com":[{"state":"error","active":true,"login":"x","error":"dial tcp: lookup api.github.com: no such host"}]}}"#;
        assert!(matches!(
            parse_auth_status(dns),
            Ok(Auth::Unconfirmed { .. })
        ));
    }

    #[test]
    fn broken_sign_in() {
        let out = r#"{"hosts":{"github.com":[{"state":"error","active":true,"login":"x","error":"HTTP 401: Bad credentials"}]}}"#;
        assert_eq!(
            parse_auth_status(out),
            Ok(Auth::Broken {
                detail: "HTTP 401: Bad credentials".into()
            })
        );
    }

    #[test]
    fn garbage_is_an_error() {
        assert!(parse_auth_status("not json").is_err());
    }
}
