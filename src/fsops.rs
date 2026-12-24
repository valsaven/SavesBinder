//! Filesystem primitives used by bind, restore, unbind, and delete operations.

use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};

const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
const PROTECTED_PATHS: &[&str] = &[
    "c:\\windows",
    "c:\\program files",
    "c:\\program files (x86)",
    "c:\\programdata",
    "c:\\users\\all users",
    "c:\\users\\default",
    "c:\\users\\public",
    "c:\\$recycle.bin",
    "c:\\system volume information",
];

static UNIQUE_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathAttributes {
    pub is_directory: bool,
    pub is_file: bool,
    pub is_reparse_point: bool,
}

pub fn normalize(path: impl AsRef<Path>) -> Result<PathBuf> {
    let path = path.as_ref();
    let absolute = std::path::absolute(path)
        .with_context(|| format!("cannot make path absolute: {}", path.display()))?;
    let mut components: Vec<OsString> = Vec::new();
    for component in absolute.components() {
        match component {
            Component::Prefix(prefix) => components.push(prefix.as_os_str().to_os_string()),
            Component::RootDir => components.push(component.as_os_str().to_os_string()),
            Component::Normal(name) => components.push(name.to_os_string()),
            Component::CurDir => {}
            Component::ParentDir => {
                // A lexical parent may remove a normal component, but never the prefix or root.
                if components.len() > 2 {
                    components.pop();
                }
            }
        }
    }
    let mut normalized = PathBuf::new();
    for component in components {
        normalized.push(component);
    }
    Ok(normalized)
}

pub fn path_text(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\")
}

pub fn paths_equal(first: &Path, second: &Path) -> bool {
    path_text(first).to_lowercase() == path_text(second).to_lowercase()
}

pub fn path_exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// Returns `Ok(None)` only when the path does not exist; other metadata errors propagate.
pub fn attributes(path: &Path) -> Result<Option<PathAttributes>> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(error)
                .with_context(|| format!("cannot read metadata for {}", path.display()));
        }
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let attributes = metadata.file_attributes();
        Ok(Some(PathAttributes {
            is_directory: attributes & FILE_ATTRIBUTE_DIRECTORY != 0,
            is_file: attributes & FILE_ATTRIBUTE_DIRECTORY == 0,
            is_reparse_point: attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0,
        }))
    }
    #[cfg(not(windows))]
    {
        Ok(Some(PathAttributes {
            is_directory: metadata.is_dir(),
            is_file: metadata.is_file(),
            is_reparse_point: metadata.file_type().is_symlink(),
        }))
    }
}

pub fn is_reparse_point(path: &Path) -> Result<bool> {
    Ok(attributes(path)?.is_some_and(|attributes| attributes.is_reparse_point))
}

pub fn validate_path(path: &Path) -> Result<()> {
    let clean_path = normalize(path)?;
    let clean = path_text(&clean_path).to_lowercase();
    let root = clean_path
        .ancestors()
        .last()
        .map(path_text)
        .unwrap_or_default()
        .trim_end_matches('\\')
        .to_lowercase();
    if clean.is_empty() || clean == root || clean == format!("{root}\\") {
        bail!("path is a drive root: {}", path.display());
    }
    for protected in PROTECTED_PATHS {
        if clean == *protected || clean.starts_with(&format!("{protected}\\")) {
            bail!("path is a protected system directory: {}", path.display());
        }
    }

    // The path itself may be a junction during restore/unbind; inspect only its parents.
    let mut current = clean_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    while !current.as_os_str().is_empty() {
        if attributes(&current)?.is_some_and(|attributes| attributes.is_reparse_point) {
            bail!("path contains a reparse point: {}", current.display());
        }
        let Some(parent) = current.parent() else {
            break;
        };
        if parent == current {
            break;
        }
        current = parent.to_path_buf();
    }
    Ok(())
}

pub fn is_reachable_directory(path: &Path) -> bool {
    match fs::read_dir(path) {
        Ok(entries) => {
            for entry in entries {
                if entry.is_err() {
                    return false;
                }
            }
            true
        }
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => true,
        Err(_) => false,
    }
}

pub fn is_nested_path(first: &Path, second: &Path) -> Result<bool> {
    let first = path_text(&normalize(first)?).to_lowercase();
    let second = path_text(&normalize(second)?).to_lowercase();
    if first == second {
        return Ok(true);
    }
    let first_with_separator = with_separator(&first);
    let second_with_separator = with_separator(&second);
    Ok(first_with_separator.starts_with(&second_with_separator)
        || second_with_separator.starts_with(&first_with_separator))
}

fn with_separator(path: &str) -> String {
    if path.ends_with('\\') {
        path.to_owned()
    } else {
        format!("{path}\\")
    }
}

pub fn check_write_permission(path: &Path) -> Result<()> {
    let absolute = normalize(path)?;
    let directory = if absolute.is_dir() {
        absolute
    } else {
        absolute
            .parent()
            .map(Path::to_path_buf)
            .context("path has no parent directory")?
    };
    if !directory.is_dir() {
        bail!("directory not found: {}", directory.display());
    }
    let probe = directory.join(format!(".write_test_{}.tmp", unique_id()));
    let result = (|| -> Result<()> {
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&probe)
            .with_context(|| format!("cannot create write probe {}", probe.display()))?;
        drop(file);
        Ok(())
    })();
    let cleanup = fs::remove_file(&probe);
    result?;
    cleanup.with_context(|| format!("cannot remove write probe {}", probe.display()))?;
    Ok(())
}

pub fn check_disk_space(source: &Path, destination: &Path) -> Result<()> {
    let (_, size) = count_files_and_size(source)?;
    if size == 0 {
        return Ok(());
    }
    let destination = normalize(destination)?;
    let Some(root) = destination.ancestors().last() else {
        return Ok(());
    };
    if let Some(free) = available_free_space(root) {
        if free < size {
            bail!("insufficient disk space: need {size} bytes, available {free} bytes");
        }
    }
    Ok(())
}

#[cfg(windows)]
fn available_free_space(root: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let root_wide: Vec<u16> = root
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut free = 0_u64;
    // SAFETY: root_wide is NUL-terminated and all output pointers are valid for the call.
    let result = unsafe {
        GetDiskFreeSpaceExW(
            root_wide.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (result != 0).then_some(free)
}

#[cfg(not(windows))]
fn available_free_space(_root: &Path) -> Option<u64> {
    None
}

pub fn count_files_and_size(root: &Path) -> Result<(u64, u64)> {
    let mut count = 0_u64;
    let mut size = 0_u64;
    count_into(root, &mut count, &mut size)?;
    Ok((count, size))
}

fn count_into(root: &Path, count: &mut u64, size: &mut u64) -> Result<()> {
    for entry in
        fs::read_dir(root).with_context(|| format!("cannot enumerate {}", root.display()))?
    {
        let entry = entry?;
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)
            .with_context(|| format!("cannot inspect {}", path.display()))?;
        let attributes = attributes(&path)
            ?.with_context(|| format!("cannot read attributes for {}", path.display()))?;
        // Never traverse a junction or another reparse point during a destructive operation.
        if attributes.is_reparse_point {
            continue;
        }
        if attributes.is_directory {
            count_into(&path, count, size)?;
        } else if metadata.is_file() {
            *count += 1;
            *size = size.saturating_add(metadata.len());
        }
    }
    Ok(())
}

pub fn generate_unique_name(path: &Path) -> PathBuf {
    if !path_exists(path) {
        return path.to_path_buf();
    }
    let directory = path.parent().unwrap_or_else(|| Path::new(""));
    let stem = path
        .file_stem()
        .map(|value| value.to_string_lossy())
        .unwrap_or_default();
    let extension = path
        .extension()
        .map(|value| format!(".{}", value.to_string_lossy()))
        .unwrap_or_default();
    for index in 1_u64.. {
        let candidate = directory.join(format!("{stem} ({index}){extension}"));
        if !path_exists(&candidate) {
            return candidate;
        }
    }
    unreachable!("unique name search is unbounded")
}

pub fn move_directory_safe(
    source: &Path,
    destination: &Path,
    backup_root: &Path,
) -> Result<PathBuf> {
    let backup_path = backup_directory(source, backup_root)?;
    let copy_result = (|| -> Result<()> {
        copy_directory(source, destination, true)?;
        verify_move_integrity(source, destination)
    })();
    if let Err(error) = copy_result {
        try_delete_directory(destination);
        try_delete_directory(&backup_path);
        return Err(error);
    }

    if let Err(error) = fs::remove_dir_all(source) {
        // The source may be partially removed; restore it from the backup when possible.
        try_delete_directory(destination);
        let rollback = (|| -> Result<()> {
            try_delete_directory(source);
            copy_directory(&backup_path, source, false)?;
            try_delete_directory(&backup_path);
            Ok(())
        })();
        if rollback.is_err() {
            // Keep the backup for manual recovery.
        }
        return Err(error).with_context(|| format!("cannot remove source {}", source.display()));
    }
    Ok(backup_path)
}

pub fn try_delete_directory(path: &Path) {
    let Ok(Some(attributes)) = attributes(path) else {
        return;
    };
    if attributes.is_reparse_point {
        if attributes.is_directory {
            let _ = fs::remove_dir(path);
        } else {
            let _ = fs::remove_file(path);
        }
    } else if attributes.is_directory {
        let _ = fs::remove_dir_all(path);
    } else if attributes.is_file {
        let _ = fs::remove_file(path);
    }
}

pub fn remove_link(path: &Path) -> Result<()> {
    let Some(attributes) = attributes(path)? else {
        return Ok(());
    };
    if attributes.is_reparse_point {
        if attributes.is_directory {
            fs::remove_dir(path)
                .with_context(|| format!("cannot remove junction {}", path.display()))?;
        } else {
            fs::remove_file(path)
                .with_context(|| format!("cannot remove link {}", path.display()))?;
        }
        return Ok(());
    }
    if attributes.is_directory && fs::read_dir(path)?.next().is_none() {
        fs::remove_dir(path)
            .with_context(|| format!("cannot remove empty directory {}", path.display()))?;
        return Ok(());
    }
    bail!(
        "refusing to delete a real non-empty path: {}",
        path.display()
    )
}

fn backup_directory(source: &Path, backup_root: &Path) -> Result<PathBuf> {
    fs::create_dir_all(backup_root)
        .with_context(|| format!("cannot create backup root {}", backup_root.display()))?;
    let source_path = normalize(source)?;
    let name = source_path
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| "saves".to_owned());
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let backup_path = backup_root.join(format!("{name}_{timestamp}_{}", unique_id()));
    if let Err(error) = copy_directory(source, &backup_path, false) {
        try_delete_directory(&backup_path);
        return Err(error);
    }
    Ok(backup_path)
}

fn copy_directory(source: &Path, destination: &Path, resolve_conflicts: bool) -> Result<()> {
    fs::create_dir_all(destination)
        .with_context(|| format!("cannot create destination {}", destination.display()))?;
    for entry in
        fs::read_dir(source).with_context(|| format!("cannot enumerate {}", source.display()))?
    {
        let entry = entry?;
        let source_path = entry.path();
        let attributes = attributes(&source_path)
            ?.with_context(|| format!("cannot inspect {}", source_path.display()))?;
        if attributes.is_reparse_point {
            bail!(
                "refusing to copy a reparse point: {}",
                source_path.display()
            );
        }
        let mut target_path = destination.join(entry.file_name());
        if resolve_conflicts && path_exists(&target_path) {
            target_path = generate_unique_name(&target_path);
        }
        if attributes.is_directory {
            copy_directory(&source_path, &target_path, resolve_conflicts)?;
        } else if attributes.is_file {
            fs::copy(&source_path, &target_path).with_context(|| {
                format!(
                    "cannot copy {} to {}",
                    source_path.display(),
                    target_path.display()
                )
            })?;
        }
    }
    Ok(())
}

fn verify_move_integrity(source: &Path, destination: &Path) -> Result<()> {
    let (source_count, source_size) = count_files_and_size(source)?;
    let (destination_count, destination_size) = count_files_and_size(destination)?;
    if source_count != destination_count {
        bail!("file count mismatch: source={source_count}, destination={destination_count}");
    }
    if source_size != destination_size {
        bail!("size mismatch: source={source_size}, destination={destination_size}");
    }
    Ok(())
}

fn unique_id() -> u128 {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let counter = UNIQUE_COUNTER.fetch_add(1, Ordering::Relaxed) as u128;
    timestamp ^ (counter << 64) ^ (std::process::id() as u128)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_directory(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("savesbinder-{name}-{}", unique_id()));
        fs::create_dir_all(&path).expect("create test directory");
        path
    }

    #[test]
    fn move_preserves_files_and_removes_source() {
        let root = temp_directory("move");
        let source = root.join("source");
        let destination = root.join("destination");
        let backup = root.join("backup");
        fs::create_dir(&source).expect("create source");
        fs::write(source.join("save.dat"), b"save data").expect("write save");
        let backup_path =
            move_directory_safe(&source, &destination, &backup).expect("move directory");
        assert!(!source.exists());
        assert_eq!(
            fs::read(destination.join("save.dat")).expect("read moved save"),
            b"save data"
        );
        assert!(backup_path.exists());
        try_delete_directory(&root);
    }

    #[test]
    fn attributes_reports_none_only_for_missing_paths() {
        let root = temp_directory("attributes");
        assert_eq!(attributes(&root.join("missing")).expect("metadata readable"), None);
        fs::create_dir(root.join("here")).expect("create dir");
        assert!(attributes(&root.join("here"))
            .expect("metadata readable")
            .is_some());
        try_delete_directory(&root);
    }

    #[test]
    fn refuses_to_remove_a_real_non_empty_directory() {
        let root = temp_directory("remove");
        fs::write(root.join("keep"), b"keep").expect("write file");
        assert!(remove_link(&root).is_err());
        assert!(root.join("keep").exists());
        try_delete_directory(&root);
    }

    #[cfg(windows)]
    #[test]
    fn nested_paths_are_case_insensitive() {
        assert!(
            is_nested_path(Path::new("C:\\Games\\One"), Path::new("c:\\games")).expect("paths")
        );
        assert!(
            !is_nested_path(Path::new("C:\\Games\\One"), Path::new("D:\\Games")).expect("paths")
        );
    }

    #[cfg(windows)]
    #[test]
    fn normalize_collapses_parent_components_without_touching_the_filesystem() {
        assert_eq!(
            normalize("C:\\Games\\sub\\..\\Game").expect("normalize"),
            PathBuf::from("C:\\Games\\Game")
        );
        assert_eq!(
            normalize("C:\\Games\\..\\Tools\\App").expect("normalize"),
            PathBuf::from("C:\\Tools\\App")
        );
    }
}
