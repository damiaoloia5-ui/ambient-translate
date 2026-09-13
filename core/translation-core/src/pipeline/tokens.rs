//! Protected-span tokenization and exact restore.
//!
//! Token format (private-use delimiters, attacker cannot forge because
//! the nonce is generated per request after the page text exists):
//!
//! ```text
//!   token      := TOKEN_START nonce-hex "-" seq TOKEN_END
//!   escape     := ESCAPE (TOKEN_START | TOKEN_END | ESCAPE)
//! ```
//!
//! Any literal occurrence of the three special chars in the
//! translatable remainder is escaped, so a page containing crafted
//! look-alike text can never collide with a real token. Restore
//! verifies: every token present exactly once, no unknown tokens, no
//! leftover escapes, and restored bytes equal the recorded originals.

use std::collections::BTreeMap;

use crate::contract::errors::SegmentError;
use crate::contract::segment::*;

/// U+E000 wraps tokens, U+E001 closes them, U+E002 escapes literals.
pub const TOKEN_START: char = '\u{E000}';
pub const TOKEN_END: char = '\u{E001}';
pub const ESCAPE: char = '\u{E002}';

const NONCE_HEX_LEN: usize = 8;

/// Random-ish nonce. std hasher seeds differ per process; combined with
/// a counter this is unpredictable enough for anti-forgery within a
/// request lifetime. P2 swaps in a real RNG when the worker exists.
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

fn is_nonce_hex(s: &str) -> bool {
    s.len() == NONCE_HEX_LEN && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Escape special chars in translatable text.
fn escape_remainder(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c == TOKEN_START || c == TOKEN_END || c == ESCAPE {
            out.push(ESCAPE);
        }
        out.push(c);
    }
    out
}

/// Tokenize a segment: replace protected spans with tokens, escape the
/// rest. Returns the prepared text and token id -> span id map.
pub fn tokenize(
    seg: &TranslationSegment,
    nonce: &str,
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
        out.push_str(&escape_remainder(before));
        let token_id = format!("{seq}");
        out.push_str(&format!("{TOKEN_START}{nonce}-{seq}{TOKEN_END}"));
        map.insert(token_id, span.id.clone());
        cursor = e;
    }
    out.push_str(&escape_remainder(&seg.raw_text[cursor..]));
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
/// length. P2 upgrades to SHA-256 when the crypto dependency is locked;
/// the field is a CAS guard, not a security primitive.
pub fn source_digest(seg: &TranslationSegment) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in seg.raw_text.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("fnv1a64:{:016x}:{}", h, seg.raw_text.len())
}

/// Restore a provider answer: decode escapes and tokens, verify each
/// token appears exactly once, unknown tokens / leftover escapes /
/// mutated originals are hard rejections.
pub fn restore(
    provider_text: &str,
    run: &PreparedRun,
    seg: &TranslationSegment,
) -> Result<Restored, SegmentError> {
    let by_span_id: BTreeMap<&str, &ProtectedSpan> = seg
        .protected_spans
        .iter()
        .map(|p| (p.id.as_str(), p))
        .collect();

    let mut rendered = String::with_capacity(provider_text.len());
    let mut runs: Vec<RenderRun> = Vec::new();
    let mut seen_tokens: BTreeMap<String, usize> = BTreeMap::new();
    let mut literal_buf = String::new();
    let mut chars = provider_text.chars().enumerate().peekable();

    fn flush_literal(buf: &mut String, runs: &mut Vec<RenderRun>) {
        if !buf.is_empty() {
            runs.push(RenderRun {
                text: std::mem::take(buf),
                is_protected: false,
            });
        }
    }

    while let Some((idx, c)) = chars.next() {
        match c {
            ESCAPE => {
                // Next char must be a literal special char.
                match chars.next() {
                    Some((_, n)) if n == TOKEN_START || n == TOKEN_END || n == ESCAPE => {
                        rendered.push(n);
                        literal_buf.push(n);
                    }
                    _ => {
                        return Err(SegmentError::QualityRejected {
                            code: "DANGLING_ESCAPE".into(),
                            detail: format!("dangling escape at char {idx}"),
                        })
                    }
                }
            }
            TOKEN_START => {
                flush_literal(&mut literal_buf, &mut runs);
                // Collect payload until TOKEN_END.
                let mut payload = String::new();
                let mut closed = false;
                for (_, pc) in chars.by_ref() {
                    if pc == TOKEN_END {
                        closed = true;
                        break;
                    }
                    payload.push(pc);
                }
                if !closed {
                    return Err(SegmentError::QualityRejected {
                        code: "UNTERMINATED_TOKEN".into(),
                        detail: format!("token starting at char {idx} never closed"),
                    });
                }
                let (nonce_part, seq_part) =
                    payload
                        .split_once('-')
                        .ok_or_else(|| SegmentError::QualityRejected {
                            code: "MALFORMED_TOKEN".into(),
                            detail: format!("payload {payload:?} lacks separator"),
                        })?;
                if !is_nonce_hex(nonce_part)
                    || seq_part.is_empty()
                    || !seq_part.bytes().all(|b| b.is_ascii_digit())
                {
                    return Err(SegmentError::QualityRejected {
                        code: "MALFORMED_TOKEN".into(),
                        detail: format!("payload {payload:?} fails format"),
                    });
                }
                if nonce_part != run.nonce {
                    return Err(SegmentError::QualityRejected {
                        code: "FOREIGN_NONCE".into(),
                        detail: format!("nonce {nonce_part} is not this request's nonce"),
                    });
                }
                let count = seen_tokens.entry(seq_part.to_string()).or_insert(0);
                *count += 1;
                if *count > 1 {
                    return Err(SegmentError::QualityRejected {
                        code: "DUPLICATED_TOKEN".into(),
                        detail: format!("token {seq_part} appears more than once"),
                    });
                }
                let span_id =
                    run.token_map
                        .get(seq_part)
                        .ok_or_else(|| SegmentError::QualityRejected {
                            code: "UNKNOWN_TOKEN".into(),
                            detail: format!("token {seq_part} not in prepared run"),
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
            TOKEN_END => {
                return Err(SegmentError::QualityRejected {
                    code: "STRAY_TOKEN_END".into(),
                    detail: format!("stray {TOKEN_END:?} at char {idx}"),
                });
            }
            _ => {
                rendered.push(c);
                literal_buf.push(c);
            }
        }
    }
    flush_literal(&mut literal_buf, &mut runs);

    // Every prepared token must have been consumed exactly once.
    for token_id in run.token_map.keys() {
        match seen_tokens.get(token_id) {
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

    #[test]
    fn escape_roundtrip_literal_specials() {
        let raw = "weird \u{E000}\u{E001}\u{E002} text";
        let seg = seg_with(raw, vec![]);
        let (prepared, map) = tokenize(&seg, "deadbeef").unwrap();
        assert!(map.is_empty());
        let run = PreparedRun {
            segment_id: seg.id.clone(),
            run_index: 0,
            text: prepared.clone(),
            token_map: map,
            nonce: "deadbeef".into(),
        };
        let restored = restore(&prepared, &run, &seg).unwrap();
        assert_eq!(restored.rendered, raw);
    }

    #[test]
    fn forged_token_rejected() {
        let seg = seg_with("plain text", vec![]);
        let run = PreparedRun {
            segment_id: "s1".into(),
            run_index: 0,
            text: "plain text".into(),
            token_map: BTreeMap::new(),
            nonce: "deadbeef".into(),
        };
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
        let (prepared, map) = tokenize(&seg, "deadbeef").unwrap();
        // Provider returns token with different nonce.
        let tampered = prepared.replace("deadbeef", "badbadba");
        let run = PreparedRun {
            segment_id: "s1".into(),
            run_index: 0,
            text: prepared,
            token_map: map,
            nonce: "deadbeef".into(),
        };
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
        let (prepared, map) = tokenize(&seg, "deadbeef").unwrap();
        let dropped = prepared.replace(&format!("{TOKEN_START}deadbeef-0{TOKEN_END}"), "");
        let run = PreparedRun {
            segment_id: "s1".into(),
            run_index: 0,
            text: prepared,
            token_map: map,
            nonce: "deadbeef".into(),
        };
        let err = restore(&dropped, &run, &seg).unwrap_err();
        assert!(
            matches!(err, SegmentError::QualityRejected { ref code, .. } if code == "MISSING_TOKEN")
        );
    }

    #[test]
    fn adjacent_spans_both_restored() {
        let raw = "git push --force origin main";
        // spans: "push --force" [4,16) and "origin" [17,23]
        let seg = seg_with(
            raw,
            vec![
                span("p1", 17, 23, "origin"),
                span("p2", 4, 16, "push --force"),
            ],
        );
        let (prepared, map) = tokenize(&seg, "deadbeef").unwrap();
        assert_eq!(map.len(), 2);
        let run = PreparedRun {
            segment_id: "s1".into(),
            run_index: 0,
            text: prepared.clone(),
            token_map: map,
            nonce: "deadbeef".into(),
        };
        let restored = restore(&prepared, &run, &seg).unwrap();
        assert_eq!(restored.rendered, raw);
        let protected: Vec<&RenderRun> = restored.runs.iter().filter(|r| r.is_protected).collect();
        assert_eq!(protected.len(), 2);
    }
}
