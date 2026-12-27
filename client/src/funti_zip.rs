//! ADR-030. Desktop hosts only. Open the selected regular file read-only.
mod index;
use std::{fs::OpenOptions, path::Path};

pub fn list(path: &str, offset: i32) -> Option<String> {
    // Only local drive paths on Windows. Do not access shares, device
    // namespaces or alternate data streams on behalf of this command.
    #[cfg(windows)]
    if !matches!(path.as_bytes(), [b'a'..=b'z' | b'A'..=b'Z', b':', ..])
        || path[2..].contains(':')
    {
        return None;
    }
    let path = Path::new(path);
    if path.components().any(|c| c == std::path::Component::ParentDir) {
        return None;
    }
    if !path.is_absolute() || !path.extension()?.eq_ignore_ascii_case("zip")
        || !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(hbb_common::libc::O_NONBLOCK | hbb_common::libc::O_NOFOLLOW);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.custom_flags(0x00200000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    let file = opts.open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    index::page(file, usize::try_from(offset).ok()?)
}
