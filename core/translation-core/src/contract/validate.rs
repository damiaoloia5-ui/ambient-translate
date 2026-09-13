//! Strict validation of a [`TranslationSegment`] against contract v1.
//!
//! JSON Schema covers structure; these checks cover everything a schema
//! cannot: UTF-8 byte boundaries, `slice == original`, span overlap,
//! size caps, metadata caps and BCP-47 tag syntax.

use super::errors::SegmentError;
use super::segment::*;

fn invalid(field: &str, detail: impl Into<String>) -> SegmentError {
    SegmentError::InvalidSegment {
        field: field.to_string(),
        detail: detail.into(),
    }
}

/// Minimal BCP-47 syntax check: 2-8 alpha language subtag, then
/// `-`-separated alphanum subtags of 2-8 chars (2-char must be alpha),
/// or the special `und`. Not a registry lookup.
pub fn is_valid_bcp47(tag: &str) -> bool {
    if tag == "und" {
        return true;
    }
    if tag.is_empty() || tag.len() > 35 {
        return false;
    }
    let mut parts = tag.split('-');
    let lang = match parts.next() {
        Some(l) => l,
        None => return false,
    };
    let lang_ok = (2..=8).contains(&lang.len()) && lang.chars().all(|c| c.is_ascii_alphabetic());
    if !lang_ok {
        return false;
    }
    for part in parts {
        let ok = (2..=8).contains(&part.len())
            && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !ok {
            return false;
        }
    }
    true
}

pub fn validate_segment(seg: &TranslationSegment) -> Result<(), SegmentError> {
    // schemaVersion major must match.
    let major = seg
        .schema_version
        .split('.')
        .next()
        .and_then(|m| m.parse::<u64>().ok())
        .ok_or_else(|| {
            invalid(
                "schemaVersion",
                format!("unparseable: {}", seg.schema_version),
            )
        })?;
    if major != CONTRACT_SCHEMA_MAJOR {
        return Err(SegmentError::UnsupportedSchemaVersion { major });
    }

    if seg.id.is_empty() || seg.stable_key.is_empty() || seg.session_id.is_empty() {
        return Err(invalid("ids", "id/stableKey/sessionId must be non-empty"));
    }

    let raw = seg.raw_text.as_bytes();
    if raw.is_empty() {
        return Err(invalid("rawText", "empty"));
    }
    if raw.len() > RAW_TEXT_MAX_BYTES {
        return Err(invalid(
            "rawText",
            format!("{} bytes exceeds {}", raw.len(), RAW_TEXT_MAX_BYTES),
        ));
    }

    if !is_valid_bcp47(&seg.source_language.tag) {
        return Err(invalid(
            "sourceLanguage.tag",
            format!("not BCP-47: {}", seg.source_language.tag),
        ));
    }
    if !is_valid_bcp47(&seg.target_language) {
        return Err(invalid(
            "targetLanguage",
            format!("not BCP-47: {}", seg.target_language),
        ));
    }
    if let Some(c) = seg.source_language.confidence {
        if !(0.0..=1.0).contains(&c) {
            return Err(invalid("sourceLanguage.confidence", "outside 0..=1"));
        }
    }
    if let Some(c) = seg.extraction_confidence {
        if !(0.0..=1.0).contains(&c) {
            return Err(invalid("extractionConfidence", "outside 0..=1"));
        }
    }
    if !(0.0..=1.0).contains(&seg.semantic.confidence) {
        return Err(invalid("semantic.confidence", "outside 0..=1"));
    }

    // Normalization map ranges must be in-bounds for both views.
    let norm = seg.normalized_text.as_bytes();
    for r in &seg.normalization_map {
        if r.normalized_end <= r.normalized_start
            || r.raw_end <= r.raw_start
            || r.normalized_end as usize > norm.len()
            || r.raw_end as usize > raw.len()
        {
            return Err(invalid(
                "normalizationMap",
                format!(
                    "invalid range norm[{}..{}) raw[{}..{})",
                    r.normalized_start, r.normalized_end, r.raw_start, r.raw_end
                ),
            ));
        }
    }

    // Protected spans: bounds, char boundary, slice equality, no overlap.
    let mut spans: Vec<&ProtectedSpan> = seg.protected_spans.iter().collect();
    spans.sort_by_key(|s| (s.start_byte, s.end_byte));
    let mut prev_end: i64 = -1;
    for span in &spans {
        let (s, e) = (span.start_byte as usize, span.end_byte as usize);
        if s >= e || e > raw.len() {
            return Err(invalid(
                "protectedSpans",
                format!("span {} range [{}, {}) out of bounds", span.id, s, e),
            ));
        }
        if !seg.raw_text.is_char_boundary(s) || !seg.raw_text.is_char_boundary(e) {
            return Err(invalid(
                "protectedSpans",
                format!("span {} not on char boundary", span.id),
            ));
        }
        let slice = &seg.raw_text[s..e];
        if slice != span.original {
            return Err(invalid(
                "protectedSpans",
                format!(
                    "span {} original mismatch: raw slice {:?} != original {:?}",
                    span.id, slice, span.original
                ),
            ));
        }
        if (s as i64) < prev_end {
            return Err(invalid(
                "protectedSpans",
                format!(
                    "span {} overlaps previous span ending at {}",
                    span.id, prev_end
                ),
            ));
        }
        prev_end = e as i64;
        if span.id.is_empty() {
            return Err(invalid("protectedSpans", "empty span id"));
        }
    }
    // Span ids unique.
    let mut seen: Vec<&str> = spans.iter().map(|s| s.id.as_str()).collect();
    seen.sort_unstable();
    for w in seen.windows(2) {
        if w[0] == w[1] {
            return Err(invalid(
                "protectedSpans",
                format!("duplicate span id {}", w[0]),
            ));
        }
    }

    // Metadata caps.
    if seg.metadata.len() > METADATA_MAX_KEYS {
        return Err(invalid(
            "metadata",
            format!("{} keys exceeds {}", seg.metadata.len(), METADATA_MAX_KEYS),
        ));
    }
    let total: usize = seg.metadata.iter().map(|(k, v)| k.len() + v.len()).sum();
    if total > METADATA_MAX_TOTAL_BYTES {
        return Err(invalid(
            "metadata",
            format!("{} bytes exceeds {}", total, METADATA_MAX_TOTAL_BYTES),
        ));
    }

    // Transcript timing sanity when present.
    if let Some(t) = &seg.transcript {
        if t.audio_end_ms < t.audio_start_ms {
            return Err(invalid("transcript", "audioEndMs before audioStartMs"));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bcp47_accepts_known_forms() {
        for ok in ["en", "zh-Hans", "zh-Hans-CN", "und", "yue-Hant-HK", "en-US"] {
            assert!(is_valid_bcp47(ok), "{ok} should be valid");
        }
        for bad in ["", "e", "toolonglanguagetag1234", "en-", "1n", "en--US"] {
            assert!(!is_valid_bcp47(bad), "{bad} should be invalid");
        }
    }
}
