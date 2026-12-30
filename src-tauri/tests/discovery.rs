//! Repository discovery against a real folder tree made here.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use overlook_lib::core::discovery::RepoKind;
use overlook_lib::sources::discovery::{scan_folder, scan_folder_with, scan_folders};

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
///   a/b/c/d/repo5/   repo, depth 5 (the limit)
///   a/b/c/d/e/deep/  repo, depth 6: too deep
///   vendor/lib/      repo inside vendor: searched, reported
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
    repo(&r.join("a").join("b").join("c").join("d").join("repo5"));
    repo(&r.join("a/b/c/d/e/deep"));
    repo(&r.join("vendor").join("lib"));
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
        vec![
            ".dotfiles",
            "a/b/c/d/repo5",
            "app1",
            "build",
            "group/app2",
            "vendor/lib"
        ]
    );
    assert!(scan.problems.is_empty(), "{:?}", scan.problems);
    assert!(scan.truncated.is_empty());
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

/// Decision 13: worktrees fold into their repository. The scan records a
/// worktree's main repository and how many worktrees a repository has,
/// including ones outside the chosen folders.
#[test]
fn worktrees_know_their_repository_and_repositories_count_them() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let main = dir.path().join("app");
    repo(&main);
    fs::write(main.join("a.txt"), "x").unwrap();
    git(&main, &["add", "a.txt"]);
    git(&main, &["commit", "-q", "-m", "first"]);
    git(
        &main,
        &["worktree", "add", "-q", "../app-feature", "-b", "feature"],
    );
    let elsewhere = outside.path().join("app-elsewhere");
    git(
        &main,
        &[
            "worktree",
            "add",
            "-q",
            elsewhere.to_str().unwrap(),
            "-b",
            "other",
        ],
    );

    let scan = scan_folder(dir.path());
    let app = scan.repos.iter().find(|r| r.name == "app").unwrap();
    assert_eq!(app.worktrees, 2, "both worktrees, wherever they are");
    assert_eq!(app.main, None);
    let wt = scan.repos.iter().find(|r| r.name == "app-feature").unwrap();
    assert_eq!(wt.worktrees, 0);
    let main_of = wt.main.as_ref().expect("the worktree's repository");
    // The same folder string the screen compares (slashes and case aside),
    // with no disk resolution.
    let key = |p: &Path| p.to_string_lossy().replace('\\', "/").to_lowercase();
    assert_eq!(key(main_of), key(&app.path));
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
    assert_eq!(scan.repos.len(), 6, "the other folder is still scanned");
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

#[test]
fn a_huge_folder_stops_early_and_says_which() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..30 {
        fs::create_dir_all(dir.path().join(format!("folder{i:02}"))).unwrap();
    }
    repo(&dir.path().join("zz-last"));
    let scan = scan_folder_with(dir.path(), 10);
    assert_eq!(scan.truncated, vec![dir.path().to_path_buf()]);
    assert!(
        scan.repos.is_empty(),
        "the repo past the cap wasn't reached"
    );
    assert!(scan_folder(dir.path()).truncated.is_empty());
}

#[test]
fn linked_repositories_and_bare_ones() {
    let dir = tempfile::tempdir().unwrap();
    // A working folder whose .git file points into another repo's modules/.
    let linked = dir.path().join("linked");
    fs::create_dir_all(&linked).unwrap();
    fs::write(
        linked.join(".git"),
        "gitdir: ../store/.git/modules/linked
",
    )
    .unwrap();
    // A bare repository: not listed, and its object folders aren't walked.
    let bare = dir.path().join("server.git");
    fs::create_dir_all(&bare).unwrap();
    git(&bare, &["init", "-q", "--bare"]);
    repo(&bare.join("objects").join("not-a-real-repo"));

    let scan = scan_folder(dir.path());
    let kinds: Vec<(String, RepoKind)> = scan
        .repos
        .iter()
        .map(|r| (r.name.clone(), r.kind))
        .collect();
    assert_eq!(kinds, vec![("linked".to_string(), RepoKind::Linked)]);
}

#[test]
fn names_with_spaces_and_other_alphabets() {
    let dir = tempfile::tempdir().unwrap();
    repo(&dir.path().join("client work").join("café app"));
    repo(&dir.path().join("مشروع"));
    let scan = scan_folder(dir.path());
    let mut names: Vec<String> = scan.repos.iter().map(|r| r.name.clone()).collect();
    names.sort();
    assert_eq!(names, vec!["café app".to_string(), "مشروع".to_string()]);
}

/// A `.git` that is a junction to a git folder kept elsewhere is a
/// repository (Linked), and its working folder isn't walked.
#[test]
fn a_git_junction_is_a_linked_repository() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("store");
    repo(&store);
    let work = dir.path().join("work");
    fs::create_dir_all(work.join("sub")).unwrap();
    repo(&work.join("sub").join("inner"));
    let out = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(work.join(".git"))
        .arg(store.join(".git"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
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
            ("store".to_string(), RepoKind::Main),
            ("work".to_string(), RepoKind::Linked)
        ]
    );
}
