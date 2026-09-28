//! A9 MADLAD quality-profile regression (in-process).
//!
//! The cross-process named-pipe path became unavailable in this
//! environment (client WriteFile gets ERROR_INVALID_HANDLE from a
//! separate process since 2026-09-26; in-process pipes verified
//! working), so the profile regression drives translate_batch
//! directly. Per-segment semantics are identical: analyze ->
//! prepare_with_codec(madlad) -> <2zh> tokenization -> CT2 -> guard
//! -> restore -> fallback ladder.
//!
//! Run explicitly (loads the 3B model, ~10 min on the desktop CPU):
//!   cargo test -p ambient-broker --test madlad_profile_regression -- --ignored --nocapture
//!
//! Writes runtime-data/smoke/madlad-profile-rows.json for the Python
//! scorer (tools/e2e/madlad_profile_regression.py --score).

use serde_json::json;
use translation_core::decision::engine::{DecisionEngine, EngineConfig};

fn repo_root() -> std::path::PathBuf {
    let mut root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    root.pop();
    root.pop();
    root
}

fn load_corpus(name: &str) -> Vec<serde_json::Value> {
    let path = repo_root().join("tests/golden").join(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path:?}: {e}"));
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).expect("corpus line"))
        .collect()
}

fn build_segment(id: &str, text: &str) -> translation_core::TranslationSegment {
    let mut seg = translation_core::pipeline_fixture(text, vec![]);
    seg.id = id.into();
    seg.stable_key = format!("reg:{id}");
    seg
}

#[test]
#[ignore]
fn madlad_profile_regression_rows() {
    let root = repo_root();
    let madlad = root.join("runtime-data/models/madlad400-3b-ct2");
    assert!(madlad.join("model.bin").exists(), "MADLAD model missing");

    let spm_bytes = std::fs::read(madlad.join("sentencepiece.model")).expect("spm file");
    let sp = spm::UnigramModel::load(&spm_bytes).expect("spm load");
    let host = ct2_bindings::Ct2Host::open(madlad.to_str().unwrap()).expect("ct2 open");
    let engine = DecisionEngine::new(EngineConfig::default());
    let mut broker = ambient_broker_lib::pipeline::Broker::new(
        engine,
        sp,
        spm::UnigramModel::load(&spm_bytes).expect("spm load 2"),
        ambient_broker_lib::pipeline::Provider::Embedded(host),
    )
    .with_madlad("madlad400-3b-mt@ct2-int8".to_string());
    assert_eq!(broker.profile.provider_id(), "ct2-madlad400-3b");

    let corpora = [
        ("p7b122", "p7b-quality-expanded.jsonl"),
        ("a8protection", "madlad-protection-regression.jsonl"),
    ];
    let batch_size = 8usize;
    let mut report = serde_json::Map::new();

    for (label, file) in corpora {
        let items = load_corpus(file);
        // Warm-up (first beam allocations).
        let warm = vec![build_segment("warm", "Warm up the engine.")];
        let t0 = std::time::Instant::now();
        broker.translate_batch(&warm).expect("warm-up");
        eprintln!("{label}: warm-up {:?}", t0.elapsed());

        let mut rows = Vec::new();
        let sidecar = root.join(format!("runtime-data/smoke/madlad-rows-{label}.jsonl"));
        let _ = std::fs::remove_file(&sidecar);
        let t0 = std::time::Instant::now();
        for (bi, chunk) in items.chunks(batch_size).enumerate() {
            let segs: Vec<_> = chunk
                .iter()
                .map(|it| build_segment(it["id"].as_str().unwrap(), it["source"].as_str().unwrap()))
                .collect();
            let outcomes = broker
                .translate_batch(&segs)
                .unwrap_or_else(|e| panic!("{label} batch {bi}: {e}"));
            assert_eq!(outcomes.len(), chunk.len(), "{label} batch {bi} count");
            for (it, o) in chunk.iter().zip(outcomes.iter()) {
                let runs: Vec<String> = o
                    .plan
                    .as_ref()
                    .map(|p| p.runs.iter().map(|r| r.text.clone()).collect())
                    .unwrap_or_default();
                rows.push(json!({
                    "id": it["id"],
                    "source": it["source"],
                    "reference": it["reference"],
                    "flags": it["flags"],
                    "output": runs.concat(),
                    "spans": o.report.protected_spans.iter()
                        .map(|s| s.original.clone()).collect::<Vec<_>>(),
                    "usedFallback": o.used_fallback,
                    "fallbackReason": o.fallback_reason,
                }));
            }
            // Incremental durability: every batch survives a crash.
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&sidecar) {
                let _ = writeln!(f, "{}", serde_json::to_string(&json!({
                    "batch": bi,
                    "rows": chunk.iter().enumerate().map(|(k, it)| {
                        let o = &outcomes[k];
                        json!({
                            "id": it["id"], "source": it["source"], "reference": it["reference"],
                            "flags": it["flags"],
                            "output": o.plan.as_ref().map(|p| p.runs.iter().map(|r| r.text.clone()).collect::<Vec<_>>().concat()).unwrap_or_default(),
                            "spans": o.report.protected_spans.iter().map(|sp| sp.original.clone()).collect::<Vec<_>>(),
                            "usedFallback": o.used_fallback,
                            "fallbackReason": o.fallback_reason,
                        })
                    }).collect::<Vec<_>>(),
                })).unwrap());
            }
            eprintln!("{label}: batch {bi} done ({}/{})", (bi + 1) * batch_size.min(chunk.len()), items.len());
        }
        let elapsed = t0.elapsed().as_secs_f64();
        eprintln!("{label}: {} rows in {:.1}s", rows.len(), elapsed);
        report.insert(
            label.to_string(),
            json!({"rows": rows, "translateSeconds": elapsed.round(),
                   "providerCalls": broker.provider_calls}),
        );
    }

    let out = root.join("runtime-data/smoke/madlad-profile-rows.json");
    std::fs::write(&out, serde_json::to_vec_pretty(&json!({
        "generatedAt": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).unwrap().as_secs(),
        "provider": "ct2-madlad400-3b",
        "modelRevision": "madlad400-3b-mt@ct2-int8",
        "codec": "madlad (ATX{nonce}X{seq:04d}XTA)",
        "batchSize": batch_size,
        "corpora": report,
    })).expect("serialize"))
    .expect("write rows");
    eprintln!("rows written: {out:?}");
}
