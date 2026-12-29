//! The tools check with a fake runner (every state), plus one run against
//! the real git on this machine.

use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use overlook_lib::core::policy::{self, Tool};
use overlook_lib::sources::runner::{Output, RunError, Runner, SystemRunner};
use overlook_lib::sources::tools::{Check, check_tools};

type Reply = Result<Output, RunError>;

/// Answers each (tool, args) with a canned reply and records the calls.
/// Also applies the real policy, so a test can't pass with a refused command.
struct FakeRunner {
    replies: Vec<(Tool, Vec<&'static str>, Reply)>,
    calls: Mutex<Vec<(Tool, Vec<String>)>>,
}

impl FakeRunner {
    fn new(replies: Vec<(Tool, Vec<&'static str>, Reply)>) -> Self {
        Self {
            replies,
            calls: Mutex::new(Vec::new()),
        }
    }
}

impl Runner for FakeRunner {
    fn run(&self, tool: Tool, _cwd: Option<&Path>, args: &[&str]) -> Reply {
        policy::check(tool, args)?;
        self.calls
            .lock()
            .unwrap()
            .push((tool, args.iter().map(|s| s.to_string()).collect()));
        self.replies
            .iter()
            .find(|(t, a, _)| *t == tool && a.as_slice() == args)
            .map(|(_, _, r)| r.clone())
            .unwrap_or_else(|| panic!("unexpected call {tool} {args:?}"))
    }
}

fn ok(stdout: &str) -> Reply {
    Ok(Output {
        code: Some(0),
        stdout: stdout.into(),
        stderr: String::new(),
    })
}

const GIT_OK: &str = "git version 2.51.1.windows.1\n";
const GH_OK: &str = "gh version 2.92.0 (2026-04-28)\n";

fn auth(json: &str) -> (Tool, Vec<&'static str>, Reply) {
    (
        Tool::Gh,
        vec!["auth", "status", "--json", "hosts"],
        ok(json),
    )
}

fn base(auth_reply: (Tool, Vec<&'static str>, Reply)) -> FakeRunner {
    FakeRunner::new(vec![
        (Tool::Git, vec!["--version"], ok(GIT_OK)),
        (Tool::Gh, vec!["--version"], ok(GH_OK)),
        auth_reply,
    ])
}

#[test]
fn everything_working() {
    let r = base(auth(
        r#"{"hosts":{"github.com":[{"state":"success","active":true,"login":"octo-sample"}]}}"#,
    ));
    let report = check_tools(&r, 1_700_000_000);
    assert_eq!(
        report.git,
        Check::Ok {
            label: "Git 2.51.1".into()
        }
    );
    assert_eq!(
        report.gh,
        Check::Ok {
            label: "GitHub CLI 2.92.0".into()
        }
    );
    assert_eq!(
        report.sign_in,
        Check::Ok {
            label: "Signed in as octo-sample".into()
        }
    );
    assert_eq!(report.login.as_deref(), Some("octo-sample"));
    assert_eq!(report.checked_at, 1_700_000_000);
}

#[test]
fn never_asks_gh_for_the_token() {
    let r = base(auth(r#"{"hosts":{}}"#));
    check_tools(&r, 0);
    for (_, args) in r.calls.lock().unwrap().iter() {
        assert!(
            !args.iter().any(|a| a.contains("token") || a == "-t"),
            "{args:?}"
        );
    }
}

#[test]
fn git_missing_is_a_failure_with_an_action() {
    let r = FakeRunner::new(vec![
        (
            Tool::Git,
            vec!["--version"],
            Err(RunError::NotInstalled(Tool::Git)),
        ),
        (Tool::Gh, vec!["--version"], ok(GH_OK)),
        auth(r#"{"hosts":{}}"#),
    ]);
    match check_tools(&r, 0).git {
        Check::Failed { title, action } => {
            assert!(title.contains("isn't installed"), "{title}");
            assert!(action.contains("git-scm.com"), "{action}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn gh_missing_leaves_sign_in_unknown_and_skips_the_auth_call() {
    let r = FakeRunner::new(vec![
        (Tool::Git, vec!["--version"], ok(GIT_OK)),
        (
            Tool::Gh,
            vec!["--version"],
            Err(RunError::NotInstalled(Tool::Gh)),
        ),
    ]);
    let report = check_tools(&r, 0);
    assert!(
        matches!(report.gh, Check::Warning { .. }),
        "{:?}",
        report.gh
    );
    assert!(
        matches!(report.sign_in, Check::Unknown { .. }),
        "{:?}",
        report.sign_in
    );
    assert_eq!(r.calls.lock().unwrap().len(), 2);
}

#[test]
fn not_signed_in_is_a_warning() {
    let r = base(auth(r#"{"hosts":{}}"#));
    match check_tools(&r, 0).sign_in {
        Check::Warning { action, .. } => assert!(action.contains("gh auth login")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn offline_is_unknown_not_fine_and_not_broken() {
    let r = base(auth(
        r#"{"hosts":{"github.com":[{"state":"timeout","active":true,"login":"x"}]}}"#,
    ));
    match check_tools(&r, 0).sign_in {
        Check::Unknown { title, action } => {
            assert!(title.contains("Couldn't reach GitHub"), "{title}");
            assert!(action.contains("offline"), "{action}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn expired_sign_in_is_a_warning_with_detail() {
    let r = base(auth(
        r#"{"hosts":{"github.com":[{"state":"error","active":true,"login":"x","tokenSource":"keyring","error":"HTTP 401: Bad credentials"}]}}"#,
    ));
    match check_tools(&r, 0).sign_in {
        Check::Warning { title, action } => {
            assert!(
                title.contains("GitHub rejected the saved sign-in"),
                "{title}"
            );
            assert!(action.contains("gh auth login"), "{action}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn bad_environment_token_says_to_fix_the_variable() {
    let r = base(auth(
        r#"{"hosts":{"github.com":[{"state":"error","active":true,"login":"x","tokenSource":"GH_TOKEN","error":"HTTP 401"}]}}"#,
    ));
    match check_tools(&r, 0).sign_in {
        Check::Warning { action, .. } => {
            assert!(action.contains("environment variable"), "{action}")
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn old_gh_without_json_is_unknown() {
    let r = FakeRunner::new(vec![
        (Tool::Git, vec!["--version"], ok(GIT_OK)),
        (Tool::Gh, vec!["--version"], ok(GH_OK)),
        (
            Tool::Gh,
            vec!["auth", "status", "--json", "hosts"],
            Ok(Output {
                code: Some(1),
                stdout: String::new(),
                stderr: "unknown flag: --json".into(),
            }),
        ),
    ]);
    match check_tools(&r, 0).sign_in {
        Check::Unknown { action, .. } => assert!(action.contains("winget upgrade")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn auth_timeout_is_unknown() {
    let r = FakeRunner::new(vec![
        (Tool::Git, vec!["--version"], ok(GIT_OK)),
        (Tool::Gh, vec!["--version"], ok(GH_OK)),
        (
            Tool::Gh,
            vec!["auth", "status", "--json", "hosts"],
            Err(RunError::TimedOut {
                tool: Tool::Gh,
                after: Duration::from_secs(20),
            }),
        ),
    ]);
    assert!(matches!(check_tools(&r, 0).sign_in, Check::Unknown { .. }));
}

#[test]
fn serializes_for_the_ui() {
    let r = base(auth(r#"{"hosts":{}}"#));
    let json = serde_json::to_value(check_tools(&r, 5)).unwrap();
    assert_eq!(json["git"]["state"], "ok");
    assert_eq!(json["git"]["label"], "Git 2.51.1");
    assert_eq!(json["signIn"]["state"], "warning");
    assert!(json["signIn"]["action"].is_string());
    assert_eq!(json["checkedAt"], 5);
}

/// The real git on this machine (tests need it anyway). gh may or may not be
/// installed or signed in on a CI runner, so only git is asserted.
#[test]
fn real_git_is_found() {
    let report = check_tools(&SystemRunner::default(), 0);
    assert!(
        matches!(&report.git, Check::Ok { label } if label.starts_with("Git ")),
        "{:?}",
        report.git
    );
}
