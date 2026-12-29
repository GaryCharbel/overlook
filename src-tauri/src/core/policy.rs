//! The read-only command policy (master-prompt §1).
//!
//! Every process Overlook starts is checked here first. The policy is a
//! strict allowlist: for each allowed command, every flag must be listed
//! (with whether it takes a value) and positionals are counted. Anything not
//! listed is refused, including short-flag clusters like `-iXPOST`, so a new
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
            Refusal::Subcommand(s) => write!(f, "'{s}' is not an allowed read-only command"),
            Refusal::Flag { command, flag } => {
                write!(f, "'{flag}' is not allowed with '{command}'")
            }
            Refusal::Shape { command, reason } => write!(f, "'{command}': {reason}"),
        }
    }
}

impl std::error::Error for Refusal {}

/// How one flag may appear.
#[derive(Clone, Copy)]
enum F {
    /// Exactly this token, e.g. `--porcelain`.
    Bare(&'static str),
    /// `--name=value` in one token, any value, e.g. `--format=%(refname)`.
    Eq(&'static str),
    /// `--name=value` in one token, value from a fixed set.
    EqOneOf(&'static str, &'static [&'static str]),
    /// This token followed by a separate value token, e.g. `--json fields`.
    Val(&'static str),
}

/// The allowed shape of one command.
struct Spec {
    name: &'static str,
    flags: &'static [F],
    min_pos: usize,
    max_pos: usize,
}

/// Splits `rest` into positionals while checking every flag against `spec`.
/// Positionals may not start with `-`, and `--` is refused, so a flag can
/// never hide as a positional.
fn parse<'a>(spec: &Spec, rest: &[&'a str]) -> Result<Vec<&'a str>, Refusal> {
    let mut pos = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        let a = rest[i];
        if a.starts_with('-') {
            let mut matched = false;
            for f in spec.flags {
                match *f {
                    F::Bare(n) if a == n => matched = true,
                    F::Eq(n) => {
                        if a.strip_prefix(n).is_some_and(|v| v.starts_with('=')) {
                            matched = true;
                        }
                    }
                    F::EqOneOf(n, values) => {
                        if let Some(v) = a.strip_prefix(n).and_then(|v| v.strip_prefix('=')) {
                            matched = values.contains(&v);
                        }
                    }
                    F::Val(n) if a == n => {
                        if i + 1 >= rest.len() {
                            return Err(Refusal::Shape {
                                command: spec.name.into(),
                                reason: "a flag is missing its value",
                            });
                        }
                        i += 1;
                        matched = true;
                    }
                    _ => {}
                }
                if matched {
                    break;
                }
            }
            if !matched {
                return Err(Refusal::Flag {
                    command: spec.name.into(),
                    flag: a.into(),
                });
            }
        } else {
            pos.push(a);
        }
        i += 1;
    }
    if pos.len() < spec.min_pos || pos.len() > spec.max_pos {
        return Err(Refusal::Shape {
            command: spec.name.into(),
            reason: "wrong number of arguments",
        });
    }
    Ok(pos)
}

fn shape(command: &str, reason: &'static str) -> Refusal {
    Refusal::Shape {
        command: command.to_string(),
        reason,
    }
}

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

// ---------------------------------------------------------------- git

const MANY: usize = 16;

const REV_PARSE: Spec = Spec {
    name: "git rev-parse",
    flags: &[
        F::Bare("--show-toplevel"),
        F::Bare("--git-dir"),
        F::Bare("--git-common-dir"),
        F::Bare("--is-inside-work-tree"),
        F::Bare("--is-bare-repository"),
        F::Bare("--abbrev-ref"),
        F::Bare("--symbolic-full-name"),
        F::Bare("--verify"),
        F::Bare("--quiet"),
        F::Bare("-q"),
        F::Bare("--short"),
        F::Eq("--short"),
    ],
    min_pos: 0,
    max_pos: MANY,
};

const STATUS: Spec = Spec {
    name: "git status",
    flags: &[
        F::Bare("--porcelain"),
        F::EqOneOf("--porcelain", &["v1", "v2"]),
        F::Bare("--branch"),
        F::Bare("-b"),
        F::Bare("-z"),
        F::Bare("--show-stash"),
        F::Bare("--no-renames"),
        F::EqOneOf("--untracked-files", &["no", "normal", "all"]),
        F::EqOneOf(
            "--ignore-submodules",
            &["none", "untracked", "dirty", "all"],
        ),
    ],
    min_pos: 0,
    max_pos: 0,
};

const FOR_EACH_REF: Spec = Spec {
    name: "git for-each-ref",
    flags: &[
        F::Eq("--format"),
        F::Eq("--sort"),
        F::Eq("--count"),
        F::Eq("--merged"),
        F::Eq("--no-merged"),
        F::Eq("--contains"),
        F::Eq("--points-at"),
    ],
    min_pos: 0,
    max_pos: MANY,
};

const LOG: Spec = Spec {
    name: "git log",
    flags: &[
        F::Eq("--format"),
        F::Eq("--pretty"),
        F::Eq("--max-count"),
        F::Eq("--date"),
        F::Eq("--since"),
        F::Eq("--until"),
        F::Eq("--decorate-refs"),
        F::EqOneOf("--decorate", &["no", "short", "full"]),
        F::Bare("--topo-order"),
        F::Bare("--date-order"),
        F::Bare("--parents"),
        F::Bare("--first-parent"),
        F::Bare("--all"),
        F::Bare("--branches"),
        F::Bare("--remotes"),
        F::Bare("--tags"),
        F::Bare("--no-merges"),
        F::Bare("--merges"),
        F::Bare("--left-right"),
        F::Bare("--cherry-mark"),
        F::Bare("--cherry-pick"),
        F::Bare("--boundary"),
        F::Bare("--ancestry-path"),
        F::Bare("--simplify-by-decoration"),
        F::Bare("-z"),
    ],
    min_pos: 0,
    max_pos: MANY,
};

const REV_LIST: Spec = Spec {
    name: "git rev-list",
    flags: &[
        F::Bare("--count"),
        F::Bare("--left-right"),
        F::Eq("--max-count"),
        F::Bare("--all"),
        F::Bare("--branches"),
        F::Bare("--remotes"),
        F::Bare("--no-merges"),
        F::Bare("--first-parent"),
        F::Bare("--cherry-mark"),
        F::Bare("--cherry-pick"),
        F::Bare("--topo-order"),
        F::Bare("--parents"),
        F::Bare("--timestamp"),
    ],
    min_pos: 1,
    max_pos: MANY,
};

const MERGE_BASE: Spec = Spec {
    name: "git merge-base",
    flags: &[F::Bare("--is-ancestor"), F::Bare("--all")],
    min_pos: 2,
    max_pos: MANY,
};

const SHOW_REF: Spec = Spec {
    name: "git show-ref",
    flags: &[
        F::Bare("--verify"),
        F::Bare("--quiet"),
        F::Bare("-q"),
        F::Bare("--heads"),
        F::Bare("--branches"),
        F::Bare("--tags"),
        F::Bare("--hash"),
        F::Bare("--head"),
        F::Bare("--exists"),
    ],
    min_pos: 0,
    max_pos: MANY,
};

const SYMBOLIC_REF: Spec = Spec {
    name: "git symbolic-ref",
    flags: &[F::Bare("-q"), F::Bare("--quiet"), F::Bare("--short")],
    // Two positionals (`symbolic-ref HEAD refs/heads/x`) would write.
    min_pos: 1,
    max_pos: 1,
};

const WORKTREE_LIST: Spec = Spec {
    name: "git worktree list",
    flags: &[
        F::Bare("--porcelain"),
        F::Bare("-z"),
        F::Bare("-v"),
        F::Bare("--verbose"),
    ],
    min_pos: 0,
    max_pos: 0,
};

const REMOTE_GET_URL: Spec = Spec {
    name: "git remote get-url",
    flags: &[F::Bare("--push"), F::Bare("--all")],
    min_pos: 1,
    max_pos: 1,
};

const CONFIG: Spec = Spec {
    name: "git config",
    flags: &[
        F::Val("--get"),
        F::Val("--get-all"),
        F::Val("--get-regexp"),
        F::Bare("-z"),
        F::Bare("--null"),
    ],
    min_pos: 0,
    max_pos: 0,
};

/// Config keys Overlook may read: remotes and branch tracking only. Never
/// credentials, http headers or anything else that can hold a secret.
const CONFIG_KEY_PREFIXES: &[&str] = &["remote.", "branch.", "^remote\\.", "^branch\\."];
const CONFIG_KEYS: &[&str] = &["init.defaultbranch", "core.bare"];
const CONFIG_SECRET_WORDS: &[&str] = &["credential", "extraheader", "token", "password"];

fn check_git(args: &[&str]) -> Result<(), Refusal> {
    let (sub, rest) = (args[0], &args[1..]);
    match sub {
        "--version" => {
            if rest.is_empty() {
                Ok(())
            } else {
                Err(shape("git --version", "takes no arguments"))
            }
        }
        "rev-parse" => parse(&REV_PARSE, rest).map(drop),
        "status" => parse(&STATUS, rest).map(drop),
        "for-each-ref" => parse(&FOR_EACH_REF, rest).map(drop),
        "log" => parse(&LOG, rest).map(drop),
        "rev-list" => parse(&REV_LIST, rest).map(drop),
        "merge-base" => parse(&MERGE_BASE, rest).map(drop),
        "show-ref" => parse(&SHOW_REF, rest).map(drop),
        "symbolic-ref" => parse(&SYMBOLIC_REF, rest).map(drop),
        "config" => check_git_config(rest),
        "worktree" => match rest.first() {
            Some(&"list") => parse(&WORKTREE_LIST, &rest[1..]).map(drop),
            _ => Err(shape("git worktree", "only 'worktree list' is allowed")),
        },
        "remote" => match rest {
            [] | ["-v"] | ["--verbose"] => Ok(()),
            ["get-url", more @ ..] => parse(&REMOTE_GET_URL, more).map(drop),
            _ => Err(shape(
                "git remote",
                "only listing remotes and 'get-url' are allowed",
            )),
        },
        other => Err(Refusal::Subcommand(format!("git {other}"))),
    }
}

/// Exactly one of `--get <key>`, `--get-all <key>`, `--get-regexp <pattern>`,
/// with the key limited to remote and branch settings.
fn check_git_config(rest: &[&str]) -> Result<(), Refusal> {
    parse(&CONFIG, rest)?;
    let reads: Vec<usize> = rest
        .iter()
        .enumerate()
        .filter(|(_, a)| matches!(**a, "--get" | "--get-all" | "--get-regexp"))
        .map(|(i, _)| i)
        .collect();
    let [i] = reads.as_slice() else {
        return Err(shape(
            "git config",
            "needs exactly one --get, --get-all or --get-regexp",
        ));
    };
    let key = rest[i + 1].to_ascii_lowercase();
    if CONFIG_SECRET_WORDS.iter().any(|w| key.contains(w)) {
        return Err(shape("git config", "that key can hold a secret"));
    }
    if CONFIG_KEYS.contains(&key.as_str()) || CONFIG_KEY_PREFIXES.iter().any(|p| key.starts_with(p))
    {
        Ok(())
    } else {
        Err(shape(
            "git config",
            "only remote.* and branch.* settings may be read",
        ))
    }
}

// ----------------------------------------------------------------- gh

const JQ: [F; 2] = [F::Val("--jq"), F::Val("-q")];

const GH_PR_LIST: Spec = Spec {
    name: "gh pr list",
    flags: &[
        F::Val("--json"),
        F::Val("--state"),
        F::Val("-s"),
        F::Val("--limit"),
        F::Val("-L"),
        F::Val("--head"),
        F::Val("-H"),
        F::Val("--base"),
        F::Val("-B"),
        F::Val("--author"),
        F::Val("--search"),
        F::Val("--repo"),
        F::Val("-R"),
        JQ[0],
        JQ[1],
    ],
    min_pos: 0,
    max_pos: 0,
};

const GH_PR_VIEW: Spec = Spec {
    name: "gh pr view",
    flags: &[
        F::Val("--json"),
        F::Val("--repo"),
        F::Val("-R"),
        JQ[0],
        JQ[1],
    ],
    min_pos: 0,
    max_pos: 1,
};

const GH_PR_CHECKS: Spec = Spec {
    name: "gh pr checks",
    flags: &[
        F::Val("--json"),
        F::Bare("--required"),
        F::Val("--repo"),
        F::Val("-R"),
        JQ[0],
        JQ[1],
    ],
    min_pos: 0,
    max_pos: 1,
};

const GH_REPO_VIEW: Spec = Spec {
    name: "gh repo view",
    flags: &[F::Val("--json"), JQ[0], JQ[1]],
    min_pos: 0,
    max_pos: 1,
};

const GH_API: Spec = Spec {
    name: "gh api",
    flags: &[
        F::Bare("--paginate"),
        F::Bare("--slurp"),
        F::Bare("--silent"),
        F::Bare("-i"),
        F::Bare("--include"),
        F::Val("--cache"),
        F::Val("-H"),
        F::Val("--header"),
        F::Val("-X"),
        F::Val("--method"),
        JQ[0],
        JQ[1],
    ],
    min_pos: 1,
    max_pos: 1,
};

/// REST paths Overlook may read on github.com.
const GH_API_PREFIXES: &[&str] = &["repos/", "user", "users/", "orgs/", "rate_limit"];

fn check_gh(args: &[&str]) -> Result<(), Refusal> {
    match args {
        ["--version"] => Ok(()),
        // One exact form: it never includes the token.
        ["auth", "status", "--json", "hosts"] => Ok(()),
        ["pr", "list", rest @ ..] => parse(&GH_PR_LIST, rest).map(drop),
        ["pr", "view", rest @ ..] => parse(&GH_PR_VIEW, rest).map(drop),
        ["pr", "checks", rest @ ..] => parse(&GH_PR_CHECKS, rest).map(drop),
        ["repo", "view", rest @ ..] => parse(&GH_REPO_VIEW, rest).map(drop),
        ["api", rest @ ..] => check_gh_api(rest),
        _ => Err(Refusal::Subcommand(format!(
            "gh {}",
            args.iter().take(2).copied().collect::<Vec<_>>().join(" ")
        ))),
    }
}

/// `gh api`: GET only, no request body, only `Accept` headers, and only a
/// relative REST path on github.com (no full URLs, no GraphQL).
fn check_gh_api(rest: &[&str]) -> Result<(), Refusal> {
    let pos = parse(&GH_API, rest)?;
    for (i, a) in rest.iter().enumerate() {
        let value = rest.get(i + 1).copied().unwrap_or("");
        match *a {
            "-X" | "--method" if !value.eq_ignore_ascii_case("GET") => {
                return Err(shape("gh api", "only GET requests are allowed"));
            }
            "-H" | "--header" if !value.to_ascii_lowercase().starts_with("accept:") => {
                return Err(shape("gh api", "only Accept headers are allowed"));
            }
            _ => {}
        }
    }
    let endpoint = pos[0].trim_start_matches('/');
    if endpoint.contains("://") || endpoint.contains('\\') || endpoint.contains("..") {
        return Err(shape(
            "gh api",
            "only relative github.com paths are allowed",
        ));
    }
    if GH_API_PREFIXES.iter().any(|p| endpoint.starts_with(p)) {
        Ok(())
    } else {
        Err(shape("gh api", "that endpoint is not on the read list"))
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
            &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"],
            &["status", "--porcelain=v2", "--branch", "-z"],
            &["status", "--porcelain=v2", "--untracked-files=normal"],
            &[
                "for-each-ref",
                "--format=%(refname)%00%(upstream)",
                "refs/heads",
            ],
            &[
                "for-each-ref",
                "--merged=refs/heads/main",
                "refs/heads",
                "refs/remotes",
            ],
            &[
                "log",
                "--max-count=50",
                "--format=%H%x00%P",
                "--topo-order",
                "--all",
            ],
            &["rev-list", "--left-right", "--count", "main...feature"],
            &["merge-base", "--is-ancestor", "a", "b"],
            &["show-ref", "--verify", "--quiet", "refs/heads/main"],
            &["symbolic-ref", "--short", "-q", "refs/remotes/origin/HEAD"],
            &["config", "--get", "remote.origin.url"],
            &["config", "--get-regexp", "^branch\\..*\\.merge$"],
            &["config", "--get", "init.defaultBranch"],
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
            &["-c", "core.pager=x", "log"],
            &["-C", "..", "status"],
            &["--exec-path=x", "status"],
        ] {
            assert!(git(args).is_err(), "should refuse {args:?}");
        }
    }

    /// Review finding: `config --file get a.b c` wrote a file named `get`.
    #[test]
    fn config_cannot_be_pointed_at_a_file_or_written() {
        for args in [
            &["config", "--file", "get", "a.b", "c"][..],
            &[
                "config",
                "--file",
                ".git/config",
                "--get",
                "remote.origin.url",
            ],
            &["config", "-f", "x", "--get", "remote.origin.url"],
            &["config", "--blob", "HEAD:x", "--get", "remote.origin.url"],
            &["config", "--global", "--get", "remote.origin.url"],
            &["config", "--get", "remote.origin.url", "extra"],
            &["config", "--get", "a", "--get", "b"],
            &["config", "get", "remote.origin.url"],
            &["config", "list"],
            &["config", "--list"],
        ] {
            assert!(git(args).is_err(), "should refuse {args:?}");
        }
    }

    /// Review finding: `config --list` and some keys print secrets.
    #[test]
    fn config_only_reads_remote_and_branch_keys() {
        for args in [
            &["config", "--get", "user.email"][..],
            &["config", "--get-regexp", "credential\\..*"],
            &["config", "--get-regexp", "^http\\..*extraheader"],
            &["config", "--get", "remote.origin.token"],
            &["config", "--get-regexp", "."],
        ] {
            assert!(git(args).is_err(), "should refuse {args:?}");
        }
    }

    #[test]
    fn refuses_unlisted_git_flags() {
        for args in [
            &["log", "--output=x.txt"][..],
            &["log", "--output", "x.txt"],
            &["log", "--outp=x.txt"],
            &["log", "-p", "--ext-diff"],
            &["log", "--textconv"],
            &["log", "--", "path"],
            &["rev-parse", "--git-dir=../other/.git"],
            &["rev-parse", "--git-path", "x"],
            &["status", "--porcelain=v3"],
            &["show-ref", "--exclude-existing"],
            &["merge-base", "--fork-point", "a"],
            &["worktree", "list", "--expire=now"],
            &["--version", "--build-options"],
        ] {
            assert!(git(args).is_err(), "should refuse {args:?}");
        }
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
            &[
                "pr",
                "list",
                "--json",
                "number,title",
                "--state",
                "open",
                "-L",
                "50",
            ],
            &["pr", "view", "12", "--json", "mergeable,mergeStateStatus"],
            &["pr", "checks", "12", "--json", "state,name"],
            &["repo", "view", "--json", "defaultBranchRef"],
            &["api", "repos/o/r/commits/abc/check-runs"],
            &["api", "/repos/o/r/pulls"],
            &["api", "-X", "GET", "repos/o/r/pulls"],
            &["api", "--method", "get", "repos/o/r/pulls"],
            &["api", "repos/o/r/pulls", "--paginate", "--jq", ".[].number"],
            &[
                "api",
                "-H",
                "Accept: application/vnd.github+json",
                "repos/o/r",
            ],
            &["api", "rate_limit"],
        ] {
            assert_eq!(gh(args), Ok(()), "{args:?}");
        }
    }

    #[test]
    fn refuses_gh_writes_and_token_display() {
        for args in [
            &["auth", "status"][..],
            &["auth", "status", "--show-token"],
            &["auth", "status", "-t"],
            &["auth", "status", "-at"],
            &["auth", "status", "--json", "hosts", "-t"],
            &["auth", "token"],
            &["auth", "login"],
            &["pr", "merge", "12"],
            &["pr", "checkout", "12"],
            &["pr", "close", "12"],
            &["pr", "view", "12", "--web"],
            &["pr", "view", "12", "-cw"],
            &["pr", "checks", "12", "--watch"],
            &["pr", "checks", "12", "-w"],
            &["repo", "delete", "o/r"],
            &["repo", "view", "-w"],
            &["repo", "view", "-cw"],
            &["workflow", "run", "ci.yml"],
        ] {
            assert!(gh(args).is_err(), "should refuse {args:?}");
        }
    }

    /// Review finding: pflag clusters like `-iXPOST` and `-if k=v` sent POSTs.
    #[test]
    fn gh_api_is_get_only_without_body() {
        for args in [
            &["api", "-X", "POST", "repos/o/r/pulls"][..],
            &["api", "--method", "DELETE", "repos/o/r/git/refs/heads/x"],
            &["api", "--method=POST", "repos/o/r"],
            &["api", "-XPATCH", "repos/o/r"],
            &["api", "-XGET", "repos/o/r"],
            &["api", "-iXPOST", "repos/o/r/issues"],
            &["api", "-if", "title=x", "repos/o/r/issues"],
            &["api", "repos/o/r/issues", "-f", "title=x"],
            &["api", "repos/o/r/issues", "-Ftitle=x"],
            &["api", "repos/o/r/issues", "--raw-field", "title=x"],
            &["api", "repos/o/r/issues", "--input", "body.json"],
            &["api", "-H", "X-HTTP-Method-Override: POST", "repos/o/r"],
            &["api", "-X"],
            &["api"],
        ] {
            assert!(gh(args).is_err(), "should refuse {args:?}");
        }
    }

    #[test]
    fn gh_api_only_reads_relative_github_paths() {
        for args in [
            &["api", "graphql"][..],
            &["api", "-X", "GET", "graphql"],
            &["api", "https://example.invalid/x"],
            &["api", "--hostname", "example.invalid", "repos/o/r"],
            &["api", "repos/o/r/../../x"],
            &["api", "notifications"],
            &["api", "repos/o/r", "user"],
        ] {
            assert!(gh(args).is_err(), "should refuse {args:?}");
        }
    }
}
