//! The list of folders Overlook looks in. Pure rules: no file system here.

use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderError {
    NotAbsolute,
    AlreadyAdded { existing: PathBuf },
    Inside { parent: PathBuf },
}

impl FolderError {
    /// What happened and what to do, for the UI.
    pub fn message(&self) -> (String, String) {
        match self {
            FolderError::NotAbsolute => (
                "That isn't a full folder path".into(),
                "Pick the folder with Add folder instead of typing it.".into(),
            ),
            FolderError::AlreadyAdded { existing } => (
                format!("{} is already in the list", existing.display()),
                "Nothing to do: Overlook already looks in this folder.".into(),
            ),
            FolderError::Inside { parent } => (
                format!(
                    "This folder is inside {}, which is already in the list",
                    parent.display()
                ),
                "Nothing to do: its repositories are found through the parent folder.".into(),
            ),
        }
    }
}

/// Removes `.` parts and a trailing separator, so the same folder always
/// compares equal. Does not touch the disk (no symlink resolution).
pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Windows paths are case-insensitive: compare lower-cased.
fn key(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\").to_lowercase()
}

fn is_inside(child: &Path, parent: &Path) -> bool {
    let (c, p) = (key(child), key(parent));
    let p = p.trim_end_matches('\\');
    c.len() > p.len() && c.starts_with(p) && c.as_bytes()[p.len()] == b'\\'
}

/// The list after an add, and the folders the new one replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added {
    pub folders: Vec<PathBuf>,
    pub replaced: Vec<PathBuf>,
}

/// Adds `path` to `folders`. A folder that contains existing entries
/// replaces them (they would be scanned twice otherwise).
pub fn add(folders: &[PathBuf], path: &Path) -> Result<Added, FolderError> {
    if !path.is_absolute() {
        return Err(FolderError::NotAbsolute);
    }
    let path = normalize(path);
    if let Some(existing) = folders.iter().find(|f| key(f) == key(&path)) {
        return Err(FolderError::AlreadyAdded {
            existing: existing.clone(),
        });
    }
    if let Some(parent) = folders.iter().find(|f| is_inside(&path, f)) {
        return Err(FolderError::Inside {
            parent: parent.clone(),
        });
    }
    let (replaced, mut out): (Vec<PathBuf>, Vec<PathBuf>) =
        folders.iter().cloned().partition(|f| is_inside(f, &path));
    out.push(path);
    out.sort_by_key(|p| key(p));
    Ok(Added {
        folders: out,
        replaced,
    })
}

/// True when `path` is one of `folders` or inside one (case-insensitive,
/// after normalising). Used to refuse reading anything outside the list.
pub fn covers(folders: &[PathBuf], path: &Path) -> bool {
    let path = normalize(path);
    folders
        .iter()
        .any(|f| key(f) == key(&path) || is_inside(&path, f))
}

/// Removes `path` (compared case-insensitively). Removing something not in
/// the list changes nothing.
pub fn remove(folders: &[PathBuf], path: &Path) -> Vec<PathBuf> {
    let k = key(&normalize(path));
    folders.iter().filter(|f| key(f) != k).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    #[test]
    fn adds_and_sorts() {
        let list = add(&[], &p(r"C:\Users\Sample\Desktop")).unwrap().folders;
        let list = add(&list, &p(r"D:\code")).unwrap().folders;
        let list = add(&list, &p(r"C:\Users\Sample\Code")).unwrap().folders;
        assert_eq!(
            list,
            vec![
                p(r"C:\Users\Sample\Code"),
                p(r"C:\Users\Sample\Desktop"),
                p(r"D:\code")
            ]
        );
    }

    #[test]
    fn same_folder_twice_in_any_case_or_spelling() {
        let list = vec![p(r"C:\Users\Sample\Desktop")];
        for again in [
            r"C:\Users\Sample\Desktop",
            r"c:\users\sample\desktop",
            r"C:\Users\Sample\Desktop\",
            r"C:\Users\Sample\.\Desktop",
            r"C:\Users\Sample\Code\..\Desktop",
            "C:/Users/Sample/Desktop",
        ] {
            assert!(
                matches!(add(&list, &p(again)), Err(FolderError::AlreadyAdded { .. })),
                "{again}"
            );
        }
    }

    #[test]
    fn folder_inside_an_existing_one_is_refused() {
        let list = vec![p(r"C:\Users\Sample\Desktop")];
        assert!(matches!(
            add(&list, &p(r"C:\Users\Sample\Desktop\project")),
            Err(FolderError::Inside { .. })
        ));
        // A sibling that merely starts with the same letters is fine.
        assert!(add(&list, &p(r"C:\Users\Sample\Desktop2")).is_ok());
    }

    #[test]
    fn parent_replaces_folders_inside_it() {
        let list = vec![
            p(r"C:\Users\Sample\Desktop\a"),
            p(r"C:\Users\Sample\Desktop\b"),
            p(r"D:\x"),
        ];
        let added = add(&list, &p(r"C:\Users\Sample\Desktop")).unwrap();
        assert_eq!(
            added.folders,
            vec![p(r"C:\Users\Sample\Desktop"), p(r"D:\x")]
        );
        assert_eq!(
            added.replaced,
            vec![
                p(r"C:\Users\Sample\Desktop\a"),
                p(r"C:\Users\Sample\Desktop\b")
            ]
        );
    }

    #[test]
    fn drive_roots_and_network_shares() {
        // A drive root contains everything on that drive.
        let added = add(&[p(r"C:\Users\Sample")], &p(r"C:\")).unwrap();
        assert_eq!(added.folders, vec![p(r"C:\")]);
        assert!(matches!(
            add(&[p(r"C:\")], &p(r"C:\code")),
            Err(FolderError::Inside { .. })
        ));
        // `..` at a root stays at the root.
        assert!(matches!(
            add(&[p(r"C:\")], &p(r"C:\..")),
            Err(FolderError::AlreadyAdded { .. })
        ));
        // Network shares nest the same way.
        let share = vec![p(r"\\server\share")];
        assert!(matches!(
            add(&share, &p(r"\\server\share\repos")),
            Err(FolderError::Inside { .. })
        ));
        assert!(add(&share, &p(r"\\server\other")).is_ok());
    }

    #[test]
    fn covers_the_folders_and_what_is_inside_them() {
        let list = vec![p(r"C:\Users\Sample\Desktop")];
        assert!(covers(&list, &p(r"C:\Users\Sample\Desktop")));
        assert!(covers(&list, &p(r"c:\users\sample\desktop\app")));
        assert!(!covers(&list, &p(r"C:\Users\Sample\Desktop2\app")));
        assert!(!covers(&list, &p(r"C:\Users\Sample\Desktop\..\Secret")));
        assert!(!covers(&[], &p(r"C:\x")));
    }

    #[test]
    fn relative_paths_are_refused() {
        assert_eq!(add(&[], &p(r"Desktop")), Err(FolderError::NotAbsolute));
    }

    #[test]
    fn removes_case_insensitively() {
        let list = vec![p(r"C:\Users\Sample\Desktop"), p(r"D:\code")];
        assert_eq!(
            remove(&list, &p(r"c:\users\sample\desktop\")),
            vec![p(r"D:\code")]
        );
        assert_eq!(remove(&list, &p(r"E:\nothing")), list);
    }

    #[test]
    fn messages_say_what_to_do() {
        let (title, action) = FolderError::Inside {
            parent: p(r"C:\Users\Sample\Desktop"),
        }
        .message();
        assert!(title.contains("inside"), "{title}");
        assert!(action.contains("parent folder"), "{action}");
    }
}
