//! The commit graph reader on temporary repositories the test makes. Never a
//! real repository, never GitHub.

use std::path::Path;
use std::process::Command;

use overlook_lib::core::graph::{RefKind, log_args};
use overlook_lib::core::policy::{self, Tool};
use overlook_lib::sources::graph::{GraphReading, read_graph};
use overlook_lib::sources::last_fetch::{Fetched, last_fetched};
use overlook_lib::sources::runner::{Output, RunError, Runner, SystemRunner};

fn git(dir: &Path, args: &[&str]) {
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
}

fn commit(dir: &Path, msg: &str) {
    git(dir, &["commit", "-q", "--allow-empty", "-m", msg]);
}

/// Real git, but every command must pass the read-only policy first.
struct Checked(SystemRunner);

impl Runner for Checked {
    fn run(&self, tool: Tool, cwd: Option<&Path>, args: &[&str]) -> Result<Output, RunError> {
        policy::check(tool, args)?;
        self.0.run(tool, cwd, args)
    }
}

fn runner() -> Checked {
    Checked(SystemRunner::default())
}

fn ok(reading: GraphReading) -> overlook_lib::core::graph::Graph {
    match reading {
        GraphReading::Ok(g) => g,
        GraphReading::Failed { title, action } => panic!("{title}: {action}"),
    }
}

#[test]
fn policy_accepts_what_the_reader_runs() {
    let oid = "0123456789abcdef0123456789abcdef01234567";
    for head in [Some(oid), None] {
        let args = log_args(300, head);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        assert!(policy::check(Tool::Git, &args).is_ok(), "{args:?}");
    }
    // What the reader asks to find HEAD's commit.
    assert!(
        policy::check(
            Tool::Git,
            &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"]
        )
        .is_ok()
    );
}

#[test]
fn a_linear_history_is_one_lane_newest_first() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    for m in ["one", "two", "three"] {
        commit(dir.path(), m);
    }
    let g = ok(read_graph(&runner(), dir.path(), 300));
    let subjects: Vec<&str> = g.commits.iter().map(|c| c.subject.as_str()).collect();
    assert_eq!(subjects, ["three", "two", "one"]);
    assert!(g.commits.iter().all(|c| c.lane == 0 && !c.merge));
    assert_eq!(g.width, 1);
    assert!(!g.more);
    assert_eq!(g.unparsed, 0);
    // HEAD names the checked-out branch.
    assert!(
        g.commits[0]
            .refs
            .iter()
            .any(|r| r.kind == RefKind::Head && r.name.contains("main")),
        "{:?}",
        g.commits[0].refs
    );
}

#[test]
fn a_merged_branch_joins_back_and_github_and_tags_are_labelled() {
    let root = tempfile::tempdir().unwrap();
    let origin = root.path().join("origin.git");
    let repo = root.path().join("repo");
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
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    commit(&repo, "base");
    git(&repo, &["switch", "-q", "-c", "feature/x"]);
    commit(&repo, "feature work");
    git(&repo, &["switch", "-q", "main"]);
    commit(&repo, "main moves on");
    git(
        &repo,
        &["merge", "-q", "--no-ff", "-m", "merge feature", "feature/x"],
    );
    git(&repo, &["tag", "v1"]);
    git(
        &repo,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );
    git(&repo, &["push", "-q", "origin", "main", "feature/x"]);
    git(&repo, &["fetch", "-q", "origin"]);

    let g = ok(read_graph(&runner(), &repo, 300));
    let by = |s: &str| g.commits.iter().find(|c| c.subject == s).unwrap();
    let merge = by("merge feature");
    assert!(merge.merge);
    assert_eq!(merge.parents.len(), 2);
    assert!(g.width >= 2, "the branch takes a second lane");
    // The feature commit sits on another lane than main's line.
    assert_ne!(by("feature work").lane, by("main moves on").lane);
    let kinds = |s: &str| by(s).refs.iter().map(|r| r.kind).collect::<Vec<_>>();
    assert!(kinds("merge feature").contains(&RefKind::Tag));
    assert!(kinds("merge feature").contains(&RefKind::Github));
    assert!(kinds("feature work").contains(&RefKind::Local));
    assert!(kinds("feature work").contains(&RefKind::Github));
}

/// Review of PR #57: work committed on a detached HEAD belongs to no branch
/// but must still be drawn.
#[test]
fn a_commit_made_on_a_detached_head_is_drawn() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    commit(dir.path(), "on main");
    git(dir.path(), &["switch", "-q", "--detach"]);
    commit(dir.path(), "detached work");
    let g = ok(read_graph(&runner(), dir.path(), 300));
    let subjects: Vec<&str> = g.commits.iter().map(|c| c.subject.as_str()).collect();
    assert!(subjects.contains(&"detached work"), "{subjects:?}");
    assert!(subjects.contains(&"on main"), "{subjects:?}");
}

#[test]
fn a_window_smaller_than_the_history_says_there_is_more() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    for i in 0..5 {
        commit(dir.path(), &format!("c{i}"));
    }
    let g = ok(read_graph(&runner(), dir.path(), 3));
    assert_eq!(g.commits.len(), 3);
    assert!(g.more);
    // The last row's lane continues past the bottom (its parent isn't shown).
    let last = g.commits.last().unwrap();
    assert!(
        last.lines.iter().any(|l| l.from == last.lane),
        "{:?}",
        last.lines
    );
}

#[test]
fn an_empty_repository_has_nothing_to_draw() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    let g = ok(read_graph(&runner(), dir.path(), 300));
    assert!(g.commits.is_empty());
    assert!(!g.more);
}

#[test]
fn a_folder_that_isnt_a_repository_says_what_to_do() {
    let outer = tempfile::tempdir().unwrap();
    let dir = outer.path().join("plain");
    std::fs::create_dir_all(&dir).unwrap();
    // Stop git looking above the folder for a repository.
    let runner = Checked(SystemRunner::default());
    match read_graph(&runner, &dir, 300) {
        GraphReading::Failed { title, action } => {
            assert!(!title.is_empty());
            assert!(action.contains("F5"), "{action}");
        }
        GraphReading::Ok(g) => panic!("not a repository: {g:?}"),
    }
}

#[test]
fn a_missing_folder_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let gone = dir.path().join("gone");
    match read_graph(&runner(), &gone, 300) {
        GraphReading::Failed { title, .. } => assert!(title.contains("isn't there"), "{title}"),
        GraphReading::Ok(_) => panic!("missing folder"),
    }
}

/// Review finding on PR #59: a top-level `head` file or folder (any case on
/// Windows) made `git log … HEAD` ambiguous, so every read failed.
#[test]
fn a_top_level_head_file_or_folder_doesnt_break_the_graph() {
    for make in ["folder", "file"] {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "-q", "-b", "main"]);
        commit(dir.path(), "first");
        if make == "folder" {
            std::fs::create_dir(dir.path().join("Head")).unwrap();
            std::fs::write(dir.path().join("Head").join("partial.html"), "x").unwrap();
        } else {
            std::fs::write(dir.path().join("head"), "x").unwrap();
        }
        git(dir.path(), &["switch", "-q", "--detach"]);
        commit(dir.path(), "detached work");
        let g = ok(read_graph(&runner(), dir.path(), 300));
        let subjects: Vec<&str> = g.commits.iter().map(|c| c.subject.as_str()).collect();
        assert!(subjects.contains(&"detached work"), "{make}: {subjects:?}");
        // HEAD is still labelled.
        assert!(
            g.commits[0].refs.iter().any(|r| r.kind == RefKind::Head),
            "{make}: {:?}",
            g.commits[0].refs
        );
    }
}

#[test]
fn an_unborn_head_still_draws_the_other_branches() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    commit(dir.path(), "on main");
    // A new branch with no commits yet, checked out.
    git(dir.path(), &["switch", "-q", "--orphan", "fresh"]);
    let g = ok(read_graph(&runner(), dir.path(), 300));
    let subjects: Vec<&str> = g.commits.iter().map(|c| c.subject.as_str()).collect();
    assert_eq!(subjects, vec!["on main"]);
}

#[test]
fn a_head_that_isnt_a_commit_draws_the_branches() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    commit(dir.path(), "on main");
    // HEAD pointing at a tree object (only a hand-edited repository does
    // this): `HEAD^{commit}` refuses it, so only the branches are drawn.
    let tree = String::from_utf8(
        Command::new("git")
            .args(["rev-parse", "HEAD^{tree}"])
            .current_dir(dir.path())
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    std::fs::write(
        dir.path().join(".git").join("HEAD"),
        format!("{}\n", tree.trim()),
    )
    .unwrap();
    // Must read (review of PR #59): a failure here would mean a non-commit
    // HEAD reached `git log`.
    match read_graph(&runner(), dir.path(), 300) {
        GraphReading::Ok(g) => {
            let subjects: Vec<&str> = g.commits.iter().map(|c| c.subject.as_str()).collect();
            assert!(subjects.contains(&"on main"), "{subjects:?}");
        }
        other => panic!("expected the branches to be drawn: {other:?}"),
    }
}

#[test]
fn a_path_with_spaces_and_other_alphabets_reads() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("my repos é ü 日本");
    std::fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    commit(&repo, "first");
    commit(&repo, "second");
    let g = ok(read_graph(&runner(), &repo, 300));
    assert_eq!(g.commits.len(), 2);
}

/// Issue #62: the graph says how old its GitHub copies are, from the same
/// FETCH_HEAD time as Branches.
#[test]
fn the_last_fetch_is_never_then_a_time() {
    let root = tempfile::tempdir().unwrap();
    let origin = root.path().join("origin");
    let repo = root.path().join("repo");
    std::fs::create_dir_all(&origin).unwrap();
    git(&origin, &["init", "-q", "-b", "main"]);
    commit(&origin, "base");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    assert_eq!(last_fetched(&runner(), &repo), Fetched::Never);
    git(
        &repo,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );
    git(&repo, &["fetch", "-q", "origin"]);
    assert!(
        matches!(last_fetched(&runner(), &repo), Fetched::At { at } if at > 0),
        "{:?}",
        last_fetched(&runner(), &repo)
    );
    // Not a repository: can't be told.
    let plain = root.path().join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    assert_eq!(last_fetched(&runner(), &plain), Fetched::Unknown);
}
