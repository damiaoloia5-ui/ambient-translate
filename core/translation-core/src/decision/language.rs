//! Language candidate resolution (docs/06 step 2).
//!
//! Explicit user setting > DOM lang > script statistics. Short token
//! sequences are never force-guessed: UNKNOWN stays unknown; a parent
//! context may offer candidates but never overwrites source evidence.

use crate::contract::segment::{LanguageStatus, LanguageTag};

#[derive(Debug, Clone, PartialEq)]
pub struct LanguageDecision {
    pub tag: LanguageTag,
    /// Script-derived candidates, confidence-ranked, may be empty.
    pub candidates: Vec<(String, f64)>,
}

pub fn resolve_language(
    raw: &str,
    declared: &LanguageTag,
    parent_hint: Option<&str>,
) -> LanguageDecision {
    let mut candidates = script_candidates(raw);
    if let Some(hint) = parent_hint {
        if !hint.is_empty() && hint != "und" {
            candidates.push((hint.to_string(), 0.5));
        }
    }

    match declared.status {
        LanguageStatus::Explicit => LanguageDecision {
            tag: declared.clone(),
            candidates,
        },
        LanguageStatus::Detected => {
            // Trust detector declaration only if script evidence agrees.
            let agree = candidates
                .iter()
                .any(|(tag, _)| same_language(tag, &declared.tag));
            if agree {
                LanguageDecision {
                    tag: declared.clone(),
                    candidates,
                }
            } else {
                LanguageDecision {
                    tag: LanguageTag {
                        tag: "und".into(),
                        status: LanguageStatus::Unknown,
                        confidence: None,
                    },
                    candidates,
                }
            }
        }
        LanguageStatus::Unknown => {
            // Short texts: do not guess. CJK text has no whitespace, so
            // alphabetic characters stand in for words there.
            let has_cjk = raw.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c));
            let word_count = if has_cjk {
                raw.chars().filter(|c| c.is_alphabetic()).count()
            } else {
                raw.split_whitespace().count()
            };
            if word_count < 3 {
                return LanguageDecision {
                    tag: LanguageTag {
                        tag: "und".into(),
                        status: LanguageStatus::Unknown,
                        confidence: None,
                    },
                    candidates,
                };
            }
            // A strong single script winner may upgrade und -> candidate.
            if let Some((best, conf)) = candidates.first() {
                if *conf >= 0.85 {
                    return LanguageDecision {
                        tag: LanguageTag {
                            tag: best.clone(),
                            status: LanguageStatus::Detected,
                            confidence: Some(*conf),
                        },
                        candidates,
                    };
                }
            }
            LanguageDecision {
                tag: LanguageTag {
                    tag: "und".into(),
                    status: LanguageStatus::Unknown,
                    confidence: None,
                },
                candidates,
            }
        }
    }
}

fn same_language(a: &str, b: &str) -> bool {
    let la = a.split('-').next().unwrap_or(a);
    let lb = b.split('-').next().unwrap_or(b);
    la.eq_ignore_ascii_case(lb)
}

/// Script-statistics candidates: (tag, confidence). Latin alone cannot
/// distinguish en/de/fr — confidence stays low; CJK is unambiguous.
fn script_candidates(raw: &str) -> Vec<(String, f64)> {
    let mut cjk = 0usize;
    let mut hangul = 0usize;
    let mut kana = 0usize;
    let mut cyrillic = 0usize;
    let mut arabic = 0usize;
    let mut hebrew = 0usize;
    let mut latin = 0usize;
    let mut total = 0usize;
    for c in raw.chars() {
        if !c.is_alphabetic() {
            continue;
        }
        total += 1;
        let cp = c as u32;
        if (0x4E00..=0x9FFF).contains(&cp) || (0x3400..=0x4DBF).contains(&cp) {
            cjk += 1;
        } else if (0xAC00..=0xD7AF).contains(&cp) || (0x1100..=0x11FF).contains(&cp) {
            hangul += 1;
        } else if (0x3040..=0x30FF).contains(&cp) {
            kana += 1;
        } else if (0x0400..=0x04FF).contains(&cp) {
            cyrillic += 1;
        } else if (0x0600..=0x06FF).contains(&cp) {
            arabic += 1;
        } else if (0x0590..=0x05FF).contains(&cp) {
            hebrew += 1;
        } else if c.is_ascii_alphabetic() {
            latin += 1;
        }
    }
    if total == 0 {
        return Vec::new();
    }
    let frac = |n: usize| n as f64 / total as f64;
    let mut out: Vec<(String, f64)> = Vec::new();
    if frac(cjk) >= 0.5 {
        out.push(("zh-Hans".into(), frac(cjk).min(0.99)));
    }
    if frac(hangul) >= 0.5 {
        out.push(("ko".into(), frac(hangul).min(0.99)));
    }
    if frac(kana) >= 0.3 || frac(kana + cjk) >= 0.5 && kana > 0 {
        out.push(("ja".into(), (frac(kana) + 0.3).min(0.99)));
    }
    if frac(cyrillic) >= 0.5 {
        out.push(("ru".into(), frac(cyrillic).min(0.99)));
    }
    if frac(arabic) >= 0.5 {
        out.push(("ar".into(), frac(arabic).min(0.99)));
    }
    if frac(hebrew) >= 0.5 {
        out.push(("he".into(), frac(hebrew).min(0.99)));
    }
    if frac(latin) >= 0.5 && out.is_empty() {
        // Latin script: language undetermined by script; English is the
        // working default for the baseline profile but confidence is low.
        out.push(("en".into(), 0.6));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(t: &str, status: LanguageStatus) -> LanguageTag {
        LanguageTag {
            tag: t.into(),
            status,
            confidence: None,
        }
    }

    #[test]
    fn explicit_wins() {
        let d = resolve_language("hello world", &tag("en", LanguageStatus::Explicit), None);
        assert_eq!(d.tag.tag, "en");
    }

    #[test]
    fn cjk_detects_zh() {
        let d = resolve_language(
            "这是一个中文句子，用来测试。",
            &tag("und", LanguageStatus::Unknown),
            None,
        );
        assert_eq!(d.tag.tag, "zh-Hans");
        assert_eq!(d.tag.status, LanguageStatus::Detected);
    }

    #[test]
    fn short_text_not_guessed() {
        let d = resolve_language("OK", &tag("und", LanguageStatus::Unknown), None);
        assert_eq!(d.tag.status, LanguageStatus::Unknown);
    }

    #[test]
    fn latin_stays_low_confidence() {
        let d = resolve_language(
            "the quick brown fox jumps over",
            &tag("und", LanguageStatus::Unknown),
            None,
        );
        // Detected as Latin-script with low confidence, not asserted to be English.
        assert!(d.candidates.iter().any(|(t, c)| t == "en" && *c < 0.9));
    }

    #[test]
    fn detected_disagrees_with_script_becomes_unknown() {
        let d = resolve_language("这是中文", &tag("fr", LanguageStatus::Detected), None);
        assert_eq!(d.tag.status, LanguageStatus::Unknown);
    }
}
