//! Reading repository status from real temporary repositories (with a
//! local bare "remote"), through the real runner and its read-only policy.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use overlook_lib::core::status::Head;
use overlook_lib::sources::runner::SystemRunner;
use overlook_lib::sources::status::{Reading, read_status, read_statuses};

fn git(dir: &Path, args: &[&str]) {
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
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn commit(dir: &Path, file: &str, text: &str) {
    fs::write(dir.join(file), text).unwrap();
    git(dir, &["add", file]);
    git(dir, &["commit", "-q", "-m", file]);
}

/// A bare remote with one commit, and a clone tracking origin/main.
fn clone_with_remote() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let remote = dir.path().join("remote.git");
    fs::create_dir(&remote).unwrap();
    git(&remote, &["init", "-q", "--bare", "-b", "main"]);
    let seed = dir.path().join("seed");
    fs::create_dir(&seed).unwrap();
    git(&seed, &["init", "-q", "-b", "main"]);
    commit(&seed, "a.txt", "one\n");
    git(
        &seed,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(&seed, &["push", "-q", "-u", "origin", "main"]);
    let work = dir.path().join("work");
    git(
        dir.path(),
        &["clone", "-q", remote.to_str().unwrap(), "work"],
    );
    (dir, seed, work)
}

fn ok(reading: Reading) -> overlook_lib::core::status::Status {
    match reading {
        Reading::Ok(s) => s,
        Reading::Failed { title, action } => panic!("{title} / {action}"),
    }
}

#[test]
fn a_clean_branch_tracking_its_upstream() {
    let (_dir, _seed, work) = clone_with_remote();
    let s = ok(read_status(&SystemRunner::default(), &work));
    assert!(
        matches!(&s.head, Head::Branch { name, .. } if name == "main"),
        "{:?}",
        s.head
    );
    let up = s.upstream.clone().expect("upstream");
    assert_eq!(up.name, "origin/main");
    assert_eq!((up.ahead, up.behind, up.gone), (Some(0), Some(0), false));
    assert_eq!(
        (s.staged, s.unstaged, s.untracked_items, s.conflicted),
        (0, 0, 0, 0)
    );
    assert!(s.is_reliable());
}

#[test]
fn ahead_and_behind() {
    let (_dir, seed, work) = clone_with_remote();
    commit(&work, "local.txt", "mine\n");
    commit(&seed, "theirs.txt", "theirs\n");
    git(&seed, &["push", "-q"]);
    git(&work, &["fetch", "-q"]); // test setup only: Overlook never fetches here
    let up = ok(read_status(&SystemRunner::default(), &work))
        .upstream
        .unwrap();
    assert_eq!((up.ahead, up.behind), (Some(1), Some(1)));
}

#[test]
fn counts_changes_stashes_and_conflicts() {
    let (_dir, _seed, work) = clone_with_remote();
    fs::write(work.join("staged.txt"), "s").unwrap();
    git(&work, &["add", "staged.txt"]);
    fs::write(work.join("a.txt"), "changed\n").unwrap();
    fs::write(work.join("new one.txt"), "u").unwrap();
    let s = ok(read_status(&SystemRunner::default(), &work));
    assert_eq!((s.staged, s.unstaged, s.untracked_items), (1, 1, 1));

    git(&work, &["stash", "-q", "-u"]);
    let s = ok(read_status(&SystemRunner::default(), &work));
    assert_eq!(
        (s.staged, s.unstaged, s.untracked_items, s.stashes),
        (0, 0, 0, 1)
    );

    // A merge conflict on a.txt.
    git(&work, &["checkout", "-q", "-b", "other"]);
    commit(&work, "a.txt", "other side\n");
    git(&work, &["checkout", "-q", "main"]);
    commit(&work, "a.txt", "main side\n");
    let merge = Command::new("git")
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(["merge", "-q", "other"])
        .current_dir(&work)
        .output()
        .unwrap();
    assert!(!merge.status.success(), "the merge should conflict");
    let s = ok(read_status(&SystemRunner::default(), &work));
    assert_eq!(s.conflicted, 1);
}

#[test]
fn a_deleted_upstream_is_gone() {
    let (_dir, _seed, work) = clone_with_remote();
    git(&work, &["checkout", "-q", "-b", "feature"]);
    git(&work, &["push", "-q", "-u", "origin", "feature"]);
    git(&work, &["push", "-q", "origin", "--delete", "feature"]);
    git(&work, &["fetch", "-q", "--prune"]);
    let up = ok(read_status(&SystemRunner::default(), &work))
        .upstream
        .unwrap();
    assert!(up.gone);
    assert_eq!((up.ahead, up.behind), (None, None));
}

#[test]
fn a_folder_that_is_no_longer_a_repository() {
    let dir = tempfile::tempdir().unwrap();
    match read_status(&SystemRunner::default(), dir.path()) {
        Reading::Failed { title, action } => {
            assert!(title.contains("isn't a Git repository"), "{title}");
            assert!(action.contains("Scan again"), "{action}");
        }
        Reading::Ok(s) => panic!("{s:?}"),
    }
}

#[test]
fn many_repositories_keep_their_order() {
    let dir = tempfile::tempdir().unwrap();
    let mut repos = Vec::new();
    for i in 0..10 {
        let r = dir.path().join(format!("repo{i}"));
        fs::create_dir(&r).unwrap();
        git(&r, &["init", "-q", "-b", &format!("branch{i}")]);
        commit(&r, "f.txt", "x");
        repos.push(r);
    }
    repos.push(dir.path().join("missing"));
    let readings = read_statuses(&SystemRunner::default(), &repos);
    assert_eq!(readings.len(), 11);
    for (i, r) in readings.iter().take(10).enumerate() {
        match r {
            Reading::Ok(s) => assert!(
                matches!(&s.head, Head::Branch { name, .. } if *name == format!("branch{i}")),
                "{i}: {:?}",
                s.head
            ),
            Reading::Failed { title, .. } => panic!("{i}: {title}"),
        }
    }
    match &readings[10] {
        Reading::Failed { title, action } => {
            assert!(title.contains("isn't there any more"), "{title}");
            assert!(action.contains("Scan again"), "{action}");
        }
        Reading::Ok(s) => panic!("{s:?}"),
    }
}

/// A .git folder git doesn't recognise (here: no HEAD, as after an
/// interrupted clone) is called damaged, not "moved or deleted".
#[test]
fn a_damaged_git_folder_is_called_damaged() {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["objects", "refs", "hooks"] {
        fs::create_dir_all(dir.path().join(".git").join(sub)).unwrap();
    }
    match read_status(&SystemRunner::default(), dir.path()) {
        Reading::Failed { title, action } => {
            assert!(title.contains("looks damaged"), "{title}");
            assert!(action.contains("clone it again"), "{action}");
        }
        Reading::Ok(s) => panic!("{s:?}"),
    }
}

/// Wraps the real runner and records every folder git was run in.
struct Counting {
    inner: SystemRunner,
    cwds: std::sync::Mutex<Vec<PathBuf>>,
}

impl overlook_lib::sources::runner::Runner for Counting {
    fn run(
        &self,
        tool: overlook_lib::core::policy::Tool,
        cwd: Option<&Path>,
        args: &[&str],
    ) -> Result<overlook_lib::sources::runner::Output, overlook_lib::sources::runner::RunError>
    {
        if let Some(dir) = cwd {
            self.cwds.lock().unwrap().push(dir.to_path_buf());
        }
        self.inner.run(tool, cwd, args)
    }
}

/// Review finding on PR #19: the boundary check was lexical, so a junction
/// inside a chosen folder could point git at a repository elsewhere. Paths
/// are now resolved first; an outside target is refused and git never runs
/// for it.
#[test]
fn a_junction_to_an_outside_repository_is_refused_without_running_git() {
    use overlook_lib::sources::status::read_statuses_within;

    let dir = tempfile::tempdir().unwrap();
    let chosen = dir.path().join("chosen");
    let inside = chosen.join("inside");
    let outside = dir.path().join("outside").join("secret");
    for repo in [&inside, &outside] {
        fs::create_dir_all(repo).unwrap();
        git(repo, &["init", "-q", "-b", "main"]);
        commit(repo, "f.txt", "x");
    }
    let link = chosen.join("link");
    let made = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(&link)
        .arg(&outside)
        .output()
        .unwrap();
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stdout)
    );

    let asked: Vec<String> = [
        inside.clone(),
        link.clone(),
        chosen
            .join("inside")
            .join("..")
            .join("..")
            .join("outside")
            .join("secret"),
        chosen.join("missing"),
        PathBuf::from(inside.to_string_lossy().to_uppercase()),
    ]
    .iter()
    .map(|p| p.display().to_string())
    .collect();

    let runner = Counting {
        inner: SystemRunner::default(),
        cwds: std::sync::Mutex::new(Vec::new()),
    };
    let results = read_statuses_within(&runner, std::slice::from_ref(&chosen), &asked);

    // inside: read; link and ".." escape: refused (None); missing: said to be
    // gone (git not run); different letter case: read.
    let ok = |i: usize| matches!(results[i].1, Some(Reading::Ok(_)));
    assert!(ok(0) && ok(4), "{results:?}");
    assert!(
        results[1].1.is_none() && results[2].1.is_none(),
        "{results:?}"
    );
    match &results[3].1 {
        Some(Reading::Failed { title, .. }) => {
            assert!(title.contains("isn't there any more"), "{title}")
        }
        other => panic!("missing path: {other:?}"),
    }
    assert_eq!(
        results[1].0, asked[1],
        "results keep the path that was asked for"
    );

    let outside_real = fs::canonicalize(&outside).unwrap();
    for cwd in runner.cwds.lock().unwrap().iter() {
        let real = fs::canonicalize(cwd).unwrap();
        assert!(
            real != outside_real,
            "git ran in the outside repository: {cwd:?}"
        );
    }
    assert_eq!(
        runner.cwds.lock().unwrap().len(),
        2,
        "git ran only for the two inside paths"
    );
}
