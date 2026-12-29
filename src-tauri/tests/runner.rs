//! The runner against real temporary repositories made here, never the
//! owner's. Test setup runs git directly; the code under test goes through
//! the runner and its read-only policy.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use overlook_lib::core::policy::Tool;
use overlook_lib::sources::runner::{RunError, Runner, SystemRunner};

/// Plain git for test setup only.
fn setup_git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git must be installed to run these tests");
    assert!(
        out.status.success(),
        "setup git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn repo_with_one_commit() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    setup_git(dir.path(), &["init", "-q", "-b", "main"]);
    fs::write(dir.path().join("a.txt"), "one\n").unwrap();
    setup_git(dir.path(), &["add", "a.txt"]);
    setup_git(dir.path(), &["commit", "-q", "-m", "first"]);
    dir
}

#[test]
fn reads_a_repository() {
    let repo = repo_with_one_commit();
    let out = SystemRunner::default()
        .run(
            Tool::Git,
            Some(repo.path()),
            &["rev-parse", "--abbrev-ref", "HEAD"],
        )
        .unwrap();
    assert!(out.success(), "{}", out.stderr);
    assert_eq!(out.stdout.trim(), "main");
}

#[test]
fn non_zero_exit_is_returned_not_raised() {
    let dir = tempfile::tempdir().unwrap(); // not a repository
    let out = SystemRunner::default()
        .run(
            Tool::Git,
            Some(dir.path()),
            &["rev-parse", "--show-toplevel"],
        )
        .unwrap();
    assert!(!out.success());
    assert!(
        out.stderr.contains("not a git repository"),
        "{}",
        out.stderr
    );
}

#[test]
fn refused_commands_never_start() {
    let repo = repo_with_one_commit();
    let runner = SystemRunner::default();
    let err = runner
        .run(Tool::Git, Some(repo.path()), &["branch", "created-by-test"])
        .unwrap_err();
    assert!(matches!(err, RunError::Refused(_)), "{err:?}");
    let refs = runner
        .run(
            Tool::Git,
            Some(repo.path()),
            &["for-each-ref", "--format=%(refname)"],
        )
        .unwrap();
    assert_eq!(refs.stdout.trim(), "refs/heads/main", "nothing was created");
}

/// `git status` normally refreshes the index when file timestamps changed.
/// With GIT_OPTIONAL_LOCKS=0 it must leave the index file untouched, so
/// other tools working in the same folder are never disturbed.
#[test]
fn status_does_not_write_the_index() {
    let repo = repo_with_one_commit();
    let index = repo.path().join(".git").join("index");
    // Same content, new timestamp: the cached stat data is now stale.
    std::thread::sleep(Duration::from_millis(1100));
    fs::write(repo.path().join("a.txt"), "one\n").unwrap();
    let before = fs::read(&index).unwrap();
    let modified_before = fs::metadata(&index).unwrap().modified().unwrap();

    let out = SystemRunner::default()
        .run(Tool::Git, Some(repo.path()), &["status", "--porcelain=v2"])
        .unwrap();
    assert!(out.success(), "{}", out.stderr);
    assert_eq!(
        out.stdout.trim(),
        "",
        "content is unchanged, so the tree is clean"
    );

    assert_eq!(fs::read(&index).unwrap(), before, "index bytes unchanged");
    assert_eq!(
        fs::metadata(&index).unwrap().modified().unwrap(),
        modified_before
    );
    assert!(!repo.path().join(".git").join("index.lock").exists());
}

#[test]
fn output_is_plain_and_paths_unquoted() {
    let repo = repo_with_one_commit();
    fs::write(repo.path().join("café.txt"), "x").unwrap();
    let out = SystemRunner::default()
        .run(Tool::Git, Some(repo.path()), &["status", "--porcelain=v1"])
        .unwrap();
    assert!(out.stdout.contains("?? café.txt"), "{:?}", out.stdout);
    assert!(!out.stdout.contains('\u{1b}'), "no colour codes");
}

#[test]
fn missing_program_is_reported_as_not_installed() {
    let runner = SystemRunner::default().with_program(Tool::Gh, "overlook-test-no-such-program");
    let err = runner.run(Tool::Gh, None, &["--version"]).unwrap_err();
    assert_eq!(err, RunError::NotInstalled(Tool::Gh));
}

#[test]
fn slow_commands_time_out() {
    let runner = SystemRunner::default().with_timeout(Duration::ZERO);
    let err = runner.run(Tool::Git, None, &["--version"]).unwrap_err();
    assert!(
        matches!(
            err,
            RunError::TimedOut {
                tool: Tool::Git,
                ..
            }
        ),
        "{err:?}"
    );
}

/// Review finding: a token in a remote URL was printed as is.
#[test]
fn tokens_in_remote_urls_are_never_returned() {
    let repo = repo_with_one_commit();
    setup_git(
        repo.path(),
        &[
            "remote",
            "add",
            "origin",
            "https://ghp_FAKE0123@github.com/o/r.git",
        ],
    );
    let runner = SystemRunner::default();
    for args in [
        &["remote", "-v"][..],
        &["remote", "get-url", "origin"],
        &["config", "--get", "remote.origin.url"],
    ] {
        let out = runner.run(Tool::Git, Some(repo.path()), args).unwrap();
        assert!(out.success(), "{args:?}: {}", out.stderr);
        assert!(
            !out.stdout.contains("ghp_FAKE0123"),
            "{args:?}: {}",
            out.stdout
        );
        assert!(
            out.stdout.contains("https://github.com/o/r.git"),
            "{}",
            out.stdout
        );
    }
}

/// A plain folder inside a repository must not report the outer repository.
#[test]
fn never_looks_above_the_given_folder() {
    let repo = repo_with_one_commit();
    let inner = repo.path().join("not-a-repo");
    fs::create_dir(&inner).unwrap();
    let out = SystemRunner::default()
        .run(Tool::Git, Some(&inner), &["rev-parse", "--show-toplevel"])
        .unwrap();
    assert!(!out.success(), "found the outer repo: {}", out.stdout);
}

#[test]
fn git_reads_need_a_folder() {
    let err = SystemRunner::default()
        .run(Tool::Git, None, &["status", "--porcelain=v2"])
        .unwrap_err();
    assert_eq!(err, RunError::NoFolder);
}

/// A repository that turns on fsmonitor must not get a daemon started or
/// its .git written by a status read.
#[test]
fn repository_fsmonitor_setting_is_ignored() {
    let repo = repo_with_one_commit();
    setup_git(repo.path(), &["config", "core.fsmonitor", "true"]);
    setup_git(repo.path(), &["config", "core.untrackedCache", "true"]);
    let index = repo.path().join(".git").join("index");
    let before = fs::read(&index).unwrap();
    let out = SystemRunner::default()
        .run(Tool::Git, Some(repo.path()), &["status", "--porcelain=v2"])
        .unwrap();
    assert!(out.success(), "{}", out.stderr);
    assert_eq!(fs::read(&index).unwrap(), before);
    // Git creates this folder when it starts the fsmonitor daemon.
    assert!(
        !repo.path().join(".git").join("fsmonitor--daemon").exists(),
        "the fsmonitor daemon was started"
    );
}
