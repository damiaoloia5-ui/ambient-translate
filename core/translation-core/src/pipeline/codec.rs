//! ProtectedSpanCodec: provider-compatible placeholder encoding.
//!
//! Translation Core owns WHAT is protected (span boundaries, restore
//! rules, QualityGuard verification); a codec owns HOW a protected
//! span becomes a placeholder the provider's tokenizer can carry
//! without mutation.
//!
//! Two codecs ship:
//!
//! * `PuaCodec` ("pua") — the original private-use-area scheme for
//!   the OPUS-MT (Marian) provider. Byte-stable since P2; unchanged.
//! * `MadladCodec` ("madlad") — ASCII no-punctuation sentinels
//!   `ATX{nonce}X{seq:04d}XTA` for the MADLAD-400 quality profile.
//!   Probe evidence (tools/e2e/madlad_placeholder_probe2.py,
//!   2026-09-26): 0 mutations / 0 duplications across 100+ instances;
//!   short-context sentences occasionally DROP the placeholder
//!   (format-independent, also true of underscore sentinels), which
//!   restore() rejects (MISSING_TOKEN) and the broker's
//!   split/reassemble fallback covers.
//!
//! Placeholder encoding is per-request and anti-forged: the nonce is
//! generated after the source text exists; both codecs refuse to
//! prepare when the translatable remainder could collide with this
//! request's placeholders (NONCE_COLLISION), so a crafted page can
//! never inject a valid placeholder.

use crate::contract::errors::SegmentError;

const NONCE_HEX_LEN: usize = 8;

/// Nonces are 8 ascii hex chars (see tokens::generate_nonce).
pub fn is_nonce_hex(s: &str) -> bool {
    s.len() == NONCE_HEX_LEN && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// One scanned element of provider output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanItem {
    /// Unescaped literal (translated) text.
    Literal(String),
    /// A placeholder found in the output, parsed to (nonce, seq).
    Placeholder { nonce: String, seq: u32 },
}

pub trait ProtectedSpanCodec: Send + Sync {
    /// Stable id recorded in PreparedRun so accept() rescans with the
    /// same codec that encoded the run.
    fn name(&self) -> &'static str;
    /// Placeholder string for protected span `seq` under `nonce`.
    fn placeholder(&self, nonce: &str, seq: u32) -> String;
    /// Neutralize literal text that could collide with this request's
    /// placeholders. Err(NONCE_COLLISION) tells the caller to draw a
    /// fresh nonce and retry.
    fn escape_remainder(&self, text: &str, nonce: &str) -> Result<String, SegmentError>;
    /// Scan provider output. Malformed placeholder-shaped text is a
    /// hard error (mutation), never silently accepted.
    fn scan(&self, text: &str, nonce: &str) -> Result<Vec<ScanItem>, SegmentError>;
}

/// Registry lookup by the id recorded in PreparedRun.
pub fn codec_by_name(name: &str) -> Option<&'static dyn ProtectedSpanCodec> {
    match name {
        PuaCodec::NAME => Some(&PuaCodec),
        MadladCodec::NAME => Some(&MadladCodec),
        _ => None,
    }
}

/// Default codec id for PreparedRuns serialized before the codec
/// field existed (P2..P13 artifacts) and for the public prepare()
/// helper.
pub const DEFAULT_CODEC: &str = PuaCodec::NAME;

/// Serde default fn (see PreparedRun::codec).
pub fn default_codec_id() -> String {
    DEFAULT_CODEC.to_string()
}

// ---------------------------------------------------------------------------
// PUA codec (OPUS-MT / Marian) — exact legacy behavior
// ---------------------------------------------------------------------------

/// U+E000 wraps tokens, U+E001 closes them, U+E002 escapes literals.
pub const TOKEN_START: char = '\u{E000}';
pub const TOKEN_END: char = '\u{E001}';
pub const ESCAPE: char = '\u{E002}';

pub struct PuaCodec;

impl PuaCodec {
    pub const NAME: &'static str = "pua";
}

impl ProtectedSpanCodec for PuaCodec {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    fn placeholder(&self, nonce: &str, seq: u32) -> String {
        format!("{TOKEN_START}{nonce}-{seq}{TOKEN_END}")
    }

    fn escape_remainder(&self, text: &str, _nonce: &str) -> Result<String, SegmentError> {
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            if c == TOKEN_START || c == TOKEN_END || c == ESCAPE {
                out.push(ESCAPE);
            }
            out.push(c);
        }
        Ok(out)
    }

    fn scan(&self, text: &str, _nonce: &str) -> Result<Vec<ScanItem>, SegmentError> {
        let mut items = Vec::new();
        let mut literal = String::new();
        let mut chars = text.chars().enumerate().peekable();
        while let Some((idx, c)) = chars.next() {
            match c {
                ESCAPE => match chars.next() {
                    Some((_, n)) if n == TOKEN_START || n == TOKEN_END || n == ESCAPE => {
                        literal.push(n);
                    }
                    _ => {
                        return Err(SegmentError::QualityRejected {
                            code: "DANGLING_ESCAPE".into(),
                            detail: format!("dangling escape at char {idx}"),
                        })
                    }
                },
                TOKEN_START => {
                    if !literal.is_empty() {
                        items.push(ScanItem::Literal(std::mem::take(&mut literal)));
                    }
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
                    let nonce_hex_ok = nonce_part.len() == 8
                        && nonce_part.bytes().all(|b| b.is_ascii_hexdigit());
                    if !nonce_hex_ok || seq_part.is_empty() || !seq_part.bytes().all(|b| b.is_ascii_digit())
                    {
                        return Err(SegmentError::QualityRejected {
                            code: "MALFORMED_TOKEN".into(),
                            detail: format!("payload {payload:?} fails format"),
                        });
                    }
                    let seq: u32 = seq_part
                        .parse()
                        .map_err(|_| SegmentError::QualityRejected {
                            code: "MALFORMED_TOKEN".into(),
                            detail: format!("payload {payload:?} seq overflow"),
                        })?;
                    items.push(ScanItem::Placeholder {
                        nonce: nonce_part.to_string(),
                        seq,
                    });
                }
                TOKEN_END => {
                    return Err(SegmentError::QualityRejected {
                        code: "STRAY_TOKEN_END".into(),
                        detail: format!("stray {TOKEN_END:?} at char {idx}"),
                    })
                }
                _ => literal.push(c),
            }
        }
        if !literal.is_empty() {
            items.push(ScanItem::Literal(literal));
        }
        Ok(items)
    }
}

// ---------------------------------------------------------------------------
// MADLAD codec — ASCII no-punctuation sentinels
// ---------------------------------------------------------------------------

pub struct MadladCodec;

impl MadladCodec {
    pub const NAME: &'static str = "madlad";
    const PREFIX: &'static str = "ATX";
    const SUFFIX: &'static str = "XTA";
    /// Minimum digit width: placeholders are emitted %04d; a narrower
    /// digit run means the model mutated the padding.
    const MIN_SEQ_DIGITS: usize = 4;
}

impl ProtectedSpanCodec for MadladCodec {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    fn placeholder(&self, nonce: &str, seq: u32) -> String {
        format!("{}{}X{:04}{}", Self::PREFIX, nonce, seq, Self::SUFFIX)
    }

    fn escape_remainder(&self, text: &str, nonce: &str) -> Result<String, SegmentError> {
        // No character-level escaping: the alphabet is plain ASCII that
        // must reach the model untouched. Anti-forgery instead relies
        // on the nonce being unguessable and collision-checked: if the
        // page happens to contain our exact sentinel prefix, the
        // caller must draw a fresh nonce.
        if text.contains(&format!("{}{}", Self::PREFIX, nonce)) {
            return Err(SegmentError::QualityRejected {
                code: "NONCE_COLLISION".into(),
                detail: format!(
                    "remainder contains {}{nonce}; regenerate the request nonce",
                    Self::PREFIX
                ),
            });
        }
        Ok(text.to_string())
    }

    fn scan(&self, text: &str, nonce: &str) -> Result<Vec<ScanItem>, SegmentError> {
        if !is_nonce_hex(nonce) {
            return Err(SegmentError::QualityRejected {
                code: "MALFORMED_NONCE".into(),
                detail: format!("nonce {nonce:?} fails hex format"),
            });
        }
        let marker = format!("{}{}", Self::PREFIX, nonce);
        let mut items = Vec::new();
        let mut literal = String::new();
        let mut rest = text;
        while let Some(pos) = rest.find(&marker) {
            literal.push_str(&rest[..pos]);
            let after_marker = &rest[pos + marker.len()..];
            // marker must be immediately followed by X, >= 4 ascii
            // digits, then the suffix. Anything else is a mutation.
            let bad = || SegmentError::QualityRejected {
                code: "MALFORMED_TOKEN".into(),
                detail: format!(
                    "sentinel at byte {pos} of output is malformed (deleted/corrupted)"
                ),
            };
            let digits_part = after_marker.strip_prefix('X').ok_or_else(bad)?;
            let digit_len = digits_part
                .bytes()
                .take_while(|b| b.is_ascii_digit())
                .count();
            if digit_len < Self::MIN_SEQ_DIGITS {
                return Err(bad());
            }
            let (digits, tail) = digits_part.split_at(digit_len);
            if !tail.starts_with(Self::SUFFIX) {
                return Err(bad());
            }
            let seq: u32 = digits
                .parse()
                .map_err(|_| SegmentError::QualityRejected {
                    code: "MALFORMED_TOKEN".into(),
                    detail: format!("seq {digits:?} overflow"),
                })?;
            if !literal.is_empty() {
                items.push(ScanItem::Literal(std::mem::take(&mut literal)));
            }
            items.push(ScanItem::Placeholder {
                nonce: nonce.to_string(),
                seq,
            });
            let consumed_end = pos + marker.len() + 1 + digit_len + Self::SUFFIX.len();
            rest = &rest[consumed_end..];
        }
        literal.push_str(rest);
        if !literal.is_empty() {
            items.push(ScanItem::Literal(literal));
        }
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pua_roundtrip_matches_legacy_format() {
        let c = PuaCodec;
        assert_eq!(c.placeholder("deadbeef", 0), "\u{E000}deadbeef-0\u{E001}");
        let esc = c.escape_remainder("a\u{E000}b\u{E001}c\u{E002}d", "n").unwrap();
        let scanned = c.scan(&esc, "n").unwrap();
        assert_eq!(
            scanned,
            vec![ScanItem::Literal("a\u{E000}b\u{E001}c\u{E002}d".into())]
        );
    }

    #[test]
    fn pua_scan_rejects_malformed() {
        let c = PuaCodec;
        assert!(c.scan("x\u{E002}", "n").is_err()); // dangling escape
        assert!(c.scan("\u{E000}deadbeef-0", "n").is_err()); // unterminated
        assert!(c.scan("\u{E001}", "n").is_err()); // stray end
        assert!(c.scan("\u{E000}zz-0\u{E001}", "n").is_err()); // bad nonce
    }

    #[test]
    fn madlad_placeholder_shape() {
        let c = MadladCodec;
        assert_eq!(c.placeholder("1a2b3c4d", 0), "ATX1a2b3c4dX0000XTA");
        assert_eq!(c.placeholder("1a2b3c4d", 12), "ATX1a2b3c4dX0012XTA");
    }

    #[test]
    fn madlad_scan_finds_all_shapes() {
        let c = MadladCodec;
        let n = "1a2b3c4d";
        let text = format!(
            "先{}中{}尾{}",
            c.placeholder(n, 0),
            c.placeholder(n, 1),
            c.placeholder(n, 2)
        );
        let items = c.scan(&text, n).unwrap();
        assert_eq!(
            items,
            vec![
                ScanItem::Literal("先".into()),
                ScanItem::Placeholder { nonce: n.into(), seq: 0 },
                ScanItem::Literal("中".into()),
                ScanItem::Placeholder { nonce: n.into(), seq: 1 },
                ScanItem::Literal("尾".into()),
                ScanItem::Placeholder { nonce: n.into(), seq: 2 },
            ]
        );
    }

    #[test]
    fn madlad_scan_rejects_padding_mutation() {
        let c = MadladCodec;
        // Model dropped the zero padding: X0XTA instead of X0000XTA.
        let bad = "run ATX1a2b3c4dX0XTA now";
        assert!(c.scan(bad, "1a2b3c4d").is_err());
    }

    #[test]
    fn madlad_scan_rejects_truncated_sentinel() {
        let c = MadladCodec;
        let bad = "run ATX1a2b3c4dX0000XT now";
        assert!(c.scan(bad, "1a2b3c4d").is_err());
    }

    #[test]
    fn madlad_scan_ignores_foreign_nonce_sentinels() {
        let c = MadladCodec;
        // Page text (or model echo) carrying a DIFFERENT nonce is
        // literal text: it can never forge this request's spans.
        let text = "value ATXdeadffffX0000XTA here";
        let items = c.scan(text, "1a2b3c4d").unwrap();
        assert_eq!(items, vec![ScanItem::Literal(text.into())]);
    }

    #[test]
    fn madlad_collision_refuses_remainder() {
        let c = MadladCodec;
        assert!(c
            .escape_remainder("see ATX1a2b3c4dX0000XTA here", "1a2b3c4d")
            .is_err());
        assert!(c.escape_remainder("plain text", "1a2b3c4d").is_ok());
    }

    #[test]
    fn registry_resolves_both_codecs() {
        assert!(codec_by_name("pua").is_some());
        assert!(codec_by_name("madlad").is_some());
        assert!(codec_by_name("nope").is_none());
    }
}
