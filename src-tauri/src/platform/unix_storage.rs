pub const TEMP_ROOTS: &[&str] = &["/tmp", "/var/tmp"];
use std::{fs::OpenOptions, os::unix::fs::OpenOptionsExt};
pub fn open_options(mode: u32) -> OpenOptions {
    let mut options = OpenOptions::new();
    options
        .mode(mode)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    options
}

pub fn reserved_name(_: &str) -> bool {
    false
}
pub fn invalid_name_char(_: char) -> bool {
    false
}

/// File identity plus content change time for validating a disposable read cache.
pub fn file_revision(path: &std::path::Path) -> Option<(u64, impl std::hash::Hash)> {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::symlink_metadata(path).ok()?;
    // Skip filesystems with no inode or only second-resolution change timestamps.
    if !m.is_file() || m.ino() == 0 || m.ctime_nsec() == 0 {
        return None;
    }
    Some((
        m.len(),
        (
            m.dev(),
            m.ino(),
            m.mtime(),
            m.mtime_nsec(),
            m.ctime(),
            m.ctime_nsec(),
        ),
    ))
}
