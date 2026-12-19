//! The move planner: decides every file's final path, finds conflicts and
//! applies the user's duplicate choices, BEFORE anything moves.
//!
//! Pure logic over a [`DestFs`] lookup (the real disk, or a map in tests).
//!
//! A conflict is a name already taken in the destination folder, on disk or by
//! an earlier file of the same batch (case- and normalization-insensitive,
//! see `naming::key`). Resolutions:
//! - `DuplicatesFolder` (Option A): `<dest>/<stem>-duplicates/<name>`, with
//!   Option B numbering inside it if that name is taken too. If a FILE named
//!   `<stem>-duplicates` is in the way, falls back to Option B in `<dest>`.
//! - `Rename` (Option B): `<dest>/<stem>-NN.<ext>`, first free NN from 01.
//! - `Skip`: the file stays where it is.

use super::naming;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The review table's "leave this file where it is" choice.
pub const KEEP_IN_PLACE: &str = "keep_in_place";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Resolution {
    DuplicatesFolder,
    Rename,
    Skip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DuplicateAction {
    None,
    DuplicatesFolder,
    Renamed,
}

impl DuplicateAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::DuplicatesFolder => "duplicates-folder",
            Self::Renamed => "renamed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FolderKind {
    Category,
    Duplicates,
    NeedsReview,
}

impl FolderKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Category => "category",
            Self::Duplicates => "duplicates",
            Self::NeedsReview => "needs_review",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PlanItem {
    pub id: u32,
    pub from: PathBuf,
    pub name: String,
    pub category: String,
    pub hash: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlannedMove {
    pub id: u32,
    pub from: PathBuf,
    pub to: PathBuf,
    pub final_name: String,
    pub category: String,
    pub action: DuplicateAction,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewFolder {
    pub path: PathBuf,
    pub kind: FolderKind,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ConflictWith {
    /// A file (or folder) already in the destination.
    Disk {
        path: String,
        name: String,
        is_dir: bool,
    },
    /// An earlier file of this batch that takes the name first.
    Batch { other_id: u32 },
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub id: u32,
    pub name: String,
    pub category: String,
    /// The destination folder's name (e.g. "Photos").
    pub dest_folder: String,
    pub with: ConflictWith,
    /// Byte-identical (same BLAKE3 hash); `None` when it can't be known.
    pub identical: Option<bool>,
    pub resolution: Option<Resolution>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BlockReason {
    /// A file with the category folder's name is in the way.
    FolderBlocked,
}

#[derive(Debug, Default)]
pub struct Plan {
    pub moves: Vec<PlannedMove>,
    /// Folders to create, parents before children.
    pub folders: Vec<NewFolder>,
    pub conflicts: Vec<Conflict>,
    /// Conflicts with no resolution yet (the plan can't run while > 0).
    pub unresolved: usize,
    /// Already in their category folder: nothing to do.
    pub unchanged: Vec<u32>,
    /// Left in place by the user's choice (Skip, or "leave in place").
    pub kept: Vec<u32>,
    pub blocked: Vec<(u32, BlockReason)>,
}

#[derive(Debug, Clone)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
}

/// What the planner needs to know about the disk.
pub trait DestFs {
    /// Entries of `dir` (empty if it doesn't exist).
    fn entries(&self, dir: &Path) -> Vec<DirEntry>;
    /// Size of a file, if it is one.
    fn file_size(&self, path: &Path) -> Option<u64>;
    fn hash(&self, path: &Path) -> Option<String>;
}

pub struct PlanInput<'a> {
    pub root: &'a Path,
    pub items: Vec<PlanItem>,
    /// Category id → folder name (sanitized here, so any display name works).
    pub folder_names: &'a HashMap<String, String>,
    pub resolutions: &'a HashMap<u32, Resolution>,
    /// Applies to conflicts without their own resolution ("apply to all").
    pub default_resolution: Option<Resolution>,
}

#[derive(Debug, Clone)]
enum Taken {
    Disk { name: String, is_dir: bool },
    Planned { id: u32, name: String, is_dir: bool },
}

impl Taken {
    fn is_dir(&self) -> bool {
        match self {
            Taken::Disk { is_dir, .. } | Taken::Planned { is_dir, .. } => *is_dir,
        }
    }
    /// The name as it is (or will be) spelled on disk.
    fn name(&self) -> &str {
        match self {
            Taken::Disk { name, .. } | Taken::Planned { name, .. } => name,
        }
    }
}

/// Names taken per folder: what's on disk plus what this plan adds.
struct Occupancy<'f, F: DestFs> {
    fs: &'f F,
    dirs: HashMap<PathBuf, HashMap<String, Taken>>,
}

impl<'f, F: DestFs> Occupancy<'f, F> {
    fn dir(&mut self, dir: &Path) -> &mut HashMap<String, Taken> {
        self.dirs.entry(dir.to_path_buf()).or_insert_with(|| {
            self.fs
                .entries(dir)
                .into_iter()
                .map(|e| {
                    (
                        naming::key(&e.name),
                        Taken::Disk {
                            name: e.name,
                            is_dir: e.is_dir,
                        },
                    )
                })
                .collect()
        })
    }

    fn get(&mut self, dir: &Path, name: &str) -> Option<Taken> {
        self.dir(dir).get(&naming::key(name)).cloned()
    }

    fn take(&mut self, dir: &Path, name: &str, id: u32, is_dir: bool) {
        self.dir(dir).insert(
            naming::key(name),
            Taken::Planned {
                id,
                name: name.to_string(),
                is_dir,
            },
        );
    }

    /// First free `<stem>-NN.<ext>` in `dir`.
    fn numbered(&mut self, dir: &Path, name: &str) -> String {
        let taken = self.dir(dir);
        (1u32..)
            .map(|n| naming::numbered(name, n))
            .find(|c| !taken.contains_key(&naming::key(c)))
            .expect("some number is free")
    }
}

pub fn folder_name(category: &str, names: &HashMap<String, String>) -> String {
    let display = names.get(category).map(String::as_str).unwrap_or(category);
    naming::sanitize_folder(display, category)
}

fn same_dir(a: &Path, b: &Path) -> bool {
    a.components().count() == b.components().count()
        && naming::key(&a.to_string_lossy()) == naming::key(&b.to_string_lossy())
}

pub fn plan<F: DestFs>(input: PlanInput<'_>, fs: &F) -> Plan {
    let mut out = Plan::default();
    let mut occ = Occupancy {
        fs,
        dirs: HashMap::new(),
    };
    let mut items = input.items;
    items.sort_by_key(|i| i.id);
    let by_id: HashMap<u32, String> = items.iter().map(|i| (i.id, i.hash.clone())).collect();
    let mut created: HashSet<PathBuf> = HashSet::new();
    let mut blocked_folders: HashSet<PathBuf> = HashSet::new();

    for item in &items {
        if item.category == KEEP_IN_PLACE {
            out.kept.push(item.id);
            continue;
        }
        let folder = folder_name(&item.category, input.folder_names);
        let dest = input.root.join(&folder);

        // The category folder: create it, or reuse it if it exists as a folder
        // (under its existing spelling: "photos" on disk wins over "Photos").
        let (folder, dest) = match occ.get(input.root, &folder) {
            Some(t) if t.is_dir() => (t.name().to_string(), input.root.join(t.name())),
            _ => (folder, dest),
        };
        if item.from.parent().is_some_and(|p| same_dir(p, &dest)) {
            out.unchanged.push(item.id);
            continue;
        }
        if !created.contains(&dest) && !blocked_folders.contains(&dest) {
            match occ.get(input.root, &folder) {
                Some(t) if !t.is_dir() => {
                    blocked_folders.insert(dest.clone());
                }
                Some(_) => {
                    created.insert(dest.clone()); // exists already: nothing to create
                }
                None => {
                    occ.take(input.root, &folder, u32::MAX, true);
                    created.insert(dest.clone());
                    out.folders.push(NewFolder {
                        path: dest.clone(),
                        kind: if item.category == crate::classify::categories::NEEDS_REVIEW {
                            FolderKind::NeedsReview
                        } else {
                            FolderKind::Category
                        },
                    });
                }
            }
        }
        if blocked_folders.contains(&dest) {
            out.blocked.push((item.id, BlockReason::FolderBlocked));
            continue;
        }

        let Some(taken) = occ.get(&dest, &item.name) else {
            occ.take(&dest, &item.name, item.id, false);
            out.moves.push(PlannedMove {
                id: item.id,
                from: item.from.clone(),
                to: dest.join(&item.name),
                final_name: item.name.clone(),
                category: item.category.clone(),
                action: DuplicateAction::None,
            });
            continue;
        };

        // Conflict.
        let (with, identical) = match &taken {
            Taken::Disk { name, is_dir } => {
                let path = dest.join(name);
                let identical = if *is_dir {
                    Some(false)
                } else {
                    match fs.file_size(&path) {
                        Some(sz) if sz != item.size => Some(false),
                        Some(_) => fs.hash(&path).map(|h| h == item.hash),
                        None => None,
                    }
                };
                (
                    ConflictWith::Disk {
                        path: path.to_string_lossy().into_owned(),
                        name: name.clone(),
                        is_dir: *is_dir,
                    },
                    identical,
                )
            }
            Taken::Planned { id, .. } => (
                ConflictWith::Batch { other_id: *id },
                by_id.get(id).map(|h| *h == item.hash),
            ),
        };
        let resolution = input
            .resolutions
            .get(&item.id)
            .copied()
            .or(input.default_resolution);
        out.conflicts.push(Conflict {
            id: item.id,
            name: item.name.clone(),
            category: item.category.clone(),
            dest_folder: folder.clone(),
            with,
            identical,
            resolution,
        });

        let planned = match resolution {
            None => {
                out.unresolved += 1;
                continue;
            }
            Some(Resolution::Skip) => {
                out.kept.push(item.id);
                continue;
            }
            Some(Resolution::Rename) => {
                let n = occ.numbered(&dest, &item.name);
                (dest.join(&n), n, DuplicateAction::Renamed, &dest)
            }
            Some(Resolution::DuplicatesFolder) => {
                let mut dname = naming::duplicates_folder(&item.name);
                let found = occ.get(&dest, &dname);
                if let Some(t) = found.as_ref().filter(|t| t.is_dir()) {
                    dname = t.name().to_string();
                }
                let ddir = dest.join(&dname);
                match found {
                    Some(t) if !t.is_dir() => {
                        // A file is in the way of the folder: Option B in place.
                        let n = occ.numbered(&dest, &item.name);
                        (dest.join(&n), n, DuplicateAction::Renamed, &dest)
                    }
                    found => {
                        if found.is_none() {
                            occ.take(&dest, &dname, u32::MAX, true);
                            out.folders.push(NewFolder {
                                path: ddir.clone(),
                                kind: FolderKind::Duplicates,
                            });
                        }
                        let n = match occ.get(&ddir, &item.name) {
                            None => item.name.clone(),
                            Some(_) => occ.numbered(&ddir, &item.name),
                        };
                        let to = ddir.join(&n);
                        occ.take(&ddir, &n, item.id, false);
                        out.moves.push(PlannedMove {
                            id: item.id,
                            from: item.from.clone(),
                            to,
                            final_name: n,
                            category: item.category.clone(),
                            action: DuplicateAction::DuplicatesFolder,
                        });
                        continue;
                    }
                }
            }
        };
        let (to, n, action, dir) = planned;
        occ.take(dir, &n, item.id, false);
        out.moves.push(PlannedMove {
            id: item.id,
            from: item.from.clone(),
            to,
            final_name: n,
            category: item.category.clone(),
            action,
        });
    }
    out
}

/// The real disk. Listings are read once per folder.
pub struct RealFs;

impl DestFs for RealFs {
    fn entries(&self, dir: &Path) -> Vec<DirEntry> {
        std::fs::read_dir(dir)
            .map(|rd| {
                rd.flatten()
                    .map(|e| DirEntry {
                        name: e.file_name().to_string_lossy().into_owned(),
                        is_dir: e.file_type().is_ok_and(|t| t.is_dir()),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
    fn file_size(&self, path: &Path) -> Option<u64> {
        std::fs::metadata(path)
            .ok()
            .filter(|m| m.is_file())
            .map(|m| m.len())
    }
    fn hash(&self, path: &Path) -> Option<String> {
        crate::scan::hash_file(path).ok()
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// In-memory disk: path → (is_dir, content hash, size).
    #[derive(Default)]
    pub struct FakeFs(pub BTreeMap<PathBuf, (bool, String, u64)>);

    impl FakeFs {
        pub fn file(mut self, p: &str, hash: &str, size: u64) -> Self {
            self.0.insert(p.into(), (false, hash.into(), size));
            self
        }
        pub fn dir(mut self, p: &str) -> Self {
            self.0.insert(p.into(), (true, String::new(), 0));
            self
        }
    }

    impl DestFs for FakeFs {
        fn entries(&self, dir: &Path) -> Vec<DirEntry> {
            self.0
                .iter()
                .filter(|(p, _)| p.parent() == Some(dir))
                .map(|(p, (d, ..))| DirEntry {
                    name: p.file_name().unwrap().to_string_lossy().into(),
                    is_dir: *d,
                })
                .collect()
        }
        fn file_size(&self, p: &Path) -> Option<u64> {
            self.0.get(p).filter(|e| !e.0).map(|e| e.2)
        }
        fn hash(&self, p: &Path) -> Option<String> {
            self.0.get(p).filter(|e| !e.0).map(|e| e.1.clone())
        }
    }

    fn item(id: u32, name: &str, cat: &str, hash: &str) -> PlanItem {
        PlanItem {
            id,
            from: PathBuf::from("/r").join(name),
            name: name.into(),
            category: cat.into(),
            hash: hash.into(),
            size: 10,
        }
    }

    fn names() -> HashMap<String, String> {
        [("photos", "Photos"), ("needs_review", "Needs Review")]
            .into_iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    fn run(
        items: Vec<PlanItem>,
        fs: &FakeFs,
        res: &[(u32, Resolution)],
        def: Option<Resolution>,
    ) -> Plan {
        let names = names();
        let resolutions = res.iter().copied().collect();
        plan(
            PlanInput {
                root: Path::new("/r"),
                items,
                folder_names: &names,
                resolutions: &resolutions,
                default_resolution: def,
            },
            fs,
        )
    }

    fn targets(p: &Plan) -> Vec<(u32, String, DuplicateAction)> {
        p.moves
            .iter()
            .map(|m| (m.id, m.to.to_string_lossy().into_owned(), m.action))
            .collect()
    }

    #[test]
    fn no_conflicts_creates_folders_once() {
        let fs = FakeFs::default();
        let p = run(
            vec![
                item(0, "a.jpg", "photos", "h0"),
                item(1, "b.jpg", "photos", "h1"),
                item(2, "x.pdf", "needs_review", "h2"),
            ],
            &fs,
            &[],
            None,
        );
        assert_eq!(p.unresolved, 0);
        assert_eq!(
            targets(&p),
            vec![
                (0, "/r/Photos/a.jpg".into(), DuplicateAction::None),
                (1, "/r/Photos/b.jpg".into(), DuplicateAction::None),
                (2, "/r/Needs Review/x.pdf".into(), DuplicateAction::None),
            ]
        );
        assert_eq!(
            p.folders,
            vec![
                NewFolder {
                    path: "/r/Photos".into(),
                    kind: FolderKind::Category
                },
                NewFolder {
                    path: "/r/Needs Review".into(),
                    kind: FolderKind::NeedsReview
                },
            ]
        );
    }

    #[test]
    fn existing_folder_is_reused_not_recorded() {
        let fs = FakeFs::default().dir("/r/Photos");
        let p = run(vec![item(0, "a.jpg", "photos", "h")], &fs, &[], None);
        assert!(p.folders.is_empty());
        assert_eq!(p.moves.len(), 1);
    }

    #[test]
    fn on_disk_conflict_is_reported_with_identical_badge() {
        let fs = FakeFs::default()
            .dir("/r/Photos")
            .file("/r/Photos/Photo.JPG", "same", 10)
            .file("/r/Photos/b.jpg", "other", 10);
        let p = run(
            vec![
                item(0, "photo.jpg", "photos", "same"),
                item(1, "b.jpg", "photos", "mine"),
            ],
            &fs,
            &[],
            None,
        );
        assert_eq!(p.unresolved, 2);
        assert!(p.moves.is_empty(), "nothing moves while unresolved");
        assert_eq!(p.conflicts[0].identical, Some(true));
        assert!(
            matches!(&p.conflicts[0].with, ConflictWith::Disk { name, .. } if name == "Photo.JPG")
        );
        assert_eq!(p.conflicts[1].identical, Some(false));
    }

    #[test]
    fn different_size_is_not_identical_without_hashing() {
        let fs = FakeFs::default().file("/r/Photos/a.jpg", "same", 99);
        let p = run(vec![item(0, "a.jpg", "photos", "same")], &fs, &[], None);
        assert_eq!(p.conflicts[0].identical, Some(false));
    }

    #[test]
    fn in_batch_conflict_first_file_wins() {
        // Two files from different subfolders with the same name.
        let mut a = item(0, "IMG_1.jpg", "photos", "h");
        a.from = "/r/trip/IMG_1.jpg".into();
        let mut b = item(1, "img_1.JPG", "photos", "h");
        b.from = "/r/old/img_1.JPG".into();
        let p = run(
            vec![b.clone(), a.clone()],
            &FakeFs::default(),
            &[],
            Some(Resolution::Rename),
        );
        assert_eq!(
            targets(&p),
            vec![
                (0, "/r/Photos/IMG_1.jpg".into(), DuplicateAction::None),
                (1, "/r/Photos/img_1-01.JPG".into(), DuplicateAction::Renamed),
            ]
        );
        assert_eq!(p.conflicts[0].with, ConflictWith::Batch { other_id: 0 });
        assert_eq!(p.conflicts[0].identical, Some(true));
    }

    #[test]
    fn option_b_picks_first_free_number_and_goes_past_99() {
        let mut fs =
            FakeFs::default()
                .file("/r/Photos/p.jpg", "x", 1)
                .file("/r/Photos/p-01.jpg", "x", 1);
        let p = run(
            vec![item(0, "p.jpg", "photos", "h")],
            &fs,
            &[],
            Some(Resolution::Rename),
        );
        assert_eq!(targets(&p)[0].1, "/r/Photos/p-02.jpg");
        for n in 2..=99 {
            fs = fs.file(&format!("/r/Photos/p-{n:02}.jpg"), "x", 1);
        }
        let p = run(
            vec![item(0, "p.jpg", "photos", "h")],
            &fs,
            &[],
            Some(Resolution::Rename),
        );
        assert_eq!(targets(&p)[0].1, "/r/Photos/p-100.jpg");
    }

    #[test]
    fn option_a_duplicates_folder_then_numbering_inside() {
        let fs = FakeFs::default()
            .file("/r/Photos/photo.jpg", "x", 1)
            .dir("/r/Photos/photo-duplicates")
            .file("/r/Photos/photo-duplicates/photo.jpg", "x", 1);
        let p = run(
            vec![item(0, "photo.jpg", "photos", "h")],
            &fs,
            &[(0, Resolution::DuplicatesFolder)],
            None,
        );
        assert_eq!(
            targets(&p),
            vec![(
                0,
                "/r/Photos/photo-duplicates/photo-01.jpg".into(),
                DuplicateAction::DuplicatesFolder
            )]
        );
        assert!(
            p.folders.iter().all(|f| f.kind != FolderKind::Duplicates),
            "folder existed"
        );

        // Fresh: the duplicates folder is created and recorded, once.
        let fs = FakeFs::default().file("/r/Photos/photo.jpg", "x", 1);
        let mut b = item(1, "PHOTO.jpg", "photos", "h");
        b.from = "/r/sub/PHOTO.jpg".into();
        let p = run(
            vec![item(0, "photo.jpg", "photos", "h"), b],
            &fs,
            &[],
            Some(Resolution::DuplicatesFolder),
        );
        assert_eq!(
            targets(&p),
            vec![
                (
                    0,
                    "/r/Photos/photo-duplicates/photo.jpg".into(),
                    DuplicateAction::DuplicatesFolder
                ),
                (
                    1,
                    "/r/Photos/photo-duplicates/PHOTO-01.jpg".into(),
                    DuplicateAction::DuplicatesFolder
                ),
            ]
        );
        assert_eq!(
            p.folders
                .iter()
                .filter(|f| f.kind == FolderKind::Duplicates)
                .count(),
            1
        );
    }

    #[test]
    fn option_a_falls_back_to_b_when_a_file_blocks_the_folder() {
        let fs = FakeFs::default().file("/r/Photos/photo.jpg", "x", 1).file(
            "/r/Photos/photo-duplicates",
            "x",
            1,
        );
        let p = run(
            vec![item(0, "photo.jpg", "photos", "h")],
            &fs,
            &[],
            Some(Resolution::DuplicatesFolder),
        );
        assert_eq!(
            targets(&p),
            vec![(0, "/r/Photos/photo-01.jpg".into(), DuplicateAction::Renamed)]
        );
    }

    #[test]
    fn per_file_resolution_beats_default_and_skip_keeps() {
        let fs = FakeFs::default()
            .file("/r/Photos/a.jpg", "x", 1)
            .file("/r/Photos/b.jpg", "x", 1);
        let p = run(
            vec![
                item(0, "a.jpg", "photos", "h"),
                item(1, "b.jpg", "photos", "h"),
            ],
            &fs,
            &[(0, Resolution::Skip)],
            Some(Resolution::Rename),
        );
        assert_eq!(p.kept, vec![0]);
        assert_eq!(
            targets(&p),
            vec![(1, "/r/Photos/b-01.jpg".into(), DuplicateAction::Renamed)]
        );
    }

    #[test]
    fn already_in_place_and_keep_in_place_are_not_moved() {
        let mut a = item(0, "a.jpg", "photos", "h");
        a.from = "/r/photos/a.jpg".into(); // case differs from "Photos"
        let p = run(
            vec![a, item(1, "b.jpg", KEEP_IN_PLACE, "h")],
            &FakeFs::default().dir("/r/photos"),
            &[],
            None,
        );
        assert_eq!((p.unchanged, p.kept), (vec![0], vec![1]));
        assert!(p.moves.is_empty());
    }

    #[test]
    fn file_named_like_the_category_folder_blocks_it() {
        let fs = FakeFs::default().file("/r/Photos", "x", 1);
        let p = run(vec![item(0, "a.jpg", "photos", "h")], &fs, &[], None);
        assert_eq!(p.blocked, vec![(0, BlockReason::FolderBlocked)]);
        assert!(p.moves.is_empty() && p.folders.is_empty());
    }

    #[test]
    fn unicode_names_collide_across_normalization() {
        let fs = FakeFs::default().file("/r/Photos/cafe\u{301}.jpg", "x", 1);
        let p = run(
            vec![item(0, "caf\u{e9}.jpg", "photos", "h")],
            &fs,
            &[],
            None,
        );
        assert_eq!(p.unresolved, 1);
        let fs = FakeFs::default().file("/r/Photos/سنڌ.jpg", "x", 1);
        let p = run(
            vec![item(0, "سنڌ.jpg", "photos", "h")],
            &fs,
            &[],
            Some(Resolution::Rename),
        );
        assert_eq!(targets(&p)[0].1, "/r/Photos/سنڌ-01.jpg");
    }

    #[test]
    fn names_without_extension_and_dotfiles() {
        let fs = FakeFs::default()
            .file("/r/Photos/README", "x", 1)
            .file("/r/Photos/.env", "x", 1);
        let p = run(
            vec![
                item(0, "README", "photos", "h"),
                item(1, ".env", "photos", "h"),
            ],
            &fs,
            &[],
            Some(Resolution::Rename),
        );
        let t: Vec<_> = targets(&p).into_iter().map(|t| t.1).collect();
        assert_eq!(t, vec!["/r/Photos/README-01", "/r/Photos/.env-01"]);
        let p = run(
            vec![item(0, "README", "photos", "h")],
            &fs,
            &[],
            Some(Resolution::DuplicatesFolder),
        );
        assert_eq!(targets(&p)[0].1, "/r/Photos/README-duplicates/README");
    }

    #[test]
    fn existing_folders_keep_their_spelling() {
        // "photos" and "PHOTO-duplicates" already exist in other casing:
        // reuse them instead of creating twins on case-sensitive disks.
        let fs = FakeFs::default()
            .dir("/r/photos")
            .file("/r/photos/photo.jpg", "x", 1)
            .dir("/r/photos/PHOTO-duplicates");
        let p = run(
            vec![item(0, "photo.jpg", "photos", "h")],
            &fs,
            &[],
            Some(Resolution::DuplicatesFolder),
        );
        assert_eq!(
            targets(&p),
            vec![(
                0,
                "/r/photos/PHOTO-duplicates/photo.jpg".into(),
                DuplicateAction::DuplicatesFolder
            )]
        );
        assert!(p.folders.is_empty());
    }

    #[test]
    fn localized_folder_names_are_sanitized() {
        let names: HashMap<String, String> =
            [("bank_tax".to_string(), "Bank/Tax: 2026".to_string())].into();
        let p = plan(
            PlanInput {
                root: Path::new("/r"),
                items: vec![item(0, "s.pdf", "bank_tax", "h")],
                folder_names: &names,
                resolutions: &HashMap::new(),
                default_resolution: None,
            },
            &FakeFs::default(),
        );
        assert_eq!(targets(&p)[0].1, "/r/Bank-Tax- 2026/s.pdf");
    }
}
