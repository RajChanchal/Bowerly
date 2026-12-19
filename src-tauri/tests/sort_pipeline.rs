//! End to end, headless: scan → analyze ("sort by file type", no model) →
//! plan with a duplicate → move (real SQLite file) → reopen + reconcile →
//! undo → the folder is exactly as before.

use bowerly_lib::classify::categories::CategorySet;
use bowerly_lib::classify::{AnalyzeCtx, Classifier};
use bowerly_lib::core::mover::{self, BatchSpec, MoveMeta};
use bowerly_lib::core::planner::{self, PlanInput, PlanItem, RealFs, Resolution};
use bowerly_lib::core::{reconcile, undo};
use bowerly_lib::db::Db;
use bowerly_lib::inference::{Classification, InferenceError, Input, Task};
use bowerly_lib::jobs::analysis::{self, Job, JobState};
use bowerly_lib::scan::ScanOptions;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

struct NeverCalled;
impl Classifier for NeverCalled {
    fn model_id(&self) -> &str {
        "none"
    }
    async fn classify(&self, _: Task, _: Input) -> Result<Classification, InferenceError> {
        panic!("type-only mode must not call the model")
    }
}

/// rel path → content, for every file under `root`.
fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                let rel = p
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(rel, std::fs::read(&p).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

#[tokio::test]
async fn sort_by_type_then_undo_restores_the_folder_exactly() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().canonicalize().unwrap();
    image::RgbImage::new(40, 30)
        .save(root.join("holiday.png"))
        .unwrap();
    image::RgbImage::new(1179, 2556)
        .save(root.join("Screenshot 2026-01-01.png"))
        .unwrap();
    std::fs::write(root.join("notes.txt"), "hello").unwrap();
    std::fs::write(root.join("سنڌي ڪتاب.pdf"), "%PDF-1.4 fake").unwrap();
    std::fs::write(root.join("clip.mp4"), "video").unwrap();
    std::fs::create_dir(root.join("old")).unwrap();
    std::fs::write(root.join("old/notes.txt"), "older notes").unwrap(); // in-batch name clash
    // An earlier sort left a Videos folder with a different clip.mp4 in it.
    std::fs::create_dir(root.join("Videos")).unwrap();
    std::fs::write(root.join("Videos/clip.mp4"), "other video").unwrap();
    let before = tree(&root);

    // Analyze (type-only).
    let job = Job::new(root.to_string_lossy().into(), true, Arc::new(|_| {}));
    let opts = ScanOptions {
        include_subfolders: true,
        sorted_folder_names: vec!["Videos".into()],
        settle_time: Duration::ZERO,
        skip_in_use: true,
        excluded: Default::default(),
    };
    let scan = analysis::scan_step(&job, root.clone(), opts).await.unwrap();
    let set = CategorySet::bundled_default();
    let ctx = AnalyzeCtx {
        set_hash: set.ai_hash(),
        set: Arc::new(set),
        classifier: Arc::new(NeverCalled),
        cache: None,
        threshold: 0.0,
        use_ai: false,
        privacy: Default::default(),
    };
    analysis::classify_step(&job, scan, Arc::new(ctx), 4).await;
    let snap = job.snapshot();
    assert_eq!(snap.state, JobState::Completed);
    let cat = |n: &str| {
        snap.items
            .iter()
            .find(|i| i.rel_path == n)
            .unwrap()
            .category
            .clone()
    };
    assert_eq!(cat("holiday.png"), "images");
    assert_eq!(cat("Screenshot 2026-01-01.png"), "screenshots");
    assert_eq!(cat("notes.txt"), "documents");
    assert_eq!(cat("سنڌي ڪتاب.pdf"), "pdfs");
    assert_eq!(cat("clip.mp4"), "videos");

    // Plan: the user leaves holiday.png in place; conflicts → duplicates folder.
    let names: HashMap<String, String> = [
        ("images", "Images"),
        ("screenshots", "Screenshots"),
        ("documents", "Documents"),
        ("pdfs", "PDFs"),
        ("videos", "Videos"),
    ]
    .into_iter()
    .map(|(a, b)| (a.into(), b.into()))
    .collect();
    let mut meta = HashMap::new();
    let items: Vec<PlanItem> = snap
        .items
        .iter()
        .map(|it| {
            meta.insert(
                it.id,
                MoveMeta {
                    ext: it.ext.clone(),
                    kind: it.kind.as_str().into(),
                    size: it.size,
                    hash: it.hash.clone(),
                    confidence: it.confidence,
                },
            );
            PlanItem {
                id: it.id,
                from: it.path.clone().into(),
                name: it.name.clone(),
                category: if it.name == "holiday.png" {
                    planner::KEEP_IN_PLACE.into()
                } else {
                    it.category.clone()
                },
                hash: it.hash.clone(),
                size: it.size,
            }
        })
        .collect();
    let plan = |default| {
        planner::plan(
            PlanInput {
                root: &root,
                items: items.clone(),
                folder_names: &names,
                resolutions: &HashMap::new(),
                default_resolution: default,
            },
            &RealFs,
        )
    };
    let asked = plan(None);
    assert_eq!(
        asked.unresolved, 2,
        "clip.mp4 on disk + notes.txt in batch: {:?}",
        asked.conflicts
    );
    let clip = asked
        .conflicts
        .iter()
        .find(|c| c.name == "clip.mp4")
        .unwrap();
    assert_eq!(clip.identical, Some(false));
    let p = plan(Some(Resolution::DuplicatesFolder));
    assert_eq!((p.unresolved, p.kept.len(), p.moves.len()), (0, 1, 5));

    // Move, with a real database file.
    let app_data = tempfile::tempdir().unwrap(); // never inside the sorted folder
    let db_path = app_data.path().join("bowerly.db");
    let db = Db::open(&db_path).unwrap();
    let out = mover::run_batch(
        &db,
        BatchSpec {
            id: "batch-e2e",
            source_folder: &root.to_string_lossy(),
            model_used: None,
        },
        &p.moves,
        &p.folders,
        &meta,
        &|| false,
        &mut |_| {},
    )
    .unwrap();
    assert!(out.failures.is_empty(), "{:?}", out.failures);
    assert_eq!(out.moved.len(), 5);
    assert!(root.join("Videos/clip-duplicates/clip.mp4").exists());
    assert!(root.join("Documents/notes.txt").exists());
    assert!(root.join("Documents/notes-duplicates/notes.txt").exists());
    assert!(root.join("PDFs/سنڌي ڪتاب.pdf").exists());
    assert!(root.join("holiday.png").exists(), "left in place");
    drop(db);

    // Relaunch: nothing to reconcile, history intact.
    let db = Db::open(&db_path).unwrap();
    assert!(reconcile::reconcile(&db).unwrap().is_empty());
    let b = db.batch_summary("batch-e2e").unwrap().unwrap();
    assert_eq!(
        (b.status.as_str(), b.file_count, b.moved),
        ("completed", 5, 5)
    );
    assert_eq!(
        db.last_undoable_batch().unwrap().as_deref(),
        Some("batch-e2e")
    );

    // Undo everything: the folder is byte-for-byte what it was.
    let rows = db.undoable_moves("batch-e2e").unwrap();
    assert!(undo::preflight(&rows).issues.is_empty());
    let r = undo::execute(&db, &rows, &HashMap::new(), &mut |_, _| {}).unwrap();
    assert_eq!((r.restored, r.skipped, r.missing), (5, 0, 0));
    assert_eq!(tree(&root), before);
    // Folders Bowerly made are gone; the pre-existing Videos folder stays.
    for f in [
        "Images",
        "Screenshots",
        "Documents",
        "PDFs",
        "Videos/clip-duplicates",
    ] {
        assert!(!root.join(f).exists(), "{f} should be removed");
    }
    assert!(root.join("Videos").is_dir());
    assert_eq!(
        db.batch_summary("batch-e2e").unwrap().unwrap().status,
        "undone"
    );
}
