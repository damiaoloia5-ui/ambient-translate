//! C ABI binding for the translation core.
//!
//! Contract (docs/03): explicit UTF-8 buffers with explicit free;
//! no panic ever crosses the FFI boundary. Results are NUL-terminated
//! UTF-8 JSON (JSON escapes any interior NUL, so the terminator is
//! unambiguous). Callers free with [`at_cabi_free`].
//!
//! Error convention: functions return `AT_CABI_OK(0)` / `AT_CABI_ERR(1)`
//! and write a JSON envelope `{"ok":bool,...}` into the result buffer.

#![allow(clippy::missing_safety_doc)]

use std::alloc::{alloc, dealloc, Layout};
use std::panic::{catch_unwind, AssertUnwindSafe};

use translation_core::contract::errors::SegmentError;

#[repr(C)]
pub struct AtCabiBuffer {
    pub ptr: *mut u8,
    pub len: usize,      // payload bytes, not counting NUL
    pub capacity: usize, // total allocation including NUL
}

pub const AT_CABI_OK: i32 = 0;
pub const AT_CABI_ERR: i32 = 1;
pub const AT_CABI_NULL: i32 = 2;

fn alloc_buffer(payload: &[u8]) -> AtCabiBuffer {
    let cap = payload.len() + 1;
    let layout = Layout::array::<u8>(cap).unwrap_or(Layout::from_size_align(1, 1).unwrap());
    let ptr = unsafe { alloc(layout) };
    if ptr.is_null() {
        return AtCabiBuffer {
            ptr: std::ptr::null_mut(),
            len: 0,
            capacity: 0,
        };
    }
    unsafe {
        std::ptr::copy_nonoverlapping(payload.as_ptr(), ptr, payload.len());
        *ptr.add(payload.len()) = 0; // NUL terminator
    }
    AtCabiBuffer {
        ptr,
        len: payload.len(),
        capacity: cap,
    }
}

/// # Safety
/// `buf` must come from one of the `at_cabi_*` entry points.
#[no_mangle]
pub unsafe extern "C" fn at_cabi_free(buf: AtCabiBuffer) {
    if buf.ptr.is_null() || buf.capacity == 0 {
        return;
    }
    if let Ok(layout) = Layout::array::<u8>(buf.capacity) {
        dealloc(buf.ptr, layout);
    }
}

fn to_error_payload(e: SegmentError) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({ "ok": false, "error": e }))
        .unwrap_or_else(|_| br#"{"ok":false}"#.to_vec())
}

fn guarded(f: impl FnOnce() -> Result<Vec<u8>, SegmentError>) -> (AtCabiBuffer, i32) {
    let result = catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| {
        Err(SegmentError::Serialization {
            detail: "panic inside C ABI boundary".into(),
        })
    });
    match result {
        Ok(bytes) => (alloc_buffer(&bytes), AT_CABI_OK),
        Err(e) => (alloc_buffer(&to_error_payload(e)), AT_CABI_ERR),
    }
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
pub unsafe extern "C" fn at_cabi_analyze(
    input: *const u8,
    len: usize,
    out: *mut AtCabiBuffer,
) -> i32 {
    let (buf, code) = guarded(|| {
        let seg: translation_core::TranslationSegment = parse_json(input, len)?;
        let report = translation_core::analyze(&seg)?;
        serde_json::to_vec(&serde_json::json!({ "ok": true, "report": report })).map_err(|e| {
            SegmentError::Serialization {
                detail: e.to_string(),
            }
        })
    });
    if !out.is_null() {
        *out = buf;
    }
    code
}

/// # Safety
/// `input` must be valid for reads of `len` bytes; `out` valid for writes.
#[no_mangle]
pub unsafe extern "C" fn at_cabi_prepare(
    input: *const u8,
    len: usize,
    out: *mut AtCabiBuffer,
) -> i32 {
    let (buf, code) = guarded(|| {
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
    });
    if !out.is_null() {
        *out = buf;
    }
    code
}

/// # Safety
/// `input` must be valid for reads of `len` bytes; `out` valid for writes.
#[no_mangle]
pub unsafe extern "C" fn at_cabi_accept(
    input: *const u8,
    len: usize,
    out: *mut AtCabiBuffer,
) -> i32 {
    let (buf, code) = guarded(|| {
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
    });
    if !out.is_null() {
        *out = buf;
    }
    code
}
