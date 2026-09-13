//! Golden corpus validation + native serialization roundtrip.
//!
//! Gate requirements (P1): every corpus entry passes strict contract
//! validation; JSON roundtrip is stable; contract-level actions agree
//! with authored labels for the decisions the P1 skeleton owns
//! (BLOCK on SENSITIVE, KEEP on full EXACT coverage, PARTIAL/TRANSLATE
//! by coverage). Punctuation-only KEEP and language-DEFER expectations
//! are owned by the P2 semantic classifier and are counted, not
//! asserted, here.

use std::path::PathBuf;

use serde_json::Value;
use translation_core::{analyze, Action, TranslationSegment};

fn corpus_files() -> Vec<PathBuf> {
    let mut root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    root.pop(); // core/
    root.pop(); // repo root
    vec![
        root.join("tests/golden/corpus-main.jsonl"),
        root.join("tests/golden/corpus-holdout.jsonl"),
    ]
}

fn load_file(path: &PathBuf) -> Vec<Value> {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            serde_json::from_str(l)
                .unwrap_or_else(|e| panic!("bad JSON in {}: {e}", path.display()))
        })
        .collect()
}

fn load_all() -> Vec<Value> {
    corpus_files().iter().flat_map(load_file).collect()
}

fn expectation(v: &Value) -> String {
    v["metadata"]["corpus.expect"]
        .as_str()
        .expect("corpus entry lacks corpus.expect")
        .to_string()
}

#[test]
fn corpus_meets_size_quotas() {
    let all = load_all();
    assert!(all.len() >= 400, "need >=400 segments, got {}", all.len());

    let mut ids: Vec<&str> = all
        .iter()
        .map(|v| v["id"].as_str().unwrap_or("?"))
        .collect();
    ids.sort_unstable();
    for w in ids.windows(2) {
        assert_ne!(w[0], w[1], "duplicate corpus id {}", w[0]);
    }

    let holdout = load_file(&corpus_files()[1]);
    assert!(holdout.len() >= 100, "holdout >=100, got {}", holdout.len());

    let main = load_file(&corpus_files()[0]);
    let keep = main.iter().filter(|v| expectation(v) == "KEEP").count();
    let mixed = main
        .iter()
        .filter(|v| expectation(v) == "PARTIAL_TRANSLATE")
        .count();
    assert!(keep >= 100, "main keep >=100, got {keep}");
    assert!(mixed >= 100, "main mixed >=100, got {mixed}");
}

#[test]
fn every_segment_validates_and_roundtrips() {
    let all = load_all();
    assert!(!all.is_empty());
    let mut p2_owned = 0usize;
    for v in &all {
        let id = v["id"].as_str().unwrap_or("?");
        let seg: TranslationSegment = serde_json::from_value(v.clone())
            .unwrap_or_else(|e| panic!("segment {id} does not deserialize: {e}"));
        translation_core::validate_segment(&seg)
            .unwrap_or_else(|e| panic!("segment {id} fails validation: {e}"));

        let ser = serde_json::to_string(&seg).expect("serialize");
        let again: TranslationSegment = serde_json::from_str(&ser).expect("re-parse");
        assert_eq!(again, seg, "roundtrip drift for {id}");

        let report = analyze(&seg).expect("analyze");
        let expected = expectation(v);
        let covered: u32 = seg
            .protected_spans
            .iter()
            .map(|s| s.end_byte - s.start_byte)
            .sum();
        let p1_decides = match expected.as_str() {
            "BLOCK" => true,
            "KEEP" => covered == seg.raw_text.len() as u32,
            "PARTIAL_TRANSLATE" | "TRANSLATE" => true,
            // Punctuation-only KEEP and language DEFER are P2 classifier
            // territory: contract-level skeleton cannot decide them yet.
            _ => false,
        };
        if p1_decides {
            let actual = serde_json::to_string(&report.action)
                .unwrap()
                .trim_matches('"')
                .to_string();
            assert_eq!(
                actual, expected,
                "action mismatch for {id}: skeleton={actual} authored={expected}"
            );
        } else {
            p2_owned += 1;
        }
    }
    eprintln!("P2-owned expectations (counted, not asserted): {p2_owned}");
    assert!(
        p2_owned < all.len() / 5,
        "too many unowned expectations: {p2_owned}"
    );
}

#[test]
fn keep_segments_with_spans_have_full_exact_coverage() {
    let all = load_all();
    for v in &all {
        if expectation(v) == "KEEP"
            && !v["protectedSpans"]
                .as_array()
                .map(|a| a.is_empty())
                .unwrap_or(true)
        {
            let id = v["id"].as_str().unwrap_or("?");
            let seg: TranslationSegment = serde_json::from_value(v.clone()).unwrap();
            let covered: u32 = seg
                .protected_spans
                .iter()
                .map(|s| s.end_byte - s.start_byte)
                .sum();
            assert_eq!(
                covered,
                seg.raw_text.len() as u32,
                "spanned KEEP segment {id} is not fully covered"
            );
        }
    }
}

#[test]
fn sensitive_block_segments_never_translate() {
    let all = load_all();
    let mut checked = 0;
    for v in &all {
        if expectation(v) == "BLOCK" {
            let id = v["id"].as_str().unwrap_or("?");
            let seg: TranslationSegment = serde_json::from_value(v.clone()).unwrap();
            let report = analyze(&seg).unwrap();
            assert_eq!(report.action, Action::Block, "sensitive {id} must BLOCK");
            checked += 1;
        }
    }
    assert!(checked >= 10, "expected >=10 BLOCK samples, got {checked}");
}
