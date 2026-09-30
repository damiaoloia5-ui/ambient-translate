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
