//! WASM binding for the translation core.
//!
//! Exposes a buffer-based C ABI (no wasm-bindgen dependency so the same
//! code compiles for any host tooling): `analyze_json` /
//! `prepare_json` / `accept_json` take a length-prefixed UTF-8 JSON
//! buffer and return a length-prefixed result buffer. Panics are caught
//! at the boundary and converted into error JSON — a panic never
//! crosses into the embedder.
//!
//! Buffer layout: `[u32 LE length][payload bytes]`.

#![allow(clippy::missing_safety_doc)]

use std::alloc::{dealloc, Layout};
use std::panic::{catch_unwind, AssertUnwindSafe};

use translation_core::contract::errors::SegmentError;

mod raw {
    use super::*;

    pub fn alloc(len: usize) -> *mut u8 {
        if len == 0 {
            return std::ptr::null_mut();
        }
        let layout = match Layout::array::<u8>(len) {
            Ok(l) => l,
            Err(_) => return std::ptr::null_mut(),
        };
        unsafe { std::alloc::alloc(layout) }
    }

    /// # Safety
    /// `ptr` must have been returned by `alloc` with the same `len`.
    pub unsafe fn free(ptr: *mut u8, len: usize) {
        if ptr.is_null() || len == 0 {
            return;
        }
        if let Ok(layout) = Layout::array::<u8>(len) {
            dealloc(ptr, layout);
        }
    }

    pub fn write_out(payload: &[u8]) -> *mut u8 {
        let total = 4 + payload.len();
        let buf = alloc(total);
        if buf.is_null() {
            return std::ptr::null_mut();
        }
        unsafe {
            let len_bytes = (payload.len() as u32).to_le_bytes();
            std::ptr::copy_nonoverlapping(len_bytes.as_ptr(), buf, 4);
            std::ptr::copy_nonoverlapping(payload.as_ptr(), buf.add(4), payload.len());
        }
        buf
    }
}

fn to_error_json(e: SegmentError) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({ "ok": false, "error": e }))
        .unwrap_or_else(|_| br#"{"ok":false}"#.to_vec())
}

fn guarded(f: impl FnOnce() -> Result<Vec<u8>, SegmentError>) -> *mut u8 {
    let result = catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| {
        Err(SegmentError::Serialization {
            detail: "panic inside wasm boundary".into(),
        })
    });
    let payload = match result {
        Ok(bytes) => bytes,
        Err(e) => to_error_json(e),
    };
    raw::write_out(&payload)
}

fn parse_json<T: serde::de::DeserializeOwned>(
    input: *const u8,
    len: usize,
) -> Result<T, SegmentError> {
    if input.is_null() {
        return Err(SegmentError::InvalidSegment {
            field: "input".into(),
            detail: "null pointer".into(),
        });
    }
    let slice = unsafe { std::slice::from_raw_parts(input, len) };
    serde_json::from_slice(slice).map_err(|e| SegmentError::Serialization {
        detail: e.to_string(),
    })
}

#[no_mangle]
pub extern "C" fn at_wasm_alloc(len: usize) -> *mut u8 {
    raw::alloc(len)
}

/// # Safety
/// Caller must pass a pointer from `at_wasm_alloc` with matching len.
#[no_mangle]
pub unsafe extern "C" fn at_wasm_free(ptr: *mut u8, len: usize) {
    raw::free(ptr, len)
}

/// # Safety
/// `input` must be valid for reads of `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn at_wasm_analyze(input: *const u8, len: usize) -> *mut u8 {
    guarded(|| {
        let seg = parse_json(input, len)?;
        let report = translation_core::analyze(&seg)?;
        serde_json::to_vec(&serde_json::json!({ "ok": true, "report": report })).map_err(|e| {
            SegmentError::Serialization {
                detail: e.to_string(),
            }
        })
    })
}

/// Input: `{ "requestId": "...", "profileId": "...", "segments": [...],
///          "capabilities": {...}, "glossarySnapshotId": "...",
///          "deadlineMonoMs": 0, "policyVersion": "..." }`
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
    #[serde(rename = "policyVersion", default = "default_policy")]
    policy_version: String,
}

fn default_policy() -> String {
    "pv1".into()
}

/// # Safety
/// `input` must be valid for reads of `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn at_wasm_prepare(input: *const u8, len: usize) -> *mut u8 {
    guarded(|| {
        let input: PrepareInput = parse_json(input, len)?;
        let req = translation_core::prepare(
            &input.request_id,
            &input.profile_id,
            &input.segments,
            &input.capabilities,
            &input.glossary_snapshot_id,
            input.deadline_mono_ms,
            &input.policy_version,
        )?;
        serde_json::to_vec(&serde_json::json!({ "ok": true, "request": req })).map_err(|e| {
            SegmentError::Serialization {
                detail: e.to_string(),
            }
        })
    })
}

/// Input: `{ "response": {...}, "request": {...}, "originals": [...], "mode": "REPLACE_TEXT" }`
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

/// # Safety
/// `input` must be valid for reads of `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn at_wasm_accept(input: *const u8, len: usize) -> *mut u8 {
    guarded(|| {
        let input: AcceptInput = parse_json(input, len)?;
        let plans = translation_core::accept(
            &input.response,
            &input.request,
            &input.originals,
            input.mode,
        )?;
        serde_json::to_vec(&serde_json::json!({ "ok": true, "plans": plans })).map_err(|e| {
            SegmentError::Serialization {
                detail: e.to_string(),
            }
        })
    })
}

/// Host-side helper mirroring the length-prefix layout for tests.
/// # Safety
/// Pointer must come from one of the `at_wasm_*` calls.
#[no_mangle]
pub unsafe extern "C" fn at_wasm_result_len(ptr: *const u8) -> usize {
    if ptr.is_null() {
        return 0;
    }
    let slice = std::slice::from_raw_parts(ptr, 4);
    u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]) as usize
}

/// # Safety
/// Pointer must come from one of the `at_wasm_*` calls; returned slice
/// borrows the allocation.
#[no_mangle]
pub unsafe extern "C" fn at_wasm_result_ptr(ptr: *const u8) -> *const u8 {
    if ptr.is_null() {
        return std::ptr::null();
    }
    ptr.add(4)
}
