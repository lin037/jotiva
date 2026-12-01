use crate::platform::{Native, StorageBackend};
use std::{
    fs::{File, OpenOptions},
    io,
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt},
    path::Path,
    ptr,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_OPEN_REPARSE_POINT, MoveFileW, ReplaceFileW,
};
fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}
impl StorageBackend for Native {
    const TEMP_ROOTS: &'static [&'static str] = &[];
    fn open_options(_mode: u32) -> OpenOptions {
        let mut options = OpenOptions::new();
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
        options
    }
    fn rename_exclusive(from: &Path, to: &Path) -> io::Result<()> {
        if unsafe { MoveFileW(wide(from).as_ptr(), wide(to).as_ptr()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
    fn swap(from: &Path, to: &Path) -> io::Result<()> {
        // Keep the displaced revision in the same directory, including on partial Win32 failures.
        let backup = tempfile::Builder::new()
            .prefix(".jot-backup-")
            .tempfile_in(to.parent().ok_or(io::ErrorKind::InvalidInput)?)?
            .into_temp_path()
            .keep()
            .map_err(io::Error::other)?;
        if unsafe {
            ReplaceFileW(
                wide(to).as_ptr(),
                wide(from).as_ptr(),
                wide(&backup).as_ptr(),
                0,
                ptr::null(),
                ptr::null(),
            )
        } == 0
        {
            let error = io::Error::last_os_error();
            // After a partial replacement the backup may be the only copy, even if empty.
            return Err(io::Error::other(format!(
                "替换失败（{error}），备份位置 {}",
                backup.display()
            )));
        }
        Self::rename_exclusive(&backup, from)
            .map_err(|e| io::Error::other(format!("原文件保存在 {}（{e}）", backup.display())))
    }
    // ReplaceFileW preserves the original file's security descriptor and attributes.
    fn copy_metadata(_original: &File, _file: &File) -> io::Result<()> {
        Ok(())
    }

    fn reserved_name(name: &str) -> bool {
        let stem = name
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_ascii_uppercase();
        matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) || stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"))
            .is_some_and(|n| {
                matches!(
                    n,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
    }
    fn invalid_name_char(c: char) -> bool {
        matches!(c, '<' | '>' | '"' | '|' | '?' | '*')
    }

    fn file_revision(path: &Path) -> Option<(u64, impl std::hash::Hash)> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
            FILE_BASIC_INFO, FileBasicInfo, GetFileInformationByHandle,
            GetFileInformationByHandleEx,
        };
        let file = Self::open_options(0).read(true).open(path).ok()?;
        let handle = file.as_raw_handle();
        let mut id = BY_HANDLE_FILE_INFORMATION::default();
        let mut basic = FILE_BASIC_INFO::default();
        // Both outputs describe this open handle. ChangeTime also detects edits when
        // another program restores LastWriteTime. Skip filesystems without this precision.
        unsafe {
            if GetFileInformationByHandle(handle, &mut id) == 0
                || GetFileInformationByHandleEx(
                    handle,
                    FileBasicInfo,
                    (&raw mut basic).cast(),
                    size_of::<FILE_BASIC_INFO>() as u32,
                ) == 0
            {
                return None;
            }
        }
        if basic.FileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY) != 0
            || id.nFileIndexHigh == 0 && id.nFileIndexLow == 0
            || basic.ChangeTime % 10_000_000 == 0
        {
            return None;
        }
        let len = (u64::from(id.nFileSizeHigh) << 32) | u64::from(id.nFileSizeLow);
        Some((
            len,
            (
                id.dwVolumeSerialNumber,
                id.nFileIndexHigh,
                id.nFileIndexLow,
                basic.CreationTime,
                basic.ChangeTime,
                basic.LastWriteTime,
            ),
        ))
    }
}
