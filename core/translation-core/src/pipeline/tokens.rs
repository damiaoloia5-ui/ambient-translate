//! Protected-span tokenization and exact restore, parameterized by a
//! ProtectedSpanCodec (see codec.rs). Core owns span selection and the
//! verification ladder; the codec owns the placeholder alphabet the
//! provider's tokenizer can carry.

use std::collections::BTreeMap;

use crate::contract::errors::SegmentError;
use crate::contract::segment::*;
use crate::pipeline::codec::{codec_by_name, is_nonce_hex, ProtectedSpanCodec, ScanItem};

#[cfg(test)]
use crate::pipeline::codec::{MadladCodec, PuaCodec};

/// Re-exports for callers that reason about the legacy PUA alphabet.
pub use crate::pipeline::codec::{ESCAPE, TOKEN_END, TOKEN_START};

/// Random-ish nonce. std hasher seeds differ per process; combined with
/// a counter this is unpredictable enough for anti-forgery within a
/// request lifetime.
pub fn generate_nonce() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let addr = &nanos as *const u128 as usize;
    let mixed = (nanos as usize as u32) ^ (addr as u32).rotate_left(13) ^ (std::process::id() << 8);
    format!("{mixed:08x}")
}

/// Tokenize a segment with the given codec: replace protected spans
/// with placeholders, neutralize the remainder. Returns the prepared
/// text and token id -> span id map.
pub fn tokenize(
    seg: &TranslationSegment,
    nonce: &str,
    codec: &dyn ProtectedSpanCodec,
) -> Result<(String, BTreeMap<String, String>), SegmentError> {
    let mut spans: Vec<&ProtectedSpan> = seg.protected_spans.iter().collect();
    spans.sort_by_key(|s| (s.start_byte, s.end_byte));

    let mut out = String::with_capacity(seg.raw_text.len());
    let mut map = BTreeMap::new();
    let mut cursor = 0usize; // byte cursor into raw_text

    for (seq, span) in (0_u32..).zip(spans) {
        let (s, e) = (span.start_byte as usize, span.end_byte as usize);
        if s < cursor {
            return Err(SegmentError::InvalidSegment {
                field: "protectedSpans".into(),
                detail: format!("span {} overlaps at byte {}", span.id, s),
            });
        }
        let before = &seg.raw_text[cursor..s];
        out.push_str(&codec.escape_remainder(before, nonce)?);
        out.push_str(&codec.placeholder(nonce, seq));
        map.insert(format!("{seq}"), span.id.clone());
        cursor = e;
    }
    out.push_str(&codec.escape_remainder(&seg.raw_text[cursor..], nonce)?);
    Ok((out, map))
}

#[derive(Debug)]
pub struct Restored {
    /// Full rendered text with originals in place.
    pub rendered: String,
    /// Runs for renderers: protected vs translated chunks.
    pub runs: Vec<RenderRun>,
}

/// SHA-256-free source digest placeholder: FNV-1a over raw bytes plus
/// length. The field is a CAS guard, not a security primitive.
pub fn source_digest(seg: &TranslationSegment) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in seg.raw_text.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("fnv1a64:{:016x}:{}", h, seg.raw_text.len())
}

/// Collapse greedy-decode repetition loops on the decoded TEXT.
/// opus-mt with beam_size=1 occasionally emits a whole-phrase cycle on
/// very short inputs ('Component' -> "构成部分"x6; token-level guards
/// miss it when the repetition is character-aligned but not
/// token-aligned). A minimal cycle is a prefix P of >= 2 chars (by
/// Unicode scalar) repeated at least twice covering the whole string,
/// optionally ending with a partial copy of P; both shapes fold to a
/// single P. Normal prose never has this shape (the P7B corpus
/// regression guards the tradeoff).
pub fn fold_repetition(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    if n < 3 {
        return text.to_string();
    }
    for len in 2..n {
        let cycle = &chars[..len];
        if chars[len..].iter().enumerate().all(|(i, c)| *c == cycle[i % len]) {
            let folded: String = cycle.iter().collect();
            return folded.trim_end().to_string();
        }
    }
    text.to_string()
}

/// Restore a provider answer using the codec recorded on the prepared
/// run. Verification ladder (codec-independent):
///
/// * nonce must be this request's           -> FOREIGN_NONCE
/// * token id must be known                 -> UNKNOWN_TOKEN
/// * each token exactly once                -> DUPLICATED_TOKEN
/// * tokens must appear in ascending order  -> REORDERED_TOKEN
/// * every prepared token consumed          -> MISSING_TOKEN
/// * rawText slice still matches            -> ORIGINAL_DRIFT
///
/// Reordering is rejected even though a swapped display might
/// occasionally read fine: protected runs (commands, URLs, versions)
/// sit at grammar positions the surrounding translation refers to, so
/// a swap is silent content corruption (A7 quality-guard closure).
pub fn restore(
    provider_text: &str,
    run: &PreparedRun,
    seg: &TranslationSegment,
) -> Result<Restored, SegmentError> {
    let codec = codec_by_name(&run.codec).ok_or_else(|| SegmentError::QualityRejected {
        code: "UNKNOWN_CODEC".into(),
        detail: format!("prepared run carries codec {:?}", run.codec),
    })?;
    if !is_nonce_hex(&run.nonce) {
        return Err(SegmentError::QualityRejected {
            code: "MALFORMED_NONCE".into(),
            detail: format!("nonce {:?} fails hex format", run.nonce),
        });
    }

    let items = codec.scan(provider_text, &run.nonce)?;

    let by_span_id: BTreeMap<&str, &ProtectedSpan> = seg
        .protected_spans
        .iter()
        .map(|p| (p.id.as_str(), p))
        .collect();

    let mut rendered = String::with_capacity(provider_text.len());
    let mut runs: Vec<RenderRun> = Vec::new();
    let mut seen_tokens: BTreeMap<u32, usize> = BTreeMap::new();
    let mut last_seq: Option<u32> = None;
    let mut literal_buf = String::new();

    fn flush_literal(buf: &mut String, runs: &mut Vec<RenderRun>) {
        if !buf.is_empty() {
            runs.push(RenderRun {
                text: std::mem::take(buf),
                is_protected: false,
            });
        }
    }

    for item in items {
        match item {
            ScanItem::Literal(lit) => {
                rendered.push_str(&lit);
                literal_buf.push_str(&lit);
            }
            ScanItem::Placeholder { nonce, seq } => {
                flush_literal(&mut literal_buf, &mut runs);
                if nonce != run.nonce {
                    return Err(SegmentError::QualityRejected {
                        code: "FOREIGN_NONCE".into(),
                        detail: format!("nonce {nonce} is not this request's nonce"),
                    });
                }
                let count = seen_tokens.entry(seq).or_insert(0);
                *count += 1;
                if *count > 1 {
                    return Err(SegmentError::QualityRejected {
                        code: "DUPLICATED_TOKEN".into(),
                        detail: format!("token {seq} appears more than once"),
                    });
                }
                if let Some(prev) = last_seq {
                    if seq < prev {
                        return Err(SegmentError::QualityRejected {
                            code: "REORDERED_TOKEN".into(),
                            detail: format!("token {seq} appears after {prev}"),
                        });
                    }
                }
                last_seq = Some(seq);
                let token_id = format!("{seq}");
                let span_id = run
                    .token_map
                    .get(&token_id)
                    .ok_or_else(|| SegmentError::QualityRejected {
                        code: "UNKNOWN_TOKEN".into(),
                        detail: format!("token {seq} not in prepared run"),
                    })?;
                let span = by_span_id.get(span_id.as_str()).ok_or_else(|| {
                    SegmentError::QualityRejected {
                        code: "UNKNOWN_SPAN".into(),
                        detail: format!("span {span_id} vanished from segment"),
                    }
                })?;
                // Re-check: rawText slice must still equal the recorded original.
                let (s, e) = (span.start_byte as usize, span.end_byte as usize);
                if seg.raw_text[s..e] != span.original {
                    return Err(SegmentError::QualityRejected {
                        code: "ORIGINAL_DRIFT".into(),
                        detail: format!("span {span_id} no longer matches rawText"),
                    });
                }
                rendered.push_str(&span.original);
                runs.push(RenderRun {
                    text: span.original.clone(),
                    is_protected: true,
                });
            }
        }
    }
    flush_literal(&mut literal_buf, &mut runs);

    // Every prepared token must have been consumed exactly once.
    for token_id in run.token_map.keys() {
        let seq: u32 = token_id
            .parse()
            .map_err(|_| SegmentError::QualityRejected {
                code: "MALFORMED_TOKEN".into(),
                detail: format!("prepared token id {token_id:?} is not numeric"),
            })?;
        match seen_tokens.get(&seq) {
            Some(1) => {}
            Some(n) => {
                return Err(SegmentError::QualityRejected {
                    code: "DUPLICATED_TOKEN".into(),
                    detail: format!("token {token_id} appeared {n} times"),
                })
            }
            None => {
                return Err(SegmentError::QualityRejected {
                    code: "MISSING_TOKEN".into(),
                    detail: format!("token {token_id} missing from provider output"),
                })
            }
        }
    }

    Ok(Restored { rendered, runs })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_repetition_collapses_whole_cycles() {
        assert_eq!(fold_repetition("构成部分构成部分构成部分构成部分"), "构成部分");
        assert_eq!(fold_repetition("内存内存"), "内存");
        assert_eq!(fold_repetition("宽带宽带"), "宽带");
    }

    #[test]
    fn fold_repetition_collapses_partial_tail() {
        assert_eq!(fold_repetition("网络网"), "网络");
        assert_eq!(fold_repetition("构成部分构成"), "构成部分");
    }

    #[test]
    fn fold_repetition_keeps_normal_text() {
        assert_eq!(fold_repetition("系统要求"), "系统要求");
        assert_eq!(fold_repetition("双核心2.0千赫"), "双核心2.0千赫");
        assert_eq!(fold_repetition("博物馆在日出后开放。"), "博物馆在日出后开放。");
        assert_eq!(fold_repetition("最低建议"), "最低建议");
        assert_eq!(fold_repetition("网络"), "网络");
        assert_eq!(fold_repetition("ab"), "ab");
    }

    #[test]
    fn fold_repetition_spaced_cycles() {
        assert_eq!(fold_repetition("谢谢 谢谢 谢谢"), "谢谢");
    }

    fn span(id: &str, s: u32, e: u32, original: &str) -> ProtectedSpan {
        ProtectedSpan {
            id: id.into(),
            start_byte: s,
            end_byte: e,
            span_type: ProtectedSpanType::Url,
            original: original.into(),
            strategy: ProtectedSpanStrategy::Exact,
            evidence: vec![],
            confidence: 0.99,
        }
    }

    fn seg_with(raw: &str, spans: Vec<ProtectedSpan>) -> TranslationSegment {
        crate::pipeline::tests_segment_fixture(raw, spans)
    }

    fn run_for(seg: &TranslationSegment, nonce: &str, codec_name: &str) -> (PreparedRun, String) {
        let codec = codec_by_name(codec_name).unwrap();
        let (prepared, map) = tokenize(seg, nonce, codec).unwrap();
        (
            PreparedRun {
                segment_id: seg.id.clone(),
                run_index: 0,
                text: prepared.clone(),
                token_map: map,
                nonce: nonce.into(),
                codec: codec_name.into(),
            },
            prepared,
        )
    }

    // ---- PUA (legacy OPUS path) ------------------------------------

    #[test]
    fn escape_roundtrip_literal_specials() {
        let raw = "weird \u{E000}\u{E001}\u{E002} text";
        let seg = seg_with(raw, vec![]);
        let (run, prepared) = run_for(&seg, "deadbeef", "pua");
        assert!(run.token_map.is_empty());
        let restored = restore(&prepared, &run, &seg).unwrap();
        assert_eq!(restored.rendered, raw);
    }

    #[test]
    fn forged_token_rejected() {
        let seg = seg_with("plain text", vec![]);
        let (run, _) = run_for(&seg, "deadbeef", "pua");
        let forged = format!("plain {TOKEN_START}deadbeef-0{TOKEN_END}");
        let err = restore(&forged, &run, &seg).unwrap_err();
        assert!(
            matches!(err, SegmentError::QualityRejected { ref code, .. } if code == "UNKNOWN_TOKEN")
        );
    }

    #[test]
    fn nonce_mismatch_rejected() {
        let seg = seg_with(
            "see https://example.com now",
            vec![span("p1", 4, 23, "https://example.com")],
        );
        let (run, prepared) = run_for(&seg, "deadbeef", "pua");
        let tampered = prepared.replace("deadbeef", "badbadba");
        let err = restore(&tampered, &run, &seg).unwrap_err();
        assert!(
            matches!(err, SegmentError::QualityRejected { ref code, .. } if code == "FOREIGN_NONCE")
        );
    }

    #[test]
    fn missing_token_rejected() {
        let seg = seg_with(
            "see https://example.com now",
            vec![span("p1", 4, 23, "https://example.com")],
        );
        let (run, prepared) = run_for(&seg, "deadbeef", "pua");
        let dropped = prepared.replace(&format!("{TOKEN_START}deadbeef-0{TOKEN_END}"), "");
        let err = restore(&dropped, &run, &seg).unwrap_err();
        assert!(
            matches!(err, SegmentError::QualityRejected { ref code, .. } if code == "MISSING_TOKEN")
        );
    }

    #[test]
    fn adjacent_spans_both_restored() {
        let raw = "git push --force origin main";
        let seg = seg_with(
            raw,
            vec![
                span("p1", 17, 23, "origin"),
                span("p2", 4, 16, "push --force"),
            ],
        );
        let (run, prepared) = run_for(&seg, "deadbeef", "pua");
        assert_eq!(run.token_map.len(), 2);
        let restored = restore(&prepared, &run, &seg).unwrap();
        assert_eq!(restored.rendered, raw);
        let protected: Vec<&RenderRun> = restored.runs.iter().filter(|r| r.is_protected).collect();
        assert_eq!(protected.len(), 2);
    }

    #[test]
    fn reordered_token_rejected() {
        // Two spans; provider echoes them swapped.
        let raw = "run npm install then docker compose up";
        let a = raw.find("npm install").unwrap() as u32;
        let b = raw.find("docker compose up").unwrap() as u32;
        let seg = seg_with(
            raw,
            vec![
                span("p1", a, a + "npm install".len() as u32, "npm install"),
                span("p2", b, b + "docker compose up".len() as u32, "docker compose up"),
            ],
        );
        let codec = &PuaCodec;
        let (prepared, map) = tokenize(&seg, "deadbeef", codec).unwrap();
        let t0 = format!("{TOKEN_START}deadbeef-0{TOKEN_END}");
        let t1 = format!("{TOKEN_START}deadbeef-1{TOKEN_END}");
        let swapped = prepared.replace(&t0, "\u{E003}").replace(&t1, &t0).replace('\u{E003}', &t1);
        let run = PreparedRun {
            segment_id: seg.id.clone(),
            run_index: 0,
            text: prepared,
            token_map: map,
            nonce: "deadbeef".into(),
            codec: "pua".into(),
        };
        let err = restore(&swapped, &run, &seg).unwrap_err();
        assert!(
            matches!(err, SegmentError::QualityRejected { ref code, .. } if code == "REORDERED_TOKEN"),
            "got {err:?}"
        );
    }

    // ---- MADLAD codec ----------------------------------------------

    #[test]
    fn madlad_roundtrip_restores_bytes() {
        let raw = "Run npm install to add the dependencies.";
        let seg = seg_with(raw, vec![span("p1", 4, 15, "npm install")]);
        let (run, prepared) = run_for(&seg, "1a2b3c4d", "madlad");
        assert_eq!(prepared, "Run ATX1a2b3c4dX0000XTA to add the dependencies.");
        // Model echoes the placeholder inside Chinese output.
        let provider_out = format!("运行 ATX1a2b3c4dX0000XTA 以添加依赖。");
        let restored = restore(&provider_out, &run, &seg).unwrap();
        assert_eq!(restored.rendered, "运行 npm install 以添加依赖。");
        assert_eq!(restored.runs.len(), 3);
        assert!(restored.runs[1].is_protected);
        assert_eq!(restored.runs[1].text, "npm install");
    }

    #[test]
    fn madlad_deleted_placeholder_rejected() {
        // Probe round-2 shape: model drops a trailing UI placeholder.
        let raw = "Copy config.yaml";
        let seg = seg_with(raw, vec![span("p1", 5, 16, "config.yaml")]);
        let (run, _prepared) = run_for(&seg, "1a2b3c4d", "madlad");
        let provider_out = "复制"; // placeholder deleted
        let err = restore(provider_out, &run, &seg).unwrap_err();
        assert!(
            matches!(err, SegmentError::QualityRejected { ref code, .. } if code == "MISSING_TOKEN"),
            "got {err:?}"
        );
    }

    #[test]
    fn madlad_duplicated_placeholder_rejected() {
        // Probe round-2 shape: model writes seq-1 twice, drops seq-0.
        let raw = "Cache responses from a.json under b.json.";
        let a = raw.find("a.json").unwrap() as u32;
        let b = raw.find("b.json").unwrap() as u32;
        let seg = seg_with(
            raw,
            vec![
                span("p1", a, a + 6, "a.json"),
                span("p2", b, b + 6, "b.json"),
            ],
        );
        let codec = &MadladCodec;
        let (prepared, map) = tokenize(&seg, "1a2b3c4d", codec).unwrap();
        let duplicated = prepared.replace("ATX1a2b3c4dX0000XTA", "ATX1a2b3c4dX0001XTA");
        let run = PreparedRun {
            segment_id: seg.id.clone(),
            run_index: 0,
            text: prepared,
            token_map: map,
            nonce: "1a2b3c4d".into(),
            codec: "madlad".into(),
        };
        let err = restore(&duplicated, &run, &seg).unwrap_err();
        assert!(
            matches!(err, SegmentError::QualityRejected { ref code, .. } if code == "DUPLICATED_TOKEN"),
            "got {err:?}"
        );
    }

    #[test]
    fn madlad_padding_mutation_rejected() {
        let raw = "Run npm install now.";
        let seg = seg_with(raw, vec![span("p1", 4, 15, "npm install")]);
        let (run, _prepared) = run_for(&seg, "1a2b3c4d", "madlad");
        let mutated = "运行 ATX1a2b3c4dX0XTA 现在。"; // padding dropped
        let err = restore(mutated, &run, &seg).unwrap_err();
        assert!(
            matches!(err, SegmentError::QualityRejected { ref code, .. } if code == "MALFORMED_TOKEN"),
            "got {err:?}"
        );
    }

    #[test]
    fn madlad_nonce_collision_regenerates_not_forges() {
        // A page whose literal (unprotected) text contains this
        // request's sentinel prefix must refuse to prepare (caller
        // redraws the nonce); the span itself is fine to protect.
        let raw = "see ATX1a2b3c4d and config.json";
        let c = raw.find("config.json").unwrap() as u32;
        let seg = seg_with(raw, vec![span("p1", c, c + 11, "config.json")]);
        let err = tokenize(&seg, "1a2b3c4d", &MadladCodec).unwrap_err();
        assert!(
            matches!(err, SegmentError::QualityRejected { ref code, .. } if code == "NONCE_COLLISION"),
            "got {err:?}"
        );
        // A different nonce has no collision.
        assert!(tokenize(&seg, "9f3e77a1", &MadladCodec).is_ok());
    }

    #[test]
    fn madlad_foreign_sentinel_is_literal() {
        // Different nonce -> plain literal text, never a forged span.
        let seg = seg_with("see https://example.com now", vec![span("p1", 4, 23, "https://example.com")]);
        let (run, prepared) = run_for(&seg, "1a2b3c4d", "madlad");
        let provider_out = format!("访问 ATXdeadffffX0000XTA 和 {prepared}");
        let restored = restore(&provider_out, &run, &seg).unwrap();
        assert!(restored.rendered.contains("npm install") || restored.rendered.contains("https://example.com"));
        // Foreign sentinel passed through as literal.
        assert!(restored.rendered.contains("ATXdeadffffX0000XTA"));
    }

    #[test]
    fn unknown_codec_rejected() {
        let seg = seg_with("hello", vec![]);
        let run = PreparedRun {
            segment_id: "s1".into(),
            run_index: 0,
            text: "hello".into(),
            token_map: BTreeMap::new(),
            nonce: "deadbeef".into(),
            codec: "nope".into(),
        };
        let err = restore("hello", &run, &seg).unwrap_err();
        assert!(
            matches!(err, SegmentError::QualityRejected { ref code, .. } if code == "UNKNOWN_CODEC")
        );
    }
}
