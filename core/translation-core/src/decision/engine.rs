//! Decision engine facade: runs the full analyze pipeline
//! (validate -> sensitive -> language -> normalize -> protect -> glossary
//! -> classify -> action) and owns the resulting span set.

use crate::contract::errors::SegmentError;
use crate::contract::segment::*;
use crate::decision::classify::classify_kind;
use crate::decision::glossary::GlossarySnapshot;
use crate::decision::language::resolve_language;
use crate::decision::normalize::collapse_whitespace;
use crate::decision::protect::{detect_spans, DetectedSpan};
use crate::decision::sensitive::classify_sensitive;
use crate::pipeline::inflation_threshold;

#[derive(Debug, Clone, PartialEq)]
pub struct EngineConfig {
    /// Source language tags the active profile supports (BCP-47 primary
    /// subtags compared case-insensitively).
    pub enabled_source_langs: Vec<String>,
    pub target_language: String,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            enabled_source_langs: vec!["en".into()],
            target_language: "zh-Hans".into(),
        }
    }
}

#[derive(Debug)]
pub struct DecisionEngine {
    config: EngineConfig,
    glossary: GlossarySnapshot,
}

impl Default for DecisionEngine {
    fn default() -> Self {
        Self::new(EngineConfig::default())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EngineReport {
    pub segment_id: String,
    pub action: Action,
    pub semantic_kind: SemanticKind,
    pub language_tag: String,
    pub language_status: LanguageStatus,
    pub sensitive: Sensitivity,
    /// Final merged span set (hints + parser), sorted, non-overlapping.
    pub protected_spans: Vec<ProtectedSpan>,
    /// Normalized analysis view (never replaces rawText).
    pub normalized_text: String,
    pub normalization_map: Vec<NormalizationRange>,
    pub covered_bytes: u32,
    pub total_bytes: u32,
    pub issues: Vec<AnalyzeIssue>,
}

impl DecisionEngine {
    pub fn new(config: EngineConfig) -> Self {
        let glossary =
            GlossarySnapshot::build(1, crate::decision::glossary::default_domain_entries(1))
                .expect("built-in glossary must be conflict-free");
        Self { config, glossary }
    }

    pub fn set_glossary(&mut self, snapshot: GlossarySnapshot) {
        self.glossary = snapshot;
    }

    pub fn analyze(&self, seg: &TranslationSegment) -> Result<EngineReport, SegmentError> {
        crate::contract::validate_segment(seg)?;
        let mut issues = Vec::new();

        // 1) Sensitive gate: adapter status wins if already SENSITIVE;
        //    otherwise the pre-filter classifies.
        let sensitive = match seg.sensitive.status {
            SensitivityStatus::Sensitive => seg.sensitive.clone(),
            SensitivityStatus::Safe => classify_sensitive(&seg.raw_text),
            SensitivityStatus::Unknown => seg.sensitive.clone(),
        };
        if sensitive.status == SensitivityStatus::Sensitive {
            return Ok(EngineReport {
                segment_id: seg.id.clone(),
                action: Action::Block,
                semantic_kind: SemanticKind::Unknown,
                language_tag: seg.source_language.tag.clone(),
                language_status: seg.source_language.status,
                sensitive,
                protected_spans: Vec::new(),
                normalized_text: seg.raw_text.clone(),
                normalization_map: Vec::new(),
                covered_bytes: 0,
                total_bytes: seg.raw_text.len() as u32,
                issues,
            });
        }
        if sensitive.status == SensitivityStatus::Unknown {
            issues.push(AnalyzeIssue::Soft {
                code: "SENSITIVE_UNKNOWN".into(),
                detail: "deferred until sensitive classification completes".into(),
            });
            return Ok(EngineReport {
                segment_id: seg.id.clone(),
                action: Action::Defer,
                semantic_kind: SemanticKind::Unknown,
                language_tag: seg.source_language.tag.clone(),
                language_status: seg.source_language.status,
                sensitive,
                protected_spans: Vec::new(),
                normalized_text: seg.raw_text.clone(),
                normalization_map: Vec::new(),
                covered_bytes: 0,
                total_bytes: seg.raw_text.len() as u32,
                issues,
            });
        }

        // 2) Language policy.
        let lang = resolve_language(
            &seg.raw_text,
            &seg.source_language,
            seg.source_document
                .as_ref()
                .and_then(|d| d.origin_scope.as_deref()),
        );
        let src_primary = lang
            .tag
            .tag
            .split('-')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let tgt_primary = self
            .config
            .target_language
            .split('-')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if lang.tag.tag == "und" && lang.tag.status == LanguageStatus::Unknown {
            issues.push(AnalyzeIssue::Soft {
                code: "LANGUAGE_UNKNOWN".into(),
                detail: "language undetermined; deferred".into(),
            });
            return Ok(EngineReport {
                segment_id: seg.id.clone(),
                action: Action::Defer,
                semantic_kind: SemanticKind::Unknown,
                language_tag: lang.tag.tag.clone(),
                language_status: lang.tag.status,
                sensitive,
                protected_spans: Vec::new(),
                normalized_text: seg.raw_text.clone(),
                normalization_map: Vec::new(),
                covered_bytes: 0,
                total_bytes: seg.raw_text.len() as u32,
                issues,
            });
        }
        // Same-language input needs no translation.
        if src_primary == tgt_primary && !src_primary.is_empty() {
            return Ok(EngineReport {
                segment_id: seg.id.clone(),
                action: Action::Keep,
                semantic_kind: classify_kind(&seg.raw_text, &[]),
                language_tag: lang.tag.tag.clone(),
                language_status: lang.tag.status,
                sensitive,
                protected_spans: Vec::new(),
                normalized_text: seg.raw_text.clone(),
                normalization_map: Vec::new(),
                covered_bytes: 0,
                total_bytes: seg.raw_text.len() as u32,
                issues,
            });
        }
        let enabled = self
            .config
            .enabled_source_langs
            .iter()
            .any(|l| l.split('-').next().unwrap_or("").to_ascii_lowercase() == src_primary);
        if !enabled {
            issues.push(AnalyzeIssue::Soft {
                code: "UNSUPPORTED_SOURCE_LANGUAGE".into(),
                detail: format!("{} not enabled for this profile", lang.tag.tag),
            });
            return Ok(EngineReport {
                segment_id: seg.id.clone(),
                action: Action::Defer,
                semantic_kind: SemanticKind::Unknown,
                language_tag: lang.tag.tag.clone(),
                language_status: lang.tag.status,
                sensitive,
                protected_spans: Vec::new(),
                normalized_text: seg.raw_text.clone(),
                normalization_map: Vec::new(),
                covered_bytes: 0,
                total_bytes: seg.raw_text.len() as u32,
                issues,
            });
        }

        // 3) Punctuation/symbol-only text has nothing to translate.
        let has_letters = seg.raw_text.chars().any(|c| c.is_alphabetic());
        if !has_letters {
            return Ok(EngineReport {
                segment_id: seg.id.clone(),
                action: Action::Keep,
                semantic_kind: SemanticKind::Unknown,
                language_tag: lang.tag.tag.clone(),
                language_status: lang.tag.status,
                sensitive,
                protected_spans: Vec::new(),
                normalized_text: seg.raw_text.clone(),
                normalization_map: Vec::new(),
                covered_bytes: 0,
                total_bytes: seg.raw_text.len() as u32,
                issues,
            });
        }

        // 4) Normalization view.
        let (normalized, map) = collapse_whitespace(&seg.raw_text);
        if normalized != seg.raw_text {
            issues.push(AnalyzeIssue::Soft {
                code: "NORMALIZED".into(),
                detail: "whitespace-collapsed analysis view".into(),
            });
        }

        // 4) Protection: adapter hints + parser detections, merged.
        #[allow(clippy::type_complexity)]
        let mut merged: Vec<(
            u32,
            u32,
            ProtectedSpanType,
            String,
            Vec<String>,
            f64,
            ProtectedSpanStrategy,
        )> = Vec::new();
        let mut cursor: i64 = -1;
        // Hints first (sorted by start): they win over parser spans.
        let mut hints: Vec<&ProtectedSpan> = seg.protected_spans.iter().collect();
        hints.sort_by_key(|s| (s.start_byte, s.end_byte));
        for h in hints {
            if (h.start_byte as i64) < cursor {
                issues.push(AnalyzeIssue::Soft {
                    code: "HINT_OVERLAP_DROPPED".into(),
                    detail: format!("hint {} overlaps earlier span", h.id),
                });
                continue;
            }
            cursor = h.end_byte as i64;
            merged.push((
                h.start_byte,
                h.end_byte,
                h.span_type.clone(),
                h.original.clone(),
                h.evidence.clone(),
                h.confidence,
                h.strategy.clone(),
            ));
        }
        // Parser detections, clipped against hint coverage.
        let detected: Vec<DetectedSpan> = detect_spans(&seg.raw_text);
        for d in detected {
            if (d.start_byte as i64) < cursor {
                continue; // overlaps a hint; hint wins
            }
            cursor = d.end_byte as i64;
            merged.push((
                d.start_byte,
                d.end_byte,
                d.span_type,
                d.original,
                vec!["parser".into()],
                0.9,
                ProtectedSpanStrategy::Exact,
            ));
        }

        // 5) Glossary application happens at translation time on the
        //    unprotected remainder; recorded via snapshot id in requests.
        let total = seg.raw_text.len() as u32;
        let covered: u32 = merged.iter().map(|(s, e, ..)| e - s).sum();

        // 6) Classification + action.
        let kind = classify_kind(
            &seg.raw_text,
            &merged
                .iter()
                .map(|(s, e, t, ..)| (*s, *e, t.clone()))
                .collect::<Vec<_>>(),
        );
        let action = if covered >= total {
            Action::Keep
        } else if covered > 0 {
            Action::PartialTranslate
        } else {
            Action::Translate
        };

        let protected_spans: Vec<ProtectedSpan> = merged
            .into_iter()
            .enumerate()
            .map(
                |(i, (start, end, t, original, evidence, conf, strategy))| ProtectedSpan {
                    id: format!("s{i}"),
                    start_byte: start,
                    end_byte: end,
                    span_type: t,
                    original,
                    strategy,
                    evidence,
                    confidence: conf,
                },
            )
            .collect();

        Ok(EngineReport {
            segment_id: seg.id.clone(),
            action,
            semantic_kind: kind,
            language_tag: lang.tag.tag.clone(),
            language_status: lang.tag.status,
            sensitive,
            protected_spans,
            normalized_text: normalized,
            normalization_map: map,
            covered_bytes: covered,
            total_bytes: total,
            issues,
        })
    }

    /// Length-inflation threshold exposed for the quality guard path.
    pub fn inflation_threshold_for(&self, source_chars: usize) -> usize {
        inflation_threshold(source_chars)
    }
}
