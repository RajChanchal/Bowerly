//! Folder scanning: which files a sort may touch, and why others are skipped.
//! Read-only. Never follows symlinks, never descends into app/library
//! packages, and refuses system folders outright.

use crate::classify::kind::{FileKind, extension, kind_from_ext};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedFile {
    #[serde(skip)]
    pub path: PathBuf,
    /// Absolute path as text (UI, logs).
    pub path_text: String,
    /// Path relative to the scanned folder, `/`-separated.
    pub rel_path: String,
    pub name: String,
    pub ext: Option<String>,
    pub kind: FileKind,
    pub size: u64,
    /// Last-modified time, ms since the Unix epoch.
    pub modified_ms: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SkipReason {
    Hidden,
    System,
    Symlink,
    /// App bundles, photo libraries and other folders that look like one file.
    Package,
    /// Still downloading or being written.
    InUse,
    Permission,
    /// Category folder from an earlier sort.
    SortedFolder,
    /// On the user's "Excluded folders and files" list.
    Excluded,
    /// Looks like it holds passwords or keys, and Privacy mode says to leave
    /// such files alone.
    Sensitive,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Skipped {
    pub rel_path: String,
    pub reason: SkipReason,
    pub is_dir: bool,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub files: Vec<ScannedFile>,
    /// Up to MAX_LISTED_SKIPS entries (hidden files are only counted).
    pub skipped: Vec<Skipped>,
    pub skipped_counts: BTreeMap<SkipReason, u64>,
}

const MAX_LISTED_SKIPS: usize = 500;
const MAX_DEPTH: usize = 32;

#[derive(Debug, Clone)]
pub struct ScanOptions {
    pub include_subfolders: bool,
    /// Folder names (any language) Bowerly uses for categories; skipped when recursing.
    pub sorted_folder_names: Vec<String>,
    /// Files modified more recently than this are treated as still being written.
    pub settle_time: Duration,
    /// Skip files that look like they're still being written. Off for
    /// read-only browsing (Showcase), where a half-written file is harmless.
    pub skip_in_use: bool,
    /// Settings → Privacy → Excluded folders and files.
    pub excluded: Exclusions,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            include_subfolders: false,
            sorted_folder_names: vec![],
            settle_time: Duration::from_secs(3),
            skip_in_use: true,
            excluded: Exclusions::default(),
        }
    }
}

/// The exclusion list: absolute paths (a file, or a folder and everything in
/// it) and name patterns with `*` and `?` (matched against each file and
/// folder name). Case-insensitive, like the default disks on macOS/Windows.
#[derive(Debug, Clone, Default)]
pub struct Exclusions {
    paths: Vec<String>,
    patterns: Vec<String>,
}

impl Exclusions {
    pub fn new(entries: &[String]) -> Self {
        let mut ex = Self::default();
        for e in entries.iter().map(|e| e.trim()).filter(|e| !e.is_empty()) {
            if e.contains(['/', '\\']) {
                ex.paths.push(norm(e));
            } else {
                ex.patterns.push(e.to_lowercase());
            }
        }
        ex
    }

    pub fn is_empty(&self) -> bool {
        self.paths.is_empty() && self.patterns.is_empty()
    }

    pub fn matches(&self, path: &Path, name: &str) -> bool {
        let lname = name.to_lowercase();
        if self
            .patterns
            .iter()
            .any(|p| glob(p.as_bytes(), lname.as_bytes()))
        {
            return true;
        }
        if self.paths.is_empty() {
            return false;
        }
        let p = norm(&path.to_string_lossy());
        self.paths
            .iter()
            .any(|e| p == *e || (p.starts_with(e.as_str()) && p[e.len()..].starts_with('/')))
    }
}

/// Lowercase, `/`-separated, without a trailing separator.
fn norm(p: &str) -> String {
    let s = p.replace('\\', "/").to_lowercase();
    let trimmed = s.trim_end_matches('/');
    if trimmed.is_empty() {
        s
    } else {
        trimmed.to_string()
    }
}

/// `*` = any run of characters, `?` = one character.
fn glob(pat: &[u8], text: &[u8]) -> bool {
    let (mut p, mut t) = (0, 0);
    let (mut star, mut mark) = (None, 0);
    while t < text.len() {
        if p < pat.len() && (pat[p] == b'?' || pat[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pat.len() && pat[p] == b'*' {
            star = Some(p);
            mark = t;
            p += 1;
        } else if let Some(sp) = star {
            p = sp + 1;
            mark += 1;
            t = mark;
        } else {
            return false;
        }
    }
    while p < pat.len() && pat[p] == b'*' {
        p += 1;
    }
    p == pat.len()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
pub enum RootRefusal {
    #[error("folder not found")]
    NotFound,
    #[error("not a folder")]
    NotDirectory,
    #[error("system folders can't be sorted")]
    SystemFolder,
    #[error("the home folder itself can't be sorted; pick a folder inside it")]
    HomeFolder,
    #[error("Bowerly's own data folder can't be sorted")]
    AppData,
}

impl RootRefusal {
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotFound => "folderNotFound",
            Self::NotDirectory => "notAFolder",
            Self::SystemFolder => "systemFolder",
            Self::HomeFolder => "homeFolder",
            Self::AppData => "appDataFolder",
        }
    }
}

/// Validates the folder the user picked. Returns its canonical path.
pub fn guard_root(
    root: &Path,
    home: Option<&Path>,
    app_data: &Path,
) -> Result<PathBuf, RootRefusal> {
    let canon = std::fs::canonicalize(root).map_err(|_| RootRefusal::NotFound)?;
    if !canon.is_dir() {
        return Err(RootRefusal::NotDirectory);
    }
    // Drive/volume roots.
    if canon.parent().is_none() {
        return Err(RootRefusal::SystemFolder);
    }
    let canon_or = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    if canon.starts_with(canon_or(app_data)) {
        return Err(RootRefusal::AppData);
    }
    if let Some(home) = home.map(canon_or) {
        if canon == home {
            return Err(RootRefusal::HomeFolder);
        }
        for inside in ["Library", "AppData", ".config", ".local"] {
            if canon.starts_with(home.join(inside)) {
                return Err(RootRefusal::SystemFolder);
            }
        }
    }
    if is_system_path(&canon) {
        return Err(RootRefusal::SystemFolder);
    }
    Ok(canon)
}

fn is_system_path(p: &Path) -> bool {
    #[cfg(windows)]
    {
        let s = p.to_string_lossy().to_lowercase();
        let s = s.trim_start_matches(r"\\?\");
        let rest = s.get(3..).unwrap_or(""); // after "c:\"
        let top = rest.split('\\').next().unwrap_or("");
        matches!(
            top,
            "windows"
                | "program files"
                | "program files (x86)"
                | "programdata"
                | "$recycle.bin"
                | "system volume information"
                | "recovery"
        ) || (top == "users" && !rest.contains('\\'))
    }
    #[cfg(not(windows))]
    {
        const SYSTEM: &[&str] = &[
            "/System",
            "/Library",
            "/Applications",
            "/usr",
            "/bin",
            "/sbin",
            "/etc",
            "/var",
            "/private",
            "/opt",
            "/dev",
            "/cores",
            "/proc",
            "/sys",
            "/boot",
            "/lib",
            "/lib64",
            "/snap",
            "/run",
            "/root",
        ];
        // `/Volumes`, `/Users`, `/home`, `/media` themselves (not what's inside).
        const CONTAINERS: &[&str] = &["/Volumes", "/Users", "/home", "/media", "/mnt"];
        // Temp dirs live under /private/var or /var: allow them (tests, Downloads on some setups).
        let s = p.to_string_lossy();
        if s.starts_with("/private/var/folders/")
            || s.starts_with("/var/folders/")
            || s.starts_with("/private/tmp/")
            || s.starts_with("/tmp/")
        {
            return false;
        }
        CONTAINERS.iter().any(|c| p == Path::new(c)) || SYSTEM.iter().any(|sys| p.starts_with(sys))
    }
}

/// Directory extensions macOS shows as single files.
const PACKAGE_EXTS: &[&str] = &[
    "app",
    "bundle",
    "framework",
    "plugin",
    "kext",
    "photoslibrary",
    "musiclibrary",
    "tvlibrary",
    "imovielibrary",
    "fcpbundle",
    "logicx",
    "band",
    "rtfd",
    "pages",
    "numbers",
    "key",
    "lrlibrary",
    "xcodeproj",
    "xcworkspace",
    "sparsebundle",
    "download",
    "playground",
    "scriptd",
];
/// Folders that belong to tools, not people.
const TOOL_DIRS: &[&str] = &[
    "node_modules",
    "__pycache__",
    "$RECYCLE.BIN",
    "System Volume Information",
    "target",
];
const SYSTEM_FILES: &[&str] = &[
    "desktop.ini",
    "thumbs.db",
    "ehthumbs.db",
    "icon\r",
    "$recycle.bin",
];
/// Partial downloads / temp files.
const INCOMPLETE_EXTS: &[&str] = &[
    "crdownload",
    "part",
    "partial",
    "opdownload",
    "tmp",
    "temp",
    "download",
    "!ut",
    "icloud",
];

pub fn scan(root: &Path, opts: &ScanOptions) -> ScanResult {
    let mut res = ScanResult::default();
    let now = SystemTime::now();
    let sorted_names: Vec<String> = opts
        .sorted_folder_names
        .iter()
        .map(|n| n.to_lowercase())
        .collect();
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let mut entries: Vec<_> = match std::fs::read_dir(&dir) {
            Ok(rd) => rd.filter_map(Result::ok).collect(),
            Err(_) => {
                skip(&mut res, root, &dir, SkipReason::Permission, true);
                continue;
            }
        };
        entries.sort_by_key(|e| e.file_name());
        let mut subdirs = Vec::new();
        for entry in entries {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(ft) = entry.file_type() else {
                skip(&mut res, root, &path, SkipReason::Permission, false);
                continue;
            };
            if ft.is_symlink() {
                skip(&mut res, root, &path, SkipReason::Symlink, false);
                continue;
            }
            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(_) => {
                    skip(&mut res, root, &path, SkipReason::Permission, ft.is_dir());
                    continue;
                }
            };
            if ft.is_dir() && !opts.include_subfolders {
                continue; // not walking folders: they're neither files nor skips
            }
            if opts.excluded.matches(&path, &name) {
                skip(&mut res, root, &path, SkipReason::Excluded, ft.is_dir());
                continue;
            }
            if name.starts_with('.') || is_hidden_attr(&meta) {
                count_only(&mut res, SkipReason::Hidden);
                continue;
            }
            if ft.is_dir() {
                let ext = extension(&name);
                if ext.as_deref().is_some_and(|e| PACKAGE_EXTS.contains(&e)) {
                    skip(&mut res, root, &path, SkipReason::Package, true);
                } else if TOOL_DIRS.iter().any(|t| t.eq_ignore_ascii_case(&name))
                    || is_system_attr(&meta)
                {
                    skip(&mut res, root, &path, SkipReason::System, true);
                } else if depth == 0 && sorted_names.contains(&name.to_lowercase()) {
                    skip(&mut res, root, &path, SkipReason::SortedFolder, true);
                } else if depth + 1 < MAX_DEPTH {
                    subdirs.push(path);
                }
                continue;
            }
            if !ft.is_file() {
                continue; // sockets, devices, …
            }
            if SYSTEM_FILES.contains(&name.to_lowercase().as_str()) || is_system_attr(&meta) {
                skip(&mut res, root, &path, SkipReason::System, false);
                continue;
            }
            let ext = extension(&name);
            let recent = meta
                .modified()
                .ok()
                .and_then(|m| now.duration_since(m).ok())
                .is_some_and(|age| age < opts.settle_time);
            if opts.skip_in_use
                && (ext.as_deref().is_some_and(|e| INCOMPLETE_EXTS.contains(&e))
                    || recent
                    || locked_by_writer(&path))
            {
                skip(&mut res, root, &path, SkipReason::InUse, false);
                continue;
            }
            res.files.push(ScannedFile {
                path_text: path.to_string_lossy().into_owned(),
                rel_path: rel(root, &path),
                kind: kind_from_ext(ext.as_deref()),
                ext,
                name,
                size: meta.len(),
                modified_ms: crate::core::fsops::mtime_ms(&meta),
                path,
            });
        }
        // Reverse so the stack pops subfolders in name order.
        stack.extend(subdirs.into_iter().rev().map(|d| (d, depth + 1)));
    }
    res
}

fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root)
        .unwrap_or(p)
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn skip(res: &mut ScanResult, root: &Path, p: &Path, reason: SkipReason, is_dir: bool) {
    count_only(res, reason);
    if res.skipped.len() < MAX_LISTED_SKIPS {
        res.skipped.push(Skipped {
            rel_path: rel(root, p),
            reason,
            is_dir,
        });
    }
}

fn count_only(res: &mut ScanResult, reason: SkipReason) {
    *res.skipped_counts.entry(reason).or_default() += 1;
}

#[cfg(target_os = "macos")]
fn is_hidden_attr(meta: &std::fs::Metadata) -> bool {
    use std::os::macos::fs::MetadataExt;
    const UF_HIDDEN: u32 = 0x8000;
    meta.st_flags() & UF_HIDDEN != 0
}
#[cfg(windows)]
fn is_hidden_attr(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & 0x2 != 0 // FILE_ATTRIBUTE_HIDDEN
}
#[cfg(not(any(target_os = "macos", windows)))]
fn is_hidden_attr(_: &std::fs::Metadata) -> bool {
    false
}

#[cfg(windows)]
fn is_system_attr(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & 0x4 != 0 // FILE_ATTRIBUTE_SYSTEM
}
#[cfg(not(windows))]
fn is_system_attr(_: &std::fs::Metadata) -> bool {
    false
}

/// Windows: another process has the file open for writing (sharing violation
/// when we ask for read access that denies writers).
#[cfg(windows)]
fn locked_by_writer(p: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 1;
    const ERROR_SHARING_VIOLATION: i32 = 32;
    matches!(
        std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(p),
        Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION)
    )
}
/// macOS/Linux have no mandatory locks; the settle time and partial-download
/// extensions catch files still being written.
#[cfg(not(windows))]
fn locked_by_writer(_: &Path) -> bool {
    false
}

/// BLAKE3 of the whole file (hex). Large files use mmap + all cores.
pub fn hash_file(path: &Path) -> std::io::Result<String> {
    let mut h = blake3::Hasher::new();
    let len = std::fs::metadata(path)?.len();
    if len > 16 * 1024 * 1024 {
        h.update_mmap_rayon(path)?;
    } else {
        h.update_reader(std::fs::File::open(path)?)?;
    }
    Ok(h.finalize().to_hex().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(sub: bool) -> ScanOptions {
        ScanOptions {
            include_subfolders: sub,
            sorted_folder_names: vec!["Photos".into(), "فوٽو".into()],
            settle_time: Duration::ZERO,
            skip_in_use: true,
            excluded: Exclusions::default(),
        }
    }

    #[test]
    fn exclusions_by_path_and_pattern() {
        let d = tree();
        let sub = d.path().join("sub");
        let r = scan(
            d.path(),
            &ScanOptions {
                excluded: Exclusions::new(&["*.PDF".into(), format!("{}/", sub.to_string_lossy())]),
                ..opts(true)
            },
        );
        let names: Vec<_> = r.files.iter().map(|f| f.rel_path.as_str()).collect();
        assert_eq!(names, ["a.jpg", "رسيد.png"]);
        let reason = |p: &str| r.skipped.iter().find(|s| s.rel_path == p).map(|s| s.reason);
        assert_eq!(reason("b.pdf"), Some(SkipReason::Excluded));
        assert_eq!(reason("sub"), Some(SkipReason::Excluded));
        // A sibling that merely shares the prefix is not inside the folder.
        let ex = Exclusions::new(&["/a/sub".into()]);
        assert!(ex.matches(Path::new("/a/sub/x.txt"), "x.txt"));
        assert!(ex.matches(Path::new("/A/Sub"), "Sub"));
        assert!(!ex.matches(Path::new("/a/subway/x.txt"), "x.txt"));
        assert!(glob(b"tax?s*", b"taxes 2024"));
        assert!(!glob(b"*.kdbx", b"a.kdb"));
    }

    fn tree() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        for (p, body) in [
            ("b.pdf", "x"),
            ("a.jpg", "x"),
            ("رسيد.png", "x"),
            (".DS_Store", "x"),
            ("desktop.ini", "x"),
            ("movie.mp4.crdownload", "x"),
            ("sub/deep/notes.txt", "x"),
            ("photos/old.jpg", "x"),
            ("فوٽو/old2.jpg", "x"),
            ("Thing.app/Contents/Info.plist", "x"),
            ("node_modules/x/index.js", "x"),
            (".git/config", "x"),
        ] {
            let p = r.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(r.join("a.jpg"), r.join("link.jpg")).unwrap();
        d
    }

    #[test]
    fn top_level_only() {
        let d = tree();
        let r = scan(d.path(), &opts(false));
        let names: Vec<_> = r.files.iter().map(|f| f.rel_path.as_str()).collect();
        assert_eq!(names, ["a.jpg", "b.pdf", "رسيد.png"]);
        assert_eq!(r.files[0].kind, FileKind::Image);
        assert_eq!(r.skipped_counts[&SkipReason::Hidden], 1);
        assert_eq!(r.skipped_counts[&SkipReason::System], 1);
        assert_eq!(r.skipped_counts[&SkipReason::InUse], 1);
        #[cfg(unix)]
        assert_eq!(r.skipped_counts[&SkipReason::Symlink], 1);
    }

    #[test]
    fn recursive_skips_packages_tools_and_sorted_folders() {
        let d = tree();
        let r = scan(d.path(), &opts(true));
        let names: Vec<_> = r.files.iter().map(|f| f.rel_path.as_str()).collect();
        assert_eq!(names, ["a.jpg", "b.pdf", "رسيد.png", "sub/deep/notes.txt"]);
        let reason = |p: &str| r.skipped.iter().find(|s| s.rel_path == p).map(|s| s.reason);
        assert_eq!(reason("Thing.app"), Some(SkipReason::Package));
        assert_eq!(reason("node_modules"), Some(SkipReason::System));
        assert_eq!(
            reason("photos"),
            Some(SkipReason::SortedFolder),
            "case-insensitive"
        );
        assert_eq!(reason("فوٽو"), Some(SkipReason::SortedFolder));
    }

    #[test]
    fn settle_time_marks_fresh_files_in_use() {
        let d = tree();
        let r = scan(
            d.path(),
            &ScanOptions {
                settle_time: Duration::from_secs(3600),
                ..opts(false)
            },
        );
        assert!(r.files.is_empty());
    }

    #[test]
    fn guards_dangerous_roots() {
        let d = tempfile::tempdir().unwrap();
        let app_data = d.path().join("appdata");
        let home = d.path().join("home");
        std::fs::create_dir_all(home.join("Library/Caches")).unwrap();
        std::fs::create_dir_all(home.join("Downloads")).unwrap();
        std::fs::create_dir_all(app_data.join("models")).unwrap();
        std::fs::write(d.path().join("f.txt"), "x").unwrap();
        let g = |p: &Path| guard_root(p, Some(&home), &app_data);
        assert!(g(&home.join("Downloads")).is_ok());
        assert_eq!(g(&home), Err(RootRefusal::HomeFolder));
        assert_eq!(
            g(&home.join("Library/Caches")),
            Err(RootRefusal::SystemFolder)
        );
        assert_eq!(g(&app_data.join("models")), Err(RootRefusal::AppData));
        assert_eq!(g(&d.path().join("f.txt")), Err(RootRefusal::NotDirectory));
        assert_eq!(g(&d.path().join("missing")), Err(RootRefusal::NotFound));
        assert_eq!(g(Path::new("/")), Err(RootRefusal::SystemFolder));
        #[cfg(unix)]
        {
            assert_eq!(g(Path::new("/usr/bin")), Err(RootRefusal::SystemFolder));
            assert_eq!(
                g(Path::new("/Users"))
                    .err()
                    .filter(|e| *e != RootRefusal::NotFound),
                if Path::new("/Users").exists() {
                    Some(RootRefusal::SystemFolder)
                } else {
                    None
                }
            );
        }
    }

    #[test]
    fn hashes_small_and_large_identically() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("f");
        std::fs::write(&p, b"hello").unwrap();
        assert_eq!(
            hash_file(&p).unwrap(),
            blake3::hash(b"hello").to_hex().to_string()
        );
        let big = vec![7u8; 17 * 1024 * 1024];
        std::fs::write(&p, &big).unwrap();
        assert_eq!(
            hash_file(&p).unwrap(),
            blake3::hash(&big).to_hex().to_string()
        );
    }
}
