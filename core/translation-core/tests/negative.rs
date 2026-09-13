//! Negative tests: every malformed input must be rejected with a typed
//! error, never panic, never produce a "close enough" accept.

use translation_core::contract::errors::SegmentError;
use translation_core::contract::segment::*;
use translation_core::validate_segment;
use translation_core::{accept, analyze, prepare};

fn base() -> TranslationSegment {
    serde_json::from_str(
        r#"{
        "schemaVersion": "1.0", "id": "n1", "stableKey": "nk", "sessionId": "s",
        "documentEpoch": 1, "revision": 1, "sourceType": "DOM",
        "sourceLanguage": {"tag": "en", "status": "DETECTED", "confidence": 0.9},
        "targetLanguage": "zh-Hans",
        "rawText": "Run npm install now.", "normalizedText": "Run npm install now.",
        "semantic": {"kind": "MIXED_CONTENT", "role": "BODY", "confidence": 0.9, "evidence": []},
        "protectedSpans": [],
        "contextRef": {"groupId": "g", "version": 1, "beforeIds": [], "afterIds": []},
        "observedAtUtc": "2026-09-13T00:00:00Z", "capturedAtMonoMs": 0,
        "renderHint": "REPLACE_TEXT",
        "sensitive": {"status": "SAFE", "reasons": [], "scope": ""}
    }"#,
    )
    .unwrap()
}

fn span(id: &str, s: u32, e: u32, original: &str) -> ProtectedSpan {
    ProtectedSpan {
        id: id.into(),
        start_byte: s,
        end_byte: e,
        span_type: ProtectedSpanType::Command,
        original: original.into(),
        strategy: ProtectedSpanStrategy::Exact,
        evidence: vec![],
        confidence: 1.0,
    }
}

#[test]
fn rejects_invalid_utf8_bytes() {
    let bad: Vec<u8> = vec![0xff, 0xfe, b' ', b'b', b'r', b'o', b'k', b'e', b'n'];
    assert!(
        std::str::from_utf8(&bad).is_err(),
        "precondition: bytes are invalid UTF-8"
    );
    // A Rust String can never hold invalid UTF-8; the boundary test is
    // that deserializing raw bytes with serde_json fails cleanly.
    let res: Result<TranslationSegment, _> = serde_json::from_slice(&bad);
    assert!(res.is_err());
}

#[test]
fn rejects_span_not_on_char_boundary() {
    let mut seg = base();
    seg.raw_text = "运行 npm install".into(); // CJK prefix: 'npm' starts at byte 7
    seg.normalized_text = seg.raw_text.clone();
    // Byte 8 is inside 'n' (0x6e is 1 byte; byte 7 is 'n' start, fine).
    // Use byte 1: inside the 3-byte CJK char 运.
    seg.protected_spans = vec![span("p1", 1, 3, "行")];
    match validate_segment(&seg) {
        Err(SegmentError::InvalidSegment { field, .. }) => assert_eq!(field, "protectedSpans"),
        other => panic!("expected boundary rejection, got {other:?}"),
    }
}

#[test]
fn rejects_overlapping_spans() {
    let mut seg = base();
    // raw: "Run npm install now." span [4,15) and [10,18) overlap.
    seg.protected_spans = vec![
        span("p1", 4, 15, "npm install"),
        span("p2", 10, 18, "install n"),
    ];
    match validate_segment(&seg) {
        Err(SegmentError::InvalidSegment { field, .. }) => assert_eq!(field, "protectedSpans"),
        other => panic!("expected overlap rejection, got {other:?}"),
    }
}

#[test]
fn rejects_original_mismatch() {
    let mut seg = base();
    seg.protected_spans = vec![span("p1", 4, 15, "npm  installx")];
    match validate_segment(&seg) {
        Err(SegmentError::InvalidSegment { field, .. }) => assert_eq!(field, "protectedSpans"),
        other => panic!("expected original mismatch rejection, got {other:?}"),
    }
}

#[test]
fn rejects_out_of_bounds_span() {
    let mut seg = base();
    seg.protected_spans = vec![span("p1", 4, 9999, "npm install")];
    assert!(matches!(
        validate_segment(&seg),
        Err(SegmentError::InvalidSegment { .. })
    ));
}

#[test]
fn rejects_unknown_schema_major() {
    let mut seg = base();
    seg.schema_version = "2.0".into();
    assert!(matches!(
        validate_segment(&seg),
        Err(SegmentError::UnsupportedSchemaVersion { major: 2 })
    ));
    let mut seg9 = base();
    seg9.schema_version = "garbage".into();
    assert!(matches!(
        validate_segment(&seg9),
        Err(SegmentError::InvalidSegment { .. })
    ));
}

#[test]
fn rejects_oversized_raw_text() {
    let mut seg = base();
    let big = "a".repeat(16 * 1024 + 1);
    seg.raw_text = big;
    seg.normalized_text = seg.raw_text.clone();
    assert!(matches!(
        validate_segment(&seg),
        Err(SegmentError::InvalidSegment { field, .. }) if field == "rawText"
    ));
}

#[test]
fn rejects_oversized_metadata() {
    let mut seg = base();
    for i in 0..65 {
        seg.metadata.insert(format!("k{i}"), "v".to_string());
    }
    assert!(matches!(
        validate_segment(&seg),
        Err(SegmentError::InvalidSegment { field, .. }) if field == "metadata"
    ));
}

#[test]
fn rejects_bad_bcp47_tags() {
    let mut seg = base();
    seg.target_language = "not a tag!".into();
    assert!(matches!(
        validate_segment(&seg),
        Err(SegmentError::InvalidSegment { .. })
    ));
    let mut seg2 = base();
    seg2.source_language.tag = "toolonglanguagetag".into();
    assert!(matches!(
        validate_segment(&seg2),
        Err(SegmentError::InvalidSegment { .. })
    ));
}

#[test]
fn prepare_rejects_sensitive_segment() {
    let mut seg = base();
    seg.sensitive.status = SensitivityStatus::Sensitive;
    let caps = ProviderCapabilities {
        provider_id: "t".into(),
        languages: vec!["en".into()],
        offline: true,
        supports_context: false,
        supports_structured_tokens: true,
        supports_partial: false,
        max_input_tokens: 1024,
        max_batch_bytes: 65536,
        model_revision: "t0".into(),
        license_status: LicenseStatus::Approved,
    };
    assert!(matches!(
        prepare("r", "p", std::slice::from_ref(&seg), &caps, "g", 0, "pv"),
        Err(SegmentError::ProtectedContent { .. })
    ));
}

#[test]
fn accept_rejects_duplicate_segment_ids() {
    let seg = base();
    let caps = ProviderCapabilities {
        provider_id: "t".into(),
        languages: vec!["en".into()],
        offline: true,
        supports_context: false,
        supports_structured_tokens: true,
        supports_partial: false,
        max_input_tokens: 1024,
        max_batch_bytes: 65536,
        model_revision: "t0".into(),
        license_status: LicenseStatus::Approved,
    };
    let req = prepare("r", "p", std::slice::from_ref(&seg), &caps, "g", 0, "pv").unwrap();
    let echo = req.prepared_runs[0].text.clone();
    let resp = TranslationResponse {
        request_id: "r".into(),
        provider_id: "t".into(),
        model_revision: "t0".into(),
        segments: vec![
            ResponseSegment {
                id: "n1".into(),
                source_revision: 1,
                text_or_runs: echo.clone(),
                status: ResponseSegmentStatus::Ok,
                error: None,
                quality_evidence: None,
            },
            ResponseSegment {
                id: "n1".into(),
                source_revision: 1,
                text_or_runs: echo,
                status: ResponseSegmentStatus::Ok,
                error: None,
                quality_evidence: None,
            },
        ],
        error: None,
    };
    assert!(matches!(
        accept(&resp, &req, std::slice::from_ref(&seg), RenderMode::ReplaceText),
        Err(SegmentError::QualityRejected { code, .. }) if code == "SEGMENT_ID_SET_MISMATCH"
    ));
}

#[test]
fn analyze_rejects_malformed_transcript_timing() {
    let mut seg = base();
    seg.transcript = Some(Transcript {
        state: TranscriptState::Final,
        utterance_id: "u1".into(),
        revision: 1,
        audio_start_ms: 2000,
        audio_end_ms: 1000,
        speaker_id: None,
        speaker_confidence: None,
    });
    assert!(matches!(
        analyze(&seg),
        Err(SegmentError::InvalidSegment { field, .. }) if field == "transcript"
    ));
}

#[test]
fn crlf_and_emoji_survive_token_roundtrip() {
    // Multi-byte content around spans must not shift offsets.
    let raw = "line1\r\n🎉 run npm install 🚀 end";
    let mut seg = base();
    seg.raw_text = raw.into();
    seg.normalized_text = raw.into();
    let start = raw.find("npm install").unwrap();
    let s = raw[..start].len(); // byte offset via UTF-8 length
    let e = s + "npm install".len();
    seg.protected_spans = vec![span("p1", s as u32, e as u32, "npm install")];
    validate_segment(&seg).expect("emoji/CRLF offsets are valid");
}
