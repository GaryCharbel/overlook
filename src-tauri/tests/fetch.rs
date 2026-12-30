//! The Fetch button, on temporary repositories the test makes (a local
//! "origin" it clones from). Never a real repository, never GitHub.

use std::path::Path;
use std::process::Command;

use overlook_lib::sources::fetch::{FetchOutcome, fetch_repo};
use overlook_lib::sources::runner::SystemRunner;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=Octo Cat",
            "-c",
            "user.email=octo@example.com",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git must be installed to run these tests");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// origin (bare), a "teammate" clone that pushes, and our clone.
fn setup() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let origin = root.path().join("origin.git");
    git(
        root.path(),
        &[
            "init",
            "-q",
            "--bare",
            "-b",
            "main",
            origin.to_str().unwrap(),
        ],
    );
    let mate = root.path().join("mate");
    git(
        root.path(),
        &[
            "clone",
            "-q",
            origin.to_str().unwrap(),
            mate.to_str().unwrap(),
        ],
    );
    git(&mate, &["commit", "-q", "--allow-empty", "-m", "first"]);
    git(&mate, &["push", "-q", "origin", "HEAD:main"]);
    git(
        &mate,
        &["push", "-q", "origin", "HEAD:refs/heads/old/topic"],
    );
    let ours = root.path().join("ours");
    git(
        root.path(),
        &[
            "clone",
            "-q",
            origin.to_str().unwrap(),
            ours.to_str().unwrap(),
        ],
    );
    (root, mate, ours)
}

fn remote_branches(repo: &Path) -> Vec<String> {
    git(
        repo,
        &["for-each-ref", "--format=%(refname)", "refs/remotes/origin"],
    )
    .lines()
    .map(str::to_string)
    .collect()
}

#[test]
fn fetch_brings_new_github_branches_and_prunes_deleted_ones() {
    let (_root, mate, ours) = setup();
    let head_before = git(&ours, &["rev-parse", "HEAD"]);
    // GitHub moves on: a new branch, a deleted one, and a tag.
    git(
        &mate,
        &["push", "-q", "origin", "HEAD:refs/heads/feature/new"],
    );
    git(&mate, &["push", "-q", "origin", "--delete", "old/topic"]);
    git(&mate, &["tag", "v1"]);
    git(&mate, &["push", "-q", "origin", "v1"]);

    assert_eq!(
        fetch_repo(&SystemRunner::default(), &ours),
        FetchOutcome::Done
    );

    let branches = remote_branches(&ours);
    assert!(
        branches.contains(&"refs/remotes/origin/feature/new".to_string()),
        "{branches:?}"
    );
    assert!(
        !branches.contains(&"refs/remotes/origin/old/topic".to_string()),
        "pruned: {branches:?}"
    );
    // Nothing else changes: no tags, same checkout, no local branches.
    assert_eq!(git(&ours, &["tag", "--list"]), "", "tags aren't fetched");
    assert_eq!(git(&ours, &["rev-parse", "HEAD"]), head_before);
    assert_eq!(
        git(
            &ours,
            &["for-each-ref", "--format=%(refname)", "refs/heads"]
        ),
        "refs/heads/main"
    );
    // FETCH_HEAD records when it happened (the screen's "GitHub as of").
    assert!(ours.join(".git").join("FETCH_HEAD").is_file());
}

#[test]
fn an_origin_that_cant_be_reached_says_what_to_do() {
    let (root, _mate, ours) = setup();
    std::fs::remove_dir_all(root.path().join("origin.git")).unwrap();
    match fetch_repo(&SystemRunner::default(), &ours) {
        FetchOutcome::Failed { title, action } => {
            // Review of PR #48: a bad origin address isn't "no origin".
            assert!(title.contains("doesn't point to a repository"), "{title}");
            assert!(action.contains("git remote -v"), "{action}");
        }
        FetchOutcome::Done => panic!("the origin is gone"),
    }
}

#[test]
fn no_origin_is_named() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    match fetch_repo(&SystemRunner::default(), dir.path()) {
        FetchOutcome::Failed { title, action } => {
            assert!(title.contains("no origin"), "{title}");
            assert!(action.contains("git remote add origin"), "{action}");
        }
        FetchOutcome::Done => panic!("there's no origin"),
    }
}

/// Review finding on PR #48: the repository's own refspecs used to steer
/// the fetch. With `+refs/heads/*:refs/heads/*` and `refs/tags/*` in its
/// config, `--prune` deleted a local branch and a tag was written. The
/// pinned form ignores them: only refs/remotes/origin/* changes.
#[test]
fn a_repositorys_own_fetch_settings_cant_widen_what_changes() {
    let (_root, mate, ours) = setup();
    git(&ours, &["branch", "keepme"]);
    git(
        &ours,
        &[
            "config",
            "--replace-all",
            "remote.origin.fetch",
            "+refs/heads/*:refs/heads/*",
        ],
    );
    git(
        &ours,
        &[
            "config",
            "--add",
            "remote.origin.fetch",
            "refs/tags/*:refs/tags/*",
        ],
    );
    git(&ours, &["config", "remote.origin.tagOpt", "--tags"]);
    git(&ours, &["config", "fetch.recurseSubmodules", "yes"]);
    git(&mate, &["tag", "v9"]);
    git(&mate, &["push", "-q", "origin", "v9"]);
    git(
        &mate,
        &["push", "-q", "origin", "HEAD:refs/heads/feature/new"],
    );
    git(&mate, &["push", "-q", "origin", "--delete", "old/topic"]);
    let head_before = git(&ours, &["rev-parse", "HEAD"]);

    assert_eq!(
        fetch_repo(&SystemRunner::default(), &ours),
        FetchOutcome::Done
    );

    let locals = git(
        &ours,
        &["for-each-ref", "--format=%(refname)", "refs/heads"],
    );
    assert!(
        locals.contains("refs/heads/keepme"),
        "local branch survives: {locals}"
    );
    assert!(
        !locals.contains("feature/new"),
        "nothing fetched into local branches: {locals}"
    );
    assert_eq!(git(&ours, &["tag", "--list"]), "", "no tags written");
    assert_eq!(git(&ours, &["rev-parse", "HEAD"]), head_before);
    let remotes = remote_branches(&ours);
    assert!(
        remotes.contains(&"refs/remotes/origin/feature/new".to_string()),
        "{remotes:?}"
    );
    assert!(
        !remotes.contains(&"refs/remotes/origin/old/topic".to_string()),
        "pruned: {remotes:?}"
    );
}

/// Review finding on PR #48: fetch ran the repository's
/// reference-transaction hook. Hooks are off for every git command.
#[test]
fn repository_hooks_dont_run() {
    let (_root, mate, ours) = setup();
    let marker = ours.join("hook-ran");
    let hook = ours
        .join(".git")
        .join("hooks")
        .join("reference-transaction");
    std::fs::write(
        &hook,
        format!(
            "#!/bin/sh\necho ran >> '{}'\n",
            marker.to_string_lossy().replace('\\', "/")
        ),
    )
    .unwrap();
    // Also through core.hooksPath.
    git(&ours, &["config", "core.hooksPath", ".git/hooks"]);
    git(
        &mate,
        &["push", "-q", "origin", "HEAD:refs/heads/feature/hooked"],
    );
    assert_eq!(
        fetch_repo(&SystemRunner::default(), &ours),
        FetchOutcome::Done
    );
    assert!(remote_branches(&ours).contains(&"refs/remotes/origin/feature/hooked".to_string()));
    assert!(!marker.exists(), "the hook must not run");
}
