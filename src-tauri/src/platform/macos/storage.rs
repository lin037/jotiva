use crate::platform::unix_storage;
use crate::platform::{Native, StorageBackend};
use std::os::fd::AsRawFd;
use std::{ffi::CString, fs::File, io, os::unix::ffi::OsStrExt, path::Path};
fn rename_with(from: &Path, to: &Path, flags: libc::c_uint) -> io::Result<()> {
    let from = CString::new(from.as_os_str().as_bytes())?;
    let to = CString::new(to.as_os_str().as_bytes())?;
    // Both C paths remain valid for this synchronous Darwin filesystem operation.
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), flags) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

impl StorageBackend for Native {
    const TEMP_ROOTS: &'static [&'static str] = unix_storage::TEMP_ROOTS;
    fn open_options(mode: u32) -> std::fs::OpenOptions {
        unix_storage::open_options(mode)
    }
    fn reserved_name(name: &str) -> bool {
        unix_storage::reserved_name(name)
    }
    fn invalid_name_char(ch: char) -> bool {
        unix_storage::invalid_name_char(ch)
    }
    fn file_revision(path: &Path) -> Option<(u64, impl std::hash::Hash)> {
        unix_storage::file_revision(path)
    }
    fn rename_exclusive(from: &Path, to: &Path) -> io::Result<()> {
        rename_with(from, to, libc::RENAME_EXCL)
    }
    fn swap(from: &Path, to: &Path) -> io::Result<()> {
        rename_with(from, to, libc::RENAME_SWAP)
    }
    fn copy_metadata(original: &File, file: &File) -> io::Result<()> {
        // Preserve Finder tags and access-control entries on the replacement.
        let flags = libc::COPYFILE_ACL | libc::COPYFILE_XATTR;
        if unsafe {
            libc::fcopyfile(
                original.as_raw_fd(),
                file.as_raw_fd(),
                std::ptr::null_mut(),
                flags,
            )
        } != 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}
