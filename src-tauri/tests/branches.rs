//! The branch reader: real git on temporary repositories the test makes (an
//! "origin" it clones from, branches, a worktree), a fake GitHub CLI for
//! merged pull requests. Never a real repository, never GitHub.

use std::path::Path;
use std::process::Command;
use std::sync::Mutex;

use overlook_lib::core::branches::{Merged, Place, VsGithub};
use overlook_lib::core::policy::{self, Tool};
use overlook_lib::sources::branches::{
    BranchesReading, Fetched, MergedPrs, branch_names, read_repo_branches,
};
use overlook_lib::sources::runner::{Output, RunError, Runner, SystemRunner};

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

fn commit(dir: &Path, msg: &str) {
    git(dir, &["commit", "-q", "--allow-empty", "-m", msg]);
}

/// Real git; gh answers with `gh_reply`. The fake still applies the policy.
struct FakeGh {
    real: SystemRunner,
    gh_reply: Result<Output, RunError>,
    gh_calls: Mutex<Vec<Vec<String>>>,
}

impl FakeGh {
    fn new(gh_reply: Result<Output, RunError>) -> Self {
        Self {
            real: SystemRunner::default(),
            gh_reply,
            gh_calls: Mutex::new(Vec::new()),
        }
    }
}

impl Runner for FakeGh {
    fn run(&self, tool: Tool, cwd: Option<&Path>, args: &[&str]) -> Result<Output, RunError> {
        match tool {
            Tool::Git => self.real.run(tool, cwd, args),
            Tool::Gh => {
                policy::check(tool, args)?;
                self.gh_calls
                    .lock()
                    .unwrap()
                    .push(args.iter().map(|s| s.to_string()).collect());
                self.gh_reply.clone()
            }
        }
    }
}

fn ok(stdout: &str) -> Result<Output, RunError> {
    Ok(Output {
        code: Some(0),
        stdout: stdout.into(),
        stderr: String::new(),
    })
}

/// origin (bare) with main and develop; a clone with:
/// - feature/pushed: pushed, then one more local commit
/// - fix/merged: merged into develop, not main
/// - feat/squashed: squash-merged on "GitHub" (a merged PR with its commit)
/// - wip/local: only on this PC, open in a worktree
/// - old/remote: only on GitHub
///
/// The clone's origin URL then points at github.com (refs stay).
struct Sample {
    _root: tempfile::TempDir,
    clone: std::path::PathBuf,
    worktree: std::path::PathBuf,
    squashed_oid: String,
}

fn sample() -> Sample {
    let root = tempfile::tempdir().unwrap();
    let origin = root.path().join("origin.git");
    let seed = root.path().join("seed");
    std::fs::create_dir_all(&seed).unwrap();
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
    git(&seed, &["init", "-q", "-b", "main"]);
    commit(&seed, "first");
    git(
        &seed,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );
    git(&seed, &["push", "-q", "origin", "main"]);
    git(&seed, &["switch", "-q", "-c", "develop"]);
    commit(&seed, "develop work");
    git(&seed, &["switch", "-q", "-c", "old/remote"]);
    commit(&seed, "old remote work");
    git(&seed, &["push", "-q", "origin", "develop", "old/remote"]);

    let clone = root.path().join("clone");
    git(
        root.path(),
        &[
            "clone",
            "-q",
            origin.to_str().unwrap(),
            clone.to_str().unwrap(),
        ],
    );
    git(&clone, &["switch", "-q", "develop"]);
    // fix/merged: merged into develop (fast-forward), develop pushed.
    git(&clone, &["switch", "-q", "-c", "fix/merged"]);
    commit(&clone, "a fix");
    git(&clone, &["switch", "-q", "develop"]);
    git(&clone, &["merge", "-q", "--ff-only", "fix/merged"]);
    commit(&clone, "develop moves on");
    git(&clone, &["push", "-q", "origin", "develop"]);
    // feature/pushed: pushed with upstream, then one more local commit.
    git(&clone, &["switch", "-q", "-c", "feature/pushed"]);
    commit(&clone, "feature part 1");
    git(&clone, &["push", "-q", "-u", "origin", "feature/pushed"]);
    commit(&clone, "feature part 2");
    // feat/squashed: its own commit; "GitHub" squash-merged it.
    git(&clone, &["switch", "-q", "-c", "feat/squashed", "develop"]);
    commit(&clone, "squashed work");
    let squashed_oid = git(&clone, &["rev-parse", "HEAD"]);
    // wip/local: only here, checked out in a worktree.
    git(&clone, &["switch", "-q", "develop"]);
    git(&clone, &["branch", "wip/local"]);
    let worktree = root.path().join("clone-wip");
    git(
        &clone,
        &[
            "worktree",
            "add",
            "-q",
            worktree.to_str().unwrap(),
            "wip/local",
        ],
    );
    git(&clone, &["fetch", "-q", "origin"]);
    git(
        &clone,
        &[
            "remote",
            "set-url",
            "origin",
            "https://github.com/octo-org/sample.git",
        ],
    );
    Sample {
        _root: root,
        clone,
        worktree,
        squashed_oid,
    }
}

#[test]
fn reads_every_branch_with_where_it_lives_and_whether_its_merged() {
    let s = sample();
    let prs = format!(
        r#"[{{"number":7,"headRefName":"feat/squashed","headRefOid":"{}"}}]"#,
        s.squashed_oid
    );
    let runner = FakeGh::new(ok(&prs));
    let BranchesReading::Ok {
        list,
        fetched,
        merged_prs,
    } = read_repo_branches(&runner, &s.clone, None)
    else {
        panic!("expected a reading");
    };
    assert_eq!(merged_prs, MergedPrs::Read { complete: true });
    assert!(
        matches!(fetched, Fetched::At { .. }),
        "the clone fetched: {fetched:?}"
    );
    assert_eq!(list.unparsed, 0);
    assert_eq!(list.bases.working_name, "develop");
    assert_eq!(list.bases.main_name, "main");
    let get = |n: &str| {
        list.branches
            .iter()
            .find(|b| b.name == n)
            .unwrap_or_else(|| panic!("{n} missing: {:?}", list.branches))
    };

    let pushed = get("feature/pushed");
    assert_eq!(pushed.place, Place::Both);
    assert_eq!(
        pushed.vs_github,
        Some(VsGithub::Tracking {
            ahead: 1,
            behind: 0
        })
    );
    assert_eq!(pushed.merged, Merged::No);
    assert!(!pushed.current);

    let fix = get("fix/merged");
    assert_eq!(fix.place, Place::Local);
    assert_eq!(fix.merged, Merged::ByAncestry);
    assert_eq!(fix.reached_main, Some(false));

    assert_eq!(
        get("feat/squashed").merged,
        Merged::ByPullRequest { number: 7 }
    );

    let wip = get("wip/local");
    assert_eq!(wip.place, Place::Local);
    let wt = wip.worktree.as_deref().expect("open in the worktree");
    assert!(!wip.worktree_missing);
    // Git reports the long path; temporary folders can be short (8.3) names.
    let long = overlook_lib::sources::status::real_path(&s.worktree).unwrap();
    assert!(
        overlook_lib::core::branches::same_folder(wt, &long.to_string_lossy()),
        "{wt} vs {:?}",
        s.worktree
    );

    assert_eq!(get("old/remote").place, Place::Github);
    let develop = get("develop");
    assert_eq!(develop.merged, Merged::Base);
    assert!(develop.current, "checked out in the clone");
    assert_eq!(develop.worktree, None);

    // gh was asked for merged pull requests of the origin repository.
    let calls = runner.gh_calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert!(
        calls[0].windows(2).any(|w| w == ["--state", "merged"]),
        "{calls:?}"
    );
    assert!(
        calls[0]
            .windows(2)
            .any(|w| w == ["--repo", "octo-org/sample"]),
        "{calls:?}"
    );
}

#[test]
fn merged_pull_requests_that_cant_be_read_are_reported_not_hidden() {
    let s = sample();
    let runner = FakeGh::new(Ok(Output {
        code: Some(1),
        stdout: String::new(),
        stderr: "error connecting to api.github.com".into(),
    }));
    let BranchesReading::Ok {
        list, merged_prs, ..
    } = read_repo_branches(&runner, &s.clone, None)
    else {
        panic!("expected a reading");
    };
    match &merged_prs {
        MergedPrs::Failed {
            title,
            action,
            offline,
        } => {
            assert_eq!(title, "Couldn't reach GitHub");
            assert!(action.contains("F5"), "{action}");
            assert!(offline);
        }
        other => panic!("{other:?}"),
    }
    // Without the pull request, the squash-merged branch isn't called merged.
    let sq = list
        .branches
        .iter()
        .find(|b| b.name == "feat/squashed")
        .unwrap();
    assert_eq!(sq.merged, Merged::No);
}

#[test]
fn a_worktree_reads_the_same_branches_and_marks_its_own_checkout() {
    let s = sample();
    let runner = FakeGh::new(ok("[]"));
    let BranchesReading::Ok { list, .. } = read_repo_branches(&runner, &s.worktree, None) else {
        panic!("expected a reading");
    };
    let wip = list
        .branches
        .iter()
        .find(|b| b.name == "wip/local")
        .unwrap();
    assert!(wip.current);
    assert_eq!(wip.worktree, None);
    // The clone's checkout is "another worktree" from here.
    let develop = list.branches.iter().find(|b| b.name == "develop").unwrap();
    assert!(develop.worktree.is_some());
    assert!(!develop.current);
}

#[test]
fn a_worktree_whose_folder_was_deleted_is_marked_missing() {
    let s = sample();
    std::fs::remove_dir_all(&s.worktree).unwrap();
    let runner = FakeGh::new(ok("[]"));
    let BranchesReading::Ok { list, .. } = read_repo_branches(&runner, &s.clone, None) else {
        panic!("expected a reading");
    };
    let wip = list
        .branches
        .iter()
        .find(|b| b.name == "wip/local")
        .unwrap();
    assert!(wip.worktree.is_some());
    assert!(wip.worktree_missing);
}

#[test]
fn no_branch_to_compare_with_says_what_to_do() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "feature/only"]);
    commit(dir.path(), "first");
    let runner = FakeGh::new(ok("[]"));
    match read_repo_branches(&runner, dir.path(), None) {
        BranchesReading::Failed { title, action } => {
            assert!(title.contains("no main, master or develop"), "{title}");
            assert!(action.contains("Fetch"), "{action}");
        }
        other => panic!("{other:?}"),
    }
    // No origin on GitHub: gh isn't asked.
    assert!(runner.gh_calls.lock().unwrap().is_empty());
}

#[test]
fn a_repository_without_github_uses_git_only() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    commit(dir.path(), "first");
    git(dir.path(), &["branch", "topic"]);
    commit(dir.path(), "main moves on");
    let runner = FakeGh::new(ok("[]"));
    let BranchesReading::Ok {
        list,
        merged_prs,
        fetched,
    } = read_repo_branches(&runner, dir.path(), None)
    else {
        panic!("expected a reading");
    };
    assert_eq!(merged_prs, MergedPrs::NotGithub);
    assert_eq!(fetched, Fetched::Never);
    let topic = list.branches.iter().find(|b| b.name == "topic").unwrap();
    assert_eq!(topic.merged, Merged::ByAncestry);
    assert!(runner.gh_calls.lock().unwrap().is_empty());
}

/// Real git, except the full `for-each-ref` answers with `stderr` for its
/// first `fail_times` calls.
struct GitFailsFirst {
    real: SystemRunner,
    stderr: &'static str,
    fail_times: Mutex<u32>,
}

impl Runner for GitFailsFirst {
    fn run(&self, tool: Tool, cwd: Option<&Path>, args: &[&str]) -> Result<Output, RunError> {
        let full = args.first() == Some(&"for-each-ref")
            && args.iter().any(|a| a.contains("ahead-behind"));
        let mut left = self.fail_times.lock().unwrap();
        if tool == Tool::Git && full && *left > 0 {
            *left -= 1;
            return Ok(Output {
                code: Some(128),
                stdout: String::new(),
                stderr: self.stderr.into(),
            });
        }
        drop(left);
        if tool == Tool::Gh {
            return ok("[]");
        }
        self.real.run(tool, cwd, args)
    }
}

#[test]
fn a_base_vanishing_mid_read_is_read_again() {
    let s = sample();
    let runner = GitFailsFirst {
        real: SystemRunner::default(),
        stderr: "fatal: failed to find 'refs/remotes/origin/develop'",
        fail_times: Mutex::new(1),
    };
    assert!(matches!(
        read_repo_branches(&runner, &s.clone, None),
        BranchesReading::Ok { .. }
    ));
    // Twice in a row: says so instead of retrying forever.
    let runner = GitFailsFirst {
        real: SystemRunner::default(),
        stderr: "fatal: failed to find 'refs/remotes/origin/develop'",
        fail_times: Mutex::new(5),
    };
    match read_repo_branches(&runner, &s.clone, None) {
        BranchesReading::Failed { title, action } => {
            assert!(title.contains("changed while it was reading"), "{title}");
            assert!(action.contains("F5"), "{action}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_old_git_says_which_version_is_needed() {
    let s = sample();
    let runner = GitFailsFirst {
        real: SystemRunner::default(),
        stderr: "fatal: unknown field name: ahead-behind:refs/remotes/origin/develop",
        fail_times: Mutex::new(5),
    };
    match read_repo_branches(&runner, &s.clone, None) {
        BranchesReading::Failed { title, action } => {
            assert!(title.contains("Git 2.41"), "{title}");
            assert!(action.contains("winget upgrade Git.Git"), "{action}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_fork_pull_request_with_the_same_branch_name_doesnt_count() {
    let s = sample();
    let prs = format!(
        r#"[{{"number":8,"headRefName":"feat/squashed","headRefOid":"{}","isCrossRepository":true}}]"#,
        s.squashed_oid
    );
    let runner = FakeGh::new(ok(&prs));
    let BranchesReading::Ok { list, .. } = read_repo_branches(&runner, &s.clone, None) else {
        panic!("expected a reading");
    };
    let sq = list
        .branches
        .iter()
        .find(|b| b.name == "feat/squashed")
        .unwrap();
    assert_eq!(sq.merged, Merged::No);
}

#[test]
fn more_merged_pull_requests_than_looked_at_is_reported() {
    let s = sample();
    let many: Vec<String> = (0..201)
        .map(|i| format!(r#"{{"number":{i},"headRefName":"old/{i}","headRefOid":"x{i}"}}"#))
        .collect();
    let runner = FakeGh::new(ok(&format!("[{}]", many.join(","))));
    let BranchesReading::Ok { merged_prs, .. } = read_repo_branches(&runner, &s.clone, None) else {
        panic!("expected a reading");
    };
    assert_eq!(merged_prs, MergedPrs::Read { complete: false });
    let calls = runner.gh_calls.lock().unwrap();
    assert!(
        calls[0].windows(2).any(|w| w == ["--limit", "201"]),
        "{calls:?}"
    );
}

/// Review finding on PR #42: the heavy for-each-ref ran twice per read.
#[test]
fn the_full_branch_listing_runs_once() {
    struct Counting {
        real: SystemRunner,
        full: Mutex<u32>,
    }
    impl Runner for Counting {
        fn run(&self, tool: Tool, cwd: Option<&Path>, args: &[&str]) -> Result<Output, RunError> {
            if tool == Tool::Gh {
                return ok("[]");
            }
            if args.iter().any(|a| a.contains("ahead-behind")) {
                *self.full.lock().unwrap() += 1;
            }
            self.real.run(tool, cwd, args)
        }
    }
    let s = sample();
    let runner = Counting {
        real: SystemRunner::default(),
        full: Mutex::new(0),
    };
    assert!(matches!(
        read_repo_branches(&runner, &s.clone, None),
        BranchesReading::Ok { .. }
    ));
    assert_eq!(*runner.full.lock().unwrap(), 1);
}

#[test]
fn compares_with_the_chosen_working_branch() {
    let s = sample();
    let runner = FakeGh::new(ok("[]"));
    // feature/pushed exists here and on GitHub: GitHub's copy is the base.
    let BranchesReading::Ok { list, .. } =
        read_repo_branches(&runner, &s.clone, Some("feature/pushed"))
    else {
        panic!("expected a reading");
    };
    assert_eq!(list.bases.working_name, "feature/pushed");
    assert_eq!(list.bases.working_ref, "refs/remotes/origin/feature/pushed");
    assert_eq!(list.bases.main_name, "main");
    assert_eq!(list.preferred_missing, None);
    // develop is now just a branch, compared like any other.
    let develop = list
        .branches
        .iter()
        .find(|b| b.name == "develop")
        .expect("develop listed");
    assert!(develop.vs_working.is_some(), "{develop:?}");
}

#[test]
fn a_chosen_branch_that_is_gone_falls_back_to_develop_and_says_so() {
    let s = sample();
    let runner = FakeGh::new(ok("[]"));
    let BranchesReading::Ok { list, .. } = read_repo_branches(&runner, &s.clone, Some("gone"))
    else {
        panic!("expected a reading");
    };
    assert_eq!(list.bases.working_name, "develop");
    assert_eq!(list.preferred_missing.as_deref(), Some("gone"));
}

#[test]
fn lists_branch_names_on_this_pc_and_github() {
    let s = sample();
    let runner = FakeGh::new(ok("[]"));
    let names = branch_names(&runner, &s.clone).unwrap_or_else(|_| panic!("names"));
    assert!(names.local.contains(&"wip/local".to_string()));
    assert!(!names.local.contains(&"old/remote".to_string()));
    assert!(names.github.contains(&"old/remote".to_string()));
    assert!(!names.github.iter().any(|n| n == "HEAD"));
}
