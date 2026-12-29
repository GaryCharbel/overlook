//! Repository discovery against a real folder tree made here.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use overlook_lib::core::discovery::RepoKind;
use overlook_lib::sources::discovery::{scan_folder, scan_folders};

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git must be installed to run these tests");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn repo(path: &Path) {
    fs::create_dir_all(path).unwrap();
    git(path, &["init", "-q", "-b", "main"]);
}

fn names(scan: &overlook_lib::sources::discovery::Scan, root: &Path) -> Vec<String> {
    scan.repos
        .iter()
        .map(|r| {
            r.path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect()
}

/// root/
///   app1/            repo (with nested/ repo inside: not reported)
///   group/app2/      repo, depth 2
///   a/b/repo3/       repo, depth 3 (the limit)
///   a/b/c/deep/      repo, depth 4: too deep
///   node_modules/pkg repo inside a skipped folder: not reported
///   build/           a repo named like a skipped folder: reported
///   .dotfiles/       a hidden repo: reported
///   .cache/inner/    repo inside a hidden folder: not reported
///   weird/           folder with a junk .git file: not a repo
fn tree() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    repo(&r.join("app1"));
    repo(&r.join("app1").join("nested"));
    repo(&r.join("group").join("app2"));
    repo(&r.join("a").join("b").join("repo3"));
    repo(&r.join("a").join("b").join("c").join("deep"));
    repo(&r.join("node_modules").join("pkg"));
    repo(&r.join("build"));
    repo(&r.join(".dotfiles"));
    repo(&r.join(".cache").join("inner"));
    fs::create_dir_all(r.join("weird")).unwrap();
    fs::write(r.join("weird").join(".git"), "not a git file").unwrap();
    dir
}

#[test]
fn finds_repositories_by_the_rules() {
    let dir = tree();
    let scan = scan_folder(dir.path());
    assert_eq!(
        names(&scan, dir.path()),
        vec![".dotfiles", "a/b/repo3", "app1", "build", "group/app2"]
    );
    assert!(scan.problems.is_empty(), "{:?}", scan.problems);
    assert!(!scan.truncated);
    let app1 = scan.repos.iter().find(|r| r.name == "app1").unwrap();
    assert_eq!(app1.kind, RepoKind::Main);
    assert_eq!(app1.folder, dir.path());
}

#[test]
fn a_chosen_folder_that_is_itself_a_repository() {
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    let scan = scan_folder(dir.path());
    assert_eq!(scan.repos.len(), 1);
    assert_eq!(scan.repos[0].path, dir.path());
}

#[test]
fn worktrees_are_reported_as_worktrees() {
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("app");
    repo(&main);
    fs::write(main.join("a.txt"), "x").unwrap();
    git(&main, &["add", "a.txt"]);
    git(&main, &["commit", "-q", "-m", "first"]);
    git(
        &main,
        &["worktree", "add", "-q", "../app-feature", "-b", "feature"],
    );

    let scan = scan_folder(dir.path());
    let kinds: Vec<(String, RepoKind)> = scan
        .repos
        .iter()
        .map(|r| (r.name.clone(), r.kind))
        .collect();
    assert_eq!(
        kinds,
        vec![
            ("app".to_string(), RepoKind::Main),
            ("app-feature".to_string(), RepoKind::Worktree)
        ]
    );
}

/// A junction pointing back up the tree must not loop or duplicate.
#[test]
fn junctions_are_not_followed() {
    let dir = tempfile::tempdir().unwrap();
    repo(&dir.path().join("app"));
    let link = dir.path().join("loop");
    let out = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(&link)
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );

    let scan = scan_folder(dir.path());
    assert_eq!(names(&scan, dir.path()), vec!["app"]);
}

#[test]
fn a_missing_folder_is_reported_not_ignored() {
    let dir = tree();
    let gone: PathBuf = dir.path().join("does-not-exist");
    let scan = scan_folders(&[dir.path().to_path_buf(), gone.clone()]);
    assert_eq!(scan.repos.len(), 5, "the other folder is still scanned");
    assert_eq!(scan.problems.len(), 1, "{:?}", scan.problems);
    assert_eq!(scan.problems[0].path, gone);
}

#[test]
fn results_from_several_folders_are_merged_and_sorted() {
    let one = tempfile::tempdir().unwrap();
    let two = tempfile::tempdir().unwrap();
    repo(&one.path().join("zeta"));
    repo(&two.path().join("alpha"));
    let scan = scan_folders(&[one.path().to_path_buf(), two.path().to_path_buf()]);
    assert_eq!(scan.repos.len(), 2);
    let mut sorted = scan.repos.clone();
    sorted.sort_by_key(|r| r.path.to_string_lossy().to_lowercase());
    assert_eq!(scan.repos, sorted);
    assert_eq!(
        scan.repos
            .iter()
            .find(|r| r.name == "alpha")
            .unwrap()
            .folder,
        two.path()
    );
}
