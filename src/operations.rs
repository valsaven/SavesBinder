//! High-level save-binding operations shared by the UI and tests.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::database::{LinkDatabase, SaveItem};
use crate::{fsops, junction};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VerifyReport {
    pub restorable: Vec<SaveItem>,
    pub conflicts: Vec<SaveItem>,
}

pub fn bind(
    database: &mut LinkDatabase,
    storage_dir: &Path,
    original_path: &Path,
    db_path: &Path,
) -> Result<String> {
    if !storage_dir.is_dir() {
        bail!("storage folder not found: {}", storage_dir.display());
    }
    let storage = fsops::normalize(storage_dir)?;
    let original = fsops::normalize(original_path)?;
    fsops::validate_path(&original)?;
    fsops::check_write_permission(&storage)?;
    if !original.is_dir() {
        bail!("saves folder not found: {}", original.display());
    }
    let game_name = original
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.trim().is_empty())
        .context("cannot determine the game folder name")?;
    let new_dir = storage.join(&game_name);
    // Reject junction-based storage targets now, or Restore/Unbind/Delete would refuse them later.
    fsops::validate_path(&new_dir)?;
    let db_full_path = fsops::normalize(db_path)?;
    if fsops::is_nested_path(&original, &db_full_path)?
        || fsops::is_nested_path(&new_dir, &db_full_path)?
    {
        bail!("the database file must not be inside the saves or storage target folder");
    }
    fsops::check_disk_space(&original, &new_dir)?;
    if fsops::is_nested_path(&storage, &original)? {
        bail!("storage and saves paths must not be nested");
    }
    if fsops::is_reparse_point(&original)? {
        bail!("path is already a link: {}", original.display());
    }

    for existing in &database.links {
        let existing_link = fsops::normalize(&existing.link)?;
        let existing_target = fsops::normalize(&existing.target)?;
        if fsops::paths_equal(&existing_link, &original) {
            bail!("this folder is already bound");
        }
        if fsops::paths_equal(&existing_target, &new_dir) {
            bail!("name collision in storage: {}", new_dir.display());
        }
    }
    if fsops::path_exists(&new_dir) {
        bail!("destination already exists: {}", new_dir.display());
    }

    let backup_root = storage.join(".backup");
    let backup_path = fsops::move_directory_safe(&original, &new_dir, &backup_root)?;
    if let Err(error) = junction::create(&original, &new_dir) {
        let rollback = (|| -> Result<()> {
            if new_dir.is_dir() {
                let rollback_backup =
                    fsops::move_directory_safe(&new_dir, &original, &backup_root)?;
                fsops::try_delete_directory(&rollback_backup);
            }
            fsops::try_delete_directory(&backup_path);
            Ok(())
        })();
        let rollback_message = if rollback.is_err() {
            " rollback also failed; data remains in storage"
        } else {
            ""
        };
        return Err(error).context(format!(
            "cannot create a junction at {}. Saves remain in {}{}",
            original.display(),
            new_dir.display(),
            rollback_message
        ));
    }
    fsops::try_delete_directory(&backup_path);
    database.links.push(SaveItem::new(
        fsops::path_text(&new_dir),
        fsops::path_text(&original),
    ));
    database.save(db_path)?;
    Ok(game_name)
}

pub fn scan_links(links: &[SaveItem]) -> VerifyReport {
    let mut report = VerifyReport::default();
    for save in links {
        if !Path::new(&save.target).is_dir() {
            continue;
        }
        let link = Path::new(&save.link);
        // Verify is advisory: an unreadable path is treated like a missing one and
        // Restore will surface the real error if the user retries.
        match fsops::attributes(link).ok().flatten() {
            None => report.restorable.push(save.clone()),
            Some(attributes) if !attributes.is_reparse_point || !attributes.is_directory => {
                report.conflicts.push(save.clone());
            }
            Some(_) if !fsops::is_reachable_directory(link) => {
                report.restorable.push(save.clone());
            }
            // Preserve the original behavior: a junction to a different target is healthy.
            Some(_) => {}
        }
    }
    report
}

pub fn verify_links(broken: &[SaveItem]) -> Vec<String> {
    let mut failures = Vec::new();
    for item in broken {
        let result = (|| -> Result<()> {
            let link = Path::new(&item.link);
            let target = Path::new(&item.target);
            fsops::remove_link(link)?;
            junction::create(link, target)
        })();
        if let Err(error) = result {
            failures.push(format!("{}: {error:#}", item.link));
        }
    }
    failures
}

fn checked_paths(item: &SaveItem) -> Result<(PathBuf, PathBuf)> {
    let link = fsops::normalize(&item.link)?;
    let target = fsops::normalize(&item.target)?;
    fsops::validate_path(&link)?;
    fsops::validate_path(&target)?;
    if fsops::is_nested_path(&link, &target)? {
        bail!("link and target must not be nested");
    }
    Ok((link, target))
}

pub fn restore(database: &mut LinkDatabase, item: &SaveItem, db_path: &Path) -> Result<()> {
    let (link, target) = checked_paths(item)?;
    let link_parent = link.parent().context("link path has no parent directory")?;
    fsops::check_write_permission(link_parent)?;
    if target.is_dir() {
        if fsops::is_reparse_point(&target)? {
            bail!(
                "storage path is a link; refusing to move it: {}",
                target.display()
            );
        }
        fsops::check_disk_space(&target, &link)?;
    }

    fsops::remove_link(&link)?;
    if target.is_dir() {
        fs::create_dir(&link)
            .with_context(|| format!("cannot create original directory {}", link.display()))?;
        let target_parent = target
            .parent()
            .context("storage path has no parent directory")?;
        let backup_root = target_parent.join(".backup");
        let backup_path = fsops::move_directory_safe(&target, &link, &backup_root)?;
        fsops::try_delete_directory(&backup_path);
    }
    remove_from_database(database, item, db_path)
}

pub fn unbind(database: &mut LinkDatabase, item: &SaveItem, db_path: &Path) -> Result<()> {
    let (link, _target) = checked_paths(item)?;
    fsops::remove_link(&link)?;
    remove_from_database(database, item, db_path)
}

pub fn destroy(database: &mut LinkDatabase, item: &SaveItem, db_path: &Path) -> Result<()> {
    let (link, target) = checked_paths(item)?;
    if target.is_dir() && fsops::is_reparse_point(&target)? {
        bail!(
            "storage path is a link; refusing recursive delete: {}",
            target.display()
        );
    }
    fsops::remove_link(&link)?;
    if target.is_dir() {
        fs::remove_dir_all(&target)
            .with_context(|| format!("cannot delete storage folder {}", target.display()))?;
    } else if target.is_file() {
        fs::remove_file(&target)
            .with_context(|| format!("cannot delete storage file {}", target.display()))?;
    }
    remove_from_database(database, item, db_path)
}

fn remove_from_database(
    database: &mut LinkDatabase,
    item: &SaveItem,
    db_path: &Path,
) -> Result<()> {
    database.links.retain(|link| !link.same_paths(item));
    database.save(db_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_reports_real_folder_conflicts_without_deleting_them() {
        let root = std::env::temp_dir().join(format!("savesbinder-scan-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create scan directory");
        let item = SaveItem::new(
            fsops::path_text(&root),
            fsops::path_text(&root.join("link")),
        );
        fs::create_dir(root.join("link")).expect("create real link path");
        let report = scan_links(&[item]);
        assert_eq!(report.conflicts.len(), 1);
        assert!(report.restorable.is_empty());
        let _ = fs::remove_dir_all(&root);
    }
}
