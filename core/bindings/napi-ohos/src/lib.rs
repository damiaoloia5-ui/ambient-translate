//! Node-API (NAPI) facade over the shared core for HarmonyOS NEXT
//! (docs/03 parity with the UniFFI facade used by Android/iOS: the
//! SAME JSON envelopes; ArkTS is the caller). Hand-written glue over
//! the node-api C surface — the napi_* symbols are provided by the
//! ArkTS runtime (libace_napi) that dlopens this library, so they are
//! left undefined here and resolved at load time.
//!
//! Long-running inference never crosses this FFI: the caller feeds
//! whole requests and receives whole responses.
//!
//! Divergences from the UniFFI facade (pragmatic NAPI shape, same
//! semantics): spm_load takes a SANDBOX FILE PATH instead of raw
//! bytes (ArkTS copies the rawfile there first), and numeric handles
//! travel as JS numbers.

#![allow(non_camel_case_types)]

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

type napi_env = *mut c_void;
type napi_value = *mut c_void;
type napi_callback_info = *mut c_void;
type napi_callback = Option<unsafe extern "C" fn(napi_env, napi_callback_info) -> napi_value>;

#[repr(C)]
struct napi_module {
    nm_version: i32,
    nm_flags: u32,
    nm_filename: *const u8,
    nm_register_func: Option<unsafe extern "C" fn(napi_env, napi_value) -> napi_value>,
    nm_modname: *const u8,
    nm_priv: *const u8,
    reserved: [*mut c_void; 4],
}

unsafe extern "C" {
    fn napi_module_register(mod_: *mut napi_module);
    // libhilog_ndk.z.so diagnostics (dev-time visibility).
    fn OH_LOG_Print(
        t: i32, level: i32, domain: u32, tag: *const u8, fmt: *const u8, ...
    ) -> i32;
    fn napi_set_named_property(
        env: napi_env, object: napi_value, name: *const u8, value: napi_value,
    ) -> i32;
    fn napi_create_function(
        env: napi_env, name: *const u8, len: usize, cb: napi_callback,
        data: *mut c_void, result: *mut napi_value,
    ) -> i32;
    fn napi_get_cb_info(
        env: napi_env, info: napi_callback_info, argc: *mut usize,
        argv: *mut napi_value, this_arg: *mut napi_value, data: *mut *mut c_void,
    ) -> i32;
    fn napi_create_string_utf8(
        env: napi_env, s: *const u8, len: usize, result: *mut napi_value,
    ) -> i32;
    fn napi_get_value_string_utf8(
        env: napi_env, value: napi_value, buf: *mut u8, bufsize: usize,
        result: *mut usize,
    ) -> i32;
    fn napi_create_double(env: napi_env, v: f64, result: *mut napi_value) -> i32;
    fn napi_get_value_double(env: napi_env, value: napi_value, result: *mut f64) -> i32;
    fn napi_get_value_bool(env: napi_env, value: napi_value, result: *mut bool) -> i32;
    fn napi_create_array_with_length(
        env: napi_env, len: usize, result: *mut napi_value,
    ) -> i32;
    fn napi_get_array_length(env: napi_env, value: napi_value, result: *mut u32) -> i32;
    fn napi_get_element(
        env: napi_env, value: napi_value, index: u32, result: *mut napi_value,
    ) -> i32;
    fn napi_set_element(
        env: napi_env, object: napi_value, index: u32, value: napi_value,
    ) -> i32;
    fn napi_throw_error(env: napi_env, code: *const u8, msg: *const u8) -> i32;
    fn napi_get_undefined(env: napi_env, result: *mut napi_value) -> i32;
}

// ---- core state (mirrors the uniffi facade) ----

static SPM_NEXT: AtomicU64 = AtomicU64::new(1);
static SPM_STORE: LazyLock<Mutex<HashMap<u64, spm::UnigramModel>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

// ---- napi helpers ----

fn arg_string(env: napi_env, v: napi_value, out: &mut String) -> bool {
    unsafe {
        let mut len: usize = 0;
        if napi_get_value_string_utf8(env, v, std::ptr::null_mut(), 0, &mut len) != 0 {
            return false;
        }
        let mut buf = vec![0u8; len + 1];
        if napi_get_value_string_utf8(env, v, buf.as_mut_ptr(), buf.len(), std::ptr::null_mut())
            != 0
        {
            return false;
        }
        buf.truncate(len);
        *out = String::from_utf8_lossy(&buf).into_owned();
        true
    }
}

fn ret_string(env: napi_env, s: &str) -> napi_value {
    unsafe {
        let mut out: napi_value = std::ptr::null_mut();
        napi_create_string_utf8(env, s.as_ptr(), s.len(), &mut out);
        out
    }
}

fn ret_undefined(env: napi_env) -> napi_value {
    unsafe {
        let mut out: napi_value = std::ptr::null_mut();
        napi_get_undefined(env, &mut out);
        out
    }
}

fn ret_double(env: napi_env, v: f64) -> napi_value {
    unsafe {
        let mut out: napi_value = std::ptr::null_mut();
        napi_create_double(env, v, &mut out);
        out
    }
}

fn arg1_string(env: napi_env, info: napi_callback_info) -> Option<String> {
    unsafe {
        let mut argc: usize = 1;
        let mut argv: [napi_value; 1] = [std::ptr::null_mut(); 1];
        if napi_get_cb_info(
            env, info, &mut argc, argv.as_mut_ptr(),
            std::ptr::null_mut(), std::ptr::null_mut(),
        ) != 0
            || argc < 1
        {
            return None;
        }
        let mut s = String::new();
        if !arg_string(env, argv[0], &mut s) {
            return None;
        }
        Some(s)
    }
}

/// Args: (handle: number, text: string, withEos: boolean).
fn args_spm_text(env: napi_env, info: napi_callback_info) -> Option<(u64, String, bool)> {
    unsafe {
        let mut argc: usize = 3;
        let mut argv: [napi_value; 3] = [std::ptr::null_mut(); 3];
        if napi_get_cb_info(
            env, info, &mut argc, argv.as_mut_ptr(),
            std::ptr::null_mut(), std::ptr::null_mut(),
        ) != 0
            || argc < 3
        {
            return None;
        }
        let mut h: f64 = 0.0;
        let mut eos = false;
        let mut text = String::new();
        if napi_get_value_double(env, argv[0], &mut h) != 0
            || !arg_string(env, argv[1], &mut text)
            || napi_get_value_bool(env, argv[2], &mut eos) != 0
        {
            return None;
        }
        Some((h as u64, text, eos))
    }
}

/// Args: (handle: number).
fn arg_handle(env: napi_env, info: napi_callback_info) -> Option<u64> {
    unsafe {
        let mut argc: usize = 1;
        let mut argv: [napi_value; 1] = [std::ptr::null_mut(); 1];
        if napi_get_cb_info(
            env, info, &mut argc, argv.as_mut_ptr(),
            std::ptr::null_mut(), std::ptr::null_mut(),
        ) != 0
            || argc < 1
        {
            return None;
        }
        let mut h: f64 = 0.0;
        if napi_get_value_double(env, argv[0], &mut h) != 0 {
            return None;
        }
        Some(h as u64)
    }
}

fn throw(env: napi_env, msg: &str) -> napi_value {
    unsafe {
        let mut c = msg.to_owned().into_bytes();
        c.push(0);
        napi_throw_error(env, std::ptr::null(), c.as_ptr());
        ret_undefined(env)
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

fn envelope_err(detail: String) -> String {
    serde_json::json!({ "ok": false, "error": detail }).to_string()
}

// ---- exported functions (same envelopes as the UniFFI facade) ----

unsafe extern "C" fn js_version(env: napi_env, _i: napi_callback_info) -> napi_value {
    ret_string(env, env!("CARGO_PKG_VERSION"))
}

unsafe extern "C" fn js_contract_version(env: napi_env, _i: napi_callback_info) -> napi_value {
    ret_string(
        env,
        translation_core::contract::CONTRACT_SCHEMA_VERSION,
    )
}

unsafe extern "C" fn js_analyze_json(env: napi_env, info: napi_callback_info) -> napi_value {
    let Some(segment_json) = arg1_string(env, info) else {
        return throw(env, "analyzeJson(segmentJson: string)");
    };
    match serde_json::from_str(&segment_json) {
        Ok(seg) => match translation_core::analyze(&seg) {
            Ok(report) => ret_string(env, &envelope_ok(&serde_json::json!({ "report": report }))),
            Err(e) => ret_string(env, &envelope_err(e.to_string())),
        },
        Err(e) => ret_string(env, &envelope_err(e.to_string())),
    }
}

unsafe extern "C" fn js_prepare_json(env: napi_env, info: napi_callback_info) -> napi_value {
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
    let Some(input_json) = arg1_string(env, info) else {
        return throw(env, "prepareJson(inputJson: string)");
    };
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
            Ok(req) => ret_string(env, &envelope_ok(&serde_json::json!({ "request": req }))),
            Err(e) => ret_string(env, &envelope_err(e.to_string())),
        },
        Err(e) => ret_string(env, &envelope_err(e.to_string())),
    }
}

unsafe extern "C" fn js_accept_json(env: napi_env, info: napi_callback_info) -> napi_value {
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
    let Some(input_json) = arg1_string(env, info) else {
        return throw(env, "acceptJson(inputJson: string)");
    };
    match serde_json::from_str::<AcceptInput>(&input_json) {
        Ok(input) => {
            match translation_core::accept(
                &input.response,
                &input.request,
                &input.originals,
                input.mode,
            ) {
                Ok(plans) => {
                    ret_string(env, &envelope_ok(&serde_json::json!({ "plans": plans })))
                }
                Err(e) => ret_string(env, &envelope_err(e.to_string())),
            }
        }
        Err(e) => ret_string(env, &envelope_err(e.to_string())),
    }
}

unsafe extern "C" fn js_fold_repetition(env: napi_env, info: napi_callback_info) -> napi_value {
    let Some(text) = arg1_string(env, info) else {
        return throw(env, "foldRepetition(text: string)");
    };
    ret_string(env, &translation_core::pipeline::tokens::fold_repetition(&text))
}

// spm handle functions ------------------------------------------------

unsafe extern "C" fn js_spm_load(env: napi_env, info: napi_callback_info) -> napi_value {
    // Sandbox path variant of the uniffi bytes API; 0 = failure
    // (same contract as the facade — no exception).
    let Some(path) = arg1_string(env, info) else {
        return ret_double(env, 0.0);
    };
    let Ok(bytes) = std::fs::read(&path) else {
        return ret_double(env, 0.0);
    };
    let Ok(model) = spm::UnigramModel::load(&bytes) else {
        return ret_double(env, 0.0);
    };
    let id = SPM_NEXT.fetch_add(1, Ordering::SeqCst);
    SPM_STORE.lock().unwrap().insert(id, model);
    ret_double(env, id as f64)
}

unsafe extern "C" fn js_spm_encode(env: napi_env, info: napi_callback_info) -> napi_value {
    let Some((h, text, eos)) = args_spm_text(env, info) else {
        return throw(env, "spmEncode(handle, text, withEos)");
    };
    let store = SPM_STORE.lock().unwrap();
    let Some(m) = store.get(&h) else {
        return throw(env, "spm model not loaded");
    };
    let ids = m.encode(&text, eos);
    drop(store);
    let mut arr: napi_value = std::ptr::null_mut();
    napi_create_array_with_length(env, ids.len(), &mut arr);
    for (i, id) in ids.iter().enumerate() {
        napi_set_element(env, arr, i as u32, ret_double(env, *id as f64));
    }
    arr
}

unsafe extern "C" fn js_spm_encode_pieces(env: napi_env, info: napi_callback_info) -> napi_value {
    // spm ids are NOT Marian vocab ids (docs/12): the mobile NMT maps
    // PIECE STRINGS through vocab.json — same call as Android.
    let Some((h, text, _eos)) = args_spm_text(env, info) else {
        return throw(env, "spmEncodePieces(handle, text, unused)");
    };
    let store = SPM_STORE.lock().unwrap();
    let Some(m) = store.get(&h) else {
        return throw(env, "spm model not loaded");
    };
    let pieces: Vec<String> = m
        .encode(&text, false)
        .into_iter()
        .filter_map(|id| m.piece(id).ok().map(|s| s.to_string()))
        .collect();
    drop(store);
    let mut arr: napi_value = std::ptr::null_mut();
    napi_create_array_with_length(env, pieces.len(), &mut arr);
    for (i, p) in pieces.iter().enumerate() {
        napi_set_element(env, arr, i as u32, ret_string(env, p));
    }
    arr
}

unsafe extern "C" fn js_spm_decode(env: napi_env, info: napi_callback_info) -> napi_value {
    // (handle, ids[]) -> string ("" on error, like the facade).
    let Some(h) = arg_handle(env, info) else {
        return throw(env, "spmDecode(handle, ids)");
    };
    let mut argc: usize = 2;
    let mut argv: [napi_value; 2] = [std::ptr::null_mut(); 2];
    if napi_get_cb_info(
        env, info, &mut argc, argv.as_mut_ptr(), std::ptr::null_mut(),
        std::ptr::null_mut(),
    ) != 0
        || argc < 2
    {
        return throw(env, "spmDecode(handle, ids)");
    }
    let mut len: u32 = 0;
    if napi_get_array_length(env, argv[1], &mut len) != 0 {
        return throw(env, "spmDecode(handle, ids)");
    }
    let mut ids = Vec::with_capacity(len as usize);
    for i in 0..len {
        let mut el: napi_value = std::ptr::null_mut();
        let mut id: f64 = 0.0;
        if napi_get_element(env, argv[1], i, &mut el) != 0
            || napi_get_value_double(env, el, &mut id) != 0
        {
            return throw(env, "spmDecode(handle, ids)");
        }
        ids.push(id as u32);
    }
    let store = SPM_STORE.lock().unwrap();
    let out = match store.get(&h) {
        Some(m) => m.decode(&ids).unwrap_or_default(),
        None => String::new(),
    };
    ret_string(env, &out)
}

unsafe extern "C" fn js_spm_info(env: napi_env, info: napi_callback_info) -> napi_value {
    let Some(h) = arg_handle(env, info) else {
        return throw(env, "spmInfo(handle)");
    };
    let store = SPM_STORE.lock().unwrap();
    let json = match store.get(&h) {
        Some(m) => serde_json::json!({
            "vocabSize": m.vocab_size(),
            "unkId": m.unk_id(),
            "eosId": m.eos_id(),
        })
        .to_string(),
        None => r#"{"error":"bad handle"}"#.to_string(),
    };
    ret_string(env, &json)
}

unsafe extern "C" fn js_spm_free(env: napi_env, info: napi_callback_info) -> napi_value {
    let Some(h) = arg_handle(env, info) else {
        return throw(env, "spmFree(handle)");
    };
    SPM_STORE.lock().unwrap().remove(&h);
    ret_undefined(env)
}


// ---- MindSpore Lite NDK direct path (libmindspore_lite_ndk.so) ----
// Bypasses the ArkTS binding entirely: if predict works here but not
// via @ohos.ai.mindSporeLite, the JS binding is the hang culprit and
// the native path becomes the product's inference line.

#[repr(C)]
struct AiTensorArray {
    handle_num: usize,
    handle_list: *mut *mut c_void,
}

unsafe extern "C" {
    fn OH_AI_ContextCreate() -> *mut c_void;
    fn OH_AI_ContextSetThreadNum(ctx: *mut c_void, n: i32);
    fn OH_AI_ContextSetThreadAffinityMode(ctx: *mut c_void, mode: i32);
    fn OH_AI_DeviceInfoCreate(dt: i32) -> *mut c_void;
    fn OH_AI_ContextAddDeviceInfo(ctx: *mut c_void, dev: *mut c_void);
    fn OH_AI_ModelCreate() -> *mut c_void;
    fn OH_AI_ModelBuildFromFile(
        m: *mut c_void, path: *const u8, model_type: i32, ctx: *mut c_void,
    ) -> i32;
    fn OH_AI_ModelPredict(
        m: *mut c_void, inputs: AiTensorArray, outputs: *mut AiTensorArray,
        before: *const c_void, after: *const c_void,
    ) -> i32;
    fn OH_AI_ModelGetInputs(m: *mut c_void) -> AiTensorArray;
    fn OH_AI_ModelGetOutputs(m: *mut c_void) -> AiTensorArray;
    fn OH_AI_TensorSetData(t: *mut c_void, data: *mut c_void);
    fn OH_AI_TensorGetDataSize(t: *mut c_void) -> usize;
    fn OH_AI_TensorGetElementNum(t: *mut c_void) -> i64;
    fn OH_AI_TensorGetData(t: *mut c_void) -> *const c_void;
    fn OH_AI_TensorGetDataType(t: *mut c_void) -> i32; // OH_AI_DataType
    fn OH_AI_ModelDestroy(m: *mut *mut c_void);
    fn OH_AI_ContextDestroy(c: *mut *mut c_void);
    fn OH_AI_TensorGetName(t: *mut c_void, len: *mut usize) -> *const u8;
}

// ---- on-device NMT engine (MindSpore C API line) ----
// Mirrors the desktop-verified padded protocol: left-aligned prefix,
// precomputed boolean mask conditions, cache-free greedy decoding.
// Models: nmt_enc64.ms / nmt_dec64.ms ([1,64] pinned surgical fp32).

const NMT_MAX_LEN: usize = 64;
const NMT_EOS: u32 = 0;
const NMT_START: u32 = 65000;

struct NmtState {
    ctx: *mut c_void,
    enc: *mut c_void,
    dec: *mut c_void,
    enc_in: Vec<*mut c_void>,
    dec_in: Vec<*mut c_void>,
    bufs: Vec<Vec<u8>>,
    spm: u64,
    piece_to_vocab: std::collections::HashMap<String, u32>,
    vocab_to_piece: Vec<String>,
}

// Raw C handles are process-global in the MindSpore C API; predict is
// serialized by the NMT mutex.
unsafe impl Send for NmtState {}

static NMT: std::sync::Mutex<Option<NmtState>> = std::sync::Mutex::new(None);

fn tensor_name(t: *mut c_void) -> String {
    unsafe {
        let mut len: usize = 0;
        let p = OH_AI_TensorGetName(t, &mut len);
        if p.is_null() || len == 0 {
            return String::new();
        }
        let bytes = std::slice::from_raw_parts(p, len);
        String::from_utf8_lossy(bytes).into_owned()
    }
}

/// Fill `tensor` with an i64-ish id array: writes int32 or int64
/// depending on the tensor's declared dtype (converter may lower).
unsafe fn set_ids_tensor(t: *mut c_void, ids: &[u32], total: usize) -> Vec<u8> {
    let dt = OH_AI_TensorGetDataType(t);
    let elem_bytes = OH_AI_TensorGetDataSize(t) / OH_AI_TensorGetElementNum(t).max(1) as usize;
    let _ = dt;
    let mut buf: Vec<u8> = match elem_bytes {
        8 => {
            let mut v = Vec::with_capacity(total * 8);
            for i in 0..total {
                v.extend_from_slice(&(ids.get(i).copied().unwrap_or(0) as i64).to_le_bytes());
            }
            v
        }
        _ => {
            let mut v = Vec::with_capacity(total * 4);
            for i in 0..total {
                v.extend_from_slice(&(ids.get(i).copied().unwrap_or(0) as i32).to_le_bytes());
            }
            v
        }
    };
    OH_AI_TensorSetData(t, buf.as_ptr() as *mut c_void);
    // grow to keep capacity owned (no-op move)
    buf.reserve(1);
    buf
}

unsafe fn set_bool_tensor(t: *mut c_void, cond: &[u8]) -> Vec<u8> {
    let mut buf = cond.to_vec();
    OH_AI_TensorSetData(t, buf.as_ptr() as *mut c_void);
    buf.reserve(1);
    buf
}

unsafe fn predict(m: *mut c_void, ins: &[*mut c_void], outs: &mut AiTensorArray) -> i32 {
    let arr = AiTensorArray {
        handle_num: ins.len(),
        handle_list: ins.as_ptr() as *mut *mut c_void,
    };
    OH_AI_ModelPredict(m, arr, outs, std::ptr::null(), std::ptr::null())
}

unsafe extern "C" fn js_nmt_init(env: napi_env, info: napi_callback_info) -> napi_value {
    // nmtInit(filesDir, threadNum) -> string ("" = ok, else error)
    let mut argc: usize = 2;
    let mut argv: [napi_value; 2] = [std::ptr::null_mut(); 2];
    if napi_get_cb_info(env, info, &mut argc, argv.as_mut_ptr(), std::ptr::null_mut(), std::ptr::null_mut()) != 0 || argc < 1 {
        return throw(env, "nmtInit(filesDir, threadNum)");
    }
    let mut dir = String::new();
    let mut threads: f64 = 2.0;
    if !arg_string(env, argv[0], &mut dir) {
        return throw(env, "nmtInit(filesDir, threadNum)");
    }
    if argc >= 2 {
        napi_get_value_double(env, argv[1], &mut threads);
    }
    let mut guard = NMT.lock().unwrap();
    if guard.is_some() {
        return ret_string(env, "already");
    }
    let enc_path = format!("{dir}/nmt_enc64.ms");
    let dec_path = format!("{dir}/nmt_dec64.ms");
    let spm_path = format!("{dir}/source.spm");
    let vocab_path = format!("{dir}/vocab.json");
    unsafe {
        let ctx = OH_AI_ContextCreate();
        OH_AI_ContextSetThreadNum(ctx, threads as i32);
        OH_AI_ContextSetThreadAffinityMode(ctx, 0);
        let dev = OH_AI_DeviceInfoCreate(0);
        OH_AI_ContextAddDeviceInfo(ctx, dev);
        let enc = OH_AI_ModelCreate();
        let mut cpath = enc_path.into_bytes();
        cpath.push(0);
        if OH_AI_ModelBuildFromFile(enc, cpath.as_ptr(), 0, ctx) != 0 {
            return ret_string(env, "enc build failed");
        }
        // A FRESH context per build: reusing one made the second
        // ModelBuildFromFile fail (each probe run used its own ctx).
        let ctx2 = OH_AI_ContextCreate();
        OH_AI_ContextSetThreadNum(ctx2, threads as i32);
        OH_AI_ContextSetThreadAffinityMode(ctx2, 0);
        let dev2 = OH_AI_DeviceInfoCreate(0);
        OH_AI_ContextAddDeviceInfo(ctx2, dev2);
        let dec = OH_AI_ModelCreate();
        let mut cpath = dec_path.into_bytes();
        cpath.push(0);
        if OH_AI_ModelBuildFromFile(dec, cpath.as_ptr(), 0, ctx2) != 0 {
            return ret_string(env, "dec build failed");
        }
        let Ok(spm_bytes) = std::fs::read(&spm_path) else {
            return ret_string(env, "spm unreadable");
        };
        let Ok(model) = spm::UnigramModel::load(&spm_bytes) else {
            return ret_string(env, "spm parse failed");
        };
        let spm_id = SPM_NEXT.fetch_add(1, Ordering::SeqCst);
        SPM_STORE.lock().unwrap().insert(spm_id, model);
        let Ok(vocab_raw) = std::fs::read(&vocab_path) else {
            return ret_string(env, "vocab unreadable");
        };
        let Ok(vj) = serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(&vocab_raw) else {
            return ret_string(env, "vocab parse failed");
        };
        let mut p2v = std::collections::HashMap::new();
        let mut id_max = 0u32;
        for (k, v) in &vj {
            if let Some(id) = v.as_u64() {
                if id <= u32::MAX as u64 {
                    p2v.insert(k.clone(), id as u32);
                    id_max = id_max.max(id as u32);
                }
            }
        }
        let mut v2p = vec!["<unk>".to_string(); id_max as usize + 1];
        for (k, v) in &p2v {
            v2p[*v as usize] = k.clone();
        }
        let enc_in: Vec<*mut c_void> = {
            let a = OH_AI_ModelGetInputs(enc);
            (0..a.handle_num).map(|i| *a.handle_list.add(i)).collect()
        };
        let dec_in: Vec<*mut c_void> = {
            let a = OH_AI_ModelGetInputs(dec);
            (0..a.handle_num).map(|i| *a.handle_list.add(i)).collect()
        };
        for (label, set) in [("enc", &enc_in), ("dec", &dec_in)] {
            for t in set.iter() {
                let dt = OH_AI_TensorGetDataType(*t);
                let sz = OH_AI_TensorGetDataSize(*t);
                let el = OH_AI_TensorGetElementNum(*t);
                hilog_diag(&format!("tensor {label} '{}' dt={dt} size={sz} elem={el}", tensor_name(*t)));
            }
        }
        *guard = Some(NmtState {
            ctx, enc, dec, enc_in, dec_in,
            bufs: Vec::new(),
            spm: spm_id,
            piece_to_vocab: p2v,
            vocab_to_piece: v2p,
        });
    }
    ret_string(env, "")
}

fn run_nmt_translate(text: &str) -> String {
    let mut guard = NMT.lock().unwrap();
    let Some(st) = guard.as_ref() else {
        return String::new();
    };
    let t0 = std::time::Instant::now();
    unsafe {
        // pieces -> vocab ids (+ EOS)
        let pieces: Vec<String> = {
            let store = SPM_STORE.lock().unwrap();
            let Some(m) = store.get(&st.spm) else {
                return String::new();
            };
            m.encode(&text, false)
                .into_iter()
                .filter_map(|id| m.piece(id).ok().map(|s| s.to_string()))
                .collect()
        };
        if pieces.is_empty() || pieces.len() + 1 > NMT_MAX_LEN {
            return String::new();
        }
        let unk = st.piece_to_vocab.get("<unk>").copied().unwrap_or(1);
        let mut src: Vec<u32> = pieces.iter().map(|p| st.piece_to_vocab.get(p).copied().unwrap_or(unk)).collect();
        src.push(NMT_EOS);
        let n = src.len();

        // .ms tensor NAMES are empty — classify by dtype+size profile
        // (from the init-time dump): enc [i32-64, i32-64, bool-4096];
        // dec [i32-64, f32-131072, i32-64, bool-4096, bool-4096].
        let profile = |t: *mut c_void| -> (i32, usize) {
            unsafe {
                (OH_AI_TensorGetDataType(t), OH_AI_TensorGetDataSize(t))
            }
        };
        let find_ids = |set: &[*mut c_void]| -> *mut c_void {
            set.iter().copied().find(|t| profile(*t).0 == 34 && profile(*t).1 == 256).unwrap_or(set[0])
        };
        let find_bools = |set: &[*mut c_void]| -> Vec<*mut c_void> {
            set.iter().copied().filter(|t| profile(*t).1 == 4096).collect()
        };
        let find_hidden = |set: &[*mut c_void]| -> *mut c_void {
            set.iter().copied().find(|t| profile(*t).0 == 43).unwrap_or(set[0])
        };
        let mut keep: Vec<Vec<u8>> = Vec::new();
        let range: Vec<u32> = (0..NMT_MAX_LEN as u32).collect();

        // ---- encoder ----
        let e_ints: Vec<*mut c_void> = st.enc_in.iter().copied().filter(|t| profile(*t).0 == 34 && profile(*t).1 == 256).collect();
        let e_ids = e_ints.first().copied().unwrap_or(st.enc_in[0]);
        let e_pos = e_ints.get(1).copied();
        let e_mask = find_bools(&st.enc_in).first().copied().unwrap_or(st.enc_in[0]);
        keep.push(set_ids_tensor(e_ids, &src, NMT_MAX_LEN));
        if let Some(p) = e_pos {
            keep.push(set_ids_tensor(p, &range, NMT_MAX_LEN));
        }
        let mut cond = vec![0u8; NMT_MAX_LEN * NMT_MAX_LEN];
        for q in 0..NMT_MAX_LEN {
            for k in 0..n {
                cond[q * NMT_MAX_LEN + k] = 1;
            }
        }
        keep.push(set_bool_tensor(e_mask, &cond));
        let mut outs = OH_AI_ModelGetOutputs(st.enc);
        let mut inputs: Vec<*mut c_void> = st.enc_in.clone();
        if predict(st.enc, &inputs, &mut outs) != 0 {
            hilog_diag("nmt: enc predict failed");
            return String::new();
        }
        let hidden_ptr = OH_AI_TensorGetData(*outs.handle_list) as *const f32;
        // [1, L, D] float32: per-row dim = elementNum / L (the old
        // byte-math divided once too often and fed the decoder a
        // 64-float "hidden" -> immediate EOS).
        let hidden_elems = OH_AI_TensorGetElementNum(*outs.handle_list).max(1) as usize;
        let hidden_dim = (hidden_elems / NMT_MAX_LEN).max(1);
        hilog_diag(&format!("hidden head: {:?} dim={hidden_dim}",
            std::slice::from_raw_parts(hidden_ptr, 4)));
        // deep-copy hidden (outputs may be reused buffers)
        let hidden_copy: Vec<f32> =
            std::slice::from_raw_parts(hidden_ptr, hidden_elems).to_vec();

        // ---- decoder greedy loop ----
        let d_ints: Vec<*mut c_void> = st.dec_in.iter().copied().filter(|t| profile(*t).0 == 34 && profile(*t).1 == 256).collect();
        let d_ids = d_ints.first().copied().unwrap_or(st.dec_in[0]);
        let d_pos = d_ints.get(1).copied();
        let d_conds = find_bools(&st.dec_in);
        // ONNX input order is [self, cross] (both orders tested
        // on-device; neither matched desktop — the dec .ms conversion
        // itself is numerically broken, see P1C notes).
        let d_self = d_conds.first().copied().unwrap_or(st.dec_in[0]);
        let d_cross = d_conds.get(1).copied().unwrap_or(d_self);
        let d_hidden = find_hidden(&st.dec_in);
        let mut cross = vec![0u8; NMT_MAX_LEN * NMT_MAX_LEN];
        for q in 0..NMT_MAX_LEN {
            for k in 0..n {
                cross[q * NMT_MAX_LEN + k] = 1;
            }
        }
        keep.push(set_bool_tensor(d_cross, &cross));
        if let Some(p) = d_pos {
            keep.push(set_ids_tensor(p, &range, NMT_MAX_LEN));
        }
        // hidden tensor: copy into a stable buffer and hand the pointer
        let mut hidden_buf: Vec<f32> = hidden_copy.clone();
        OH_AI_TensorSetData(d_hidden, hidden_buf.as_ptr() as *mut c_void);

        let mut generated: Vec<u32> = vec![NMT_START];
        for _ in 0..NMT_MAX_LEN {
            let ln = generated.len();
            if ln >= NMT_MAX_LEN {
                break;
            }
            keep.push(set_ids_tensor(d_ids, &generated, NMT_MAX_LEN));
            let mut self_cond = vec![0u8; NMT_MAX_LEN * NMT_MAX_LEN];
            for q in 0..ln {
                for k in 0..=q.min(ln - 1) {
                    self_cond[q * NMT_MAX_LEN + k] = 1;
                }
            }
            keep.push(set_bool_tensor(d_self, &self_cond));
            let mut douts = OH_AI_ModelGetOutputs(st.dec);
            let din: Vec<*mut c_void> = st.dec_in.clone();
            if predict(st.dec, &din, &mut douts) != 0 {
                hilog_diag("nmt: dec predict failed");
                return String::new();
            }
            let logits_ptr = OH_AI_TensorGetData(*douts.handle_list) as *const f32;
            let total = OH_AI_TensorGetElementNum(*douts.handle_list) as usize;
            let vocab_size = total / NMT_MAX_LEN;
            let last = logits_ptr.add((ln - 1) * vocab_size);
            let scores = std::slice::from_raw_parts(last, vocab_size);
            let mut best = 0usize;
            let mut bv = f32::NEG_INFINITY;
            for (c, s) in scores.iter().enumerate() {
                if *s > bv {
                    bv = *s;
                    best = c;
                }
            }
            let top: Vec<f32> = scores.iter().take(4).copied().collect();
            hilog_diag(&format!("step ln={ln} best={best} top={top:?}"));
            if best as u32 == NMT_EOS {
                break;
            }
            generated.push(best as u32);
        }
        let _ = keep;
        let mut out = String::new();
        for id in generated.iter().skip(1) {
            out.push_str(&st.vocab_to_piece[*id as usize]);
        }
        let zh = out.replace('\u{2581}', " ").replace("</s>", "").replace("<pad>", "").trim().to_string();
        hilog_diag(&format!("nmt: {}ms '{}'", t0.elapsed().as_millis(), zh));
        zh
    }
}


// ---- async result slot (main-thread freeze watchdog kills long
// synchronous predicts; inference runs on a Rust thread, ArkTS polls) ----
static NMT_JOB: std::sync::Mutex<(u64, Option<String>)> = std::sync::Mutex::new((0, None));
static NMT_JOB_NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

unsafe extern "C" fn js_nmt_translate_sync(env: napi_env, info: napi_callback_info) -> napi_value {
    let Some(text) = arg1_string(env, info) else {
        return throw(env, "nmtTranslate(text)");
    };
    ret_string(env, &run_nmt_translate(&text))
}

unsafe extern "C" fn js_nmt_translate_async(env: napi_env, info: napi_callback_info) -> napi_value {
    let Some(text) = arg1_string(env, info) else {
        return throw(env, "nmtTranslateAsync(text)");
    };
    let job = NMT_JOB_NEXT.fetch_add(1, Ordering::SeqCst);
    {
        let mut slot = NMT_JOB.lock().unwrap();
        *slot = (job, None);
    }
    std::thread::Builder::new()
        .name("ambient-nmt".into())
        .spawn(move || {
            let zh = run_nmt_translate(&text);
            let mut slot = NMT_JOB.lock().unwrap();
            *slot = (job, Some(zh));
        })
        .ok();
    ret_double(env, job as f64)
}

unsafe extern "C" fn js_nmt_fetch(env: napi_env, info: napi_callback_info) -> napi_value {
    // nmtFetch(job) -> "" pending | ""+text done | "" no job
    let Some(a) = arg1_string(env, info) else {
        return throw(env, "nmtFetch(job)");
    };
    let Ok(job) = a.parse::<u64>() else {
        return ret_string(env, "");
    };
    let slot = NMT_JOB.lock().unwrap();
    if slot.0 != job {
        return ret_string(env, "");
    }
    match &slot.1 {
        None => ret_string(env, ""),
        Some(zh) => ret_string(env, &format!("{zh}")),
    }
}

fn hilog_diag(msg: &str) {
    unsafe {
        let fmt = b"%{public}s\0".as_ptr();
        let mut c = msg.to_owned().into_bytes();
        c.push(0);
        OH_LOG_Print(0, 4, 0x0000, b"AmbientNapi\0".as_ptr(), fmt, c.as_ptr());
    }
}

unsafe extern "C" fn js_msl_probe(env: napi_env, info: napi_callback_info) -> napi_value {
    // mslProbe(path, threadNum) -> JSON {ok, loadMs, predictMs, nIn, nOut, firstOut, status}
    let mut argc: usize = 2;
    let mut argv: [napi_value; 2] = [std::ptr::null_mut(); 2];
    if napi_get_cb_info(
        env, info, &mut argc, argv.as_mut_ptr(), std::ptr::null_mut(), std::ptr::null_mut(),
    ) != 0
        || argc < 1
    {
        return throw(env, "mslProbe(path, threadNum)");
    }
    let mut path = String::new();
    if !arg_string(env, argv[0], &mut path) {
        return throw(env, "mslProbe(path, threadNum)");
    }
    let mut threads: f64 = 1.0;
    if argc >= 2 {
        napi_get_value_double(env, argv[1], &mut threads);
    }
    let t0 = std::time::Instant::now();
    let ctx = OH_AI_ContextCreate();
    OH_AI_ContextSetThreadNum(ctx, threads as i32);
    OH_AI_ContextSetThreadAffinityMode(ctx, 0); // no affinities
    let dev = OH_AI_DeviceInfoCreate(0); // CPU
    OH_AI_ContextAddDeviceInfo(ctx, dev);
    let model = OH_AI_ModelCreate();
    let mut cpath = path.into_bytes();
    cpath.push(0);
    let st = OH_AI_ModelBuildFromFile(model, cpath.as_ptr(), 0 /*MINDIR=.ms*/, ctx);
    let load_ms = t0.elapsed().as_millis();
    if st != 0 {
        return ret_string(
            env,
            &format!("{{\"ok\":false,\"stage\":\"build\",\"status\":\"0x{st:08X}\",\"loadMs\":{load_ms}}}"),
        );
    }
    let ins = OH_AI_ModelGetInputs(model);
    let t1 = std::time::Instant::now();
    // zero-fill every input (type-agnostic by data size); buffers
    // must OUTLIVE predict — TensorSetData borrows, it does not copy.
    let mut keepalive: Vec<Vec<u8>> = Vec::new();
    for i in 0..ins.handle_num {
        let t = *ins.handle_list.add(i);
        let sz = OH_AI_TensorGetDataSize(t);
        keepalive.push(vec![0u8; sz]);
        OH_AI_TensorSetData(t, keepalive[i].as_ptr() as *mut c_void);
    }
    let mut outs = OH_AI_ModelGetOutputs(model);
    let n_in = ins.handle_num;
    let st2 = OH_AI_ModelPredict(model, ins, &mut outs, std::ptr::null(), std::ptr::null());
    let predict_ms = t1.elapsed().as_millis();
    if st2 != 0 {
        return ret_string(
            env,
            &format!(
                "{{\"ok\":false,\"stage\":\"predict\",\"status\":\"0x{st2:08X}\",\"loadMs\":{load_ms},\"predictMs\":{predict_ms},\"nIn\":{}}}",
                n_in
            ),
        );
    }
    let mut first_out: Vec<f32> = Vec::new();
    if outs.handle_num > 0 {
        let t = *outs.handle_list;
        let n = OH_AI_TensorGetElementNum(t).min(4) as usize;
        let data = OH_AI_TensorGetData(t);
        let f32s = std::slice::from_raw_parts(data as *const f32, n);
        first_out.extend_from_slice(f32s);
    }
    // Free the model+context: leaked models caused emulator OOM kills
    // when several probes ran in one process (~580MB each).
    drop(keepalive);
    let mut mp = model;
    OH_AI_ModelDestroy(&mut mp);
    let mut cp = ctx;
    OH_AI_ContextDestroy(&mut cp);
    ret_string(
        env,
        &format!(
            "{{\"ok\":true,\"loadMs\":{load_ms},\"predictMs\":{predict_ms},\"nIn\":{},\"nOut\":{},\"firstOut\":{:?}}}",
            n_in, outs.handle_num, first_out
        ),
    )
}

// ---- module registration ----

fn diag(msg: &str) {
    unsafe {
        let fmt = b"%{public}s\0".as_ptr();
        let mut c = msg.to_owned().into_bytes();
        c.push(0);
        OH_LOG_Print(0, 4, 0x0000, b"AmbientNapi\0".as_ptr(), fmt, c.as_ptr());
    }
}

unsafe extern "C" fn register(env: napi_env, exports: napi_value) -> napi_value {
    diag("register: enter");
    macro_rules! reg {
        // napi_set_named_property takes a NUL-TERMINATED C string —
        // the byte literals here MUST carry the trailing \0.
        ($js:literal, $f:expr) => {{
            let mut f: napi_value = std::ptr::null_mut();
            let name_len = $js.len() - 1; // exclude the NUL
            napi_create_function(env, $js.as_ptr(), name_len, $f, std::ptr::null_mut(), &mut f);
            napi_set_named_property(env, exports, $js.as_ptr(), f);
        }};
    }
    reg!(b"version\0", Some(js_version));
    reg!(b"contractVersion\0", Some(js_contract_version));
    reg!(b"analyzeJson\0", Some(js_analyze_json));
    reg!(b"prepareJson\0", Some(js_prepare_json));
    reg!(b"acceptJson\0", Some(js_accept_json));
    reg!(b"foldRepetition\0", Some(js_fold_repetition));
    reg!(b"spmLoad\0", Some(js_spm_load));
    reg!(b"spmEncode\0", Some(js_spm_encode));
    reg!(b"spmEncodePieces\0", Some(js_spm_encode_pieces));
    reg!(b"spmDecode\0", Some(js_spm_decode));
    reg!(b"spmInfo\0", Some(js_spm_info));
    reg!(b"spmFree\0", Some(js_spm_free));
    reg!(b"mslProbe\0", Some(js_msl_probe));
    reg!(b"nmtInit\0", Some(js_nmt_init));
    reg!(b"nmtTranslate\0", Some(js_nmt_translate_sync));
    reg!(b"nmtTranslateAsync\0", Some(js_nmt_translate_async));
    reg!(b"nmtFetch\0", Some(js_nmt_fetch));
    // Default-import interop: `import ambient from 'libambient_napi.so'`
    // resolves to exports.default on some loader versions; point it at
    // the exports object itself.
    napi_set_named_property(env, exports, b"default\0".as_ptr(), exports);
    diag("register: done");
    exports
}

#[used]
#[link_section = ".init_array"]
static INIT: [unsafe extern "C" fn(); 1] = [module_init];

/// napi_module carries raw pointers (registration metadata only);
/// it is written once before napi_module_register and never mutated.
struct SyncModule(napi_module);
unsafe impl Sync for SyncModule {}

unsafe extern "C" fn module_init() {
    static MODULE: SyncModule = SyncModule(napi_module {
        nm_version: 1,
        nm_flags: 0,
        nm_filename: b"libambient_napi.so\0".as_ptr(),
        nm_register_func: Some(register),
        nm_modname: b"ambient_napi\0".as_ptr(),
        nm_priv: std::ptr::null(),
        reserved: [std::ptr::null_mut(); 4],
    });
    diag("module_init: registering");
    napi_module_register(&MODULE.0 as *const napi_module as *mut napi_module);
    diag("module_init: registered");
}
