//! A9 OPUS-through-core regression (in-process): the DEFAULT profile
//! on the shared 122-segment corpus, for the three-way comparison
//! (MADLAD direct / MADLAD through core / OPUS through core).
//!
//! Run: cargo test -p ambient-broker --test opus_profile_regression -- --ignored --nocapture

use serde_json::json;

fn repo_root() -> std::path::PathBuf {
    let mut root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    root.pop();
    root.pop();
    root
}

fn build_segment(id: &str, text: &str) -> translation_core::TranslationSegment {
    let mut seg = translation_core::pipeline_fixture(text, vec![]);
    seg.id = id.into();
    seg.stable_key = format!("opusreg:{id}");
    seg
}

#[test]
#[ignore]
fn opus_profile_regression_rows() {
    let root = repo_root();
    let hf = root.join("runtime-data/models/opus-mt-en-zh-hf");
    let ct2 = root.join("runtime-data/models/opus-mt-en-zh-ct2");
    assert!(ct2.join("model.bin").exists(), "OPUS model missing");

    let src = spm::UnigramModel::load(&std::fs::read(hf.join("source.spm")).expect("spm"))
        .expect("spm load");
    let tgt = spm::UnigramModel::load(&std::fs::read(hf.join("target.spm")).expect("spm"))
        .expect("spm load 2");
    let host = ct2_bindings::Ct2Host::open(ct2.to_str().unwrap()).expect("ct2 open");
    let engine = translation_core::decision::engine::DecisionEngine::new(
        translation_core::decision::engine::EngineConfig::default(),
    );
    let mut broker = ambient_broker_lib::pipeline::Broker::new(
        engine, src, tgt,
        ambient_broker_lib::pipeline::Provider::Embedded(host),
    );
    assert_eq!(broker.profile.provider_id(), "ct2-opus-en-zh");

    let corpus = root.join("tests/golden/p7b-quality-expanded.jsonl");
    let items: Vec<serde_json::Value> = std::fs::read_to_string(corpus)
        .expect("corpus")
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()
        .expect("corpus parse");

    let batch_size = 8usize;
    let sidecar = root.join("runtime-data/smoke/opus-rows-p7b122.jsonl");
    let _ = std::fs::remove_file(&sidecar);
    let mut rows = Vec::new();
    let t0 = std::time::Instant::now();
    for (bi, chunk) in items.chunks(batch_size).enumerate() {
        let segs: Vec<_> = chunk
            .iter()
            .map(|it| build_segment(it["id"].as_str().unwrap(), it["source"].as_str().unwrap()))
            .collect();
        let outcomes = broker.translate_batch(&segs).expect("batch");
        for (it, o) in chunk.iter().zip(outcomes.iter()) {
            rows.push(json!({
                "id": it["id"], "source": it["source"], "reference": it["reference"],
                "flags": it["flags"],
                "output": o.plan.as_ref().map(|p| p.runs.iter().map(|r| r.text.clone()).collect::<Vec<_>>().concat()).unwrap_or_default(),
                "spans": o.report.protected_spans.iter().map(|sp| sp.original.clone()).collect::<Vec<_>>(),
                "usedFallback": o.used_fallback,
                "fallbackReason": o.fallback_reason,
            }));
        }
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&sidecar) {
            let _ = writeln!(f, "{}", serde_json::to_string(&json!({"batch": bi, "rows": rows[bi * batch_size..]})).unwrap());
        }
        eprintln!("opus: batch {bi} done");
    }
    let elapsed = t0.elapsed().as_secs_f64();
    let out = root.join("runtime-data/smoke/opus-profile-rows.json");
    std::fs::write(
        &out,
        serde_json::to_vec_pretty(&json!({
            "generatedAt": std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH).unwrap().as_secs(),
            "provider": "ct2-opus-en-zh",
            "modelRevision": "opus-mt-en-zh@408d9bc-int8",
            "codec": "pua",
            "batchSize": batch_size,
            "corpora": {"p7b122": {"rows": rows, "translateSeconds": elapsed.round(),
                                    "providerCalls": broker.provider_calls}},
        })).expect("serialize"),
    ).expect("write");
    eprintln!("opus rows written: {out:?} in {elapsed:.1}s");
}
