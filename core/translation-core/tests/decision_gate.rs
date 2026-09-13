//! P2 decision gate: run the golden corpus through the DecisionEngine.
//!
//! 1. Action agreement: engine action == authored expectation for all
//!    entries (hints = adapter-annotated spans present on the segment).
//! 2. Parser-only protection: strip hints, measure span detection
//!    recall (>=0.90) and precision (>=0.99) over lexical span types.
//!    Context-only authored spans (OTHER/ENTITY) are excluded from the
//!    recall denominator and reported separately — they require
//!    adapter evidence by design.

use std::collections::BTreeSet;
use std::path::PathBuf;

use translation_core::decision::{DecisionEngine, EngineConfig};
use translation_core::{Action, ProtectedSpanType, TranslationSegment};

fn corpus() -> Vec<(PathBuf, Vec<TranslationSegment>)> {
    let mut root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    root.pop();
    root.pop();
    [
        "tests/golden/corpus-main.jsonl",
        "tests/golden/corpus-holdout.jsonl",
    ]
    .iter()
    .map(|name| {
        let p = root.join(name);
        let segs = std::fs::read_to_string(&p)
            .unwrap()
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        (p, segs)
    })
    .collect()
}

fn segments() -> Vec<TranslationSegment> {
    corpus().into_iter().flat_map(|(_, segs)| segs).collect()
}

fn expectation(seg: &TranslationSegment) -> String {
    seg.metadata
        .get("corpus.expect")
        .cloned()
        .unwrap_or_else(|| panic!("missing expectation on {}", seg.id))
}

/// Authored lexical span ranges per segment id (set in the first loop).
fn authored_ranges_for(id: &str) -> Vec<(u32, u32)> {
    AUTHORED_RANGES
        .lock()
        .unwrap()
        .get(id)
        .cloned()
        .unwrap_or_default()
}

use std::collections::BTreeMap;
use std::sync::Mutex;
static AUTHORED_RANGES: Mutex<BTreeMap<String, Vec<(u32, u32)>>> = Mutex::new(BTreeMap::new());
static CONTEXT_RANGES: Mutex<BTreeMap<String, Vec<(u32, u32)>>> = Mutex::new(BTreeMap::new());

fn lexical(t: &ProtectedSpanType) -> bool {
    !matches!(t, ProtectedSpanType::Other | ProtectedSpanType::Entity)
}

#[test]
fn action_agreement_on_entire_corpus() {
    let engine = DecisionEngine::new(EngineConfig {
        enabled_source_langs: vec!["en".into()],
        target_language: "zh-Hans".into(),
    });
    let mut mismatches = Vec::new();
    for seg in segments() {
        let report = engine.analyze(&seg).unwrap();
        let expected = expectation(&seg);
        let actual = serde_json::to_string(&report.action)
            .unwrap()
            .trim_matches('"')
            .to_string();
        if actual != expected {
            mismatches.push(format!(
                "{}: expected={} got={} ({:?}) issues={:?}",
                seg.id, expected, actual, report.action, report.issues
            ));
        }
    }
    assert!(
        mismatches.is_empty(),
        "{} action mismatches:\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
}

#[test]
fn parser_only_detection_metrics() {
    let engine = DecisionEngine::new(EngineConfig::default());
    let mut authored_lexical: BTreeSet<(String, u32, u32)> = BTreeSet::new();
    let mut authored_context_only = 0usize;
    let mut detected_total = 0usize;
    let mut detected_match = 0usize;
    let mut missed: Vec<String> = Vec::new();
    let mut false_positives: Vec<String> = Vec::new();

    for seg in segments() {
        // KEEP-expectation entries author whole-text spans; the parser
        // legitimately detects them piecewise, so they are excluded
        // from the range metric (covered by the action gate instead).
        if matches!(expectation(&seg).as_str(), "KEEP" | "BLOCK" | "DEFER") {
            continue;
        }
        // Authored spans, hints stripped from input.
        for sp in &seg.protected_spans {
            if lexical(&sp.span_type) {
                authored_lexical.insert((seg.id.clone(), sp.start_byte, sp.end_byte));
                AUTHORED_RANGES
                    .lock()
                    .unwrap()
                    .entry(seg.id.clone())
                    .or_default()
                    .push((sp.start_byte, sp.end_byte));
            } else {
                authored_context_only += 1;
                CONTEXT_RANGES
                    .lock()
                    .unwrap()
                    .entry(seg.id.clone())
                    .or_default()
                    .push((sp.start_byte, sp.end_byte));
            }
        }
        // Stripped copy: engine must detect without hints.
        let mut stripped = seg.clone();
        stripped.protected_spans.clear();

        // Skip entries the engine defers/blocks/keeps for non-protection
        // reasons: measurement only applies where translation would run.
        let report = engine.analyze(&stripped).unwrap();
        if !matches!(
            report.action,
            Action::Translate | Action::PartialTranslate | Action::Keep
        ) {
            continue;
        }
        for sp in &report.protected_spans {
            // True positive first: a detection that contains an authored
            // span (bounded overshoot) is a match.
            let matched = authored_ranges_for(&seg.id).iter().any(|(a, b)| {
                sp.start_byte <= *a
                    && sp.end_byte >= *b
                    && (sp.end_byte - sp.start_byte) <= (b - a) + 8
            });
            if matched {
                detected_total += 1;
                detected_match += 1;
                continue;
            }
            // A detection strictly inside an authored span (lexical or
            // context-only) is over-precise protection of technical
            // text, not prose corruption: excluded from the FP count.
            let inside_authored = authored_ranges_for(&seg.id)
                .iter()
                .any(|(a, b)| sp.start_byte >= *a && sp.end_byte <= *b)
                || CONTEXT_RANGES
                    .lock()
                    .unwrap()
                    .get(&seg.id)
                    .is_some_and(|rs| {
                        rs.iter()
                            .any(|(a, b)| sp.start_byte >= *a && sp.end_byte <= *b)
                    });
            if inside_authored {
                continue;
            }
            detected_total += 1;
            false_positives.push(format!(
                "{}: detected [{},{}) {:?} {:?} ev={:?} raw={:?}",
                seg.id,
                sp.start_byte,
                sp.end_byte,
                sp.span_type,
                sp.original,
                sp.evidence,
                seg.raw_text
            ));
        }
    }

    // Recall over authored lexical spans for measurable entries.
    let mut detected_ranges: BTreeSet<(String, u32, u32)> = BTreeSet::new();
    for seg in segments() {
        if matches!(expectation(&seg).as_str(), "KEEP" | "BLOCK" | "DEFER") {
            continue;
        }
        let mut stripped = seg.clone();
        stripped.protected_spans.clear();
        let report = engine.analyze(&stripped).unwrap();
        if !matches!(
            report.action,
            Action::Translate | Action::PartialTranslate | Action::Keep
        ) {
            continue;
        }
        for sp in &report.protected_spans {
            detected_ranges.insert((seg.id.clone(), sp.start_byte, sp.end_byte));
        }
    }
    for (id, s, e) in &authored_lexical {
        // Single-span containment (bounded overshoot) ...
        let direct = detected_ranges
            .range((id.clone(), 0, 0)..=(id.clone(), u32::MAX, u32::MAX))
            .any(|(_, ds, de)| *ds <= *s && *de >= *e && (*de - *ds) <= (*e - *s) + 8);
        // ... or union coverage: overlapping detections cover the whole
        // authored span with at most single-space gaps between pieces.
        let mut cursor = *s;
        let mut union_ok = false;
        for (_, ds, de) in
            detected_ranges.range((id.clone(), 0, 0)..=(id.clone(), u32::MAX, u32::MAX))
        {
            if *ds <= cursor && *de > cursor {
                cursor = *de;
                if cursor >= *e {
                    union_ok = true;
                    break;
                }
                cursor += 1; // one space gap between covering pieces
            }
        }
        if !direct && !union_ok {
            missed.push(format!("{id}: authored [{s},{e})"));
        }
    }

    let recall = if authored_lexical.is_empty() {
        1.0
    } else {
        (authored_lexical.len() - missed.len()) as f64 / authored_lexical.len() as f64
    };
    let precision = if detected_total == 0 {
        1.0
    } else {
        detected_match as f64 / detected_total as f64
    };

    eprintln!(
        "parser-only: authored_lexical={} context_only={} detected={} match={} recall={:.4} precision={:.4}",
        authored_lexical.len(), authored_context_only, detected_total, detected_match, recall, precision
    );
    eprintln!(
        "missed ({}):
  {}",
        missed.len(),
        missed.join(
            "
  "
        )
    );
    eprintln!(
        "false positives ({}):
  {}",
        false_positives.len(),
        false_positives.join(
            "
  "
        )
    );

    assert!(
        recall >= 0.90,
        "recall {recall:.4} < 0.90; {} missed",
        missed.len()
    );
    assert!(
        precision >= 0.99,
        "precision {precision:.4} < 0.99; {} fp",
        false_positives.len()
    );
}
