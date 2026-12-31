//! The settings a Fetch runs with (decision 15), worked out from the user's
//! own Git configuration. Pure: no IO.
//!
//! A repository's own config must not be able to make Fetch start a program
//! or prompt. The upload-pack program is pinned in `policy::FETCH_ARGS`
//! (`--upload-pack=`: a `-c remote.origin.uploadpack=` loses to the
//! repository's value, Git keeps the first one). This module adds the rest
//! as `-c` settings in front of `fetch`:
//!
//! - `core.sshCommand`: the user's own (system or global) command, else
//!   `ssh`, always with `-o BatchMode=yes` so SSH fails at once instead of
//!   asking for a passphrase or to accept a host key. A repository's
//!   `core.sshCommand` is never used.
//! - `credential.helper=` empties the helper list (repository helpers
//!   included), then the user's own system and global helpers are added back
//!   in their order, so Git Credential Manager (and `gh auth setup-git`)
//!   still sign in.

/// Reads the user's credential helpers and SSH command with the scope each
/// comes from. One exact form, allowed by the policy.
pub const USER_CONFIG_READ: &[&str] = &[
    "config",
    "--show-scope",
    "--null",
    "--get-regexp",
    r"^(credential\..*helper|core\.sshcommand)$",
];

/// What every SSH command for a fetch ends with.
pub const BATCH_MODE: &str = " -o BatchMode=yes";

/// The user's own settings that Fetch keeps.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UserFetchConfig {
    /// The last system or global `core.sshCommand`.
    pub ssh_command: Option<String>,
    /// System and global `credential.helper` and `credential.<url>.helper`
    /// entries, as `(key, value)` in config order. An empty value resets
    /// the list, as it does in Git.
    pub helpers: Vec<(String, String)>,
}

/// A config key for a credential helper: `credential.helper` or
/// `credential.<url>.helper` (any case for the fixed parts).
pub fn is_helper_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    if lower == "credential.helper" {
        return true;
    }
    lower
        .strip_prefix("credential.")
        .and_then(|rest| rest.strip_suffix(".helper"))
        .is_some_and(|url| !url.is_empty())
}

/// Scopes that belong to the repository, not the user.
fn repository_scope(scope: &str) -> bool {
    matches!(scope, "local" | "worktree")
}

/// Parses the output of [`USER_CONFIG_READ`]: `scope NUL key LF value NUL`
/// per entry (`scope NUL key NUL` for a key with no value). Entries from the
/// repository (`local`, `worktree`) are dropped, and so is anything with a
/// line break (it could not be passed back safely).
pub fn parse_user_config(stdout: &str) -> UserFetchConfig {
    let mut config = UserFetchConfig::default();
    let mut fields = stdout.split('\0');
    while let (Some(scope), Some(entry)) = (fields.next(), fields.next()) {
        if scope.is_empty() || repository_scope(scope) {
            continue;
        }
        let (key, value) = entry.split_once('\n').unwrap_or((entry, ""));
        if value.contains(['\n', '\r']) {
            continue;
        }
        if key.eq_ignore_ascii_case("core.sshcommand") {
            config.ssh_command = (!value.trim().is_empty()).then(|| value.to_string());
        } else if is_helper_key(key) {
            config.helpers.push((key.to_string(), value.to_string()));
        }
    }
    config
}

/// The `-c` settings in front of `fetch`.
pub fn fetch_settings(config: &UserFetchConfig) -> Vec<String> {
    let ssh = config.ssh_command.as_deref().unwrap_or("ssh");
    let mut args = vec![
        "-c".to_string(),
        format!("core.sshCommand={ssh}{BATCH_MODE}"),
        "-c".to_string(),
        "credential.helper=".to_string(),
    ];
    for (key, value) in &config.helpers {
        args.push("-c".to_string());
        args.push(format!("{key}={value}"));
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_the_users_own_settings() {
        let out = concat!(
            "system\0credential.helper\nmanager\0",
            "global\0credential.https://github.com.helper\n\0",
            "global\0credential.https://github.com.helper\n!gh auth git-credential\0",
            "global\0core.sshcommand\nC:/Windows/System32/OpenSSH/ssh.exe\0",
            "local\0credential.helper\n!evil\0",
            "local\0core.sshcommand\nevil\0",
            "worktree\0credential.https://x.helper\n!evil\0",
        );
        let config = parse_user_config(out);
        assert_eq!(
            config.ssh_command.as_deref(),
            Some("C:/Windows/System32/OpenSSH/ssh.exe")
        );
        assert_eq!(
            config.helpers,
            vec![
                ("credential.helper".into(), "manager".into()),
                ("credential.https://github.com.helper".into(), "".into()),
                (
                    "credential.https://github.com.helper".into(),
                    "!gh auth git-credential".into()
                ),
            ]
        );
    }

    #[test]
    fn odd_entries_are_dropped() {
        let config = parse_user_config(concat!(
            "global\0credential.helper\0",
            "global\0credential.helperx\nnope\0",
            "global\0credential..helper\nnope\0",
            "global\0credential.helper\ntwo\nlines\0",
            "global\0core.sshcommand\n  \0",
            "\0",
        ));
        assert_eq!(
            config.helpers,
            vec![("credential.helper".into(), "".into())]
        );
        assert_eq!(config.ssh_command, None);
        assert_eq!(parse_user_config(""), UserFetchConfig::default());
    }

    #[test]
    fn settings_reset_helpers_and_never_prompt() {
        let none = fetch_settings(&UserFetchConfig::default());
        assert_eq!(
            none,
            vec![
                "-c",
                "core.sshCommand=ssh -o BatchMode=yes",
                "-c",
                "credential.helper="
            ]
        );
        let mine = fetch_settings(&UserFetchConfig {
            ssh_command: Some("plink-ish".into()),
            helpers: vec![("credential.helper".into(), "manager".into())],
        });
        assert_eq!(
            mine,
            vec![
                "-c",
                "core.sshCommand=plink-ish -o BatchMode=yes",
                "-c",
                "credential.helper=",
                "-c",
                "credential.helper=manager"
            ]
        );
    }

    #[test]
    fn helper_keys() {
        assert!(is_helper_key("credential.helper"));
        assert!(is_helper_key("Credential.HELPER"));
        assert!(is_helper_key("credential.https://github.com.helper"));
        assert!(!is_helper_key("credential.helperx"));
        assert!(!is_helper_key("credential..helper"));
        assert!(!is_helper_key("credential.username"));
        assert!(!is_helper_key("core.sshcommand"));
    }
}
