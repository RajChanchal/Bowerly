//! The offline guarantee, enforced by tests:
//! 1. Only `download.rs` (model downloads, host allowlist) may use the network.
//! 2. The app's configuration can't reach the network either: strict CSP, no
//!    HTTP / WebSocket / updater plugins.
//! 3. A real analysis (scan, extraction, classification) opens no internet
//!    socket. This file is its own test binary, so no other test's sockets
//!    can interfere. With BOWERLY_MODELS_DIR set (see live_inference.rs) the
//!    `--ignored` variant runs the real model too.

use bowerly_lib::classify::categories::CategorySet;
use bowerly_lib::classify::{AnalyzeCtx, Classifier, EngineClassifier, PrivacyOpts};
use bowerly_lib::db::Db;
use bowerly_lib::inference::{Classification, InferenceError, Input, Task, state::InferenceState};
use bowerly_lib::jobs::analysis::{self, Job, JobState};
use bowerly_lib::scan::ScanOptions;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const MANIFEST: &str = env!("CARGO_MANIFEST_DIR");

/// APIs that open network connections.
const NETWORK_APIS: &[&str] = &[
    "reqwest",
    "std::net",
    "tokio::net",
    "TcpStream",
    "TcpListener",
    "UdpSocket",
    "hyper::",
    "ureq::",
    "surf::",
    "isahc",
    "curl::",
    "websocket",
    "tungstenite",
];
/// The one module allowed to use them: model downloads.
const NETWORK_ALLOWED: &[&str] = &["src/download.rs"];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

#[test]
fn only_the_model_download_uses_the_network() {
    let root = Path::new(MANIFEST);
    let mut files = Vec::new();
    rust_files(&root.join("src"), &mut files);
    assert!(files.len() > 20, "found the sources");
    let mut offenders = Vec::new();
    for f in files {
        let rel = f
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if NETWORK_ALLOWED.contains(&rel.as_str()) {
            continue;
        }
        let src = std::fs::read_to_string(&f).unwrap();
        for (i, line) in src.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            if let Some(api) = NETWORK_APIS.iter().find(|a| code.contains(*a)) {
                offenders.push(format!("{rel}:{}: {api}", i + 1));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "network code outside download.rs:\n{}",
        offenders.join("\n")
    );
}

#[test]
fn configuration_blocks_the_network() {
    let root = Path::new(MANIFEST);
    let conf: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("tauri.conf.json")).unwrap())
            .unwrap();
    let csp = &conf["app"]["security"]["csp"];
    assert_eq!(csp["default-src"], "'self'");
    let connect = csp["connect-src"].as_str().expect("connect-src is set");
    for src in connect.split_whitespace() {
        assert!(
            src == "ipc:" || src == "http://ipc.localhost",
            "the UI may only talk to the Rust core, found {src}"
        );
    }
    for key in ["script-src", "font-src", "img-src", "style-src"] {
        let v = csp[key].as_str().unwrap_or("");
        assert!(
            !v.contains("https:") && !v.contains("*"),
            "{key} allows remote content: {v}"
        );
    }

    let cargo = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let package = std::fs::read_to_string(root.join("../package.json")).unwrap();
    let caps = std::fs::read_to_string(root.join("capabilities/default.json")).unwrap();
    for plugin in [
        "plugin-http",
        "plugin-websocket",
        "plugin-updater",
        "plugin-upload",
    ] {
        assert!(
            !cargo.contains(&format!("tauri-{plugin}")),
            "Cargo.toml has tauri-{plugin}"
        );
        assert!(
            !package.contains(&format!("@tauri-apps/{plugin}")),
            "package.json has {plugin}"
        );
    }
    let caps: serde_json::Value = serde_json::from_str(&caps).unwrap();
    for p in caps["permissions"].as_array().unwrap() {
        let id = p
            .as_str()
            .or_else(|| p["identifier"].as_str())
            .unwrap_or("");
        for banned in ["http:", "websocket:", "updater:", "upload:", "fs:"] {
            assert!(!id.starts_with(banned), "capability grants {id}");
        }
    }
}

/// Internet sockets this process has open right now, or `None` if the
/// platform tool isn't available.
fn open_internet_sockets() -> Option<Vec<String>> {
    let pid = std::process::id().to_string();
    #[cfg(unix)]
    let out = std::process::Command::new("lsof")
        .args(["-nP", "-a", "-p", &pid, "-i"])
        .output()
        .ok()?;
    #[cfg(windows)]
    let out = std::process::Command::new("netstat")
        .args(["-ano"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    #[cfg(unix)]
    let lines = text.lines().skip(1).map(str::to_string).collect();
    #[cfg(windows)]
    let lines = text
        .lines()
        .filter(|l| l.split_whitespace().last() == Some(pid.as_str()))
        .map(str::to_string)
        .collect();
    Some(lines)
}

/// Runs `f` while sampling the process's sockets; fails on any internet socket.
async fn assert_no_network<F: std::future::Future<Output = ()>>(f: F) {
    let Some(initial) = open_internet_sockets() else {
        eprintln!("socket listing tool unavailable; runtime network check skipped");
        return f.await;
    };
    assert!(
        initial.is_empty(),
        "sockets open before the run: {initial:?}"
    );
    let stop = Arc::new(AtomicBool::new(false));
    let sampler = {
        let stop = stop.clone();
        std::thread::spawn(move || {
            let mut seen = Vec::new();
            while !stop.load(Ordering::Relaxed) {
                seen.extend(open_internet_sockets().unwrap_or_default());
                std::thread::sleep(Duration::from_millis(20));
            }
            seen
        })
    };
    f.await;
    // Connection pools keep sockets open after a request: look once more.
    std::thread::sleep(Duration::from_millis(100));
    stop.store(true, Ordering::Relaxed);
    let mut seen = sampler.join().unwrap();
    seen.extend(open_internet_sockets().unwrap_or_default());
    assert!(
        seen.is_empty(),
        "network activity during analysis: {seen:?}"
    );
}

fn sample_folder() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let r = d.path();
    std::fs::write(
        r.join("invoice.txt"),
        "Invoice 1042. Total due: 120.00 USD by 1 March. Thank you.",
    )
    .unwrap();
    std::fs::write(
        r.join("notes.md"),
        "# Garden plan\nPlant tomatoes in spring and water them daily.",
    )
    .unwrap();
    std::fs::write(
        r.join("accounts.csv"),
        "Site,Username,Password\nmail,me,x\n",
    )
    .unwrap();
    std::fs::write(r.join("clip.mp4"), "video").unwrap();
    image::RgbImage::from_pixel(320, 200, image::Rgb([30, 140, 200]))
        .save(r.join("sky.png"))
        .unwrap();
    d
}

fn opts() -> ScanOptions {
    ScanOptions {
        settle_time: Duration::ZERO,
        ..Default::default()
    }
}

async fn run<C: Classifier>(root: &Path, classifier: C) -> Arc<Job> {
    let job = Job::new(root.to_string_lossy().into(), false, Arc::new(|_| {}));
    let scan = analysis::scan_step(&job, root.to_path_buf(), opts())
        .await
        .unwrap();
    let set = CategorySet::bundled_default();
    let ctx = AnalyzeCtx {
        set_hash: set.ai_hash(),
        set: Arc::new(set),
        classifier: Arc::new(classifier),
        cache: Some(Arc::new(Db::open_in_memory().unwrap())),
        threshold: 0.5,
        use_ai: true,
        privacy: PrivacyOpts::default(),
    };
    analysis::classify_step(&job, scan, Arc::new(ctx), 2).await;
    job
}

/// Answers instantly; stands in for the model so scan, hashing, extraction,
/// image decoding, the sensitive pre-check and the cache all run for real.
struct Local;
impl Classifier for Local {
    fn model_id(&self) -> &str {
        "local-test"
    }
    async fn classify(&self, task: Task, _: Input) -> Result<Classification, InferenceError> {
        let category = task.categories[0].id.clone();
        Ok(Classification {
            category,
            confidence: 0.9,
            token_prob: 0.9,
            self_reported: 0.9,
            elapsed_ms: 1,
        })
    }
}

#[test]
fn analysis_opens_no_network_connection() {
    let d = sample_folder();
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(assert_no_network(async {
        let job = run(d.path(), Local).await;
        let snap = job.snapshot();
        assert_eq!(snap.state, JobState::Completed);
        assert_eq!(snap.items.len(), 5);
    }));
}

#[test]
#[ignore = "needs a downloaded model (set BOWERLY_MODELS_DIR)"]
fn inference_with_the_real_model_opens_no_network_connection() {
    let Ok(dir) = std::env::var("BOWERLY_MODELS_DIR") else {
        return;
    };
    let d = sample_folder();
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(assert_no_network(async {
        let state = InferenceState::default();
        let engine = state
            .ensure(dir.as_ref(), "qwen3-vl-2b-q4km")
            .await
            .expect("load");
        let job = run(
            d.path(),
            EngineClassifier {
                engine,
                model_id: "qwen3-vl-2b-q4km".into(),
            },
        )
        .await;
        assert_eq!(job.snapshot().state, JobState::Completed);
        state.unload();
    }));
}
