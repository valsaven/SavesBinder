#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use savesbinder::database::LinkDatabase;
use savesbinder::{fsops, operations};

#[test]
fn bind_restore_unbind_destroy_preserve_saves() -> Result<()> {
    let root = test_root("flow");
    let original = root.join("original");
    let storage = root.join("storage");
    let database_path = root.join("links.json");
    fs::create_dir_all(original.join("nested"))?;
    fs::create_dir_all(&storage)?;
    fs::write(original.join("nested").join("save.dat"), b"keep me")?;

    let mut database = LinkDatabase::default();
    let game_name = operations::bind(&mut database, &storage, &original, &database_path)?;
    assert_eq!(game_name, "original");
    let stored = storage.join(game_name);
    assert_attributes(&original, true, true);
    assert_eq!(
        fs::read(stored.join("nested").join("save.dat"))?,
        b"keep me"
    );
    assert_eq!(
        fs::read(original.join("nested").join("save.dat"))?,
        b"keep me"
    );
    assert_eq!(database.links.len(), 1);
    let item = database.links[0].clone();
    assert_eq!(LinkDatabase::load(&database_path)?.links, database.links);

    let report = operations::scan_links(&database.links);
    assert!(report.restorable.is_empty());
    assert!(report.conflicts.is_empty());

    operations::restore(&mut database, &item, &database_path)?;
    assert_attributes(&original, true, false);
    assert_eq!(
        fs::read(original.join("nested").join("save.dat"))?,
        b"keep me"
    );
    assert!(!stored.exists());
    assert!(database.links.is_empty());

    operations::bind(&mut database, &storage, &original, &database_path)?;
    let item = database.links[0].clone();
    operations::unbind(&mut database, &item, &database_path)?;
    assert!(!fsops::path_exists(&original));
    assert!(stored.exists());
    assert!(database.links.is_empty());

    operations::restore(&mut database, &item, &database_path)?;
    assert_eq!(
        fs::read(original.join("nested").join("save.dat"))?,
        b"keep me"
    );

    operations::bind(&mut database, &storage, &original, &database_path)?;
    let item = database.links[0].clone();
    operations::destroy(&mut database, &item, &database_path)?;
    assert!(!fsops::path_exists(&original));
    assert!(!stored.exists());
    assert!(database.links.is_empty());

    remove_tree(&root);
    Ok(())
}

#[test]
fn bind_rejects_a_junction_storage_folder() -> Result<()> {
    let root = test_root("junction-storage");
    let original = root.join("original");
    let storage_real = root.join("storage_real");
    let storage = root.join("storage");
    let database_path = root.join("links.json");
    fs::create_dir(&original)?;
    fs::create_dir(&storage_real)?;
    savesbinder::junction::create(&storage, &storage_real)?;

    let mut database = LinkDatabase::default();
    let result = operations::bind(&mut database, &storage, &original, &database_path);
    assert!(
        result.is_err(),
        "bind should reject a junction-based storage target"
    );
    assert!(database.links.is_empty());

    remove_tree(&root);
    Ok(())
}

#[test]
fn verify_detects_missing_and_real_folder_conflicts() -> Result<()> {
    let root = test_root("verify");
    let original = root.join("original");
    let storage = root.join("storage");
    let database_path = root.join("links.json");
    fs::create_dir_all(&original)?;
    fs::create_dir_all(&storage)?;

    let mut database = LinkDatabase::default();
    operations::bind(&mut database, &storage, &original, &database_path)?;
    let item = database.links[0].clone();
    fsops::remove_link(&original)?;

    let report = operations::scan_links(std::slice::from_ref(&item));
    assert_eq!(report.restorable.len(), 1);
    let failures = operations::verify_links(&report.restorable);
    assert!(failures.is_empty(), "{failures:?}");
    assert_attributes(&original, true, true);

    fsops::remove_link(&original)?;
    fs::create_dir(&original)?;
    let report = operations::scan_links(&[item]);
    assert_eq!(report.conflicts.len(), 1);
    assert!(fs::read_dir(&original)?.next().is_none());

    remove_tree(&root);
    Ok(())
}

fn test_root(name: &str) -> PathBuf {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "savesbinder-{name}-{}-{unique}",
        std::process::id()
    ));
    fs::create_dir_all(&root).expect("create test root");
    root
}

fn assert_attributes(path: &Path, is_directory: bool, is_reparse_point: bool) {
    let attributes = fsops::attributes(path)
        .expect("metadata readable")
        .expect("path exists");
    assert_eq!(attributes.is_directory, is_directory);
    assert_eq!(attributes.is_reparse_point, is_reparse_point);
}

fn remove_tree(root: &Path) {
    let original = root.join("original");
    if fsops::attributes(&original)
        .ok()
        .flatten()
        .is_some_and(|attributes| attributes.is_reparse_point)
    {
        let _ = fs::remove_dir(&original);
    }
    let _ = fs::remove_dir_all(root);
}
