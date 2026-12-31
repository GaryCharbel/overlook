//! The commit graph. Pure: reads what one
//! `git <log_args(limit)>` prints and lays the commits out in lanes
//! (columns), with the line segments to draw between rows.
//!
//! History is all branches: this PC's (`--branches`) and the remote-tracking
//! ones (`--remotes`), newest first in topological order. Only `origin`'s
//! remote-tracking branches are labelled (as GitHub); commits reachable only
//! from another remote are still drawn, unlabelled.
//!
//! Lines: every row lists the segments that run from that row's centre (at
//! column `from`) to the next row's centre (at column `to`): lanes passing
//! through, a lane ending in the next commit, and the branch-off of a merge's
//! other parents. A lane whose parent is older than the window (history cut
//! at `--max-count`) keeps going; on the last row its segment has `from ==
//! to`, meaning "continues below the bottom edge".

use std::collections::HashMap;

use serde::Serialize;

/// One commit per line, fields separated by NUL: full hash, parent hashes
/// (space separated), author name, author time (Unix seconds), subject
/// (one line), decorations (full ref names).
pub const LOG_FORMAT: &str = "%H%x00%P%x00%an%x00%at%x00%s%x00%D";

/// How many lane colours the screen has; lanes cycle through them.
pub const PALETTE: u8 = 8;

/// What the reader runs after `git`: every local and remote-tracking branch,
/// topologically ordered, decorations as full ref names, newest `limit`
/// commits. ("Show more" asks again with a larger limit.)
pub fn log_args(limit: usize) -> Vec<String> {
    vec![
        "log".into(),
        "--branches".into(),
        "--remotes".into(),
        "--topo-order".into(),
        "--decorate=full".into(),
        format!("--format={LOG_FORMAT}"),
        format!("--max-count={limit}"),
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RefKind {
    /// A branch on this PC.
    Local,
    /// `origin`'s copy of a branch (as of the last fetch).
    Github,
    /// What's checked out: the branch HEAD points to, or `HEAD` itself when
    /// detached.
    Head,
    Tag,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefLabel {
    /// Short name: `main`, `feature/x`, `v1.0`, or `HEAD` when detached.
    pub name: String,
    pub kind: RefKind,
}

/// One commit as `git log` printed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogCommit {
    pub oid: String,
    pub parents: Vec<String>,
    pub author: String,
    /// Unix seconds; None if Git didn't say.
    pub at: Option<u64>,
    pub subject: String,
    pub refs: Vec<RefLabel>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedLog {
    pub commits: Vec<LogCommit>,
    /// Lines that couldn't be read (never silently dropped).
    pub unparsed: u32,
}

/// Reads the decorations (`%D` with `--decorate=full`).
fn parse_refs(field: &str) -> Vec<RefLabel> {
    let mut out = Vec::new();
    for part in field.split(", ").map(str::trim).filter(|p| !p.is_empty()) {
        if let Some(target) = part.strip_prefix("HEAD -> ") {
            if let Some(name) = target.strip_prefix("refs/heads/") {
                out.push(RefLabel {
                    name: name.into(),
                    kind: RefKind::Head,
                });
            }
        } else if part == "HEAD" {
            out.push(RefLabel {
                name: "HEAD".into(),
                kind: RefKind::Head,
            });
        } else if let Some(tag) = part.strip_prefix("tag: ") {
            if let Some(name) = tag.strip_prefix("refs/tags/") {
                out.push(RefLabel {
                    name: name.into(),
                    kind: RefKind::Tag,
                });
            }
        } else if let Some(name) = part.strip_prefix("refs/heads/") {
            out.push(RefLabel {
                name: name.into(),
                kind: RefKind::Local,
            });
        } else if let Some(name) = part.strip_prefix("refs/remotes/origin/") {
            // origin/HEAD only points at the default branch.
            if name != "HEAD" {
                out.push(RefLabel {
                    name: name.into(),
                    kind: RefKind::Github,
                });
            }
        }
        // Other remotes, notes, stash and the like: not labelled.
    }
    out
}

fn is_oid(s: &str) -> bool {
    s.len() >= 7 && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// Reads `git <log_args>` output.
pub fn parse_log(stdout: &str) -> Result<ParsedLog, String> {
    let mut commits = Vec::new();
    let mut unparsed = 0;
    for line in stdout.lines().filter(|l| !l.trim().is_empty()) {
        let f: Vec<&str> = line.split('\0').collect();
        if f.len() != 6 || !is_oid(f[0]) {
            unparsed += 1;
            continue;
        }
        let parents: Vec<String> = f[1].split_whitespace().map(str::to_string).collect();
        if parents.iter().any(|p| !is_oid(p)) {
            unparsed += 1;
            continue;
        }
        commits.push(LogCommit {
            oid: f[0].to_string(),
            parents,
            author: f[2].to_string(),
            at: f[3].trim().parse().ok(),
            subject: f[4].to_string(),
            refs: parse_refs(f[5]),
        });
    }
    Ok(ParsedLog { commits, unparsed })
}

/// A segment from this row (column `from`) to the next row (column `to`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Line {
    pub from: usize,
    pub to: usize,
    pub color: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowLayout {
    /// Column of this commit's dot.
    pub lane: usize,
    pub color: u8,
    pub lines: Vec<Line>,
    pub merge: bool,
}

#[derive(Clone)]
struct Slot {
    /// The commit this lane is waiting for.
    oid: String,
    color: u8,
    /// Created at this row from the commit's dot (a merge's other parent):
    /// its first segment starts at the dot.
    born_at: Option<usize>,
}

/// Lays topologically ordered commits (children before parents) out in
/// lanes. Deterministic; freed lanes are reused, so the graph stays narrow.
/// Returns the rows and the width (number of columns used).
pub fn layout(commits: &[LogCommit]) -> (Vec<RowLayout>, usize) {
    let mut slots: Vec<Option<Slot>> = Vec::new();
    let mut next_color: u8 = 0;
    let mut take_color = || {
        let c = next_color;
        next_color = (next_color + 1) % PALETTE;
        c
    };
    let alloc = |slots: &mut Vec<Option<Slot>>, slot: Slot| -> usize {
        if let Some(i) = slots.iter().position(Option::is_none) {
            slots[i] = Some(slot);
            i
        } else {
            slots.push(Some(slot));
            slots.len() - 1
        }
    };
    let find = |slots: &[Option<Slot>], oid: &str, except: Option<usize>| -> Option<usize> {
        slots
            .iter()
            .enumerate()
            .find(|(i, s)| Some(*i) != except && s.as_ref().is_some_and(|s| s.oid == oid))
            .map(|(i, _)| i)
    };

    struct Step {
        lane: usize,
        color: u8,
        merge: bool,
        after: Vec<Option<Slot>>,
        /// (from column, lane it joins, colour): a lane ending into another
        /// that waits for the same parent, or the dot joining one.
        joins: Vec<(usize, usize, u8)>,
    }
    let mut steps: Vec<Step> = Vec::with_capacity(commits.len());

    for (i, c) in commits.iter().enumerate() {
        let hits: Vec<usize> = slots
            .iter()
            .enumerate()
            .filter(|(_, s)| s.as_ref().is_some_and(|s| s.oid == c.oid))
            .map(|(i, _)| i)
            .collect();
        let lane = match hits.first() {
            Some(&l) => l,
            // A branch tip: nothing above leads here.
            None => {
                let color = take_color();
                alloc(
                    &mut slots,
                    Slot {
                        oid: c.oid.clone(),
                        color,
                        born_at: None,
                    },
                )
            }
        };
        let color = slots[lane].as_ref().map_or(0, |s| s.color);
        // Other lanes that were waiting for this commit end here.
        for &h in hits.iter().skip(1) {
            slots[h] = None;
        }
        let mut joins = Vec::new();
        match c.parents.first() {
            None => slots[lane] = None,
            Some(p) => match find(&slots, p, Some(lane)) {
                // The first parent is already waiting on a lane to the left:
                // this lane ends and joins it.
                Some(m) if m < lane => {
                    slots[lane] = None;
                    joins.push((lane, m, color));
                }
                // ... or to the right: this lane (further left) carries on to
                // the parent and that lane joins it, so lines don't jog right.
                Some(m) => {
                    let m_color = slots[m].as_ref().map_or(color, |s| s.color);
                    slots[m] = None;
                    slots[lane] = Some(Slot {
                        oid: p.clone(),
                        color,
                        born_at: None,
                    });
                    joins.push((m, lane, m_color));
                }
                None => {
                    slots[lane] = Some(Slot {
                        oid: p.clone(),
                        color,
                        born_at: None,
                    })
                }
            },
        }
        for p in c.parents.iter().skip(1) {
            match find(&slots, p, None) {
                // Another parent already waiting on a lane: the dot joins it.
                Some(m) => joins.push((lane, m, slots[m].as_ref().map_or(color, |s| s.color))),
                None => {
                    let color = take_color();
                    alloc(
                        &mut slots,
                        Slot {
                            oid: p.clone(),
                            color,
                            born_at: Some(i),
                        },
                    );
                }
            }
        }
        steps.push(Step {
            lane,
            color,
            merge: c.parents.len() > 1,
            after: slots.clone(),
            joins,
        });
    }

    let mut width = 0;
    let rows: Vec<RowLayout> = steps
        .iter()
        .enumerate()
        .map(|(i, step)| {
            let next = commits
                .get(i + 1)
                .map(|c| (c.oid.as_str(), steps[i + 1].lane));
            // Where a lane waiting for `oid` at column `k` arrives next row.
            let arrive = |k: usize, oid: &str| match next {
                Some((n, lane)) if n == oid => lane,
                _ => k,
            };
            let mut lines: Vec<Line> = step
                .after
                .iter()
                .enumerate()
                .filter_map(|(k, s)| {
                    let s = s.as_ref()?;
                    let from = if s.born_at == Some(i) { step.lane } else { k };
                    Some(Line {
                        from,
                        to: arrive(k, &s.oid),
                        color: s.color,
                    })
                })
                .collect();
            for &(from, m, color) in &step.joins {
                let oid = step.after[m].as_ref().map_or("", |s| s.oid.as_str());
                lines.push(Line {
                    from,
                    to: arrive(m, oid),
                    color,
                });
            }
            width = width.max(step.lane + 1).max(
                lines
                    .iter()
                    .map(|l| l.from.max(l.to) + 1)
                    .max()
                    .unwrap_or(0),
            );
            RowLayout {
                lane: step.lane,
                color: step.color,
                lines,
                merge: step.merge,
            }
        })
        .collect();
    (rows, width)
}

/// One commit as the screen draws it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphCommit {
    pub oid: String,
    pub parents: Vec<String>,
    pub author: String,
    pub at: Option<u64>,
    pub subject: String,
    pub refs: Vec<RefLabel>,
    pub lane: usize,
    pub color: u8,
    pub lines: Vec<Line>,
    pub merge: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Graph {
    pub commits: Vec<GraphCommit>,
    /// Columns used.
    pub width: usize,
    /// The window was full: there may be older history ("Show more").
    pub more: bool,
    /// Lines Git printed that couldn't be read.
    pub unparsed: u32,
}

/// Reads `git <log_args(limit)>` output and lays it out.
pub fn build_graph(stdout: &str, limit: usize) -> Result<Graph, String> {
    let parsed = parse_log(stdout)?;
    let (rows, width) = layout(&parsed.commits);
    let more = parsed.commits.len() >= limit && limit > 0;
    let commits = parsed
        .commits
        .into_iter()
        .zip(rows)
        .map(|(c, r)| GraphCommit {
            oid: c.oid,
            parents: c.parents,
            author: c.author,
            at: c.at,
            subject: c.subject,
            refs: c.refs,
            lane: r.lane,
            color: r.color,
            lines: r.lines,
            merge: r.merge,
        })
        .collect();
    Ok(Graph {
        commits,
        width,
        more,
        unparsed: parsed.unparsed,
    })
}

/// Commits by hash, for callers that need to look one up.
pub fn by_oid(commits: &[GraphCommit]) -> HashMap<&str, usize> {
    commits
        .iter()
        .enumerate()
        .map(|(i, c)| (c.oid.as_str(), i))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::policy::{self, Tool};

    /// A commit with short fake hashes (`a` → "aaaaaaa").
    fn c(id: char, parents: &[char]) -> LogCommit {
        let h = |x: char| x.to_string().repeat(7);
        LogCommit {
            oid: h(id),
            parents: parents.iter().map(|&p| h(p)).collect(),
            author: "Octo Cat".into(),
            at: Some(1),
            subject: format!("commit {id}"),
            refs: vec![],
        }
    }

    fn line(from: usize, to: usize, color: u8) -> Line {
        Line { from, to, color }
    }

    #[test]
    fn policy_accepts_the_log_arguments() {
        for limit in [300, 600, 1] {
            let args = log_args(limit);
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            assert!(policy::check(Tool::Git, &refs).is_ok(), "{refs:?}");
        }
    }

    #[test]
    fn linear_history_is_one_lane() {
        let commits = [c('a', &['b']), c('b', &['c']), c('c', &[])];
        let (rows, width) = layout(&commits);
        assert_eq!(width, 1);
        assert!(rows.iter().all(|r| r.lane == 0 && r.color == 0 && !r.merge));
        assert_eq!(rows[0].lines, vec![line(0, 0, 0)]);
        assert_eq!(rows[1].lines, vec![line(0, 0, 0)]);
        // The root ends its lane: nothing below.
        assert_eq!(rows[2].lines, vec![]);
    }

    #[test]
    fn a_branch_and_its_merge() {
        // m merges f into main; f and b both come from r.
        //   m (main, merge of b and f)
        //   f (feature)        b
        //   r
        let commits = [
            c('m', &['b', 'f']),
            c('f', &['r']),
            c('b', &['r']),
            c('r', &[]),
        ];
        let (rows, width) = layout(&commits);
        assert_eq!(width, 2);
        assert!(rows[0].merge);
        // From the merge: main continues in lane 0 to b (two rows down, so it
        // passes through), the other parent branches off into lane 1 and
        // reaches f on the next row.
        assert_eq!(rows[0].lane, 0);
        assert_eq!(rows[0].lines, vec![line(0, 0, 0), line(0, 1, 1)]);
        assert_eq!((rows[1].lane, rows[1].color), (1, 1));
        // f's lane goes on to r, b's lane reaches b.
        assert_eq!(rows[1].lines, vec![line(0, 0, 0), line(1, 1, 1)]);
        assert_eq!(rows[2].lane, 0);
        // At b both lanes are waiting for r: they meet on the next row.
        assert_eq!(rows[2].lines, vec![line(0, 0, 0), line(1, 0, 1)]);
        assert_eq!(rows[3].lane, 0);
        assert_eq!(rows[3].lines, vec![]);
    }

    #[test]
    fn two_parallel_branches_keep_their_own_lanes_and_colours() {
        // Two tips, x and y, with separate histories joining at the root.
        let commits = [
            c('x', &['p']),
            c('y', &['q']),
            c('p', &['r']),
            c('q', &['r']),
            c('r', &[]),
        ];
        let (rows, width) = layout(&commits);
        assert_eq!(width, 2);
        assert_eq!((rows[0].lane, rows[0].color), (0, 0));
        assert_eq!((rows[1].lane, rows[1].color), (1, 1));
        assert_eq!(rows[2].lane, 0);
        assert_eq!(rows[3].lane, 1);
        // Both lanes end at the shared root.
        assert_eq!(rows[3].lines, vec![line(0, 0, 0), line(1, 0, 1)]);
        assert_eq!(rows[4].lane, 0);
    }

    #[test]
    fn an_octopus_merge_opens_a_lane_per_parent() {
        let commits = [
            c('o', &['a', 'b', 'd']),
            c('a', &['r']),
            c('b', &['r']),
            c('d', &['r']),
            c('r', &[]),
        ];
        let (rows, width) = layout(&commits);
        assert!(rows[0].merge);
        assert_eq!(width, 3);
        // First parent straight down; the other two branch off the dot.
        assert_eq!(rows[0].lines.len(), 3);
        assert!(rows[0].lines.iter().all(|l| l.from == 0));
        let mut to: Vec<usize> = rows[0].lines.iter().map(|l| l.to).collect();
        to.sort_unstable();
        assert_eq!(to, vec![0, 1, 2]);
        assert_eq!(rows[1].lane, 0);
        assert_eq!(rows[2].lane, 1);
        assert_eq!(rows[3].lane, 2);
    }

    #[test]
    fn a_parent_outside_the_window_continues_below() {
        // b's parent z isn't in the window.
        let commits = [c('a', &['b']), c('b', &['z'])];
        let (rows, _) = layout(&commits);
        // On the last row the lane runs to the bottom edge: from == to.
        assert_eq!(rows[1].lines, vec![line(0, 0, 0)]);
    }

    #[test]
    fn freed_lanes_are_reused() {
        // A short side branch s merged early, then another side branch t
        // later: t reuses s's column.
        let commits = [
            c('m', &['a', 't']),
            c('t', &['a']),
            c('a', &['n']),
            c('n', &['b', 's']),
            c('s', &['b']),
            c('b', &[]),
        ];
        let (rows, width) = layout(&commits);
        assert_eq!(width, 2);
        assert_eq!(rows[1].lane, 1);
        assert_eq!(rows[4].lane, 1);
    }

    #[test]
    fn a_first_parent_already_on_another_lane_joins_it() {
        // Two branch tips, x then y, where y's parent is x itself.
        let commits = [c('t', &['x']), c('y', &['x']), c('x', &[])];
        let (rows, width) = layout(&commits);
        assert_eq!(width, 2);
        assert_eq!(rows[1].lane, 1);
        // y's lane meets t's lane at x.
        assert_eq!(rows[1].lines, vec![line(0, 0, 0), line(1, 0, 1)]);
        assert_eq!(rows[2].lane, 0);
    }

    #[test]
    fn layout_is_deterministic() {
        let commits = [
            c('m', &['b', 'f']),
            c('f', &['r']),
            c('b', &['r']),
            c('r', &[]),
        ];
        assert_eq!(layout(&commits), layout(&commits));
    }

    #[test]
    fn reads_refs_in_full_form() {
        let refs = parse_refs(
            "HEAD -> refs/heads/main, tag: refs/tags/v1.0, refs/remotes/origin/main, \
             refs/remotes/origin/HEAD, refs/heads/feature/x, refs/remotes/upstream/main, \
             refs/remotes/origin/fix/y",
        );
        assert_eq!(
            refs,
            vec![
                RefLabel {
                    name: "main".into(),
                    kind: RefKind::Head
                },
                RefLabel {
                    name: "v1.0".into(),
                    kind: RefKind::Tag
                },
                RefLabel {
                    name: "main".into(),
                    kind: RefKind::Github
                },
                RefLabel {
                    name: "feature/x".into(),
                    kind: RefKind::Local
                },
                RefLabel {
                    name: "fix/y".into(),
                    kind: RefKind::Github
                },
            ]
        );
        // Detached HEAD.
        assert_eq!(
            parse_refs("HEAD"),
            vec![RefLabel {
                name: "HEAD".into(),
                kind: RefKind::Head
            }]
        );
        assert_eq!(parse_refs(""), vec![]);
    }

    #[test]
    fn parses_log_lines_and_counts_bad_ones() {
        let a = "a".repeat(40);
        let b = "b".repeat(40);
        let out = format!(
            "{a}\0{b}\0Octo Cat\01700000000\0Add a thing\0HEAD -> refs/heads/main\n\
             {b}\0\0Octo Cat\0\0First\0\n\
             not-a-hash\0\0x\01\0y\0\n\
             only\0three\0fields\n\
             {a}\0zzz\0x\01\0bad parent\0\n"
        );
        let log = parse_log(&out).unwrap();
        assert_eq!(log.unparsed, 3);
        assert_eq!(log.commits.len(), 2);
        assert_eq!(log.commits[0].parents, vec![b.clone()]);
        assert_eq!(log.commits[0].at, Some(1_700_000_000));
        assert_eq!(log.commits[0].refs[0].kind, RefKind::Head);
        assert_eq!(log.commits[1].parents, Vec::<String>::new());
        assert_eq!(log.commits[1].at, None);
    }

    #[test]
    fn serialises_for_the_screen() {
        let a = "a".repeat(40);
        let b = "b".repeat(40);
        let out = format!(
            "{a}\0{b}\0Octo Cat\01700000000\0Add\0HEAD -> refs/heads/main, refs/remotes/origin/main\n\
             {b}\0\0Octo Cat\01600000000\0First\0tag: refs/tags/v1\n"
        );
        let graph = build_graph(&out, 2).unwrap();
        assert!(graph.more, "the window was full");
        assert!(!build_graph(&out, 300).unwrap().more);
        let v = serde_json::to_value(&graph).unwrap();
        assert_eq!(v["width"], 1);
        assert_eq!(v["unparsed"], 0);
        assert_eq!(v["more"], true);
        let first = &v["commits"][0];
        assert_eq!(first["oid"], a);
        assert_eq!(first["parents"][0], b);
        assert_eq!(first["author"], "Octo Cat");
        assert_eq!(first["at"], 1_700_000_000);
        assert_eq!(first["subject"], "Add");
        assert_eq!(
            first["refs"][0],
            serde_json::json!({"name": "main", "kind": "head"})
        );
        assert_eq!(
            first["refs"][1],
            serde_json::json!({"name": "main", "kind": "github"})
        );
        assert_eq!(first["lane"], 0);
        assert_eq!(first["color"], 0);
        assert_eq!(
            first["lines"][0],
            serde_json::json!({"from": 0, "to": 0, "color": 0})
        );
        assert_eq!(first["merge"], false);
        assert_eq!(v["commits"][1]["refs"][0]["kind"], "tag");
        assert_eq!(by_oid(&graph.commits).get(b.as_str()), Some(&1));
    }
}
