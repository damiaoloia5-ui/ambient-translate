//! Rust tokenizer equivalence against real sentencepiece output
//! (reference dumped by tools/model-convert/dump_spm_reference.py from
//! the pinned opus-mt-en-zh models). P2 gate: SentencePiece token
//! correctness — the Rust loader must produce identical ids for the
//! probe set, and decode must roundtrip.

use std::path::PathBuf;

use spm::UnigramModel;

fn fixture_path() -> PathBuf {
    let mut root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    root.pop(); // spm
    root.pop(); // translation
    root.pop(); // engines -> repo root
    root.join("tests/fixtures/spm-reference.json")
}

fn model_path(name: &str) -> PathBuf {
    let mut root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    root.pop(); // spm
    root.pop(); // translation
    root.pop(); // engines -> repo root
    root.join("runtime-data/models/opus-mt-en-zh-hf").join(name)
}

#[test]
fn rust_tokenizer_matches_sentencepiece_reference() {
    if !model_path("source.spm").exists() {
        eprintln!("model files not present locally; reference equivalence NOT_RUN (models are runtime-data)");
        return;
    }
    let reference: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(fixture_path()).expect("reference fixture"))
            .unwrap();

    let bytes = std::fs::read(model_path("source.spm")).unwrap();
    let model = UnigramModel::load(&bytes).expect("load source.spm");

    assert_eq!(
        model.vocab_size(),
        reference["vocab_size"].as_u64().unwrap() as usize
    );
    assert_eq!(
        model.eos_id().unwrap() as u64,
        reference["eos_id"].as_u64().unwrap()
    );
    assert_eq!(model.unk_id() as u64, reference["unk_id"].as_u64().unwrap());

    let probes = reference["probes"].as_array().unwrap();
    let ref_ids = reference["source_ids"].as_array().unwrap();
    let mut mismatches = 0usize;
    for (probe, ref_list) in probes.iter().zip(ref_ids) {
        let text = probe.as_str().unwrap();
        let expected: Vec<u32> = ref_list
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as u32)
            .collect();
        let got = model.encode(text, false);
        if got != expected {
            mismatches += 1;
            eprintln!(
                "MISMATCH {:?}\n  expected {} ids: {:?}\n  got      {} ids: {:?}",
                text,
                expected.len(),
                expected.iter().take(40).collect::<Vec<_>>(),
                got.len(),
                got.iter().take(40).collect::<Vec<_>>()
            );
        }
    }
    // Exact-match requirement on the probe set; the probes cover plain
    // prose, mixed technical, emoji/CJK and diacritics.
    assert_eq!(
        mismatches, 0,
        "{mismatches} probe mismatches vs sentencepiece"
    );
}

#[test]
fn decode_roundtrip_on_reference_pieces() {
    if !model_path("source.spm").exists() {
        eprintln!("model files not present locally; NOT_RUN");
        return;
    }
    let reference: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(fixture_path()).expect("reference fixture"))
            .unwrap();
    let bytes = std::fs::read(model_path("source.spm")).unwrap();
    let model = UnigramModel::load(&bytes).unwrap();
    let probes = reference["probes"].as_array().unwrap();
    for probe in probes {
        let text = probe.as_str().unwrap();
        let ids = model.encode(text, false);
        let decoded = model.decode(&ids).unwrap();
        // Unknown runs are irreversible by design (this model has no
        // byte fallback): probes with unks are checked on their ASCII
        // word substrings only.
        if ids.contains(&model.unk_id()) {
            for word in text.split_whitespace() {
                if word.is_ascii() && word.len() > 2 {
                    assert!(
                        decoded.contains(word.trim_end_matches(['!', '.', '?'])),
                        "{text:?} -> {decoded:?} missing {word:?}"
                    );
                }
            }
            continue;
        }
        let norm = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(
            norm(&decoded),
            norm(text),
            "roundtrip drift: {text:?} -> {decoded:?}"
        );
    }
}
