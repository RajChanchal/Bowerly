//! Live tests against a real downloaded model. Skipped unless
//! BOWERLY_MODELS_DIR points at an app-data `models` folder that has the model:
//!   BOWERLY_MODELS_DIR=~/Library/Application\ Support/io.github.ubedthaheem.bowerly/models \
//!     cargo test --release --test live_inference -- --ignored --nocapture
use bowerly_lib::inference::{selftest, state::InferenceState};

const MODEL: &str = "qwen3-vl-2b-q4km";

#[test]
#[ignore = "needs a downloaded model (set BOWERLY_MODELS_DIR)"]
fn self_test_classifies_bundled_receipt() {
    let Ok(dir) = std::env::var("BOWERLY_MODELS_DIR") else {
        return;
    };
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let state = InferenceState::default();
        let engine = state.ensure(dir.as_ref(), MODEL).await.expect("load");
        assert!(engine.info.vision);
        let c = selftest::run(&engine).await.expect("classify");
        println!("{c:?} gpu={}", engine.info.gpu);
        assert_eq!(c.category, selftest::EXPECTED);
        // Loading the same model again reuses the engine.
        let again = state.ensure(dir.as_ref(), MODEL).await.unwrap();
        assert!(std::sync::Arc::ptr_eq(&engine, &again));
        drop((engine, again));
        state.unload(); // joins the engine thread: clean Metal teardown
        assert!(state.loaded_model().is_none());
    });
}

#[test]
#[ignore = "needs a downloaded model (set BOWERLY_MODELS_DIR)"]
fn refuses_models_that_are_not_installed() {
    let Ok(dir) = std::env::var("BOWERLY_MODELS_DIR") else {
        return;
    };
    let rt = tokio::runtime::Runtime::new().unwrap();
    let r = rt.block_on(InferenceState::default().ensure(dir.as_ref(), "qwen3-vl-8b-q4km"));
    if let Err(e) = r {
        assert!(e.to_string().contains("not installed"), "{e}");
    }
}

/// "Use a file on this computer": the installed model's files, picked from
/// another folder under different names, load and classify from where they are.
#[test]
#[ignore = "needs a downloaded model (set BOWERLY_MODELS_DIR)"]
fn linked_model_files_load_in_place() {
    use bowerly_lib::model_link::{self, LinkOutcome};
    use bowerly_lib::models::{self, Catalog};
    let Ok(dir) = std::env::var("BOWERLY_MODELS_DIR") else {
        return;
    };
    let catalog = Catalog::bundled();
    let entry = catalog.get(MODEL).unwrap();
    // The "other app": hard links under other names (no extra disk space).
    let other_app = tempfile::tempdir().unwrap();
    for (f, name) in entry.files.iter().zip(["picked.gguf", "vision-part.gguf"]) {
        let src = models::model_dir(dir.as_ref(), MODEL).join(&f.file_name);
        std::fs::hard_link(&src, other_app.path().join(name)).unwrap();
    }
    let root = tempfile::tempdir().unwrap();
    let picked = [other_app.path().join("picked.gguf")];
    let started = std::time::Instant::now();
    let mut hash = |p: &std::path::Path| model_link::sha256(p, &mut |_, _| {});
    let out = model_link::link(&catalog, root.path(), &picked, &mut hash).unwrap();
    println!("verified in {:?}", started.elapsed());
    assert_eq!(
        out,
        LinkOutcome::Linked {
            model_id: MODEL.into()
        }
    );
    assert!(
        std::fs::read_dir(models::model_dir(root.path(), MODEL))
            .unwrap()
            .all(|e| !e.unwrap().file_name().to_string_lossy().ends_with(".gguf")),
        "nothing is copied into Bowerly's folder"
    );

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let state = InferenceState::default();
        let engine = state.ensure(root.path(), MODEL).await.expect("load linked");
        let c = selftest::run(&engine).await.expect("classify");
        println!("{c:?} gpu={}", engine.info.gpu);
        assert_eq!(c.category, selftest::EXPECTED);
        drop(engine);
        state.unload();
    });
    models::delete_model(root.path(), MODEL).unwrap();
    assert!(
        other_app.path().join("picked.gguf").exists(),
        "the user's files stay"
    );
}
