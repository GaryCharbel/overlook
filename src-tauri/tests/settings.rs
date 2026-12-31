//! The settings store against a real file in a temporary folder.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;

use overlook_lib::core::folders::FolderError;
use overlook_lib::sources::settings::{
    FolderState, SettingsError, SettingsStore, folder_state, folder_states,
};

fn store() -> (tempfile::TempDir, SettingsStore) {
    let dir = tempfile::tempdir().unwrap();
    let store = SettingsStore::new(dir.path().join("config").join("settings.json"));
    (dir, store)
}

#[test]
fn starts_empty_without_creating_a_file() {
    let (_dir, store) = store();
    assert!(store.load().unwrap().folders.is_empty());
    assert!(!store.path().exists(), "reading must not create the file");
}

#[test]
fn adds_survive_a_restart() {
    let (dir, store) = store();
    let a = dir.path().join("code");
    fs::create_dir(&a).unwrap();
    store.add_folder(&a).unwrap();

    let again = SettingsStore::new(store.path().to_path_buf());
    assert_eq!(again.load().unwrap().folders, vec![a]);
    assert!(
        !store.path().with_extension("json.tmp").exists(),
        "temporary file left behind"
    );
}

#[test]
fn removes_and_saves() {
    let (dir, store) = store();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    store.add_folder(&a).unwrap();
    store.add_folder(&b).unwrap();
    store.remove_folder(&a).unwrap();
    let again = SettingsStore::new(store.path().to_path_buf());
    assert_eq!(again.load().unwrap().folders, vec![b]);
}

#[test]
fn duplicate_is_refused_and_nothing_changes() {
    let (dir, store) = store();
    let a = dir.path().join("a");
    store.add_folder(&a).unwrap();
    let before = fs::read(store.path()).unwrap();
    let err = store.add_folder(&a).unwrap_err();
    assert!(
        matches!(err, SettingsError::Folder(FolderError::AlreadyAdded { .. })),
        "{err:?}"
    );
    assert_eq!(fs::read(store.path()).unwrap(), before);
}

#[test]
fn a_broken_file_is_reported_not_overwritten() {
    let (_dir, store) = store();
    fs::create_dir_all(store.path().parent().unwrap()).unwrap();
    fs::write(store.path(), "{ not json").unwrap();

    let err = store.load().unwrap_err();
    let (title, action) = err.message();
    assert!(title.contains("couldn't read its settings file"), "{title}");
    assert!(action.contains("settings.json"), "{action}");

    // Adding must not silently replace the user's broken file either.
    assert!(store.add_folder(&PathBuf::from(r"C:\x")).is_err());
    assert_eq!(fs::read_to_string(store.path()).unwrap(), "{ not json");
}

#[test]
fn quick_adds_from_two_threads_are_both_kept() {
    let (dir, store) = store();
    let store = Arc::new(store);
    let handles: Vec<_> = (0..8)
        .map(|i| {
            let store = Arc::clone(&store);
            let path = dir.path().join(format!("folder{i}"));
            thread::spawn(move || store.add_folder(&path).unwrap())
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    assert_eq!(store.load().unwrap().folders.len(), 8);
}

#[test]
fn folder_state_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("file.txt");
    fs::write(&file, "x").unwrap();
    assert_eq!(folder_state(dir.path()), FolderState::Ok);
    assert_eq!(folder_state(&file), FolderState::NotAFolder);
    assert_eq!(folder_state(&dir.path().join("gone")), FolderState::Missing);
    assert_eq!(
        folder_states(&[dir.path().to_path_buf(), dir.path().join("gone")]),
        vec![FolderState::Ok, FolderState::Missing]
    );
}

#[test]
fn an_unreachable_share_is_not_called_missing() {
    // A share on a host that doesn't exist: Windows can't say it's gone.
    let state = folder_state(&PathBuf::from(
        r"\\overlook-test-no-such-host.invalid\share",
    ));
    assert_ne!(state, FolderState::Missing);
    assert_eq!(state, FolderState::Unreachable);
}

#[test]
fn adding_a_parent_reports_what_it_replaced() {
    let (dir, store) = store();
    let inner = dir.path().join("parent").join("inner");
    store.add_folder(&inner).unwrap();
    let (settings, replaced) = store.add_folder(&dir.path().join("parent")).unwrap();
    assert_eq!(settings.folders, vec![dir.path().join("parent")]);
    assert_eq!(replaced, vec![inner]);
}

/// A folder name that isn't valid Unicode can't be stored as JSON: the save
/// must fail with an error, never panic (release builds abort on a panic).
#[test]
fn a_name_that_cannot_be_saved_is_an_error_not_a_crash() {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    let (dir, store) = store();
    let mut odd = dir.path().as_os_str().to_owned();
    odd.push("\\");
    odd.push(OsString::from_wide(&[0xD800]));
    let err = store.add_folder(&PathBuf::from(odd)).unwrap_err();
    assert!(matches!(err, SettingsError::Unwritable { .. }), "{err:?}");
    assert!(store.load().unwrap().folders.is_empty(), "nothing saved");
}

#[test]
fn a_working_branch_survives_a_restart_and_folder_changes() {
    let (dir, store) = store();
    let repo = dir.path().join("Repo");
    store.add_folder(dir.path()).unwrap();
    store.set_working_branch(&repo, Some("next")).unwrap();
    // A folder change keeps it (every update rewrites the whole file).
    store.add_folder(&dir.path().join("..").join("other")).ok();
    let again = SettingsStore::new(store.path().to_path_buf());
    let s = again.load().unwrap();
    assert_eq!(s.working_branch_for(&repo), Some("next"));
    // Windows folder names ignore case.
    let upper = PathBuf::from(repo.to_string_lossy().to_uppercase());
    assert_eq!(s.working_branch_for(&upper), Some("next"));
    // Choosing again under another spelling replaces it, not adds one.
    again.set_working_branch(&upper, Some("main")).unwrap();
    let s = again.load().unwrap();
    assert_eq!(s.working_branch.len(), 1);
    assert_eq!(s.working_branch_for(&repo), Some("main"));
    // None goes back to the default.
    again.set_working_branch(&repo, None).unwrap();
    let s = again.load().unwrap();
    assert_eq!(s.working_branch_for(&repo), None);
    assert!(s.working_branch.is_empty());
    assert!(!s.folders.is_empty(), "folders kept");
}

#[test]
fn an_older_settings_file_without_choices_still_reads() {
    let (_dir, store) = store();
    fs::create_dir_all(store.path().parent().unwrap()).unwrap();
    fs::write(store.path(), r#"{"folders":["C:\\x"]}"#).unwrap();
    let s = store.load().unwrap();
    assert_eq!(s.folders, vec![PathBuf::from(r"C:\x")]);
    assert!(s.working_branch.is_empty());
}

#[test]
fn a_broken_file_is_not_overwritten_by_a_working_branch_choice() {
    let (_dir, store) = store();
    fs::create_dir_all(store.path().parent().unwrap()).unwrap();
    fs::write(store.path(), "{ not json").unwrap();
    let err = store
        .set_working_branch(&PathBuf::from(r"C:\x"), Some("main"))
        .unwrap_err();
    let (title, action) = err.message();
    assert!(title.contains("couldn't read its settings file"), "{title}");
    assert!(action.contains("settings.json"), "{action}");
    assert_eq!(fs::read_to_string(store.path()).unwrap(), "{ not json");
}
