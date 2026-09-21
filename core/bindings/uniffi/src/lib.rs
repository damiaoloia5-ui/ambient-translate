//! UniFFI synchronous facade over the shared core (docs/03: Android
//! Kotlin / iOS Swift use a UniFFI sync facade; long-running inference
//! never crosses an FFI callback — platforms run providers in their own
//! task/coroutine and feed responses back through these entry points).

uniffi::setup_scaffolding!();

use std::sync::atomic::Ordering;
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

    // ------------------------------------------------------------------
    // SentencePiece tokenizer (P8 mobile NMT): ID-level parity with the
    // desktop pipeline is a hard requirement (docs/12); the SAME pure
    // Rust spm implementation runs on both sides.
    // ------------------------------------------------------------------

    /// Load a SentencePiece model from bytes (source.spm / target.spm).
    /// Returns a handle, or 0 on failure (UniFFI has no String error).
    pub fn spm_load(&self, model_bytes: Vec<u8>) -> u64 {
    let Ok(model) = spm::UnigramModel::load(&model_bytes) else {
            return 0;
        };
        let id = NEXT_SPM.fetch_add(1, Ordering::SeqCst);
        SPM_STORE.lock().unwrap().insert(id, model);
        id
    }

    /// Encode text to SentencePiece ids. `with_eos` appends </s>
    /// (Marian source convention).
    pub fn spm_encode(&self, handle: u64, text: String, with_eos: bool) -> Vec<u32> {
        let store = SPM_STORE.lock().unwrap();
        match store.get(&handle) {
            Some(m) => m.encode(&text, with_eos),
            None => Vec::new(),
        }
    }

    /// Decode ids back to text.
    pub fn spm_decode(&self, handle: u64, ids: Vec<u32>) -> String {
        let store = SPM_STORE.lock().unwrap();
        match store.get(&handle) {
            Some(m) => m.decode(&ids).unwrap_or_default(),
            None => String::new(),
        }
    }

    /// Vocab size + special ids for tokenizer parity probes.
    pub fn spm_info(&self, handle: u64) -> String {
        let store = SPM_STORE.lock().unwrap();
        match store.get(&handle) {
            Some(m) => serde_json::json!({
                "vocabSize": m.vocab_size(),
                "unkId": m.unk_id(),
                "eosId": m.eos_id(),
            })
            .to_string(),
            None => r#"{"error":"bad handle"}"#.to_string(),
        }
    }

    /// Encode text to SentencePiece PIECE STRINGS (no EOS). Mobile NMT
    /// maps pieces through the model's vocab.json — spm ids are NOT
    /// Marian vocab ids.
    pub fn spm_encode_pieces(&self, handle: u64, text: String) -> Vec<String> {
        let store = SPM_STORE.lock().unwrap();
        match store.get(&handle) {
            Some(m) => m
                .encode(&text, false)
                .into_iter()
                .filter_map(|id| m.piece(id).ok().map(|s| s.to_string()))
                .collect(),
            None => Vec::new(),
        }
    }

    /// Fold opus-mt greedy repetition loops on translated text
    /// (shared-core fold_repetition; same behavior as the desktop
    /// broker).
    pub fn fold_repetition(&self, text: String) -> String {
        translation_core::pipeline::tokens::fold_repetition(&text)
    }

    /// Release a loaded tokenizer.
    pub fn spm_free(&self, handle: u64) {
        SPM_STORE.lock().unwrap().remove(&handle);
    }
}

static NEXT_SPM: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
static SPM_STORE: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<u64, spm::UnigramModel>>,
> = std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashMap::new()));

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
