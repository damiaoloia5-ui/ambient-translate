//! UniFFI synchronous facade over the shared core (docs/03: Android
//! Kotlin / iOS Swift use a UniFFI sync facade; long-running inference
//! never crosses an FFI callback — platforms run providers in their own
//! task/coroutine and feed responses back through these entry points).

uniffi::setup_scaffolding!();

use std::sync::Arc;

#[derive(uniffi::Object)]
pub struct AmbientCore;

#[uniffi::export]
impl AmbientCore {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(AmbientCore)
    }

    /// Validate + analyze one segment (JSON in / JSON envelope out).
    pub fn analyze_json(&self, segment_json: String) -> String {
        match serde_json::from_str(&segment_json) {
            Ok(seg) => match translation_core::analyze(&seg) {
                Ok(report) => envelope_ok(&serde_json::json!({ "report": report })),
                Err(e) => envelope_err(&e),
            },
            Err(e) => envelope_err(&translation_core::SegmentError::Serialization {
                detail: e.to_string(),
            }),
        }
    }

    /// Prepare a request from segments + capabilities.
    pub fn prepare_json(&self, input_json: String) -> String {
        #[derive(serde::Deserialize)]
        struct PrepareInput {
            #[serde(rename = "requestId")]
            request_id: String,
            #[serde(rename = "profileId")]
            profile_id: String,
            segments: Vec<translation_core::TranslationSegment>,
            capabilities: translation_core::ProviderCapabilities,
            #[serde(rename = "glossarySnapshotId")]
            glossary_snapshot_id: String,
            #[serde(rename = "deadlineMonoMs", default)]
            deadline_mono_ms: u64,
            #[serde(rename = "policyVersion", default)]
            policy_version: String,
        }
        match serde_json::from_str::<PrepareInput>(&input_json) {
            Ok(input) => match translation_core::prepare(
                &input.request_id,
                &input.profile_id,
                &input.segments,
                &input.capabilities,
                &input.glossary_snapshot_id,
                input.deadline_mono_ms,
                &input.policy_version,
            ) {
                Ok(req) => envelope_ok(&serde_json::json!({ "request": req })),
                Err(e) => envelope_err(&e),
            },
            Err(e) => envelope_err(&translation_core::SegmentError::Serialization {
                detail: e.to_string(),
            }),
        }
    }

    /// Accept a provider response and produce render plans.
    pub fn accept_json(&self, input_json: String) -> String {
        #[derive(serde::Deserialize)]
        struct AcceptInput {
            response: translation_core::TranslationResponse,
            request: translation_core::TranslationRequest,
            originals: Vec<translation_core::TranslationSegment>,
            #[serde(default = "default_mode")]
            mode: translation_core::RenderMode,
        }
        fn default_mode() -> translation_core::RenderMode {
            translation_core::RenderMode::ReplaceText
        }
        match serde_json::from_str::<AcceptInput>(&input_json) {
            Ok(input) => match translation_core::accept(
                &input.response,
                &input.request,
                &input.originals,
                input.mode,
            ) {
                Ok(plans) => envelope_ok(&serde_json::json!({ "plans": plans })),
                Err(e) => envelope_err(&e),
            },
            Err(e) => envelope_err(&translation_core::SegmentError::Serialization {
                detail: e.to_string(),
            }),
        }
    }

    /// Contract version exposed to mobile diagnostics.
    pub fn contract_version(&self) -> String {
        translation_core::contract::CONTRACT_SCHEMA_VERSION.to_string()
    }
}

fn envelope_ok(payload: &serde_json::Value) -> String {
    let mut obj = serde_json::Map::new();
    obj.insert("ok".into(), serde_json::Value::Bool(true));
    if let serde_json::Value::Object(map) = payload {
        for (k, v) in map {
            obj.insert(k.clone(), v.clone());
        }
    }
    serde_json::Value::Object(obj).to_string()
}

fn envelope_err(e: &translation_core::SegmentError) -> String {
    serde_json::json!({ "ok": false, "error": e }).to_string()
}
