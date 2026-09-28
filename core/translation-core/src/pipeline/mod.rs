//! Minimal `analyze -> prepare -> accept` pipeline skeleton.
//!
//! Phase 1 scope: contract-level decisions (BLOCK on sensitive, KEEP on
//! full EXACT coverage, PARTIAL on partial coverage), nonce-bearing
//! protected tokens with escape, and exact-restore acceptance with the
//! QualityGuard hard rejections that are decidable without a model.
//! The semantic classifier that produces spans lands in Phase 2.

pub mod codec;
pub mod tokens;

use crate::contract::errors::SegmentError;
use crate::contract::segment::*;
use crate::contract::validate_segment;
use crate::pipeline::codec::{ProtectedSpanCodec, PuaCodec};

/// Contract-level analyze. Returns the decision plus issues; never
/// performs IO. Callers must have pre-filtered secure fields; a
/// `SENSITIVE` status here is the last line of defense, not the first.
pub fn analyze(seg: &TranslationSegment) -> Result<AnalyzeReport, SegmentError> {
    validate_segment(seg)?;

    let mut issues = Vec::new();
    let action = match seg.sensitive.status {
        SensitivityStatus::Sensitive => Action::Block,
        SensitivityStatus::Unknown => {
            // UNKNOWN must not auto-egress; locally we defer pending
            // explicit classification (docs/05: UNKNOWN 不能自动上云).
            issues.push(AnalyzeIssue::Soft {
                code: "SENSITIVE_UNKNOWN".into(),
                detail: "sensitive.status is UNKNOWN; deferred until classified".into(),
            });
            Action::Defer
        }
        SensitivityStatus::Safe => {
            let raw_len = seg.raw_text.len() as u32;
            let covered: u32 = seg
                .protected_spans
                .iter()
                .map(|s| s.end_byte - s.start_byte)
                .sum();
            if covered >= raw_len {
                Action::Keep
            } else if covered > 0 {
                Action::PartialTranslate
            } else {
                Action::Translate
            }
        }
    };

    Ok(AnalyzeReport {
        segment_id: seg.id.clone(),
        session_id: seg.session_id.clone(),
        document_epoch: seg.document_epoch,
        revision: seg.revision,
        action,
        covered_bytes: seg
            .protected_spans
            .iter()
            .map(|s| s.end_byte - s.start_byte)
            .sum(),
        total_bytes: seg.raw_text.len() as u32,
        issues,
    })
}

/// Replace protected spans with nonce-bearing placeholder tokens and
/// neutralize any literal occurrences of the token alphabet in the
/// translatable remainder. Provider never sees the originals.
/// Uses the default (PUA / OPUS-Marian) codec.
pub fn prepare(
    request_id: &str,
    profile_id: &str,
    segments: &[TranslationSegment],
    caps: &ProviderCapabilities,
    glossary_snapshot_id: &str,
    deadline_mono_ms: u64,
    policy_version: &str,
) -> Result<TranslationRequest, SegmentError> {
    prepare_with_codec(
        request_id,
        profile_id,
        segments,
        caps,
        glossary_snapshot_id,
        deadline_mono_ms,
        policy_version,
        &PuaCodec,
    )
}

/// Codec-parameterized prepare. Draws fresh nonces if the codec
/// reports a collision between the translatable remainder and this
/// request's placeholder alphabet (anti-forgery: a page can never
/// inject a valid placeholder).
pub fn prepare_with_codec(
    request_id: &str,
    profile_id: &str,
    segments: &[TranslationSegment],
    caps: &ProviderCapabilities,
    glossary_snapshot_id: &str,
    deadline_mono_ms: u64,
    policy_version: &str,
    codec: &dyn ProtectedSpanCodec,
) -> Result<TranslationRequest, SegmentError> {
    for seg in segments {
        let report = analyze(seg)?;
        if report.action == Action::Block {
            return Err(SegmentError::ProtectedContent {
                reason: format!("segment {} is SENSITIVE", seg.id),
            });
        }
    }

    let mut nonce = tokens::generate_nonce();
    let mut prepared_runs = Vec::with_capacity(segments.len());
    let mut total_bytes = 0usize;

    // Bounded nonce redraws: a collision means the page text contains
    // this exact sentinel; a fresh 32-bit nonce makes the next attempt
    // collision-free with overwhelming probability.
    for attempt in 0..8u32 {
        let mut runs = Vec::with_capacity(segments.len());
        let mut bytes = 0usize;
        let mut collision = false;
        for seg in segments {
            match tokens::tokenize(seg, &nonce, codec) {
                Ok((text, token_map)) => {
                    bytes += text.len();
                    runs.push(PreparedRun {
                        segment_id: seg.id.clone(),
                        run_index: 0,
                        text,
                        token_map,
                        nonce: nonce.clone(),
                        codec: codec.name().to_string(),
                    });
                }
                Err(SegmentError::QualityRejected { ref code, .. }) if code == "NONCE_COLLISION" => {
                    collision = true;
                    break;
                }
                Err(e) => return Err(e),
            }
        }
        if !collision {
            prepared_runs = runs;
            total_bytes = bytes;
            break;
        }
        if attempt == 7 {
            return Err(SegmentError::QualityRejected {
                code: "NONCE_COLLISION".into(),
                detail: "8 nonce redraws still collide with page text".into(),
            });
        }
        nonce = tokens::generate_nonce();
    }

    if total_bytes > caps.max_batch_bytes as usize {
        return Err(SegmentError::MessageTooLarge {
            bytes: total_bytes,
            limit: caps.max_batch_bytes as usize,
        });
    }

    // Language capability check happens at the provider router in P2;
    // here we validate the pair syntax and record it.
    let src = segments
        .first()
        .map(|s| s.source_language.tag.clone())
        .unwrap_or_else(|| "und".into());
    let tgt = segments
        .first()
        .map(|s| s.target_language.clone())
        .unwrap_or_else(|| "zh-Hans".into());

    Ok(TranslationRequest {
        request_id: request_id.to_string(),
        profile_id: profile_id.to_string(),
        segment_ids: segments.iter().map(|s| s.id.clone()).collect(),
        prepared_runs,
        context: None,
        glossary_snapshot_id: glossary_snapshot_id.to_string(),
        locale_pair: (src, tgt),
        deadline_mono_ms,
        policy_version: policy_version.to_string(),
    })
}

/// Length-inflation heuristic threshold from docs/06:
/// `max(source_chars * 4, 64)` for body text.
pub fn inflation_threshold(source_chars: usize) -> usize {
    (source_chars * 4).max(64)
}

/// Accept a provider response: verify ids, restore protected tokens
/// byte-exactly, enforce hard QualityGuard rejections, and emit a
/// compare-and-swap RenderPlan.
pub fn accept(
    response: &TranslationResponse,
    request: &TranslationRequest,
    originals: &[TranslationSegment],
    expected_mode: RenderMode,
) -> Result<Vec<RenderPlan>, SegmentError> {
    if response.request_id != request.request_id {
        return Err(SegmentError::RequestIdMismatch {
            expected: request.request_id.clone(),
            got: response.request_id.clone(),
        });
    }

    // Segment id multiset must match the request exactly: no missing,
    // no duplicate, no unknown ids.
    let mut want: Vec<&String> = request.segment_ids.iter().collect();
    want.sort();
    let mut got: Vec<&String> = response.segments.iter().map(|s| &s.id).collect();
    got.sort();
    if want != got {
        return Err(SegmentError::QualityRejected {
            code: "SEGMENT_ID_SET_MISMATCH".into(),
            detail: format!("request ids {:?} vs response ids {:?}", want, got),
        });
    }

    let by_id: std::collections::BTreeMap<&str, &TranslationSegment> =
        originals.iter().map(|s| (s.id.as_str(), s)).collect();

    let mut plans = Vec::with_capacity(response.segments.len());
    for rs in &response.segments {
        let seg = *by_id
            .get(rs.id.as_str())
            .ok_or_else(|| SegmentError::SegmentIdMismatch {
                expected: "<originals>".into(),
                got: rs.id.clone(),
            })?;

        // Stale revision: the renderer must never show outdated text.
        if rs.source_revision != seg.revision {
            return Err(SegmentError::StaleRevision {
                current: seg.revision,
                carried: rs.source_revision,
            });
        }

        if rs.status == ResponseSegmentStatus::Errored {
            return Err(SegmentError::QualityRejected {
                code: "PROVIDER_SEGMENT_ERROR".into(),
                detail: rs.error.clone().unwrap_or_default(),
            });
        }
        if rs.text_or_runs.is_empty() {
            return Err(SegmentError::QualityRejected {
                code: "EMPTY_OUTPUT".into(),
                detail: format!("segment {} produced empty text", rs.id),
            });
        }
        if rs.text_or_runs.contains('\u{0}') {
            return Err(SegmentError::QualityRejected {
                code: "INVALID_UNICODE".into(),
                detail: "NUL byte in output".into(),
            });
        }
        // Excessive replacement chars signal broken decoding.
        let repl = rs.text_or_runs.matches('\u{FFFD}').count();
        if repl > 0
            && repl
                > originals
                    .iter()
                    .map(|s| s.raw_text.matches('\u{FFFD}').count())
                    .sum::<usize>()
        {
            return Err(SegmentError::QualityRejected {
                code: "REPLACEMENT_CHAR_INFLUX".into(),
                detail: format!("{} replacement chars appeared", repl),
            });
        }

        let run = request
            .prepared_runs
            .iter()
            .find(|r| r.segment_id == rs.id)
            .ok_or_else(|| SegmentError::SegmentIdMismatch {
                expected: rs.id.clone(),
                got: "<missing prepared run>".into(),
            })?;

        let restored = tokens::restore(rs.text_or_runs.as_str(), run, seg)?;

        // Length inflation heuristic (REVIEW-grade rejection).
        let threshold = inflation_threshold(seg.raw_text.chars().count());
        if restored.rendered.chars().count() > threshold {
            return Err(SegmentError::QualityRejected {
                code: "LENGTH_INFLATION".into(),
                detail: format!(
                    "{} chars exceeds threshold {}",
                    restored.rendered.chars().count(),
                    threshold
                ),
            });
        }

        plans.push(RenderPlan {
            segment_id: seg.id.clone(),
            expected_revision: seg.revision,
            expected_source_digest: tokens::source_digest(seg),
            mode: expected_mode,
            runs: restored.runs,
            geometry_version: seg
                .bounds
                .as_ref()
                .and_then(|b| b.first())
                .map(|g| g.transform_version)
                .unwrap_or(0),
            restore_token: format!("rt:{}:{}", request.request_id, seg.id),
        });
    }
    Ok(plans)
}

pub fn pipeline_fixture(raw: &str, spans: Vec<ProtectedSpan>) -> TranslationSegment {
    TranslationSegment {
        schema_version: "1.0".into(),
        id: "s1".into(),
        stable_key: "k1".into(),
        session_id: "sess".into(),
        document_epoch: 1,
        revision: 1,
        source_type: SourceType::Dom,
        source_app: None,
        source_document: None,
        source_language: LanguageTag {
            tag: "en".into(),
            status: LanguageStatus::Detected,
            confidence: Some(0.9),
        },
        target_language: "zh-Hans".into(),
        raw_text: raw.into(),
        normalized_text: raw.into(),
        normalization_map: vec![],
        semantic: SemanticClass {
            kind: SemanticKind::Prose,
            role: SemanticRole::Body,
            entity_type: None,
            confidence: 0.9,
            evidence: vec![],
        },
        protected_spans: spans,
        context_ref: ContextRef {
            group_id: "g".into(),
            version: 1,
            before_ids: vec![],
            after_ids: vec![],
        },
        bounds: None,
        extraction_confidence: None,
        transcript: None,
        observed_at_utc: "2026-09-13T00:00:00Z".into(),
        captured_at_mono_ms: 0,
        render_hint: RenderHint::ReplaceText,
        sensitive: Sensitivity {
            status: SensitivityStatus::Safe,
            reasons: vec![],
            scope: String::new(),
        },
        metadata: Default::default(),
    }
}

#[cfg(test)]
pub(crate) fn tests_segment_fixture(raw: &str, spans: Vec<ProtectedSpan>) -> TranslationSegment {
    pipeline_fixture(raw, spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    use super::tests_segment_fixture as seg_fixture;

    fn span(id: &str, s: u32, e: u32, original: &str) -> ProtectedSpan {
        ProtectedSpan {
            id: id.into(),
            start_byte: s,
            end_byte: e,
            span_type: ProtectedSpanType::Command,
            original: original.into(),
            strategy: ProtectedSpanStrategy::Exact,
            evidence: vec!["test".into()],
            confidence: 0.99,
        }
    }

    fn caps() -> ProviderCapabilities {
        ProviderCapabilities {
            provider_id: "test".into(),
            languages: vec!["en".into(), "zh-Hans".into()],
            offline: true,
            supports_context: false,
            supports_structured_tokens: true,
            supports_partial: false,
            max_input_tokens: 1024,
            max_batch_bytes: 65536,
            model_revision: "test-0".into(),
            license_status: LicenseStatus::Approved,
        }
    }

    #[test]
    fn analyze_blocks_sensitive() {
        let mut seg = seg_fixture("hello world", vec![]);
        seg.sensitive.status = SensitivityStatus::Sensitive;
        let r = analyze(&seg).unwrap();
        assert_eq!(r.action, Action::Block);
    }

    #[test]
    fn analyze_keep_on_full_coverage() {
        let seg = seg_fixture("npm install", vec![span("p1", 0, 11, "npm install")]);
        let r = analyze(&seg).unwrap();
        assert_eq!(r.action, Action::Keep);
    }

    #[test]
    fn roundtrip_protects_exact_bytes() {
        // "Run npm install now." — span [4,15) = "npm install"
        let seg = seg_fixture(
            "Run npm install now.",
            vec![span("p1", 4, 15, "npm install")],
        );
        let req = prepare(
            "r1",
            "lite",
            std::slice::from_ref(&seg),
            &caps(),
            "g1",
            1000,
            "pv1",
        )
        .unwrap();
        // Simulated provider returns the prepared text unchanged.
        let resp = TranslationResponse {
            request_id: "r1".into(),
            provider_id: "test".into(),
            model_revision: "test-0".into(),
            segments: vec![ResponseSegment {
                id: "s1".into(),
                source_revision: 1,
                text_or_runs: req.prepared_runs[0].text.clone(),
                status: ResponseSegmentStatus::Ok,
                error: None,
                quality_evidence: None,
            }],
            error: None,
        };
        let plans = accept(
            &resp,
            &req,
            std::slice::from_ref(&seg),
            RenderMode::ReplaceText,
        )
        .unwrap();
        assert_eq!(plans.len(), 1);
        let joined: String = plans[0].runs.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(joined, "Run npm install now.");
        // The protected run is flagged.
        let protected_runs: Vec<&RenderRun> =
            plans[0].runs.iter().filter(|r| r.is_protected).collect();
        assert_eq!(protected_runs.len(), 1);
        assert_eq!(protected_runs[0].text, "npm install");
    }

    #[test]
    fn provider_mutated_token_is_rejected() {
        let seg = seg_fixture(
            "Run npm install now.",
            vec![span("p1", 4, 15, "npm install")],
        );
        let req = prepare(
            "r1",
            "lite",
            std::slice::from_ref(&seg),
            &caps(),
            "g1",
            1000,
            "pv1",
        )
        .unwrap();
        // Provider "translates" the token into text: must be rejected.
        let mut text = req.prepared_runs[0].text.clone();
        // Replace first placeholder payload char sequence: simplest mutation is
        // inserting junk inside the token.
        let pos = text.find(tokens::TOKEN_START).unwrap();
        text.insert_str(pos + tokens::TOKEN_START.len_utf8(), "XX");
        let resp = TranslationResponse {
            request_id: "r1".into(),
            provider_id: "test".into(),
            model_revision: "test-0".into(),
            segments: vec![ResponseSegment {
                id: "s1".into(),
                source_revision: 1,
                text_or_runs: text,
                status: ResponseSegmentStatus::Ok,
                error: None,
                quality_evidence: None,
            }],
            error: None,
        };
        let err = accept(
            &resp,
            &req,
            std::slice::from_ref(&seg),
            RenderMode::ReplaceText,
        )
        .unwrap_err();
        assert!(
            matches!(err, SegmentError::QualityRejected { .. }),
            "got {err:?}"
        );
    }

    #[test]
    fn stale_revision_rejected() {
        let seg = seg_fixture("hello world", vec![]);
        let req = prepare(
            "r1",
            "lite",
            std::slice::from_ref(&seg),
            &caps(),
            "g1",
            1000,
            "pv1",
        )
        .unwrap();
        let resp = TranslationResponse {
            request_id: "r1".into(),
            provider_id: "test".into(),
            model_revision: "test-0".into(),
            segments: vec![ResponseSegment {
                id: "s1".into(),
                source_revision: 0, // older than current revision 1
                text_or_runs: "你好世界".into(),
                status: ResponseSegmentStatus::Ok,
                error: None,
                quality_evidence: None,
            }],
            error: None,
        };
        let err = accept(
            &resp,
            &req,
            std::slice::from_ref(&seg),
            RenderMode::ReplaceText,
        )
        .unwrap_err();
        assert!(matches!(err, SegmentError::StaleRevision { .. }));
    }
}
