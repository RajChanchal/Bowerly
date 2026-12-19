//! Dev tool: run the real analysis pipeline (scan → extract → classify) on a
//! folder with an installed model and print the dry-run plan. Read-only.
//!
//!   cargo run --release --example analyze_folder -- <folder> [--subfolders] [--model <id>]
//!
//! Uses the app's models dir; a throwaway cache DB unless BOWERLY_CACHE_DB is set.
use bowerly_lib::classify::{AnalyzeCtx, EngineClassifier, categories::CategorySet};
use bowerly_lib::db::Db;
use bowerly_lib::inference::state::InferenceState;
use bowerly_lib::jobs::analysis::{self, AnalysisEvent, Job};
use bowerly_lib::scan::ScanOptions;
use std::sync::Arc;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let folder = args
        .first()
        .expect("usage: analyze_folder <folder> [--subfolders] [--model <id>]")
        .clone();
    let subfolders = args.iter().any(|a| a == "--subfolders");
    let model = args
        .iter()
        .position(|a| a == "--model")
        .and_then(|i| args.get(i + 1))
        .cloned()
        .unwrap_or_else(|| "qwen3-vl-2b-q4km".into());
    let models_dir = std::env::var("BOWERLY_MODELS_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| {
            dirs_home().join("Library/Application Support/io.github.ubedthaheem.bowerly/models")
        });
    let db_path = std::env::var("BOWERLY_CACHE_DB")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir().join("bowerly-example-cache.db"));

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let t0 = Instant::now();
        let sink: analysis::Sink = Arc::new(|ev| {
            if let AnalysisEvent::Scanned {
                total,
                skipped_counts,
                ..
            } = &ev
            {
                println!("scanned: {total} files, skipped {skipped_counts:?}");
            }
        });
        let job = Job::new(folder.clone(), subfolders, sink);
        let opts = ScanOptions {
            include_subfolders: subfolders,
            ..Default::default()
        };
        let scan = analysis::scan_step(&job, folder.clone().into(), opts)
            .await
            .expect("scan");
        let state = InferenceState::default();
        let engine = state.ensure(&models_dir, &model).await.expect("model load");
        println!(
            "model {model} loaded in {} ms (gpu={})",
            engine.info.load_ms, engine.info.gpu
        );
        let set = CategorySet::bundled_default();
        let ctx = AnalyzeCtx {
            set_hash: set.ai_hash(),
            set: Arc::new(set),
            classifier: Arc::new(EngineClassifier {
                engine: engine.clone(),
                model_id: model.clone(),
            }),
            cache: Some(Arc::new(Db::open(&db_path).expect("db"))),
            threshold: 0.55,
            use_ai: true,
            privacy: Default::default(),
        };
        let t1 = Instant::now();
        analysis::classify_step(&job, scan, Arc::new(ctx), 2).await;
        let mut snap = job.snapshot();
        snap.items.sort_by_key(|i| i.id);
        println!(
            "\n{:<40} {:<7} {:<20} {:<20} {:>5} {:>7}  notes",
            "file", "method", "ai choice", "proposed", "conf", "ms"
        );
        for i in &snap.items {
            println!(
                "{:<40} {:<7} {:<20} {:<20} {:>5} {:>7}  {}{}{}",
                i.rel_path,
                format!("{:?}", i.method).to_lowercase(),
                i.ai_category.as_deref().unwrap_or("-"),
                i.category,
                i.confidence
                    .map(|c| format!("{c:.2}"))
                    .unwrap_or_else(|| "-".into()),
                i.elapsed_ms,
                i.review_reason
                    .map(|r| format!("{r:?} "))
                    .unwrap_or_default(),
                if i.likely_screenshot {
                    "screenshot-signals "
                } else {
                    ""
                },
                if i.cached { "cached" } else { "" },
            );
        }
        println!(
            "\nstate={:?}  classify {:.1}s  total {:.1}s",
            snap.state,
            t1.elapsed().as_secs_f32(),
            t0.elapsed().as_secs_f32()
        );
        drop(engine);
        state.unload();
    });
}

fn dirs_home() -> std::path::PathBuf {
    std::env::var_os("HOME").map(Into::into).unwrap_or_default()
}
