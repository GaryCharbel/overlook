//! Rules for finding repositories under a folder. Pure: the walk itself
//! lives in `sources::discovery`; this decides what to look into and what a
//! `.git` entry means.

/// How deep below a chosen folder Overlook looks (the folder itself is 0).
pub const MAX_DEPTH: usize = 5;

/// The most folders one scan of a chosen folder visits, so a huge drive
/// can't stall the app.
pub const MAX_VISITS: usize = 20_000;

/// Dependency and build output: never worth searching inside, at any depth.
/// (A repository with one of these names is still found; the scan just
/// doesn't search inside other such folders.)
const SKIP_ANYWHERE: &[&str] = &[
    "node_modules",
    "target",
    "dist",
    "build",
    "obj",
    "venv",
    "__pycache__",
];

/// Windows system folders: skipped only directly under a drive root, so a
/// project folder that happens to be called `Windows` elsewhere is searched.
const SKIP_AT_DRIVE_ROOT: &[&str] = &[
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "$recycle.bin",
    "system volume information",
    "recovery",
];

/// Whether a folder with this name should be searched. `parent_is_drive_root`
/// is true when the folder sits directly under `C:\` or similar.
pub fn should_descend(name: &str, parent_is_drive_root: bool) -> bool {
    let lower = name.to_ascii_lowercase();
    if name.starts_with('.') || SKIP_ANYWHERE.contains(&lower.as_str()) {
        return false;
    }
    !(parent_is_drive_root && SKIP_AT_DRIVE_ROOT.contains(&lower.as_str()))
}

/// What kind of repository a folder is, from its `.git` entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RepoKind {
    /// `.git` is a folder: a normal repository.
    Main,
    /// `.git` is a file pointing at `<repo>/.git/worktrees/<name>`.
    Worktree,
    /// `.git` points somewhere else: a submodule checked out on its own, a
    /// git folder kept elsewhere, or a `.git` link.
    Linked,
}

/// Reads the contents of a `.git` file (`gitdir: <path>`).
pub fn kind_from_git_file(contents: &str) -> Option<RepoKind> {
    let target = contents
        .lines()
        .next()?
        .trim()
        .strip_prefix("gitdir:")?
        .trim();
    if target.is_empty() {
        return None;
    }
    // A worktree's gitdir is exactly `.../worktrees/<name>`: the segment
    // before the last one must be `worktrees`.
    let parts: Vec<&str> = target
        .split(['/', '\\'])
        .filter(|p| !p.is_empty())
        .collect();
    let is_worktree = parts.len() >= 2 && parts[parts.len() - 2] == "worktrees";
    Some(if is_worktree {
        RepoKind::Worktree
    } else {
        RepoKind::Linked
    })
}

/// For a worktree's `.git` file (`gitdir: <main>/.git/worktrees/<name>`),
/// the main repository's folder `<main>`, with the path's own separators.
/// None for anything else (or a relative path, which Git doesn't write for
/// worktrees).
pub fn worktree_main(contents: &str) -> Option<String> {
    let target = contents
        .lines()
        .next()?
        .trim()
        .strip_prefix("gitdir:")?
        .trim()
        .trim_end_matches(['/', '\\']);
    let is_absolute =
        target.starts_with(['/', '\\']) || (target.len() > 2 && target.as_bytes()[1] == b':');
    if !is_absolute {
        return None;
    }
    // Drop `<name>`, then `worktrees`, then `.git`.
    let cut = |s: &str| {
        s.rfind(['/', '\\'])
            .map(|i| (s[..i].to_string(), s[i + 1..].to_string()))
    };
    let (rest, _name) = cut(target)?;
    let (rest, worktrees) = cut(&rest)?;
    let (main, git) = cut(&rest)?;
    (worktrees == "worktrees" && git.eq_ignore_ascii_case(".git") && !main.is_empty())
        .then_some(main)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_worktrees_main_repository() {
        assert_eq!(
            worktree_main("gitdir: C:/code/app/.git/worktrees/feature-x\n"),
            Some("C:/code/app".into())
        );
        assert_eq!(
            worktree_main("gitdir: C:\\code\\app\\.git\\worktrees\\x"),
            Some("C:\\code\\app".into())
        );
        // A submodule, a relative path, or a stray worktrees folder: none.
        assert_eq!(worktree_main("gitdir: C:/code/app/.git/modules/lib"), None);
        assert_eq!(worktree_main("gitdir: ../.git/worktrees/x"), None);
        assert_eq!(worktree_main("gitdir: D:/worktrees/x"), None);
        assert_eq!(worktree_main(""), None);
    }

    #[test]
    fn skips_dependency_build_and_hidden_folders_everywhere() {
        for name in ["node_modules", "Target", "dist", "build", ".venv", ".cache"] {
            assert!(!should_descend(name, false), "{name}");
            assert!(!should_descend(name, true), "{name}");
        }
        for name in [
            "projects", "code", "vendor", "out", "bin", "targets", "distance",
        ] {
            assert!(should_descend(name, false), "{name}");
        }
    }

    #[test]
    fn system_folders_only_at_a_drive_root() {
        for name in ["Windows", "Program Files", "$RECYCLE.BIN", "ProgramData"] {
            assert!(!should_descend(name, true), "{name} at the root");
            assert!(should_descend(name, false), "{name} inside a project");
        }
    }

    #[test]
    fn git_file_kinds() {
        assert_eq!(
            kind_from_git_file("gitdir: C:/code/app/.git/worktrees/feature-x\n"),
            Some(RepoKind::Worktree)
        );
        assert_eq!(
            kind_from_git_file("gitdir: C:\\code\\app\\.git\\worktrees\\x"),
            Some(RepoKind::Worktree)
        );
        assert_eq!(
            kind_from_git_file("gitdir: ../.git/modules/lib"),
            Some(RepoKind::Linked)
        );
        // A path that merely contains a `worktrees` folder higher up.
        assert_eq!(
            kind_from_git_file("gitdir: D:/worktrees/client/.git/modules/lib"),
            Some(RepoKind::Linked)
        );
        assert_eq!(kind_from_git_file("gitdir:"), None);
        assert_eq!(kind_from_git_file("not a git file"), None);
        assert_eq!(kind_from_git_file(""), None);
    }
}
