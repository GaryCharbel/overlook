//! The read-only command policy (master-prompt §1).
//!
//! Every process Overlook starts is checked here first. Only commands that
//! read are allowed. Anything not listed is refused, so a new subcommand or
//! flag has to be added on purpose (with the owner's approval).
//!
//! `args` are the arguments after the program name, as the runner will pass
//! them, without the runner's own fixed prefix (`-c color.ui=never` etc.).

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Git,
    Gh,
}

impl Tool {
    pub fn program(self) -> &'static str {
        match self {
            Tool::Git => "git",
            Tool::Gh => "gh",
        }
    }
}

impl fmt::Display for Tool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.program())
    }
}

/// Why a command was refused. A refusal is a programming error: the UI never
/// builds commands from user input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    Empty,
    NulByte,
    Subcommand(String),
    Flag {
        command: String,
        flag: String,
    },
    Shape {
        command: String,
        reason: &'static str,
    },
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::Empty => write!(f, "no command given"),
            Refusal::NulByte => write!(f, "an argument contains a NUL byte"),
            Refusal::Subcommand(s) => write!(f, "'{s}' is not a read-only command"),
            Refusal::Flag { command, flag } => {
                write!(f, "'{flag}' is not allowed with '{command}'")
            }
            Refusal::Shape { command, reason } => write!(f, "'{command}': {reason}"),
        }
    }
}

impl std::error::Error for Refusal {}

pub fn check(tool: Tool, args: &[&str]) -> Result<(), Refusal> {
    if args.is_empty() {
        return Err(Refusal::Empty);
    }
    if args.iter().any(|a| a.contains('\0')) {
        return Err(Refusal::NulByte);
    }
    match tool {
        Tool::Git => check_git(args),
        Tool::Gh => check_gh(args),
    }
}

fn flag(command: &str, flag: &str) -> Refusal {
    Refusal::Flag {
        command: command.to_string(),
        flag: flag.to_string(),
    }
}

fn shape(command: &str, reason: &'static str) -> Refusal {
    Refusal::Shape {
        command: command.to_string(),
        reason,
    }
}

/// True when `arg` is `name` or `name=value`.
fn is_opt(arg: &str, name: &str) -> bool {
    arg == name
        || arg
            .strip_prefix(name)
            .is_some_and(|rest| rest.starts_with('='))
}

fn positionals<'a>(rest: &[&'a str]) -> Vec<&'a str> {
    rest.iter()
        .copied()
        .filter(|a| !a.starts_with('-'))
        .collect()
}

// ---------------------------------------------------------------- git

/// Flags refused on every git subcommand: they write files, run external
/// programs, or point git at another repository or config.
const GIT_FORBIDDEN_ANYWHERE: &[&str] = &[
    "--output",
    "--ext-diff",
    "--textconv",
    "--exec",
    "--upload-pack",
    "--receive-pack",
    "--git-dir",
    "--work-tree",
    "--exec-path",
];

fn check_git(args: &[&str]) -> Result<(), Refusal> {
    let (sub, rest) = (args[0], &args[1..]);
    for a in rest {
        // After `rev-parse`, a bare `--git-dir` asks where the git directory
        // is; it only points git elsewhere when given a value.
        if sub == "rev-parse" && *a == "--git-dir" {
            continue;
        }
        if let Some(bad) = GIT_FORBIDDEN_ANYWHERE.iter().find(|f| is_opt(a, f)) {
            return Err(flag(sub, bad));
        }
    }
    match sub {
        "--version" => {
            if rest.is_empty() {
                Ok(())
            } else {
                Err(shape(sub, "takes no arguments"))
            }
        }
        "rev-parse" | "status" | "for-each-ref" | "log" | "rev-list" | "merge-base"
        | "show-ref" => Ok(()),
        "symbolic-ref" => {
            for a in rest.iter().filter(|a| a.starts_with('-')) {
                if !matches!(*a, "-q" | "--quiet" | "--short") {
                    return Err(flag(sub, a));
                }
            }
            // Two positionals (`symbolic-ref HEAD refs/heads/x`) would write.
            if positionals(rest).len() == 1 {
                Ok(())
            } else {
                Err(shape(sub, "only the one-name read form is allowed"))
            }
        }
        "config" => check_git_config(rest),
        "worktree" => match rest.first() {
            Some(&"list") => {
                for a in &rest[1..] {
                    if !matches!(*a, "--porcelain" | "-z" | "-v" | "--verbose") {
                        return Err(flag("worktree list", a));
                    }
                }
                Ok(())
            }
            _ => Err(shape(sub, "only 'worktree list' is allowed")),
        },
        "remote" => match rest {
            [] | ["-v"] | ["--verbose"] => Ok(()),
            ["get-url", more @ ..] => {
                for a in more.iter().filter(|a| a.starts_with('-')) {
                    if !matches!(*a, "--push" | "--all") {
                        return Err(flag("remote get-url", a));
                    }
                }
                if positionals(more).len() == 1 {
                    Ok(())
                } else {
                    Err(shape("remote get-url", "needs exactly one remote name"))
                }
            }
            _ => Err(shape(sub, "only listing remotes and 'get-url' are allowed")),
        },
        other => Err(Refusal::Subcommand(format!("git {other}"))),
    }
}

fn check_git_config(rest: &[&str]) -> Result<(), Refusal> {
    const READ_FLAGS: &[&str] = &["--get", "--get-all", "--get-regexp", "--list", "-l"];
    const WRITE_FLAGS: &[&str] = &[
        "--add",
        "--unset",
        "--unset-all",
        "--replace-all",
        "--rename-section",
        "--remove-section",
        "--edit",
        "-e",
    ];
    const WRITE_VERBS: &[&str] = &["set", "unset", "rename-section", "remove-section", "edit"];

    if let Some(bad) = rest
        .iter()
        .find(|a| WRITE_FLAGS.iter().any(|w| is_opt(a, w)))
    {
        return Err(flag("config", bad));
    }
    // New-style verbs (`git config get <key>`, `git config list`).
    match positionals(rest).first() {
        Some(v) if WRITE_VERBS.contains(v) => return Err(flag("config", v)),
        Some(&"get") | Some(&"list") => return Ok(()),
        _ => {}
    }
    if rest.iter().any(|a| READ_FLAGS.contains(a)) {
        Ok(())
    } else {
        // `git config key value` writes; only explicit read forms pass.
        Err(shape(
            "config",
            "only --get, --get-all, --get-regexp and --list are allowed",
        ))
    }
}

// ----------------------------------------------------------------- gh

fn check_gh(args: &[&str]) -> Result<(), Refusal> {
    match args {
        ["--version"] => Ok(()),
        ["auth", "status", rest @ ..] => {
            if let Some(bad) = rest
                .iter()
                .find(|a| is_opt(a, "--show-token") || **a == "-t")
            {
                return Err(flag("gh auth status", bad));
            }
            Ok(())
        }
        ["pr", sub @ ("list" | "view" | "checks"), rest @ ..] => {
            let command = format!("gh pr {sub}");
            if let Some(bad) = rest
                .iter()
                .find(|a| is_opt(a, "--web") || **a == "-w" || is_opt(a, "--watch"))
            {
                return Err(flag(&command, bad));
            }
            Ok(())
        }
        ["repo", "view", rest @ ..] => {
            if let Some(bad) = rest.iter().find(|a| is_opt(a, "--web") || **a == "-w") {
                return Err(flag("gh repo view", bad));
            }
            Ok(())
        }
        ["api", rest @ ..] => check_gh_api(rest),
        _ => Err(Refusal::Subcommand(format!("gh {}", args.join(" ")))),
    }
}

/// `gh api` is allowed for GET requests only: no method other than GET and
/// no request body (fields or input switch gh to POST).
fn check_gh_api(rest: &[&str]) -> Result<(), Refusal> {
    let command = "gh api";
    // Options of `gh api` that take a separate value (skipped when looking
    // for the endpoint).
    const WITH_VALUE: &[&str] = &[
        "-H",
        "--header",
        "--hostname",
        "-q",
        "--jq",
        "-t",
        "--template",
        "--cache",
        "-p",
        "--preview",
    ];
    let mut endpoint = None;
    let mut i = 0;
    while i < rest.len() {
        let a = rest[i];
        if a == "-X" || a == "--method" {
            match rest.get(i + 1) {
                Some(m) if m.eq_ignore_ascii_case("GET") => i += 1,
                _ => return Err(flag(command, a)),
            }
        } else if let Some(m) = a.strip_prefix("--method=").or_else(|| a.strip_prefix("-X")) {
            if !m.eq_ignore_ascii_case("GET") {
                return Err(flag(command, a));
            }
        } else if a.starts_with("-f")
            || a.starts_with("-F")
            || is_opt(a, "--field")
            || is_opt(a, "--raw-field")
            || is_opt(a, "--input")
        {
            return Err(flag(command, a));
        } else if WITH_VALUE.contains(&a) {
            i += 1;
        } else if !a.starts_with('-') && endpoint.is_none() {
            endpoint = Some(a);
        }
        i += 1;
    }
    match endpoint {
        Some("graphql") => Err(shape(
            command,
            "GraphQL requests are POSTs and are not allowed",
        )),
        Some(_) => Ok(()),
        None => Err(shape(command, "needs an endpoint")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(args: &[&str]) -> Result<(), Refusal> {
        check(Tool::Git, args)
    }
    fn gh(args: &[&str]) -> Result<(), Refusal> {
        check(Tool::Gh, args)
    }

    #[test]
    fn allows_git_reads() {
        for args in [
            &["--version"][..],
            &["rev-parse", "--show-toplevel"],
            &["rev-parse", "--git-dir", "--git-common-dir"],
            &["status", "--porcelain=v2", "--branch", "-z"],
            &["for-each-ref", "--format=%(refname)", "refs/heads"],
            &["log", "--max-count=50", "--format=%H"],
            &["rev-list", "--left-right", "--count", "a...b"],
            &["merge-base", "--is-ancestor", "a", "b"],
            &["show-ref", "--verify", "refs/heads/main"],
            &["symbolic-ref", "--short", "-q", "refs/remotes/origin/HEAD"],
            &["config", "--get", "remote.origin.url"],
            &["config", "--get-regexp", "^branch\\."],
            &["config", "get", "user.name"],
            &["config", "list"],
            &["worktree", "list", "--porcelain"],
            &["remote"],
            &["remote", "-v"],
            &["remote", "get-url", "origin"],
        ] {
            assert_eq!(git(args), Ok(()), "{args:?}");
        }
    }

    #[test]
    fn refuses_every_git_write() {
        for args in [
            &["checkout", "main"][..],
            &["switch", "main"],
            &["commit", "-m", "x"],
            &["merge", "x"],
            &["rebase", "main"],
            &["reset", "--hard"],
            &["push"],
            &["pull"],
            &["fetch"],
            &["stash"],
            &["branch", "-D", "x"],
            &["tag", "v1"],
            &["gc"],
            &["update-ref", "refs/heads/x", "abc"],
            &["worktree", "add", "../x"],
            &["worktree", "remove", "x"],
            &["worktree", "prune"],
            &["remote", "add", "x", "url"],
            &["remote", "set-url", "origin", "url"],
            &["remote", "prune", "origin"],
            &["symbolic-ref", "HEAD", "refs/heads/x"],
            &["symbolic-ref", "--delete", "HEAD"],
            &["config", "user.name", "x"],
            &["config", "--unset", "user.name"],
            &["config", "--get", "--add", "a.b", "c"],
            &["config", "set", "user.name", "x"],
            &["config", "--edit"],
        ] {
            assert!(git(args).is_err(), "should refuse {args:?}");
        }
    }

    #[test]
    fn refuses_flags_that_write_or_run_programs() {
        assert!(git(&["log", "--output=x.txt"]).is_err());
        assert!(git(&["log", "--output", "x.txt"]).is_err());
        assert!(git(&["log", "-p", "--ext-diff"]).is_err());
        assert!(git(&["rev-parse", "--git-dir=../other/.git"]).is_err());
        assert!(git(&["worktree", "list", "--expire=now"]).is_err());
        assert!(git(&["--version", "--build-options"]).is_err());
    }

    #[test]
    fn refuses_empty_and_nul() {
        assert_eq!(git(&[]), Err(Refusal::Empty));
        assert_eq!(gh(&["api", "repos/a\0b"]), Err(Refusal::NulByte));
    }

    #[test]
    fn allows_gh_reads() {
        for args in [
            &["--version"][..],
            &["auth", "status", "--json", "hosts"],
            &["pr", "list", "--json", "number,title", "--state", "open"],
            &["pr", "view", "12", "--json", "mergeable"],
            &["pr", "checks", "12", "--json", "state"],
            &["repo", "view", "--json", "defaultBranchRef"],
            &["api", "repos/o/r/commits/abc/check-runs"],
            &["api", "-X", "GET", "repos/o/r/pulls"],
            &["api", "--method=get", "repos/o/r/pulls"],
            &[
                "api",
                "-XGET",
                "repos/o/r/pulls",
                "--paginate",
                "--jq",
                ".[].number",
            ],
            &["api", "-H", "Accept: application/json", "repos/o/r"],
        ] {
            assert_eq!(gh(args), Ok(()), "{args:?}");
        }
    }

    #[test]
    fn refuses_gh_writes_and_token_display() {
        for args in [
            &["auth", "status", "--show-token"][..],
            &["auth", "status", "-t"],
            &["auth", "token"],
            &["auth", "login"],
            &["pr", "merge", "12"],
            &["pr", "checkout", "12"],
            &["pr", "close", "12"],
            &["pr", "view", "12", "--web"],
            &["pr", "checks", "12", "--watch"],
            &["repo", "delete", "o/r"],
            &["repo", "view", "-w"],
            &["api", "-X", "POST", "repos/o/r/pulls"],
            &["api", "--method", "DELETE", "repos/o/r/git/refs/heads/x"],
            &["api", "-XPATCH", "repos/o/r"],
            &["api", "repos/o/r/issues", "-f", "title=x"],
            &["api", "repos/o/r/issues", "-Ftitle=x"],
            &["api", "repos/o/r/issues", "--raw-field", "title=x"],
            &["api", "repos/o/r/issues", "--input", "body.json"],
            &["api", "graphql"],
            &["api", "-X", "GET", "graphql"],
            &["api", "--jq", ".x", "graphql"],
            &["api", "-X"],
            &["api"],
            &["workflow", "run", "ci.yml"],
        ] {
            assert!(gh(args).is_err(), "should refuse {args:?}");
        }
    }
}
