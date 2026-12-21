//! NTFS directory junction creation through the Win32 reparse-point API.

use std::path::Path;

use anyhow::{bail, Context, Result};

use crate::fsops;

#[cfg(windows)]
const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00A4;
#[cfg(windows)]
const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;

pub fn create(link_path: &Path, target_path: &Path) -> Result<()> {
    let target = fsops::normalize(target_path)?;
    let link = fsops::normalize(link_path)?;
    if !target.is_dir() {
        bail!("junction target does not exist: {}", target.display());
    }
    if fsops::path_exists(&link) {
        bail!("link path already exists: {}", link.display());
    }
    let parent = link.parent().context("link path has no parent directory")?;
    if !parent.is_dir() {
        bail!("link parent directory does not exist: {}", parent.display());
    }
    std::fs::create_dir(&link)
        .with_context(|| format!("cannot create link directory {}", link.display()))?;

    let result = create_reparse_point(&link, &target);
    if result.is_err() {
        // This is deliberately non-recursive: a junction must never be followed.
        if let Some(attributes) = fsops::attributes_or_null(&link) {
            if attributes.is_directory {
                let _ = std::fs::remove_dir(&link);
            }
        }
    }
    result
}

#[cfg(windows)]
fn create_reparse_point(link: &Path, target: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    use windows_sys::Win32::Foundation::{GENERIC_WRITE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_NONE,
        OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;

    let link_wide: Vec<u16> = link
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: link_wide is a live NUL-terminated path and all other arguments are valid constants.
    let handle = unsafe {
        CreateFileW(
            link_wide.as_ptr(),
            GENERIC_WRITE,
            FILE_SHARE_NONE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(std::io::Error::last_os_error()).context("cannot open link path");
    }
    // SAFETY: CreateFileW returned a new owned handle; File closes it on drop.
    let file = unsafe { std::fs::File::from_raw_handle(handle) };
    let buffer = reparse_buffer(target)?;
    let buffer_length = u32::try_from(buffer.len()).context("reparse buffer is too large")?;
    let mut bytes_returned = 0_u32;
    // SAFETY: file owns a valid handle, buffer remains alive for the call, and optional outputs are null.
    let result = unsafe {
        DeviceIoControl(
            file.as_raw_handle(),
            FSCTL_SET_REPARSE_POINT,
            buffer.as_ptr().cast(),
            buffer_length,
            std::ptr::null_mut(),
            0,
            &mut bytes_returned,
            std::ptr::null_mut(),
        )
    };
    if result == 0 {
        return Err(std::io::Error::last_os_error()).context("cannot set junction reparse point");
    }
    Ok(())
}

#[cfg(not(windows))]
fn create_reparse_point(_link: &Path, _target: &Path) -> Result<()> {
    bail!("NTFS junctions are supported only on Windows")
}

#[cfg(windows)]
fn reparse_buffer(target: &Path) -> Result<Vec<u8>> {
    let target = fsops::path_text(target);
    let substitute = utf16_with_nul(&format!("\\??\\{target}"));
    let print = utf16_with_nul(&target);
    let data_length = 8_usize
        .checked_add(substitute.len())
        .and_then(|length| length.checked_add(print.len()))
        .context("reparse data is too large")?;
    let data_length_u16 = u16::try_from(data_length).context("reparse data exceeds u16")?;
    let substitute_length =
        u16::try_from(substitute.len().saturating_sub(2)).context("substitute name exceeds u16")?;
    let print_offset = u16::try_from(substitute.len()).context("print name offset exceeds u16")?;
    let print_length =
        u16::try_from(print.len().saturating_sub(2)).context("print name exceeds u16")?;
    let buffer_length = 16_usize
        .checked_add(substitute.len())
        .and_then(|length| length.checked_add(print.len()))
        .context("reparse buffer is too large")?;
    let mut buffer = vec![0_u8; buffer_length];
    buffer[0..4].copy_from_slice(&IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
    buffer[4..6].copy_from_slice(&data_length_u16.to_le_bytes());
    buffer[8..10].copy_from_slice(&0_u16.to_le_bytes());
    buffer[10..12].copy_from_slice(&substitute_length.to_le_bytes());
    buffer[12..14].copy_from_slice(&print_offset.to_le_bytes());
    buffer[14..16].copy_from_slice(&print_length.to_le_bytes());
    buffer[16..16 + substitute.len()].copy_from_slice(&substitute);
    buffer[16 + substitute.len()..].copy_from_slice(&print);
    Ok(buffer)
}

#[cfg(windows)]
fn utf16_with_nul(value: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity((value.len() + 1) * 2);
    for unit in value.encode_utf16().chain(std::iter::once(0)) {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn reparse_buffer_has_mount_point_tag_and_utf16_names() {
        let buffer = reparse_buffer(Path::new("D:\\saves\\game")).expect("buffer");
        assert_eq!(&buffer[0..4], &IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
        assert!(buffer.windows(2).any(|pair| pair == [b'D', 0]));
        assert!(buffer.ends_with(&[0, 0]));
    }
}
