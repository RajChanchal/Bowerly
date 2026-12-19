//! Dev tool: run the real model downloader outside the UI.
//!   cargo run --example fetch_model -- <model-id> <models-dir>
use bowerly_lib::download::{Fetcher, download_model, hf_host_allowed};
use bowerly_lib::models::Catalog;
use std::sync::Arc;

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let id = args.next().expect("model id");
    let dir = std::path::PathBuf::from(args.next().expect("models dir"));
    let model = Catalog::bundled().get(&id).expect("known model").clone();
    let started = std::time::Instant::now();
    let sink = Arc::new(|p: bowerly_lib::download::Progress| {
        eprintln!(
            "{:?} {:>6.1}% {:>8.1} MB/s",
            p.phase,
            p.received_bytes as f64 * 100.0 / p.total_bytes.max(1) as f64,
            p.bytes_per_sec / 1e6
        );
    });
    let r = download_model(
        &Fetcher::new(hf_host_allowed),
        &dir,
        &model,
        Default::default(),
        sink,
    )
    .await;
    eprintln!(
        "result: {:?} in {:?}",
        r.map_err(|e| e.to_string()),
        started.elapsed()
    );
}
