//! Normalization view (docs/05: rawText immutable; normalization is an
//! analysis view with an explicit range map, never a rewrite).

use crate::contract::segment::NormalizationRange;

/// Build a normalization map for whitespace collapse: runs of spaces /
/// tabs become a single space; line breaks are preserved. Returns the
/// normalized text plus byte-range mappings raw -> normalized.
///
/// The map direction follows the contract field order:
/// `[normalizedStart, normalizedEnd)` -> `[rawStart, rawEnd)`.
pub fn collapse_whitespace(raw: &str) -> (String, Vec<NormalizationRange>) {
    let mut out = String::with_capacity(raw.len());
    let mut ranges = Vec::new();
    let raw_bytes = raw.as_bytes();
    let mut i = 0usize; // raw byte cursor

    let mut push_map = |out_start: usize, out_end: usize, raw_start: usize, raw_end: usize| {
        if out_end > out_start && raw_end > raw_start {
            ranges.push(NormalizationRange {
                normalized_start: out_start as u32,
                normalized_end: out_end as u32,
                raw_start: raw_start as u32,
                raw_end: raw_end as u32,
                kind: crate::contract::segment::NormalizationRangeKind::Folded,
            });
        }
    };

    let mut run_start: Option<usize> = None; // normalized-space run start
    let mut raw_run_start = 0usize;
    while i < raw_bytes.len() {
        let b = raw_bytes[i];
        if b == b' ' || b == b'\t' {
            if run_start.is_none() {
                run_start = Some(out.len());
                raw_run_start = i;
            }
            i += 1;
            continue;
        }
        if run_start.take().is_some() {
            let out_end = out.len();
            // The collapsed space is emitted once when the run closes.
            // Map: normalized [start, start+1) covers raw [raw_run_start, i).
            push_map(out_end, out_end + 1, raw_run_start, i);
            out.push(' ');
        }
        // Copy this non-space char (multi-byte safe: copy byte, mapping
        // per byte-run chunk).
        let ch_len = utf8_len(b);
        let out_start = out.len();
        for k in 0..ch_len {
            out.push(raw_bytes[i + k] as char);
        }
        // Rebuild from str slice to avoid char-by-byte corruption.
        out.truncate(out_start);
        let chunk = &raw[i..i + ch_len];
        out.push_str(chunk);
        push_map(out_start, out.len(), i, i + ch_len);
        i += ch_len;
    }
    if let Some(_start) = run_start.take() {
        let out_end = out.len();
        push_map(out_end, out_end + 1, raw_run_start, raw.len());
        out.push(' ');
    }
    (out, ranges)
}

fn utf8_len(b: u8) -> usize {
    if b < 0x80 {
        1
    } else if b >> 5 == 0b110 {
        2
    } else if b >> 4 == 0b1110 {
        3
    } else {
        4
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collapses_runs_and_maps_ranges() {
        let raw = "a  b\t\tc";
        let (norm, ranges) = collapse_whitespace(raw);
        assert_eq!(norm, "a b c");
        // Every normalized byte maps back into raw.
        for r in &ranges {
            let n = &norm[r.normalized_start as usize..r.normalized_end as usize];
            assert!(!n.is_empty());
            assert!(r.raw_end > r.raw_start);
        }
    }

    #[test]
    fn preserves_multibyte() {
        let raw = "中文  test 🎉 value";
        let (norm, ranges) = collapse_whitespace(raw);
        assert_eq!(norm, "中文 test 🎉 value");
        assert!(ranges.len() >= 5);
    }

    #[test]
    fn single_spaces_stay_identity() {
        let raw = "one two three";
        let (norm, ranges) = collapse_whitespace(raw);
        assert_eq!(norm, raw);
        // Reconstructing raw from mappings must cover the whole string.
        let covered: usize = ranges
            .iter()
            .map(|r| (r.raw_end - r.raw_start) as usize)
            .sum();
        assert_eq!(covered, raw.len());
    }
}
