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

/// A shell script that appends a line to `marker` and fails: stands in for
/// a program a repository's settings try to start (decision 15).
fn marker_script(dir: &Path, marker: &Path) -> String {
    let script = dir.join("planted.sh");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\necho \"$0 $*\" >> '{}'\nexit 1\n",
            marker.to_string_lossy().replace('\\', "/")
        ),
    )
    .unwrap();
    script.to_string_lossy().replace('\\', "/")
}

/// Decision 15: a repository's remote.origin.uploadpack names the program
/// run on the "server" side, which for a local or SSH origin is this PC.
#[test]
fn a_repositorys_upload_pack_program_doesnt_run() {
    let (root, mate, ours) = setup();
    let marker = root.path().join("upload-pack-ran");
    let script = marker_script(root.path(), &marker);
    git(&ours, &["config", "remote.origin.uploadpack", &script]);
    git(
        &mate,
        &["push", "-q", "origin", "HEAD:refs/heads/feature/packed"],
    );
    assert_eq!(
        fetch_repo(&SystemRunner::default(), &ours),
        FetchOutcome::Done
    );
    assert!(remote_branches(&ours).contains(&"refs/remotes/origin/feature/packed".to_string()));
    assert!(
        !marker.exists(),
        "the repository's upload-pack must not run"
    );
}

/// Decision 15: a repository's core.sshCommand is never used. The origin
/// is an SSH address on a closed local port, so whatever SSH Git starts
/// fails at once; the repository's command must not be the one started.
/// (That the fetch runs SSH with `-o BatchMode=yes` is checked where the
/// settings are built, in core::fetch and the policy.)
#[test]
fn a_repositorys_ssh_command_doesnt_run() {
    let (root, _mate, ours) = setup();
    let marker = root.path().join("ssh-ran");
    let script = marker_script(root.path(), &marker);
    git(&ours, &["config", "core.sshCommand", &script]);
    git(
        &ours,
        &["remote", "set-url", "origin", "ssh://git@127.0.0.1:1/x.git"],
    );
    assert!(matches!(
        fetch_repo(&SystemRunner::default(), &ours),
        FetchOutcome::Failed { .. }
    ));
    assert!(
        !marker.exists(),
        "the repository's SSH command must not run"
    );
}

/// A local "server" that answers every request with 401 Basic, so Git asks
/// its credential helpers. Runs until the test process ends.
fn server_wanting_a_password() -> u16 {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
            let mut seen = Vec::new();
            let mut buf = [0u8; 1024];
            while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => seen.extend_from_slice(&buf[..n]),
                }
            }
            let _ = stream.write_all(
                b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"t\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
        }
    });
    port
}

/// Decision 15: a repository-level credential helper never runs (the
/// user's own system and global helpers still do).
#[test]
fn a_repositorys_credential_helper_doesnt_run() {
    let (root, _mate, ours) = setup();
    let marker = root.path().join("helper-ran");
    let script = marker_script(root.path(), &marker);
    let port = server_wanting_a_password();
    let url = format!("http://127.0.0.1:{port}/x.git");
    git(&ours, &["remote", "set-url", "origin", &url]);
    git(
        &ours,
        &["config", "credential.helper", &format!("!{script}")],
    );
    git(
        &ours,
        &[
            "config",
            &format!("credential.http://127.0.0.1:{port}.helper"),
            &format!("!{script}"),
        ],
    );

    // Without the lockdown, this setup does run the helper: the test can
    // see the difference.
    let plain = Command::new("git")
        .args(["fetch", "-q", "origin"])
        .current_dir(&ours)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .env_remove("GIT_ASKPASS")
        .env_remove("SSH_ASKPASS")
        .output()
        .unwrap();
    assert!(!plain.status.success());
    assert!(
        marker.exists(),
        "a plain fetch asks the repository's helper"
    );
    std::fs::remove_file(&marker).unwrap();

    assert!(matches!(
        fetch_repo(&SystemRunner::default(), &ours),
        FetchOutcome::Failed { .. }
    ));
    assert!(
        !marker.exists(),
        "the repository's credential helper must not run"
    );
}
