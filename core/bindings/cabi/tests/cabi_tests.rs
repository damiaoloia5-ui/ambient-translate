//! C ABI boundary tests: roundtrip, memory ownership, panic containment.

use ambient_cabi::*;
use serde_json::json;
use translation_core::TranslationSegment;

fn segment_json(raw: &str, span_json: Option<serde_json::Value>) -> String {
    let mut seg = json!({
        "schemaVersion": "1.0",
        "id": "s1",
        "stableKey": "k1",
        "sessionId": "sess",
        "documentEpoch": 1,
        "revision": 1,
        "sourceType": "DOM",
        "sourceLanguage": { "tag": "en", "status": "DETECTED", "confidence": 0.9 },
        "targetLanguage": "zh-Hans",
        "rawText": raw,
        "normalizedText": raw,
        "semantic": { "kind": "MIXED_CONTENT", "role": "BODY", "confidence": 0.9, "evidence": [] },
        "contextRef": { "groupId": "g", "version": 1, "beforeIds": [], "afterIds": [] },
        "observedAtUtc": "2026-09-13T00:00:00Z",
        "capturedAtMonoMs": 0,
        "renderHint": "REPLACE_TEXT",
        "sensitive": { "status": "SAFE", "reasons": [], "scope": "" }
    });
    if let Some(spans) = span_json {
        seg["protectedSpans"] = spans;
    }
    seg.to_string()
}

/// Helper mirroring the C caller: write input bytes, call, read the
/// NUL-terminated result, free.
unsafe fn call_analyze(input: &str) -> (i32, String) {
    let mut out = AtCabiBuffer {
        ptr: std::ptr::null_mut(),
        len: 0,
        capacity: 0,
    };
    let code = at_cabi_analyze(input.as_ptr(), input.len(), &mut out);
    let payload = if out.ptr.is_null() {
        String::new()
    } else {
        let bytes = std::slice::from_raw_parts(out.ptr, out.len);
        let s = String::from_utf8_lossy(bytes).into_owned();
        at_cabi_free(out);
        s
    };
    (code, payload)
}

#[test]
fn analyze_roundtrip_ok() {
    let raw = "Run npm install before starting the project.";
    let input = segment_json(
        raw,
        Some(json!([{
            "id": "p1", "startByte": 4, "endByte": 15, "type": "COMMAND",
            "original": "npm install", "strategy": "EXACT",
            "evidence": ["shell-grammar"], "confidence": 0.99
        }])),
    );
    let (code, out) = unsafe { call_analyze(&input) };
    assert_eq!(code, AT_CABI_OK);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["ok"], true);
    assert_eq!(v["report"]["action"], "PARTIAL_TRANSLATE");
}

#[test]
fn analyze_rejects_bad_payload() {
    let (code, out) = unsafe { call_analyze("this is not json") };
    assert_eq!(code, AT_CABI_ERR);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["ok"], false);
}

#[test]
fn null_input_is_error_not_crash() {
    let mut out = AtCabiBuffer {
        ptr: std::ptr::null_mut(),
        len: 0,
        capacity: 0,
    };
    let code = unsafe { at_cabi_analyze(std::ptr::null(), 0, &mut out) };
    assert_eq!(code, AT_CABI_ERR);
    if !out.ptr.is_null() {
        unsafe { at_cabi_free(out) };
    }
}

#[test]
fn free_accepts_empty_buffer() {
    let empty = AtCabiBuffer {
        ptr: std::ptr::null_mut(),
        len: 0,
        capacity: 0,
    };
    unsafe { at_cabi_free(empty) };
}

#[test]
fn full_pipeline_over_cabi() {
    let span = json!([{
        "id": "p1", "startByte": 4, "endByte": 28, "type": "URL",
        "original": "https://example.com/docs", "strategy": "EXACT",
        "evidence": ["uri-parser"], "confidence": 0.99
    }]);
    let segment: TranslationSegment = serde_json::from_str(&segment_json(
        "See https://example.com/docs for details.",
        Some(span),
    ))
    .unwrap();
    let segment_value = serde_json::to_value(&segment).unwrap();
    let caps = json!({
        "providerId": "ct2-opus", "languages": ["en", "zh-Hans"], "offline": true,
        "supportsContext": false, "supportsStructuredTokens": true, "supportsPartial": false,
        "maxInputTokens": 1024, "maxBatchBytes": 65536,
        "modelRevision": "test-0", "licenseStatus": "APPROVED"
    });
    // prepare
    let prepare_input = json!({
        "requestId": "r1",
        "profileId": "lite",
        "segments": [segment_value.clone()],
        "capabilities": caps,
        "glossarySnapshotId": "g1",
        "deadlineMonoMs": 1000,
        "policyVersion": "pv1"
    })
    .to_string();

    let mut out = AtCabiBuffer {
        ptr: std::ptr::null_mut(),
        len: 0,
        capacity: 0,
    };
    let code = unsafe { at_cabi_prepare(prepare_input.as_ptr(), prepare_input.len(), &mut out) };
    assert_eq!(code, AT_CABI_OK);
    let req_out: String = unsafe {
        let bytes = std::slice::from_raw_parts(out.ptr, out.len);
        let s = String::from_utf8_lossy(bytes).into_owned();
        at_cabi_free(out);
        s
    };
    let req_v: serde_json::Value = serde_json::from_str(&req_out).unwrap();
    let request = req_v["request"].clone();

    // Simulated provider echoes the prepared text.
    let provider_text = request["preparedRuns"][0]["text"]
        .as_str()
        .unwrap()
        .to_string();
    let accept_input = json!({
        "response": {
            "requestId": "r1", "providerId": "ct2-opus", "modelRevision": "test-0",
            "segments": [{
                "id": "s1", "sourceRevision": 1,
                "textOrRuns": provider_text, "status": "OK"
            }]
        },
        "request": request,
        "originals": [segment_value],
        "mode": "REPLACE_TEXT"
    })
    .to_string();

    let mut out2 = AtCabiBuffer {
        ptr: std::ptr::null_mut(),
        len: 0,
        capacity: 0,
    };
    let code2 = unsafe { at_cabi_accept(accept_input.as_ptr(), accept_input.len(), &mut out2) };
    assert_eq!(code2, AT_CABI_OK);
    let plans: String = unsafe {
        let bytes = std::slice::from_raw_parts(out2.ptr, out2.len);
        let s = String::from_utf8_lossy(bytes).into_owned();
        at_cabi_free(out2);
        s
    };
    let v: serde_json::Value = serde_json::from_str(&plans).unwrap();
    let runs = v["plans"][0]["runs"].as_array().unwrap();
    let joined: String = runs.iter().map(|r| r["text"].as_str().unwrap()).collect();
    assert_eq!(joined, "See https://example.com/docs for details.");
    let protected: Vec<&serde_json::Value> =
        runs.iter().filter(|r| r["isProtected"] == true).collect();
    assert_eq!(protected.len(), 1);
    assert_eq!(protected[0]["text"], "https://example.com/docs");
}
