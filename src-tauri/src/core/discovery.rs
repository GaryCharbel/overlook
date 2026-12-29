//! Rules for finding repositories under a folder. Pure: the walk itself
//! lives in `sources::discovery`; this decides what to look into and what a
//! `.git` entry means.

/// How deep below a chosen folder Overlook looks (the folder itself is 0).
pub const MAX_DEPTH: usize = 3;

/// The most folders one scan visits, so a huge drive can't stall the app.
pub const MAX_VISITS: usize = 20_000;

/// Folders never worth looking into: dependency and build output, and
/// Windows system folders.
const SKIP: &[&str] = &[
    "node_modules",
    "target",
    "dist",
    "build",
    "out",
    "bin",
    "obj",
    "vendor",
    "venv",
    "__pycache__",
    "$recycle.bin",
    "system volume information",
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "appdata",
];

/// Whether a folder with this name should be looked into.
pub fn should_descend(name: &str) -> bool {
    !name.starts_with('.') && !SKIP.contains(&name.to_ascii_lowercase().as_str())
}

/// What kind of repository a folder is, from its `.git` entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RepoKind {
    /// `.git` is a folder: a normal repository.
    Main,
    /// `.git` is a file pointing into another repository's `worktrees/`.
    Worktree,
    /// `.git` is a file pointing into a `modules/` folder (a submodule
    /// checked out on its own) or somewhere else.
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
    let normalized = target.replace('\\', "/");
    Some(if normalized.contains("/worktrees/") {
        RepoKind::Worktree
    } else {
        RepoKind::Linked
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_dependency_build_hidden_and_system_folders() {
        for name in [
            "node_modules",
            "Target",
            "dist",
            ".venv",
            ".cache",
            "$RECYCLE.BIN",
            "AppData",
            "Program Files",
        ] {
            assert!(!should_descend(name), "{name}");
        }
        for name in [
            "projects", "code", "my-app", "Desktop", "targets", "distance",
        ] {
            assert!(should_descend(name), "{name}");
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
        assert_eq!(kind_from_git_file("gitdir:"), None);
        assert_eq!(kind_from_git_file("not a git file"), None);
        assert_eq!(kind_from_git_file(""), None);
    }
}
