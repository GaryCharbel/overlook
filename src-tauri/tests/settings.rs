//! The settings store against a real file in a temporary folder.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;

use overlook_lib::core::folders::FolderError;
use overlook_lib::sources::settings::{FolderState, SettingsError, SettingsStore, folder_state};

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
}
