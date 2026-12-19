//! File operations that never overwrite.
//!
//! `std::fs::rename` silently replaces an existing target on macOS/Linux, so
//! moves use the OS's exclusive rename instead: `renamex_np(RENAME_EXCL)` on
//! macOS, `MoveFileExW` without `MOVEFILE_REPLACE_EXISTING` on Windows. Across
//! volumes a move is copy (to a new file only) → fsync → verify hash → delete.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::Path;

/// Renames `from` → `to`, failing with `AlreadyExists` if `to` exists.
pub fn rename_noreplace(from: &Path, to: &Path) -> io::Result<()> {
    imp::rename_noreplace(from, to)
}

pub fn is_cross_device(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::CrossesDevices || imp::is_cross_device(e)
}

/// Moves a file without ever replacing `to`. Cross-volume moves are verified
/// against `expected_hash` (BLAKE3 hex) before the source is deleted.
pub fn move_file(from: &Path, to: &Path, expected_hash: &str) -> io::Result<()> {
    match rename_noreplace(from, to) {
        Err(e) if is_cross_device(&e) => {
            copy_verified(from, to, expected_hash)?;
            fs::remove_file(from)
        }
        other => other,
    }
}

/// Copies into a NEW file, fsyncs it, and checks its hash. On any failure the
/// partial copy is removed and the source is untouched.
pub fn copy_verified(from: &Path, to: &Path, expected_hash: &str) -> io::Result<()> {
    let result = (|| {
        let mut src = File::open(from)?;
        let mut dst = OpenOptions::new().write(true).create_new(true).open(to)?;
        io::copy(&mut src, &mut dst)?;
        dst.sync_all()?;
        drop(dst);
        if let Ok(modified) = src.metadata().and_then(|m| m.modified()) {
            let _ = File::options()
                .write(true)
                .open(to)
                .and_then(|f| f.set_modified(modified));
        }
        let got = crate::scan::hash_file(to)?;
        if got != expected_hash {
            return Err(io::Error::other("copy verification failed"));
        }
        Ok(())
    })();
    if let Err(e) = &result
        && e.kind() != io::ErrorKind::AlreadyExists
    {
        let _ = fs::remove_file(to);
    }
    result
}

/// Files that OSes drop into folders on their own; a folder holding only
/// these counts as empty.
const OS_LITTER: &[&str] = &[".DS_Store", "Thumbs.db", "desktop.ini", "Icon\r"];

/// Removes `dir` if it is empty (ignoring OS litter). Returns whether it did.
pub fn remove_dir_if_empty(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    let mut litter = vec![];
    for e in entries.flatten() {
        let name = e.file_name();
        if OS_LITTER.iter().any(|l| name == *l) {
            litter.push(e.path());
        } else {
            return false;
        }
    }
    for l in litter {
        let _ = fs::remove_file(l);
    }
    fs::remove_dir(dir).is_ok()
}

/// Modification time in ms since the epoch (for change detection on undo).
pub fn mtime_ms(meta: &fs::Metadata) -> Option<i64> {
    let t = meta.modified().ok()?;
    let d = t.duration_since(std::time::UNIX_EPOCH).ok()?;
    i64::try_from(d.as_millis()).ok()
}

#[cfg(target_os = "macos")]
mod imp {
    use std::ffi::CString;
    use std::io;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    pub fn rename_noreplace(from: &Path, to: &Path) -> io::Result<()> {
        let f = CString::new(from.as_os_str().as_bytes())?;
        let t = CString::new(to.as_os_str().as_bytes())?;
        // SAFETY: both are valid NUL-terminated C strings that outlive the call.
        let rc = unsafe { libc::renamex_np(f.as_ptr(), t.as_ptr(), libc::RENAME_EXCL) };
        if rc == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    pub fn is_cross_device(e: &io::Error) -> bool {
        e.raw_os_error() == Some(libc::EXDEV)
    }
}

#[cfg(windows)]
mod imp {
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use windows::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};
    use windows::core::PCWSTR;

    fn wide(p: &Path) -> Vec<u16> {
        p.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    pub fn rename_noreplace(from: &Path, to: &Path) -> io::Result<()> {
        let (f, t) = (wide(from), wide(to));
        // No MOVEFILE_REPLACE_EXISTING: fails if `to` exists. No
        // MOVEFILE_COPY_ALLOWED: cross-volume moves are verified by us.
        // SAFETY: both buffers are NUL-terminated and outlive the call.
        unsafe {
            MoveFileExW(
                PCWSTR(f.as_ptr()),
                PCWSTR(t.as_ptr()),
                MOVEFILE_WRITE_THROUGH,
            )
        }
        .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xFFFF))
    }

    pub fn is_cross_device(e: &io::Error) -> bool {
        e.raw_os_error() == Some(17) // ERROR_NOT_SAME_DEVICE
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod imp {
    use std::io;
    use std::path::Path;

    /// Portable fallback: a hard link fails if the target exists.
    pub fn rename_noreplace(from: &Path, to: &Path) -> io::Result<()> {
        std::fs::hard_link(from, to)?;
        std::fs::remove_file(from)
    }

    pub fn is_cross_device(e: &io::Error) -> bool {
        e.raw_os_error() == Some(libc::EXDEV)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_overwrites() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("a.txt"), d.path().join("b.txt"));
        fs::write(&a, "A").unwrap();
        fs::write(&b, "B").unwrap();
        let e = rename_noreplace(&a, &b).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&b).unwrap(), "B");
        assert!(a.exists());
        // Case-only twin on a case-insensitive disk is the same file: also refused.
        let upper = d.path().join("B.TXT");
        if upper.exists() {
            assert!(rename_noreplace(&a, &upper).is_err());
        }
        let c = d.path().join("c.txt");
        rename_noreplace(&a, &c).unwrap();
        assert!(!a.exists() && c.exists());
    }

    #[test]
    fn verified_copy_refuses_existing_and_cleans_partial() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("a.bin"), d.path().join("b.bin"));
        fs::write(&a, vec![7u8; 10_000]).unwrap();
        let h = crate::scan::hash_file(&a).unwrap();
        copy_verified(&a, &b, &h).unwrap();
        assert_eq!(fs::read(&b).unwrap(), fs::read(&a).unwrap());
        // Existing target is left alone.
        fs::write(&b, "keep").unwrap();
        assert!(copy_verified(&a, &b, &h).is_err());
        assert_eq!(fs::read_to_string(&b).unwrap(), "keep");
        // Hash mismatch: copy removed.
        let c = d.path().join("c.bin");
        assert!(copy_verified(&a, &c, "0000").is_err());
        assert!(!c.exists());
    }

    #[test]
    fn empty_means_only_os_litter() {
        let d = tempfile::tempdir().unwrap();
        let x = d.path().join("x");
        fs::create_dir(&x).unwrap();
        fs::write(x.join(".DS_Store"), "").unwrap();
        assert!(remove_dir_if_empty(&x));
        fs::create_dir(&x).unwrap();
        fs::write(x.join("real.txt"), "").unwrap();
        assert!(!remove_dir_if_empty(&x));
        assert!(x.join("real.txt").exists());
    }
}
