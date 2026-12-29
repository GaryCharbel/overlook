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
    /// `detail` is one short plain line, never raw gh output. `from_env` is
    /// true when gh took the sign-in from GH_TOKEN or GITHUB_TOKEN.
    Broken {
        detail: String,
        from_env: bool,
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
    #[serde(default, rename = "tokenSource")]
    token_source: String,
}

/// Reads `gh auth status --json hosts`. Only the active github.com account
/// counts. Fields the app doesn't need (scopes) are ignored; gh never prints
/// the token in this form.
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
        _ => Auth::Broken {
            detail: summarize_error(&acc.error),
            from_env: acc.token_source.contains("TOKEN"),
        },
    })
}

/// The login of the active github.com account in `gh auth status --json
/// hosts`, whatever its state (offline, the account is still known). Used
/// to pick out your own pull requests; never a token.
pub fn active_login(stdout: &str) -> Option<String> {
    let parsed: StatusJson = serde_json::from_str(stdout).ok()?;
    let accounts = parsed.hosts.get("github.com")?;
    let acc = accounts.iter().find(|a| a.active).or(accounts.first())?;
    let login = acc.login.trim();
    (!login.is_empty()).then(|| login.to_string())
}

/// One short line for the UI. gh's error can hold a whole HTTP body.
fn summarize_error(error: &str) -> String {
    if error.contains("401") || error.to_ascii_lowercase().contains("bad credentials") {
        return "GitHub rejected the saved sign-in".into();
    }
    let line = error.lines().next().unwrap_or("").trim();
    if line.is_empty() {
        return "GitHub reported a sign-in problem".into();
    }
    let mut short: String = line.chars().take(100).collect();
    if line.chars().count() > 100 {
        short.push('…');
    }
    short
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
    fn active_login_whatever_the_state() {
        let ok = r#"{"hosts":{"github.com":[
          {"state":"success","active":false,"login":"other-account"},
          {"state":"timeout","active":true,"login":"octo-sample"}]}}"#;
        assert_eq!(active_login(ok), Some("octo-sample".into()));
        assert_eq!(active_login(r#"{"hosts":{}}"#), None);
        assert_eq!(
            active_login(r#"{"hosts":{"github.com":[{"state":"success","login":" "}]}}"#),
            None
        );
        assert_eq!(active_login("not json"), None);
    }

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
        // Shape gh 2.92 prints for a rejected token: a whole HTTP body.
        let out = r#"{"hosts":{"github.com":[{"state":"error","active":true,"login":"x","tokenSource":"keyring","error":"non-200 OK status code: 401 Unauthorized body: \"{\r\n  \\\"message\\\": \\\"Bad credentials\\\"\r\n}\""}]}}"#;
        assert_eq!(
            parse_auth_status(out),
            Ok(Auth::Broken {
                detail: "GitHub rejected the saved sign-in".into(),
                from_env: false,
            })
        );
    }

    #[test]
    fn broken_sign_in_from_environment_variable() {
        let out = r#"{"hosts":{"github.com":[{"state":"error","active":true,"login":"x","tokenSource":"GH_TOKEN","error":"HTTP 401"}]}}"#;
        assert!(matches!(
            parse_auth_status(out),
            Ok(Auth::Broken { from_env: true, .. })
        ));
    }

    #[test]
    fn long_errors_become_one_short_line() {
        let long = "x".repeat(300);
        let out = format!(
            r#"{{"hosts":{{"github.com":[{{"state":"error","active":true,"login":"x","error":"{long}\nsecond"}}]}}}}"#
        );
        let Ok(Auth::Broken { detail, .. }) = parse_auth_status(&out) else {
            panic!("expected Broken");
        };
        assert!(detail.chars().count() <= 101, "{detail}");
        assert!(
            !detail.contains('\n') && !detail.contains("second"),
            "{detail}"
        );
    }

    #[test]
    fn garbage_is_an_error() {
        assert!(parse_auth_status("not json").is_err());
    }
}
