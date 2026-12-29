//! Branches and where they live. Pure: reads what one
//! `git for-each-ref --format=<branch_format(bases)> refs/heads refs/remotes/origin`
//! prints, plus the repository's merged pull requests, and decides for every
//! branch: on this PC, on GitHub or both; merged into the working branch (by
//! Git ancestry or a merged pull request); reached main; ahead/behind; last
//! commit; checked out in another worktree.
//!
//! "GitHub" means the remote-tracking branch `origin/<name>` as of the last
//! fetch. Anything that can't be told is None, never "merged" or "in sync".

use serde::{Deserialize, Serialize};

/// The branches everything is compared with. `working` is where work is
/// merged first (develop when the repository has one), `main` is what is
/// live. Both are full ref names (`refs/remotes/origin/develop` or
/// `refs/heads/develop`) that exist in the repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bases {
    /// Short name shown to the user ("develop").
    pub working_name: String,
    pub working_ref: String,
    pub main_name: String,
    pub main_ref: String,
}

impl Bases {
    pub fn same(&self) -> bool {
        self.working_ref == self.main_ref
    }
}

/// Picks the working and main branches from the branch names that exist.
/// `local` and `github` are short names (`develop`, `main`); `origin_head`
/// is what `origin/HEAD` points to, if known (`main`). GitHub's copy is
/// preferred: merges land there first.
/// Working: develop, else the default branch. Main: main, else master,
/// else the default branch. None when the repository has none of them.
pub fn choose_bases(local: &[&str], github: &[&str], origin_head: Option<&str>) -> Option<Bases> {
    let find = |name: &str| -> Option<String> {
        if github.contains(&name) {
            Some(format!("refs/remotes/origin/{name}"))
        } else if local.contains(&name) {
            Some(format!("refs/heads/{name}"))
        } else {
            None
        }
    };
    let pick = |names: &[&str]| -> Option<(String, String)> {
        names
            .iter()
            .find_map(|n| find(n).map(|r| ((*n).to_string(), r)))
    };
    let default = origin_head.filter(|h| find(h).is_some());
    let main = match default {
        Some(d) => pick(&["main", "master", d]),
        None => pick(&["main", "master"]),
    }?;
    let working = pick(&["develop"]).unwrap_or_else(|| main.clone());
    Some(Bases {
        working_name: working.0,
        working_ref: working.1,
        main_name: main.0,
        main_ref: main.1,
    })
}

/// The `--format` for `git for-each-ref`: NUL-separated fields, one ref per
/// line. Ahead/behind against main is asked only when it differs from the
/// working branch.
pub fn branch_format(bases: &Bases) -> String {
    let mut f = String::from(
        "%(refname)%00%(objectname)%00%(upstream)%00%(upstream:track,nobracket)%00\
         %(committerdate:unix)%00%(authorname)%00%(contents:subject)%00%(worktreepath)%00",
    );
    f.push_str(&format!("%(ahead-behind:{})", bases.working_ref));
    if !bases.same() {
        f.push_str(&format!("%00%(ahead-behind:{})", bases.main_ref));
    }
    f
}

/// A pull request GitHub says was merged, for squash-merge detection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergedPr {
    pub number: u64,
    /// The branch it came from.
    pub head: String,
    /// The branch's last commit when it was merged.
    pub head_oid: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MergedPrJson {
    number: u64,
    #[serde(default)]
    head_ref_name: Option<String>,
    #[serde(default)]
    head_ref_oid: Option<String>,
}

/// Reads `gh pr list --state merged --json number,headRefName,headRefOid`.
/// Entries without a branch name or commit are skipped (they can't match).
pub fn parse_merged_prs(stdout: &str) -> Result<Vec<MergedPr>, String> {
    let raw: Vec<MergedPrJson> = serde_json::from_str(stdout).map_err(|e| {
        format!("GitHub's list of merged pull requests wasn't in the expected form ({e})")
    })?;
    Ok(raw
        .into_iter()
        .filter_map(|p| {
            let head = p.head_ref_name.filter(|h| !h.is_empty())?;
            let head_oid = p.head_ref_oid.filter(|o| !o.is_empty())?;
            Some(MergedPr {
                number: p.number,
                head,
                head_oid,
            })
        })
        .collect())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Place {
    /// Only on this PC.
    Local,
    /// Only on GitHub (as of the last fetch).
    Github,
    /// On both.
    Both,
}

/// How it stands against the working branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Merged {
    /// It is the working or main branch itself.
    Base,
    /// Every commit is in the working branch.
    ByAncestry,
    /// Its pull request was merged with exactly this last commit (catches
    /// squash and rebase merges, which Git can't see).
    ByPullRequest { number: u64 },
    /// Its pull request was merged, but it has commits made since.
    PullRequestThenMore { number: u64 },
    /// Has commits the working branch doesn't.
    No,
    /// Couldn't be told.
    Unknown,
}

/// Ahead/behind a branch: commits here not there, and there not here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct AheadBehind {
    pub ahead: u32,
    pub behind: u32,
}

/// Its local copy against GitHub's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum VsGithub {
    /// Tracks `origin/<same name>`; ahead/behind it.
    Tracking { ahead: u32, behind: u32 },
    /// Tracked a GitHub branch that has since been deleted (and pruned).
    Gone,
    /// Exists on both but the local one doesn't track GitHub's (or tracks
    /// another branch): how they compare isn't known.
    NotTracking,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LastCommit {
    /// Unix seconds; None if Git didn't say.
    pub at: Option<u64>,
    pub author: String,
    pub subject: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Branch {
    pub name: String,
    pub place: Place,
    /// Local branches only.
    pub vs_github: Option<VsGithub>,
    /// Checked out in the folder being read.
    pub current: bool,
    /// Checked out in another worktree: its folder.
    pub worktree: Option<String>,
    pub merged: Merged,
    /// Every commit has reached main. None when working = main, for the
    /// bases themselves, or when unknown.
    pub reached_main: Option<bool>,
    /// Against the working branch; None for the bases or when unknown.
    pub vs_working: Option<AheadBehind>,
    pub last_commit: LastCommit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchList {
    pub bases: Bases,
    /// Newest commit first.
    pub branches: Vec<Branch>,
    /// Lines Git printed that couldn't be read (never silently dropped).
    pub unparsed: u32,
}

struct Raw<'a> {
    oid: &'a str,
    upstream: &'a str,
    track: &'a str,
    at: Option<u64>,
    author: &'a str,
    subject: &'a str,
    worktree: &'a str,
    vs_working: Option<AheadBehind>,
    vs_main: Option<AheadBehind>,
}

fn ahead_behind(field: &str) -> Option<AheadBehind> {
    let mut it = field.split_whitespace();
    let ahead = it.next()?.parse().ok()?;
    let behind = it.next()?.parse().ok()?;
    if it.next().is_some() {
        return None;
    }
    Some(AheadBehind { ahead, behind })
}

/// `ahead 1, behind 2` / `ahead 1` / `behind 2` / `gone` / `` (in sync).
fn parse_track(track: &str) -> Option<VsGithub> {
    let t = track.trim();
    if t == "gone" {
        return Some(VsGithub::Gone);
    }
    let (mut ahead, mut behind) = (0, 0);
    for part in t.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (word, n) = part.split_once(' ')?;
        let n: u32 = n.trim().parse().ok()?;
        match word {
            "ahead" => ahead = n,
            "behind" => behind = n,
            _ => return None,
        }
    }
    Some(VsGithub::Tracking { ahead, behind })
}

/// Same folder? Windows paths, in any slash style or letter case.
pub fn same_folder(a: &str, b: &str) -> bool {
    let norm = |p: &str| {
        p.trim()
            .trim_end_matches(['/', '\\'])
            .replace('\\', "/")
            .to_ascii_lowercase()
    };
    !a.trim().is_empty() && norm(a) == norm(b)
}

/// Reads `git for-each-ref --format=<branch_format(bases)>` output.
/// `this_folder` is the worktree being read, so its own checkout isn't
/// reported as "open in another worktree".
pub fn read_branches(
    stdout: &str,
    bases: &Bases,
    merged_prs: &[MergedPr],
    this_folder: &str,
) -> BranchList {
    let fields_expected = if bases.same() { 9 } else { 10 };
    let mut local: Vec<(String, Raw)> = Vec::new();
    let mut github: Vec<(String, Raw)> = Vec::new();
    let mut unparsed = 0;
    for line in stdout.lines().filter(|l| !l.trim().is_empty()) {
        let f: Vec<&str> = line.split('\0').collect();
        if f.len() != fields_expected {
            unparsed += 1;
            continue;
        }
        let raw = Raw {
            oid: f[1],
            upstream: f[2],
            track: f[3],
            at: f[4].trim().parse().ok(),
            author: f[5],
            subject: f[6],
            worktree: f[7],
            vs_working: ahead_behind(f[8]),
            vs_main: if bases.same() {
                ahead_behind(f[8])
            } else {
                ahead_behind(f[9])
            },
        };
        if let Some(name) = f[0].strip_prefix("refs/heads/") {
            local.push((name.to_string(), raw));
        } else if let Some(name) = f[0].strip_prefix("refs/remotes/origin/") {
            // origin/HEAD only points at the default branch.
            if name != "HEAD" {
                github.push((name.to_string(), raw));
            }
        } else {
            unparsed += 1;
        }
    }

    let mut names: Vec<&String> = local.iter().map(|(n, _)| n).collect();
    for (n, _) in &github {
        if !names.contains(&n) {
            names.push(n);
        }
    }

    let mut branches: Vec<Branch> = names
        .into_iter()
        .map(|name| {
            let l = local.iter().find(|(n, _)| n == name).map(|(_, r)| r);
            let g = github.iter().find(|(n, _)| n == name).map(|(_, r)| r);
            let place = match (l, g) {
                (Some(_), Some(_)) => Place::Both,
                (Some(_), None) => Place::Local,
                _ => Place::Github,
            };
            // The copy whose commits count: this PC's when there is one
            // (that's where unpushed work is), otherwise GitHub's.
            let tip = l.or(g).expect("a name comes from local or github");
            let vs_github = l.map(|l| {
                if l.upstream == format!("refs/remotes/origin/{name}") || l.track.trim() == "gone" {
                    parse_track(l.track).unwrap_or(VsGithub::NotTracking)
                } else {
                    VsGithub::NotTracking
                }
            });
            let is_base = *name == bases.working_name || *name == bases.main_name;
            let merged = if is_base {
                Merged::Base
            } else {
                let pr = merged_prs.iter().find(|p| p.head == *name);
                match (tip.vs_working, pr) {
                    (Some(ab), _) if ab.ahead == 0 => Merged::ByAncestry,
                    (_, Some(p)) if p.head_oid.eq_ignore_ascii_case(tip.oid) => {
                        Merged::ByPullRequest { number: p.number }
                    }
                    (_, Some(p)) => Merged::PullRequestThenMore { number: p.number },
                    (Some(_), None) => Merged::No,
                    (None, None) => Merged::Unknown,
                }
            };
            let reached_main = if is_base || bases.same() {
                None
            } else {
                match (&merged, tip.vs_main) {
                    (Merged::ByPullRequest { .. }, _) => None,
                    (_, Some(ab)) => Some(ab.ahead == 0),
                    (_, None) => None,
                }
            };
            let worktree = l
                .map(|l| l.worktree)
                .filter(|w| !w.trim().is_empty() && !same_folder(w, this_folder))
                .map(str::to_string);
            let current = l.is_some_and(|l| same_folder(l.worktree, this_folder));
            Branch {
                name: name.clone(),
                place,
                vs_github,
                current,
                worktree,
                merged,
                reached_main,
                vs_working: if is_base { None } else { tip.vs_working },
                last_commit: LastCommit {
                    at: tip.at,
                    author: tip.author.to_string(),
                    subject: tip.subject.to_string(),
                },
            }
        })
        .collect();
    branches.sort_by(|a, b| {
        b.last_commit
            .at
            .cmp(&a.last_commit.at)
            .then(a.name.cmp(&b.name))
    });
    BranchList {
        bases: bases.clone(),
        branches,
        unparsed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev_bases() -> Bases {
        choose_bases(&["develop", "main"], &["develop", "main"], Some("main")).unwrap()
    }

    /// One for-each-ref line with the fields in order.
    #[allow(clippy::too_many_arguments)]
    fn line(
        refname: &str,
        oid: &str,
        upstream: &str,
        track: &str,
        at: &str,
        worktree: &str,
        vs_working: &str,
        vs_main: Option<&str>,
    ) -> String {
        let mut f = vec![
            refname,
            oid,
            upstream,
            track,
            at,
            "Octo Cat",
            "Do a thing",
            worktree,
            vs_working,
        ];
        if let Some(m) = vs_main {
            f.push(m);
        }
        f.join("\0")
    }

    const HERE: &str = "C:\\Sample\\app";

    #[test]
    fn chooses_develop_then_the_default_branch() {
        let b = dev_bases();
        assert_eq!(
            (b.working_name.as_str(), b.working_ref.as_str()),
            ("develop", "refs/remotes/origin/develop")
        );
        assert_eq!(
            (b.main_name.as_str(), b.main_ref.as_str()),
            ("main", "refs/remotes/origin/main")
        );
        // No develop: working = main.
        let b = choose_bases(&["main"], &["main"], Some("main")).unwrap();
        assert!(b.same());
        // Only local develop: still used, as a local ref.
        let b = choose_bases(&["develop", "master"], &["master"], None).unwrap();
        assert_eq!(b.working_ref, "refs/heads/develop");
        assert_eq!(b.main_name, "master");
        // An unusual default branch.
        let b = choose_bases(&["trunk"], &["trunk"], Some("trunk")).unwrap();
        assert_eq!(b.main_name, "trunk");
        // Nothing to compare with.
        assert_eq!(choose_bases(&["feature/x"], &[], None), None);
        // origin/HEAD pointing at a branch that doesn't exist is ignored.
        assert_eq!(choose_bases(&["feature/x"], &[], Some("gone")), None);
    }

    #[test]
    fn format_asks_for_main_only_when_it_differs() {
        let f = branch_format(&dev_bases());
        assert!(f.contains("%(ahead-behind:refs/remotes/origin/develop)"));
        assert!(f.contains("%(ahead-behind:refs/remotes/origin/main)"));
        let same = choose_bases(&["main"], &["main"], None).unwrap();
        assert_eq!(branch_format(&same).matches("ahead-behind").count(), 1);
    }

    #[test]
    fn where_each_branch_lives_and_how_it_compares() {
        let out = [
            line(
                "refs/heads/develop",
                "d1",
                "refs/remotes/origin/develop",
                "",
                "300",
                HERE,
                "0 0",
                Some("4 0"),
            ),
            line(
                "refs/remotes/origin/develop",
                "d1",
                "",
                "",
                "300",
                "",
                "0 0",
                Some("4 0"),
            ),
            line(
                "refs/remotes/origin/main",
                "m1",
                "",
                "",
                "100",
                "",
                "0 4",
                Some("0 0"),
            ),
            line(
                "refs/remotes/origin/HEAD",
                "m1",
                "",
                "",
                "100",
                "",
                "0 4",
                Some("0 0"),
            ),
            // On both, ahead of GitHub by 2, not merged.
            line(
                "refs/heads/feature/a",
                "a1",
                "refs/remotes/origin/feature/a",
                "ahead 2",
                "500",
                "",
                "3 1",
                Some("7 0"),
            ),
            line(
                "refs/remotes/origin/feature/a",
                "a0",
                "",
                "",
                "400",
                "",
                "1 1",
                Some("5 0"),
            ),
            // Only on this PC, merged into develop but not main yet.
            line(
                "refs/heads/fix/b",
                "b1",
                "",
                "",
                "200",
                "C:/Elsewhere/app-b",
                "0 2",
                Some("1 0"),
            ),
            // Only on GitHub, merged into both.
            line(
                "refs/remotes/origin/old/c",
                "c1",
                "",
                "",
                "50",
                "",
                "0 9",
                Some("0 3"),
            ),
        ]
        .join("\n");
        let list = read_branches(&out, &dev_bases(), &[], HERE);
        assert_eq!(list.unparsed, 0);
        let get = |n: &str| list.branches.iter().find(|b| b.name == n).unwrap();
        assert_eq!(list.branches.len(), 5, "origin/HEAD isn't a branch");
        // Newest first.
        assert_eq!(list.branches[0].name, "feature/a");

        let a = get("feature/a");
        assert_eq!(a.place, Place::Both);
        assert_eq!(
            a.vs_github,
            Some(VsGithub::Tracking {
                ahead: 2,
                behind: 0
            })
        );
        assert_eq!(a.merged, Merged::No);
        assert_eq!(a.reached_main, Some(false));
        assert_eq!(
            a.vs_working,
            Some(AheadBehind {
                ahead: 3,
                behind: 1
            })
        );
        assert_eq!(a.last_commit.at, Some(500));

        let b = get("fix/b");
        assert_eq!(b.place, Place::Local);
        assert_eq!(b.vs_github, Some(VsGithub::NotTracking));
        assert_eq!(b.merged, Merged::ByAncestry);
        assert_eq!(b.reached_main, Some(false));
        assert_eq!(b.worktree.as_deref(), Some("C:/Elsewhere/app-b"));
        assert!(!b.current);

        let c = get("old/c");
        assert_eq!(c.place, Place::Github);
        assert_eq!(c.vs_github, None);
        assert_eq!(c.merged, Merged::ByAncestry);
        assert_eq!(c.reached_main, Some(true));

        let d = get("develop");
        assert_eq!(d.merged, Merged::Base);
        assert_eq!((d.reached_main, d.vs_working), (None, None));
        // Checked out here (any slash style): current, not "another worktree".
        assert!(d.current);
        assert_eq!(d.worktree, None);
        assert_eq!(get("main").merged, Merged::Base);
    }

    #[test]
    fn squash_merged_pull_requests_count_as_merged() {
        let bases = choose_bases(&["main"], &["main"], Some("main")).unwrap();
        let out = [
            line(
                "refs/heads/feat/squashed",
                "aaa111",
                "",
                "gone",
                "10",
                "",
                "3 5",
                None,
            ),
            line(
                "refs/heads/feat/more-after",
                "bbb222",
                "",
                "",
                "20",
                "",
                "4 5",
                None,
            ),
            line(
                "refs/heads/feat/open",
                "ccc333",
                "",
                "",
                "30",
                "",
                "1 0",
                None,
            ),
        ]
        .join("\n");
        let prs = [
            MergedPr {
                number: 12,
                head: "feat/squashed".into(),
                head_oid: "AAA111".into(),
            },
            MergedPr {
                number: 13,
                head: "feat/more-after".into(),
                head_oid: "old000".into(),
            },
        ];
        let list = read_branches(&out, &bases, &prs, HERE);
        let get = |n: &str| list.branches.iter().find(|b| b.name == n).unwrap();
        assert_eq!(
            get("feat/squashed").merged,
            Merged::ByPullRequest { number: 12 }
        );
        assert_eq!(get("feat/squashed").vs_github, Some(VsGithub::Gone));
        assert_eq!(
            get("feat/more-after").merged,
            Merged::PullRequestThenMore { number: 13 }
        );
        assert_eq!(get("feat/open").merged, Merged::No);
        // Working = main: "reached main" isn't asked separately.
        assert_eq!(get("feat/open").reached_main, None);
    }

    #[test]
    fn what_cant_be_told_is_unknown_not_fine() {
        let out = [
            // ahead-behind empty (Git couldn't compare): unknown.
            line(
                "refs/heads/weird",
                "w1",
                "refs/remotes/origin/weird",
                "ahead x",
                "",
                "",
                "",
                Some(""),
            ),
            // Wrong number of fields: counted, not dropped silently.
            "refs/heads/broken\0only-two".to_string(),
            // A ref outside branches and origin.
            line(
                "refs/remotes/upstream/main",
                "u1",
                "",
                "",
                "1",
                "",
                "0 0",
                Some("0 0"),
            ),
        ]
        .join("\n");
        let list = read_branches(&out, &dev_bases(), &[], HERE);
        assert_eq!(list.unparsed, 2);
        let w = &list.branches[0];
        assert_eq!(w.merged, Merged::Unknown);
        assert_eq!((w.reached_main, w.vs_working), (None, None));
        assert_eq!(w.vs_github, Some(VsGithub::NotTracking));
        assert_eq!(w.last_commit.at, None);
    }

    #[test]
    fn tracking_another_branch_is_not_compared() {
        let out = line(
            "refs/heads/feature/a",
            "a1",
            "refs/remotes/origin/other",
            "ahead 1",
            "5",
            "",
            "1 0",
            Some("1 0"),
        );
        let list = read_branches(&out, &dev_bases(), &[], HERE);
        assert_eq!(list.branches[0].vs_github, Some(VsGithub::NotTracking));
    }

    #[test]
    fn reads_merged_pull_requests() {
        let prs = parse_merged_prs(
            r#"[{"number":12,"headRefName":"feat/a","headRefOid":"abc"},
                {"number":11,"headRefName":"","headRefOid":"def"},
                {"number":10,"headRefName":"feat/b","headRefOid":null}]"#,
        )
        .unwrap();
        assert_eq!(
            prs,
            vec![MergedPr {
                number: 12,
                head: "feat/a".into(),
                head_oid: "abc".into()
            }]
        );
        assert!(parse_merged_prs("nope").is_err());
    }

    #[test]
    fn track_forms() {
        assert_eq!(
            parse_track(""),
            Some(VsGithub::Tracking {
                ahead: 0,
                behind: 0
            })
        );
        assert_eq!(
            parse_track("ahead 1, behind 2"),
            Some(VsGithub::Tracking {
                ahead: 1,
                behind: 2
            })
        );
        assert_eq!(
            parse_track("behind 3"),
            Some(VsGithub::Tracking {
                ahead: 0,
                behind: 3
            })
        );
        assert_eq!(parse_track("gone"), Some(VsGithub::Gone));
        assert_eq!(parse_track("sideways 1"), None);
    }

    #[test]
    fn folders_compare_in_any_style() {
        assert!(same_folder("C:/Sample/App/", "c:\\sample\\app"));
        assert!(!same_folder("", ""));
        assert!(!same_folder("C:/Sample/app-b", "C:/Sample/app"));
    }

    #[test]
    fn serialises_for_the_screen() {
        let out = line(
            "refs/heads/feat/x",
            "a",
            "",
            "",
            "1",
            "",
            "1 0",
            Some("1 0"),
        );
        let list = read_branches(&out, &dev_bases(), &[], HERE);
        let v = serde_json::to_value(&list).unwrap();
        assert_eq!(v["bases"]["workingName"], "develop");
        let b = &v["branches"][0];
        assert_eq!(b["place"], "local");
        assert_eq!(b["merged"]["kind"], "no");
        assert_eq!(b["vsGithub"]["kind"], "notTracking");
        assert_eq!(b["vsWorking"]["ahead"], 1);
        assert_eq!(b["lastCommit"]["subject"], "Do a thing");
        assert_eq!(b["reachedMain"], false);
    }
}
