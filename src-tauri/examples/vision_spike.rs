//! M3 spike: does in-process llama.cpp + mtmd classify images reliably?
//!   cargo run --release --example vision_spike -- <model.gguf> <mmproj.gguf> <image>...
use bowerly_lib::inference::{
    CategorySpec, EngineHandle, EngineOptions, Input, Task, TaskKind, prepare_image,
};
use std::time::Instant;

fn image_task() -> Task {
    let c = |id: &str, d: &str| CategorySpec {
        id: id.into(),
        description: d.into(),
    };
    Task {
        kind: TaskKind::Image,
        categories: vec![
            c(
                "photo",
                "A photograph of people, places, animals, food, objects or events taken with a camera.",
            ),
            c(
                "screenshot_useful",
                "A screenshot with information worth keeping: receipts, tickets, order confirmations, important chats, codes, notes, documents, maps or instructions.",
            ),
            c(
                "screenshot_junk",
                "A screenshot with nothing worth keeping: accidental captures, home screens, app or website interfaces, memes, feeds or games.",
            ),
        ],
        hints: vec![],
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let model = args.next().expect("model path");
    let mmproj = args.next().expect("mmproj path");
    let cpu = std::env::var("SPIKE_CPU").is_ok();
    let t = Instant::now();
    let mut opts = EngineOptions::new(model.into(), mmproj.into());
    opts.prefer_gpu = !cpu;
    let engine = EngineHandle::spawn(opts).expect("load");
    println!("loaded in {:?}: {:?}", t.elapsed(), engine.info);

    for path in args {
        let t = Instant::now();
        let img = image::open(&path).expect("decode");
        let prepared = prepare_image(&img);
        let decode = t.elapsed();
        let r = engine.classify_blocking(image_task(), Input::Image(prepared));
        match r {
            Ok(c) => println!(
                "{:<28} → {:<18} conf {:.2} (tok {:.2}, self {:.2}) {:>5}ms (+{}ms decode)",
                std::path::Path::new(&path)
                    .file_name()
                    .unwrap()
                    .to_string_lossy(),
                c.category,
                c.confidence,
                c.token_prob,
                c.self_reported,
                c.elapsed_ms,
                decode.as_millis()
            ),
            Err(e) => println!("{path}: ERROR {e}"),
        }
    }

    let c = |id: &str, d: &str| CategorySpec {
        id: id.into(),
        description: d.into(),
    };
    let doc = Task {
        kind: TaskKind::Document,
        categories: vec![
            c(
                "invoices_receipts",
                "Invoices, receipts, bills and payment confirmations.",
            ),
            c(
                "contracts",
                "Contracts, agreements, leases and legal terms.",
            ),
            c(
                "study_work",
                "Study notes, assignments, reports, presentations and work documents.",
            ),
            c(
                "personal_ids",
                "Passports, ID cards, licences, certificates and other identity documents.",
            ),
            c("other_documents", "Any other document."),
        ],
        hints: vec![],
    };
    for (name, text) in [
        (
            "INV-0042.pdf",
            "INVOICE #0042\nBill to: Sara Khan\nWeb design services — 12 hours @ $40\nSubtotal $480.00\nTax $38.40\nTotal due $518.40\nDue date: 15 January 2027",
        ),
        (
            "lease.docx",
            "RESIDENTIAL LEASE AGREEMENT\nThis Lease is made between the Landlord and the Tenant. The Tenant agrees to pay monthly rent of PKR 45,000. Term: 12 months. Either party may terminate with 60 days written notice.",
        ),
        (
            "notes.md",
            "# Week 3 — Thermodynamics\nFirst law: energy is conserved. dU = Q - W.\nHomework: problems 3.1–3.8, due Friday. Exam on chapters 1–4.",
        ),
    ] {
        let r = engine
            .classify_blocking(
                doc.clone(),
                Input::Text {
                    file_name: name.into(),
                    text: text.into(),
                },
            )
            .unwrap();
        println!(
            "{:<28} → {:<18} conf {:.2} (tok {:.2}, self {:.2}) {:>5}ms",
            name, r.category, r.confidence, r.token_prob, r.self_reported, r.elapsed_ms
        );
    }
}
