//! JSON database compatible with the original SavesBinder files.

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::fsops;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SaveItem {
    pub target: String,
    pub link: String,
}

impl SaveItem {
    pub fn new(target: impl Into<String>, link: impl Into<String>) -> Self {
        Self {
            target: target.into(),
            link: link.into(),
        }
    }

    pub fn target_text(&self) -> String {
        format!("target: \"{}\"", self.target)
    }

    pub fn link_text(&self) -> String {
        format!("link: \"{}\"", self.link)
    }

    pub fn same_paths(&self, other: &Self) -> bool {
        fsops::paths_equal(Path::new(&self.target), Path::new(&other.target))
            && fsops::paths_equal(Path::new(&self.link), Path::new(&other.link))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct LinkDatabase {
    pub links: Vec<SaveItem>,
}

impl LinkDatabase {
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let file =
            File::open(path).with_context(|| format!("cannot open database {}", path.display()))?;
        let value: Value = serde_json::from_reader(file)
            .with_context(|| format!("cannot parse database {}", path.display()))?;
        Self::from_value(value)
    }

    fn from_value(value: Value) -> Result<Self> {
        if value.is_null() {
            return Ok(Self::default());
        }
        let Value::Object(root) = value else {
            bail!("database root must be an object");
        };
        let links = field(&root, "links");
        let entries = match links {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(entries)) => entries
                .iter()
                .filter(|entry| !entry.is_null())
                .map(parse_save_item)
                .collect::<Result<Vec<_>>>()?,
            Some(_) => bail!("database field 'links' must be an array"),
        };
        Ok(Self { links: entries })
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        let full_path = fsops::normalize(path)?;
        if let Some(parent) = full_path.parent() {
            fs::create_dir_all(parent).with_context(|| {
                format!("cannot create database directory {}", parent.display())
            })?;
        }
        let json = serde_json::to_string_pretty(self).context("cannot serialize database")?;
        let mut tmp_name = full_path.as_os_str().to_os_string();
        tmp_name.push(".tmp");
        let tmp_path = PathBuf::from(tmp_name);
        fs::write(&tmp_path, json)
            .with_context(|| format!("cannot write temporary database {}", tmp_path.display()))?;
        if let Err(error) = replace_file(&tmp_path, &full_path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(error).with_context(|| {
                format!(
                    "cannot replace database {} with {}",
                    tmp_path.display(),
                    full_path.display()
                )
            });
        }
        Ok(())
    }
}

fn field<'a>(object: &'a Map<String, Value>, name: &str) -> Option<&'a Value> {
    object
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value)
}

fn parse_save_item(value: &Value) -> Result<SaveItem> {
    let Value::Object(object) = value else {
        bail!("database link entries must be objects");
    };
    Ok(SaveItem {
        target: string_field(object, "target")?,
        link: string_field(object, "link")?,
    })
}

fn string_field(object: &Map<String, Value>, name: &str) -> Result<String> {
    match field(object, name) {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(value)) => Ok(value.clone()),
        Some(_) => bail!("database field '{name}' must be a string"),
    }
}

#[cfg(windows)]
fn replace_file(source: &Path, destination: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING};

    let source_wide: Vec<u16> = source
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let destination_wide: Vec<u16> = destination
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: both pointers refer to live, NUL-terminated UTF-16 strings for the call.
    let result = unsafe {
        MoveFileExW(
            source_wide.as_ptr(),
            destination_wide.as_ptr(),
            MOVEFILE_REPLACE_EXISTING,
        )
    };
    if result == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}

#[cfg(not(windows))]
fn replace_file(source: &Path, destination: &Path) -> Result<()> {
    fs::rename(source, destination)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_case_insensitive_fields_and_ignores_null_entries() {
        let database = LinkDatabase::from_value(serde_json::json!({
            "Links": [
                null,
                {"Target": "D:\\saves\\game", "LiNk": "C:\\game"},
                {"target": null, "link": 4}
            ]
        }));
        assert!(database.is_err());

        let database = LinkDatabase::from_value(serde_json::json!({
            "Links": [null, {"Target": "D:\\saves\\game", "LiNk": "C:\\game"}]
        }))
        .expect("valid database");
        assert_eq!(database.links.len(), 1);
        assert_eq!(database.links[0].target, "D:\\saves\\game");
        assert_eq!(database.links[0].link, "C:\\game");
    }

    #[test]
    fn missing_or_null_links_produce_an_empty_database() {
        assert_eq!(
            LinkDatabase::from_value(serde_json::json!({})).expect("empty object"),
            LinkDatabase::default()
        );
        assert_eq!(
            LinkDatabase::from_value(serde_json::json!({"links": null})).expect("null links"),
            LinkDatabase::default()
        );
    }
}
