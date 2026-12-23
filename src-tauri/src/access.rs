//! Folder and file access that lasts between launches, for the Mac App Store
//! build.
//!
//! The App Store build runs in the macOS App Sandbox. There, a folder the user
//! picks in an open panel, or drops on the window, can be used only until the
//! app quits. To keep using it (Showcase pins and recents, History's undo, a
//! model used in place), the app saves a security-scoped bookmark for it while
//! it still has access, and opens the bookmark again at the next launch.
//!
//! Outside the sandbox (the GitHub DMG and the Windows build) everything here
//! does nothing: [`sandboxed`] is false, so nothing is saved or opened.
//!
//! Bookmarks are kept in `access.json` in the app's data folder, as
//! `{ "<path>": "<base64 bookmark>" }`. A path whose bookmark can no longer be
//! resolved (the folder was deleted, or the disk is gone) is dropped.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const FILE: &str = "access.json";

/// True when the app runs in the macOS App Sandbox.
pub fn sandboxed() -> bool {
    cfg!(target_os = "macos") && std::env::var_os("APP_SANDBOX_CONTAINER_ID").is_some()
}

/// The user's real home folder. In the sandbox `$HOME` (and so Tauri's
/// `home_dir`) is the app's container, not the folder the user knows as home,
/// so the safety checks that refuse the home folder itself and `~/Library`
/// need the real one.
pub fn real_home() -> Option<PathBuf> {
    #[cfg(unix)]
    {
        // SAFETY: getpwuid returns a pointer into static storage or null; the
        // string is copied out before anything else can call getpw*.
        unsafe {
            let pw = libc::getpwuid(libc::getuid());
            if !pw.is_null() && !(*pw).pw_dir.is_null() {
                let dir = std::ffi::CStr::from_ptr((*pw).pw_dir);
                use std::os::unix::ffi::OsStrExt;
                return Some(PathBuf::from(std::ffi::OsStr::from_bytes(dir.to_bytes())));
            }
        }
        None
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// Saved bookmarks, managed as Tauri state.
pub struct Access {
    file: PathBuf,
    saved: Mutex<BTreeMap<String, String>>,
}

impl Access {
    /// Loads `access.json` and, in the sandbox, opens every saved bookmark for
    /// the rest of the app's life.
    pub fn load(data_dir: &Path) -> Self {
        let file = data_dir.join(FILE);
        let mut saved: BTreeMap<String, String> = std::fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if sandboxed() {
            let before = saved.len();
            let mut refreshed = false;
            saved.retain(|path, b64| match imp::open(b64) {
                Some(Opened { fresh }) => {
                    if let Some(fresh) = fresh {
                        *b64 = fresh;
                        refreshed = true;
                    }
                    true
                }
                None => {
                    log::warn!(
                        "access: a saved folder can no longer be opened: {}",
                        crate::logging::path(Path::new(path))
                    );
                    false
                }
            });
            log::info!("access: opened {} of {} saved folders", saved.len(), before);
            let me = Self {
                file,
                saved: Mutex::new(saved),
            };
            if refreshed || me.saved.lock().unwrap().len() != before {
                me.write();
            }
            return me;
        }
        Self {
            file,
            saved: Mutex::new(saved),
        }
    }

    /// Remembers `path` (a folder or a file) so it can be used after the next
    /// launch. Call it while the app has access, that is, in the command that
    /// first receives the path the user picked or dropped. Paths already
    /// covered by a saved folder are skipped. Does nothing outside the sandbox.
    pub fn remember(&self, path: &Path) {
        if !sandboxed() {
            return;
        }
        let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let key = path.to_string_lossy().into_owned();
        {
            let saved = self.saved.lock().unwrap();
            if saved.keys().any(|k| path.starts_with(k)) {
                return;
            }
        }
        match imp::create(&path) {
            Some(b64) => {
                let mut saved = self.saved.lock().unwrap();
                // A new folder that holds saved ones replaces them.
                saved.retain(|k, _| !Path::new(k).starts_with(&path));
                saved.insert(key, b64);
                drop(saved);
                self.write();
            }
            None => log::warn!(
                "access: could not save access to {}",
                crate::logging::path(&path)
            ),
        }
    }

    fn write(&self) {
        let saved = self.saved.lock().unwrap();
        let Ok(bytes) = serde_json::to_vec_pretty(&*saved) else {
            return;
        };
        let tmp = self.file.with_extension("json.tmp");
        if std::fs::write(&tmp, bytes)
            .and_then(|_| std::fs::rename(&tmp, &self.file))
            .is_err()
        {
            log::error!("access: could not write {FILE}");
        }
    }
}

struct Opened {
    /// A new bookmark to save when the old one was stale.
    fresh: Option<String>,
}

#[cfg(target_os = "macos")]
mod imp {
    use super::Opened;
    use base64::Engine;
    use objc2::runtime::Bool;
    use objc2_foundation::{
        NSData, NSString, NSURL, NSURLBookmarkCreationOptions, NSURLBookmarkResolutionOptions,
    };
    use std::path::Path;

    const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

    pub fn create(path: &Path) -> Option<String> {
        let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
        let data = url
            .bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
                NSURLBookmarkCreationOptions::WithSecurityScope,
                None,
                None,
            )
            .ok()?;
        Some(B64.encode(data.to_vec()))
    }

    pub fn open(b64: &str) -> Option<Opened> {
        let bytes = B64.decode(b64).ok()?;
        let data = NSData::with_bytes(&bytes);
        let mut stale = Bool::NO;
        // SAFETY: `stale` is a valid pointer for the call.
        let url = unsafe {
            NSURL::URLByResolvingBookmarkData_options_relativeToURL_bookmarkDataIsStale_error(
                &data,
                NSURLBookmarkResolutionOptions::WithSecurityScope,
                None,
                &mut stale,
            )
        }
        .ok()?;
        // SAFETY: plain Foundation call on a valid URL. The access is kept for
        // the app's life on purpose, so it is never stopped.
        if !unsafe { url.startAccessingSecurityScopedResource() } {
            return None;
        }
        let fresh = if stale.as_bool() {
            url.path().and_then(|p| create(Path::new(&p.to_string())))
        } else {
            None
        };
        Some(Opened { fresh })
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::Opened;
    use std::path::Path;
    pub fn create(_: &Path) -> Option<String> {
        None
    }
    pub fn open(_: &str) -> Option<Opened> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outside_the_sandbox_nothing_is_saved() {
        if sandboxed() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let a = Access::load(dir.path());
        a.remember(dir.path());
        assert!(!dir.path().join(FILE).exists());
    }

    #[cfg(unix)]
    #[test]
    fn real_home_is_a_folder() {
        assert!(real_home().is_some_and(|h| h.is_dir()));
    }
}
