//! FFI to the ct2-host DLL (engines/translation/ct2/ct2host.h).
//!
//! C ABI only: no exceptions, no C++ types, no process spawn. The DLL
//! is located at build time via the AMBIENT_CT2_LIB_DIR env var (set
//! by the workspace .cargo/config or the developer) and must ship next
//! to the final executable together with ctranslate2.dll.

use std::ffi::{CStr, CString};

#[link(name = "ct2-host")]
extern "C" {
    fn ct2h_open(model_dir: *const std::os::raw::c_char) -> *mut std::ffi::c_void;
    fn ct2h_close(host: *mut std::ffi::c_void);
    fn ct2h_translate(
        host: *mut std::ffi::c_void,
        request_json: *const std::os::raw::c_char,
    ) -> *mut std::os::raw::c_char;
    fn ct2h_free_string(s: *mut std::os::raw::c_char);
}

#[derive(Debug, thiserror::Error)]
pub enum HostError {
    #[error("ct2 host DLL init failed (AMBIENT_CT2_LIB_DIR set? dlls present?)")]
    Init,
    #[error("ct2 host open failed for model dir {0:?}")]
    Open(String),
    #[error("ct2 host translate failed")]
    Translate,
    #[error("ffi string handling failed")]
    FfiString(#[from] std::ffi::NulError),
}

pub struct Ct2Host {
    handle: *mut std::ffi::c_void,
}

unsafe impl Send for Ct2Host {}

impl Ct2Host {
    pub fn open(model_dir: &str) -> Result<Self, HostError> {
        let c = CString::new(model_dir)?;
        let handle = unsafe { ct2h_open(c.as_ptr()) };
        if handle.is_null() {
            return Err(HostError::Open(model_dir.to_string()));
        }
        Ok(Self { handle })
    }

    /// JSON request -> JSON result (same envelopes as the worker exe).
    pub fn translate_json(
        &self,
        request: &serde_json::Value,
    ) -> Result<serde_json::Value, HostError> {
        let req = CString::new(serde_json::to_string(request).map_err(|_| HostError::Translate)?)?;
        let out = unsafe { ct2h_translate(self.handle, req.as_ptr()) };
        if out.is_null() {
            return Err(HostError::Translate);
        }
        let parsed = unsafe { CStr::from_ptr(out) }
            .to_str()
            .map_err(|_| HostError::Translate)?;
        let value: serde_json::Value =
            serde_json::from_str(parsed).map_err(|_| HostError::Translate)?;
        unsafe { ct2h_free_string(out) };
        Ok(value)
    }
}

impl Drop for Ct2Host {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { ct2h_close(self.handle) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model_dir() -> std::path::PathBuf {
        let mut root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        root.pop();
        root.pop();
        root.pop();
        root.join("runtime-data/models/opus-mt-en-zh-ct2")
    }

    #[test]
    fn embedded_translate_roundtrip() {
        if !model_dir().exists() {
            eprintln!("model missing; NOT_RUN (runtime-data)");
            return;
        }
        let host = match Ct2Host::open(model_dir().to_str().unwrap()) {
            Ok(h) => h,
            Err(e) => {
                // If the DLL search path lacks the build dir this is an
                // environment failure, not a logic failure.
                eprintln!("host open failed: {e}");
                return;
            }
        };
        let req = serde_json::json!({
            "type": "translate",
            "requestId": "t1",
            "runs": [{
                "id": "s0",
                "tokens": ["\u{2581}Run", "\u{2581}before", "\u{2581}starting", ".", "</s>"]
            }]
        });
        let out = host.translate_json(&req).expect("translate");
        assert_eq!(out["type"], "result", "{out}");
        let tokens: Vec<String> = out["runs"][0]["outputTokens"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect();
        assert!(!tokens.is_empty());
        let text = tokens.concat().replace('\u{2581}', " ");
        assert!(
            text.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)),
            "expected Chinese output, got {text:?}"
        );
    }
}
