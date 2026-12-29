//! Parses what `git status --porcelain=v2 --branch -z --show-stash` prints.
//! Pure: no processes here.
//!
//! With `-z` every record ends with NUL, and a renamed or copied entry
//! (`2 …`) is followed by one more NUL-terminated field: its original path.
//! Paths are never quoted in this form, so they may hold spaces, leading or
//! trailing spaces and any Unicode.
//!
//! Never merge unknown into fine (master-prompt §3): a record this parser
//! does not understand is kept in `unparsed`, never dropped, so the UI can
//! show the reading as unreliable. The one exception is a `#` header line
//! with an unknown key, which git's docs say parsers should ignore.

use serde::Serialize;

/// Where HEAD points.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Head {
    /// On a branch that has at least one commit.
    Branch { name: String, oid: String },
    /// HEAD is a commit, not a branch.
    Detached { oid: String },
    /// On a branch with no commits yet (`# branch.oid (initial)`).
    Unborn { name: String },
}

/// The branch's upstream as git reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Upstream {
    /// For example `origin/main`.
    pub name: String,
    /// Commits on the branch that the upstream lacks. `None` when not known
    /// (gone, unborn head, or an unreadable `# branch.ab`).
    pub ahead: Option<u32>,
    /// Commits on the upstream that the branch lacks. `None` when not known,
    /// as for `ahead`.
    pub behind: Option<u32>,
    /// The upstream branch no longer exists: an upstream is configured but
    /// its remote-tracking ref is missing (deleted on the remote and pruned),
    /// so git prints `# branch.upstream` with no `# branch.ab` line at all.
    /// Never set for an unborn head, where git also omits `# branch.ab`
    /// (for example a fresh clone of an empty repository).
    pub gone: bool,
}

/// One reading of a repository's working state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub head: Head,
    pub upstream: Option<Upstream>,
    /// Tracked entries with any change, counted once each: a file staged
    /// and then edited again (`MM`) is one entry, not two.
    pub changed_entries: u32,
    /// Entries with a change in the index (staged).
    pub staged: u32,
    /// Entries with a change in the working tree that is not staged.
    pub unstaged: u32,
    /// Untracked entries. With the default `--untracked-files=normal` a
    /// wholly untracked folder is one entry.
    pub untracked_items: u32,
    /// Unmerged entries (`u` records).
    pub conflicted: u32,
    /// Stash entries (`# stash N`; git omits the line when there are none).
    pub stashes: u32,
    /// Records that could not be understood, as printed. Non-empty means the
    /// counts above may be wrong and must be shown as unreliable.
    pub unparsed: Vec<String>,
}

impl Status {
    /// True when every record was understood.
    pub fn is_reliable(&self) -> bool {
        self.unparsed.is_empty()
    }
}

/// Reads the raw stdout bytes. Fails only when the branch headers are
/// missing or broken (wrong flags, truncated or garbled output), because
/// then there is nothing trustworthy to show at all.
pub fn parse_status(stdout: &[u8]) -> Result<Status, String> {
    let mut fields: Vec<&[u8]> = stdout.split(|&b| b == 0).collect();
    let mut unparsed = Vec::new();
    // A complete output ends with NUL, which leaves one empty piece. If it
    // doesn't, the output was cut off and the last record may be partial.
    match fields.last() {
        Some([]) => {
            fields.pop();
        }
        Some(last) => {
            unparsed.push(text(last));
            fields.pop();
        }
        None => {}
    }

    let mut oid: Option<String> = None;
    let mut initial = false;
    let mut head_name: Option<String> = None;
    let mut detached = false;
    let mut upstream: Option<String> = None;
    // Outer `Some`: a `# branch.ab` line was seen; inner: it was readable.
    let mut ahead_behind: Option<Option<(u32, u32)>> = None;
    let mut s = Counts::default();

    let mut i = 0;
    while i < fields.len() {
        let line = text(fields[i]);
        i += 1;
        let ok = if let Some(header) = line.strip_prefix("# ") {
            parse_header(
                header,
                &mut oid,
                &mut initial,
                &mut head_name,
                &mut detached,
                &mut upstream,
                &mut ahead_behind,
                &mut s.stashes,
            )
        } else if line.starts_with("1 ") {
            changed(&line, 9).map(|xy| s.add(xy)).is_some()
        } else if line.starts_with("2 ") {
            // The original path is the next NUL-separated field.
            match (rename(&line), fields.get(i)) {
                (Some(xy), Some(orig)) if !orig.is_empty() => {
                    i += 1;
                    s.add(xy);
                    true
                }
                _ => false,
            }
        } else if line.starts_with("u ") {
            unmerged(&line).map(|()| s.conflicted += 1).is_some()
        } else if let Some(path) = line.strip_prefix("? ") {
            if path.is_empty() {
                false
            } else {
                s.untracked += 1;
                true
            }
        } else {
            false
        };
        if !ok {
            unparsed.push(line);
        }
    }

    // Git prints `# branch.head (unknown)` (with `# branch.oid (initial)`)
    // and still exits 0 when it cannot resolve HEAD at all.
    if head_name.as_deref() == Some("(unknown)") {
        return Err("Git couldn't work out this repository's current branch. \
                    Run `git status` in this folder to see what's wrong."
            .into());
    }
    let head = match (oid, head_name) {
        (Some(_), Some(name)) if initial && !detached => Head::Unborn { name },
        (Some(oid), None) if detached && !initial => Head::Detached { oid },
        (Some(oid), Some(name)) if !initial && !detached => Head::Branch { name, oid },
        _ => {
            return Err(
                "Git status did not report the current branch, so this reading \
                        can't be trusted. Refresh; if it keeps happening, run `git status` \
                        in this folder to see what's wrong."
                    .into(),
            );
        }
    };
    let unborn = matches!(head, Head::Unborn { .. });

    let upstream = match (upstream, ahead_behind) {
        (Some(name), ab) => {
            let counts = ab.flatten();
            Some(Upstream {
                name,
                ahead: counts.map(|(a, _)| a),
                behind: counts.map(|(_, b)| b),
                // Only when no `# branch.ab` line appeared at all: a
                // malformed one is already in `unparsed`.
                gone: ab.is_none() && !unborn,
            })
        }
        (None, Some(Some((a, b)))) => {
            // Ahead/behind with no upstream to be ahead of.
            unparsed.push(format!("# branch.ab +{a} -{b}"));
            None
        }
        // A malformed `# branch.ab` is already in `unparsed`.
        (None, _) => None,
    };

    Ok(Status {
        head,
        upstream,
        changed_entries: s.changed,
        staged: s.staged,
        unstaged: s.unstaged,
        untracked_items: s.untracked,
        conflicted: s.conflicted,
        stashes: s.stashes,
        unparsed,
    })
}

#[derive(Default)]
struct Counts {
    changed: u32,
    staged: u32,
    unstaged: u32,
    untracked: u32,
    conflicted: u32,
    stashes: u32,
}

impl Counts {
    fn add(&mut self, (x, y): (char, char)) {
        // One entry, however many sides changed.
        if x != '.' || y != '.' {
            self.changed += 1;
        }
        if x != '.' {
            self.staged += 1;
        }
        if y != '.' {
            self.unstaged += 1;
        }
    }
}

/// Lossless for UTF-8; anything else is shown with replacement characters.
fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Returns false when a known header is malformed or repeated. Unknown
/// headers are skipped (returns true): git's docs tell parsers to ignore
/// headers they don't recognise, so a newer git must not make every
/// repository look unreliable.
#[allow(clippy::too_many_arguments)]
fn parse_header(
    header: &str,
    oid: &mut Option<String>,
    initial: &mut bool,
    head_name: &mut Option<String>,
    detached: &mut bool,
    upstream: &mut Option<String>,
    ahead_behind: &mut Option<Option<(u32, u32)>>,
    stashes: &mut u32,
) -> bool {
    let (key, value) = header.split_once(' ').unwrap_or((header, ""));
    match key {
        "branch.oid" if oid.is_none() => {
            if value == "(initial)" {
                *initial = true;
            } else if !is_oid(value) {
                return false;
            }
            *oid = Some(value.to_string());
            true
        }
        "branch.head" if head_name.is_none() && !*detached => {
            if value == "(detached)" {
                *detached = true;
            } else if value.is_empty() {
                return false;
            } else {
                *head_name = Some(value.to_string());
            }
            true
        }
        "branch.upstream" if upstream.is_none() && !value.is_empty() => {
            *upstream = Some(value.to_string());
            true
        }
        "branch.ab" if ahead_behind.is_none() => {
            let parsed = value.split_once(' ').and_then(|(a, b)| {
                Some((
                    a.strip_prefix('+')?.parse().ok()?,
                    b.strip_prefix('-')?.parse().ok()?,
                ))
            });
            *ahead_behind = Some(parsed);
            parsed.is_some()
        }
        "stash" if *stashes == 0 => match value.parse::<u32>() {
            Ok(n) if n > 0 => {
                *stashes = n;
                true
            }
            _ => false,
        },
        "branch.oid" | "branch.head" | "branch.upstream" | "branch.ab" | "stash" => false,
        _ => true,
    }
}

/// SHA-1 (40) or SHA-256 (64) object id, lowercase hex.
fn is_oid(s: &str) -> bool {
    matches!(s.len(), 40 | 64) && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_mode(s: &str) -> bool {
    s.len() == 6 && s.bytes().all(|b| matches!(b, b'0'..=b'7'))
}

/// `N...` or `S<c><m><u>` for submodules.
fn is_sub(s: &str) -> bool {
    let b = s.as_bytes();
    s == "N..."
        || (b.len() == 4
            && b[0] == b'S'
            && matches!(b[1], b'C' | b'.')
            && matches!(b[2], b'M' | b'.')
            && matches!(b[3], b'U' | b'.'))
}

/// The two-letter XY field; `.` means unchanged on that side.
fn xy(s: &str) -> Option<(char, char)> {
    let mut chars = s.chars();
    let pair = (chars.next()?, chars.next()?);
    let valid = |c: char| ".MTADRCU".contains(c);
    (chars.next().is_none() && valid(pair.0) && valid(pair.1) && pair != ('.', '.')).then_some(pair)
}

/// `1 XY sub mH mI mW hH hI path`: `n` is the field count including the
/// path, which is last and may itself contain spaces.
fn changed(line: &str, n: usize) -> Option<(char, char)> {
    let parts: Vec<&str> = line.splitn(n, ' ').collect();
    if parts.len() != n || parts[n - 1].is_empty() {
        return None;
    }
    let pair = xy(parts[1])?;
    (is_sub(parts[2])
        && parts[3..6].iter().all(|m| is_mode(m))
        && parts[6..8].iter().all(|h| is_oid(h)))
    .then_some(pair)
}

/// `2 XY sub mH mI mW hH hI Xscore path`, e.g. `R100` or `C75`.
fn rename(line: &str) -> Option<(char, char)> {
    let pair = changed(line, 10)?;
    let score = line.split(' ').nth(8)?;
    let valid_score = matches!(score.chars().next(), Some('R' | 'C'))
        && (2..=4).contains(&score.len())
        && score[1..].bytes().all(|b| b.is_ascii_digit());
    (valid_score && [pair.0, pair.1].iter().any(|c| matches!(c, 'R' | 'C'))).then_some(pair)
}

/// `u XY sub m1 m2 m3 mW h1 h2 h3 path`.
fn unmerged(line: &str) -> Option<()> {
    let parts: Vec<&str> = line.splitn(11, ' ').collect();
    if parts.len() != 11 || parts[10].is_empty() {
        return None;
    }
    let ok = matches!(parts[1], "DD" | "AU" | "UD" | "UA" | "DU" | "AA" | "UU")
        && is_sub(parts[2])
        && parts[3..7].iter().all(|m| is_mode(m))
        && parts[7..10].iter().all(|h| is_oid(h));
    ok.then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Every fixture below was captured from a throwaway repository built
    // with plain git 2.51 (author "Test") by running
    // `git status --porcelain=v2 --branch -z --show-stash`.

    const OID_A: &str = "f9c66602023006f912a6e269954696bf89437295";

    fn ok(bytes: &[u8]) -> Status {
        parse_status(bytes).expect("should parse")
    }

    fn clean_branch(st: &Status) {
        assert_eq!(
            (
                st.staged,
                st.unstaged,
                st.untracked_items,
                st.conflicted,
                st.stashes
            ),
            (0, 0, 0, 0, 0)
        );
        assert!(st.is_reliable(), "{:?}", st.unparsed);
    }

    #[test]
    fn unborn_branch() {
        let st = ok(b"# branch.oid (initial)\0# branch.head main\0");
        assert_eq!(
            st.head,
            Head::Unborn {
                name: "main".into()
            }
        );
        assert_eq!(st.upstream, None);
        clean_branch(&st);
    }

    #[test]
    fn unborn_branch_with_a_staged_file() {
        let st = ok(b"# branch.oid (initial)\0# branch.head main\0\
1 A. N... 000000 100644 100644 0000000000000000000000000000000000000000 587be6b4c3f93f93c489c0111bba5596147a26cb a.txt\0");
        assert!(matches!(st.head, Head::Unborn { .. }));
        assert_eq!((st.staged, st.unstaged), (1, 0));
        assert!(st.is_reliable());
    }

    #[test]
    fn clean_and_in_sync() {
        let st = ok(
            b"# branch.oid f0def5b8c059a154d8dcbbbead87e698db5c0f11\0# branch.head main\0\
# branch.upstream origin/main\0# branch.ab +0 -0\0",
        );
        assert_eq!(
            st.head,
            Head::Branch {
                name: "main".into(),
                oid: "f0def5b8c059a154d8dcbbbead87e698db5c0f11".into()
            }
        );
        assert_eq!(
            st.upstream,
            Some(Upstream {
                name: "origin/main".into(),
                ahead: Some(0),
                behind: Some(0),
                gone: false
            })
        );
        clean_branch(&st);
    }

    #[test]
    fn ahead_and_behind() {
        let st = ok(
            b"# branch.oid f9c66602023006f912a6e269954696bf89437295\0# branch.head main\0\
# branch.upstream origin/main\0# branch.ab +1 -1\0",
        );
        let up = st.upstream.expect("upstream");
        assert_eq!((up.ahead, up.behind, up.gone), (Some(1), Some(1), false));
    }

    #[test]
    fn staged_modified_and_untracked_with_awkward_paths() {
        // Untracked: " lead trail .txt " (leading and trailing spaces), a
        // folder "dir/" holding "space name.txt", and a Unicode name.
        let st = ok(b"# branch.oid f9c66602023006f912a6e269954696bf89437295\0# branch.head main\0\
# branch.upstream origin/main\0# branch.ab +1 -1\0\
1 .M N... 100644 100644 100644 5626abf0f72e58d7a153368ba57db4c673c0e171 5626abf0f72e58d7a153368ba57db4c673c0e171 a.txt\0\
1 A. N... 000000 100644 100644 0000000000000000000000000000000000000000 19d9cc8584ac2c7dcf57d2680375e80f099dc481 s.txt\0\
?  lead trail .txt \0? dir/\0\
? \xc3\xbcn\xc3\xafc\xc3\xb8d\xc3\xa9 \xd1\x84\xd0\xb0\xd0\xb9\xd0\xbb.txt\0");
        assert_eq!((st.staged, st.unstaged, st.untracked_items), (1, 1, 3));
        assert!(st.is_reliable(), "{:?}", st.unparsed);
    }

    #[test]
    fn rename_with_spaces_and_unicode_plus_staged_and_modified() {
        let st = ok(b"# branch.oid f9c66602023006f912a6e269954696bf89437295\0# branch.head main\0\
# branch.upstream origin/main\0# branch.ab +1 -1\0\
1 .M N... 100644 100644 100644 5626abf0f72e58d7a153368ba57db4c673c0e171 5626abf0f72e58d7a153368ba57db4c673c0e171 a.txt\0\
1 MM N... 100644 100644 100644 1f9d725a9de833a65966881dce2e907b86e72c5e 3a6b8cc2a64bc25e584dabb8f2c81fdde631135f l.txt\0\
2 R. N... 100644 100644 100644 f719efd430d52bcfc8566a43b2eb655688d38871 f719efd430d52bcfc8566a43b2eb655688d38871 R100 renamed file \xc3\xbc.txt\0b file.txt\0\
1 A. N... 000000 100644 100644 0000000000000000000000000000000000000000 19d9cc8584ac2c7dcf57d2680375e80f099dc481 s.txt\0\
?  lead trail .txt \0? dir/\0\
? \xc3\xbcn\xc3\xafc\xc3\xb8d\xc3\xa9 \xd1\x84\xd0\xb0\xd0\xb9\xd0\xbb.txt\0");
        // Staged: l.txt, the rename, s.txt. Unstaged: a.txt, l.txt. The
        // rename's original path ("b file.txt") is not a separate entry.
        assert_eq!((st.staged, st.unstaged, st.untracked_items), (3, 2, 3));
        assert!(st.is_reliable(), "{:?}", st.unparsed);
    }

    #[test]
    fn copy() {
        // Captured with `-c status.renames=copies`.
        let st = ok(b"# branch.oid 55fe1f21cae5af1b78222ebc6e3654dd89438e53\0# branch.head feat\0\
# branch.upstream origin/feat\0\
1 M. N... 100644 100644 100644 6a69f92020f5df77af6e8813ff1232493383b708 35c5fe56f0d8c409966e293c3ba1093d164ab5d4 f.txt\0\
2 C. N... 100644 100644 100644 6a69f92020f5df77af6e8813ff1232493383b708 6a69f92020f5df77af6e8813ff1232493383b708 C100 f2.txt\0f.txt\0");
        assert_eq!((st.staged, st.unstaged), (2, 0));
        assert!(st.is_reliable(), "{:?}", st.unparsed);
    }

    #[test]
    fn stashes() {
        let st = ok(
            b"# branch.oid f9c66602023006f912a6e269954696bf89437295\0# branch.head main\0\
# branch.upstream origin/main\0# branch.ab +1 -1\0# stash 3\0\
?  lead trail .txt \0? dir/\0? z.txt\0\
? \xc3\xbcn\xc3\xafc\xc3\xb8d\xc3\xa9 \xd1\x84\xd0\xb0\xd0\xb9\xd0\xbb.txt\0",
        );
        assert_eq!((st.stashes, st.untracked_items), (3, 4));
        assert!(st.is_reliable());
    }

    #[test]
    fn merge_conflict() {
        let st = ok(b"# branch.oid 95ff1ac72cae4820ce4edd71dd4f36cd1f191037\0# branch.head main\0\
u UU N... 100644 100644 100644 100644 df967b96a579e45a18b8251732d16804b2e56a55 ba2906d0666cf726c7eaadd2cd3db615dedfdf3a 0f62d67e76ce1255a098942495a846df0f8a2c11 c.txt\0\
u UD N... 100644 100644 000000 100644 df967b96a579e45a18b8251732d16804b2e56a55 ba2906d0666cf726c7eaadd2cd3db615dedfdf3a 0000000000000000000000000000000000000000 d.txt\0\
u AA N... 000000 100644 100644 100644 0000000000000000000000000000000000000000 28ce6a8b26aa170e1de65536fe8abe1832bd3242 718f4d2ff533cf8ead8d3556cf43912bd245fbc4 new.txt\0");
        assert_eq!((st.conflicted, st.staged, st.unstaged), (3, 0, 0));
        assert_eq!(st.upstream, None);
        assert!(st.is_reliable(), "{:?}", st.unparsed);
    }

    #[test]
    fn staged_then_deleted_in_worktree() {
        let st = ok(b"# branch.oid 95ff1ac72cae4820ce4edd71dd4f36cd1f191037\0# branch.head main\0\
1 MD N... 100644 100644 000000 ba2906d0666cf726c7eaadd2cd3db615dedfdf3a f03f6945fbf941fa91cb460eab583c7f36c8cee3 d.txt\0");
        assert_eq!((st.staged, st.unstaged), (1, 1));
        assert!(st.is_reliable());
    }

    #[test]
    fn detached_head() {
        let st = ok(
            b"# branch.oid 29057b2bd4497b6c3a0db35764e6efc6d05de087\0# branch.head (detached)\0",
        );
        assert_eq!(
            st.head,
            Head::Detached {
                oid: "29057b2bd4497b6c3a0db35764e6efc6d05de087".into()
            }
        );
        clean_branch(&st);
    }

    #[test]
    fn upstream_gone() {
        let st = ok(
            b"# branch.oid 55fe1f21cae5af1b78222ebc6e3654dd89438e53\0# branch.head feat\0\
# branch.upstream origin/feat\0",
        );
        assert_eq!(
            st.upstream,
            Some(Upstream {
                name: "origin/feat".into(),
                ahead: None,
                behind: None,
                gone: true
            })
        );
        assert!(st.is_reliable());
    }

    #[test]
    fn no_upstream() {
        let st = ok(b"# branch.oid 55fe1f21cae5af1b78222ebc6e3654dd89438e53\0# branch.head noup\0");
        assert_eq!(st.upstream, None);
        clean_branch(&st);
    }

    #[test]
    fn serializes_camel_case_for_the_ui() {
        let st = ok(
            b"# branch.oid 55fe1f21cae5af1b78222ebc6e3654dd89438e53\0# branch.head feat\0\
# branch.upstream origin/feat\0",
        );
        let json = serde_json::to_value(&st).unwrap();
        assert_eq!(json["head"]["kind"], "branch");
        assert_eq!(json["head"]["name"], "feat");
        assert_eq!(json["upstream"]["gone"], true);
        assert!(json["upstream"]["ahead"].is_null());
        assert_eq!(json["stashes"], 0);
        assert_eq!(json["untrackedItems"], 0);
        assert!(json["unparsed"].as_array().unwrap().is_empty());
    }

    // ---- malformed input -------------------------------------------------

    fn head(extra: &str) -> Vec<u8> {
        format!("# branch.oid {OID_A}\0# branch.head main\0{extra}").into_bytes()
    }

    #[test]
    fn missing_or_broken_head_is_an_error() {
        for bad in [
            &b""[..],
            b"\0",
            b"# branch.head main\0",
            b"# branch.oid f9c66602023006f912a6e269954696bf89437295\0",
            b"# branch.oid nothex\0# branch.head main\0",
            b"# branch.oid (initial)\0# branch.head (detached)\0",
            b"1 .M N... 100644 100644 100644 5626abf0f72e58d7a153368ba57db4c673c0e171 5626abf0f72e58d7a153368ba57db4c673c0e171 a.txt\0",
            // Not -z output: one newline-separated blob.
            b"# branch.oid f9c66602023006f912a6e269954696bf89437295\n# branch.head main\n",
        ] {
            assert!(parse_status(bad).is_err(), "should fail: {bad:?}");
        }
    }

    #[test]
    fn malformed_records_are_kept_not_dropped() {
        for bad in [
            "1 .M N... 100644 100644 100644 abc abc a.txt",
            "1 .. N... 100644 100644 100644 5626abf0f72e58d7a153368ba57db4c673c0e171 5626abf0f72e58d7a153368ba57db4c673c0e171 a.txt",
            "1 ZZ N... 100644 100644 100644 5626abf0f72e58d7a153368ba57db4c673c0e171 5626abf0f72e58d7a153368ba57db4c673c0e171 a.txt",
            "1 .M X... 100644 100644 100644 5626abf0f72e58d7a153368ba57db4c673c0e171 5626abf0f72e58d7a153368ba57db4c673c0e171 a.txt",
            "1 .M N... 100644 100644 100644 5626abf0f72e58d7a153368ba57db4c673c0e171 5626abf0f72e58d7a153368ba57db4c673c0e171 ",
            "1 .M N...",
            "u XY N... 100644 100644 100644 100644 df967b96a579e45a18b8251732d16804b2e56a55 ba2906d0666cf726c7eaadd2cd3db615dedfdf3a 0f62d67e76ce1255a098942495a846df0f8a2c11 c.txt",
            "u UU N... 100644 100644 100644 c.txt",
            "? ",
            "! ignored.txt",
            "# branch.ab +x -1",
            "# stash many",
            "# stash 0",
            "# branch.upstream ",
            "# branch.upstream",
            "# stash",
            "#nospace",
            "random text",
            "",
        ] {
            let st = ok(&head(&format!("{bad}\0")));
            assert_eq!(st.unparsed, vec![bad.to_string()], "input: {bad:?}");
            assert!(!st.is_reliable());
            assert_eq!(
                (st.staged, st.unstaged, st.untracked_items, st.conflicted),
                (0, 0, 0, 0),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn unknown_headers_are_ignored_as_git_documents() {
        // A newer git may add headers; that alone must not make the reading
        // unreliable. Known headers around them still count.
        let st = ok(&head(
            "# something.new 1\0# branch.upstream origin/main\0# branch.ab +2 -0\0# bare\0? a.txt\0",
        ));
        assert!(st.is_reliable(), "{:?}", st.unparsed);
        assert_eq!(st.upstream.expect("upstream").ahead, Some(2));
        assert_eq!(st.untracked_items, 1);
    }

    #[test]
    fn rename_without_original_path_is_unparsed() {
        let rec = "2 R. N... 100644 100644 100644 f719efd430d52bcfc8566a43b2eb655688d38871 f719efd430d52bcfc8566a43b2eb655688d38871 R100 new.txt";
        let st = ok(&head(&format!("{rec}\0")));
        assert_eq!(st.unparsed, vec![rec.to_string()]);
        assert_eq!(st.staged, 0);
    }

    #[test]
    fn rename_with_a_bad_score_is_unparsed_and_consumes_nothing_else() {
        let rec = "2 R. N... 100644 100644 100644 f719efd430d52bcfc8566a43b2eb655688d38871 f719efd430d52bcfc8566a43b2eb655688d38871 X9 new.txt";
        let st = ok(&head(&format!("{rec}\0? u.txt\0")));
        assert_eq!(st.unparsed, vec![rec.to_string()]);
        assert_eq!(st.untracked_items, 1);
    }

    #[test]
    fn output_without_final_nul_keeps_the_last_record_as_unparsed() {
        let st = ok(&head("? a.txt\0? cut-off"));
        assert_eq!(st.untracked_items, 1);
        assert_eq!(st.unparsed, vec!["? cut-off".to_string()]);
    }

    #[test]
    fn repeated_headers_are_unparsed() {
        let st = ok(&head(
            "# branch.upstream origin/main\0# branch.upstream origin/other\0# branch.ab +1 -0\0# branch.ab +2 -0\0",
        ));
        let up = st.upstream.expect("upstream");
        assert_eq!((up.name.as_str(), up.ahead), ("origin/main", Some(1)));
        assert_eq!(
            st.unparsed,
            vec![
                "# branch.upstream origin/other".to_string(),
                "# branch.ab +2 -0".to_string()
            ]
        );
    }

    #[test]
    fn ahead_behind_without_upstream_is_unparsed() {
        let st = ok(&head("# branch.ab +1 -2\0"));
        assert_eq!(st.upstream, None);
        assert_eq!(st.unparsed, vec!["# branch.ab +1 -2".to_string()]);
    }

    #[test]
    fn unresolvable_head_is_an_actionable_error() {
        let err = parse_status(b"# branch.oid (initial)\0# branch.head (unknown)\0")
            .expect_err("(unknown) must not look like an unborn branch");
        assert_eq!(
            err,
            "Git couldn't work out this repository's current branch. \
             Run `git status` in this folder to see what's wrong."
        );
    }

    #[test]
    fn every_error_says_what_to_do() {
        for bad in [
            &b""[..],
            b"# branch.head main\0",
            b"# branch.oid (initial)\0# branch.head (unknown)\0",
        ] {
            let err = parse_status(bad).expect_err("should fail");
            assert!(
                err.to_lowercase()
                    .contains("run `git status` in this folder"),
                "{err}"
            );
        }
    }

    #[test]
    fn malformed_ahead_behind_is_unparsed_not_gone() {
        // `+? -?` is what --no-ahead-behind prints.
        let st = ok(&head("# branch.upstream origin/main\0# branch.ab +? -?\0"));
        assert_eq!(
            st.upstream,
            Some(Upstream {
                name: "origin/main".into(),
                ahead: None,
                behind: None,
                gone: false
            })
        );
        assert_eq!(st.unparsed, vec!["# branch.ab +? -?".to_string()]);
    }

    #[test]
    fn repeated_ahead_behind_after_a_malformed_one_is_unparsed() {
        let st = ok(&head(
            "# branch.upstream origin/main\0# branch.ab +? -?\0# branch.ab +1 -0\0",
        ));
        let up = st.upstream.expect("upstream");
        assert_eq!((up.ahead, up.gone), (None, false));
        assert_eq!(st.unparsed.len(), 2);
    }

    #[test]
    fn unborn_branch_with_upstream_is_not_gone() {
        // A fresh clone of an empty repository.
        let st = ok(b"# branch.oid (initial)\0# branch.head main\0# branch.upstream origin/main\0");
        assert!(matches!(st.head, Head::Unborn { .. }));
        assert_eq!(
            st.upstream,
            Some(Upstream {
                name: "origin/main".into(),
                ahead: None,
                behind: None,
                gone: false
            })
        );
        assert!(st.is_reliable());
    }

    #[test]
    fn submodule_intent_to_add_and_rename_to_a_hash_path() {
        // Captured with git 2.51: a rename to "#lead.txt", an intent-to-add
        // file (`git add -N`), a submodule with new commits and untracked
        // content, and an untracked name holding U+F00A.
        let st = ok(b"# branch.oid bf6c2305807872810bdf63784cad4246dcfdb763\0# branch.head main\0\
2 R. N... 100644 100644 100644 f384549cbeb481e437091320de6d1f2e15e11b4a f384549cbeb481e437091320de6d1f2e15e11b4a R100 #lead.txt\0mv.txt\0\
1 .A N... 000000 000000 100644 0000000000000000000000000000000000000000 0000000000000000000000000000000000000000 ita.txt\0\
1 .M SC.U 160000 160000 160000 f6e9c2ec44ea6187a9bb046812580ccccfab9318 f6e9c2ec44ea6187a9bb046812580ccccfab9318 sm\0\
? new\xef\x80\x8aline.txt\0");
        assert_eq!(
            (st.staged, st.unstaged, st.untracked_items, st.conflicted),
            (1, 2, 1, 0)
        );
        assert!(st.is_reliable(), "{:?}", st.unparsed);
    }

    #[test]
    fn every_conflict_code_and_a_staged_submodule() {
        // Captured with git 2.51: the same repository mid-merge, with the
        // DD, UA, DU and AU conflict codes and a submodule changed in both
        // the index and the working tree.
        let st = ok(b"# branch.oid f9dc417619754cda07abaebcb6b181ec67a61ff4\0# branch.head main\0\
2 R. N... 100644 100644 100644 f384549cbeb481e437091320de6d1f2e15e11b4a f384549cbeb481e437091320de6d1f2e15e11b4a R100 #lead.txt\0mv.txt\0\
1 A. N... 000000 100644 100644 0000000000000000000000000000000000000000 0ddf2bae71d08623786db120996eea00b75f8237 ita.txt\0\
1 MM S..U 160000 160000 160000 f6e9c2ec44ea6187a9bb046812580ccccfab9318 caf6b6e6be9fade24b651edac2bf0fb64660445b sm\0\
u DD N... 100644 000000 000000 000000 587be6b4c3f93f93c489c0111bba5596147a26cb 0000000000000000000000000000000000000000 0000000000000000000000000000000000000000 a.txt\0\
u UA N... 000000 000000 100644 100644 0000000000000000000000000000000000000000 0000000000000000000000000000000000000000 587be6b4c3f93f93c489c0111bba5596147a26cb b1.txt\0\
u DU N... 100644 000000 100644 100644 df967b96a579e45a18b8251732d16804b2e56a55 0000000000000000000000000000000000000000 950b81b7eee953d050aa05a641f8e056c85dd1bd c.txt\0\
u AU N... 000000 100644 000000 100644 0000000000000000000000000000000000000000 587be6b4c3f93f93c489c0111bba5596147a26cb 0000000000000000000000000000000000000000 m.txt\0\
? new\xef\x80\x8aline.txt\0");
        assert_eq!(
            (st.staged, st.unstaged, st.untracked_items, st.conflicted),
            (3, 1, 1, 4)
        );
        assert!(st.is_reliable(), "{:?}", st.unparsed);
    }

    #[test]
    fn invalid_utf8_is_kept_readably() {
        let mut bytes = head("");
        bytes.extend_from_slice(b"? ok\xff.txt\0\xff\xfe\0");
        let st = ok(&bytes);
        assert_eq!(st.untracked_items, 1);
        assert_eq!(st.unparsed, vec!["\u{fffd}\u{fffd}".to_string()]);
    }

    #[test]
    fn a_file_staged_and_edited_again_is_one_changed_entry() {
        let h = "1111111111111111111111111111111111111111";
        let mut bytes = head("");
        for (xy, path) in [("MM", "a.txt"), ("M.", "b.txt"), (".M", "c.txt")] {
            bytes.extend_from_slice(
                format!("1 {xy} N... 100644 100644 100644 {h} {h} {path}").as_bytes(),
            );
            bytes.push(0);
        }
        let s = ok(&bytes);
        assert_eq!((s.changed_entries, s.staged, s.unstaged), (3, 2, 2));
        assert!(s.unparsed.is_empty(), "{:?}", s.unparsed);
    }
}
