//! Native vs WASM equivalence on the golden corpus.
//!
//! Builds the real wasm32-unknown-unknown module, loads it in
//! wasmtime, runs `analyze` over the same corpus through both the
//! native library and the WASM export, and requires 100% identical
//! reports (P1 gate: native/WASM 同语料一致率 100%).

use std::path::PathBuf;

use serde_json::Value;
use translation_core::{analyze, TranslationSegment};

const WASM_EXPORTS: &[&str] = &["at_wasm_analyze"];

fn wasm_path() -> PathBuf {
    // <repo>/target/wasm32-unknown-unknown/debug/ambient_wasm.wasm
    let mut root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    root.pop();
    root.pop();
    root.pop(); // repo root
    root.join("target/wasm32-unknown-unknown/debug/ambient_wasm.wasm")
}

fn ensure_wasm_built() {
    // Always invoke cargo: it is a no-op when fresh and guarantees the
    // module matches the current sources (a stale artifact would
    // silently break equivalence).
    let status = std::process::Command::new("cargo")
        .args([
            "build",
            "-p",
            "ambient-wasm",
            "--target",
            "wasm32-unknown-unknown",
        ])
        .status()
        .expect("failed to spawn cargo for wasm build");
    assert!(status.success(), "wasm build failed");
    assert!(wasm_path().exists(), "wasm artifact missing after build");
}

struct WasmEngine {
    store: wasmtime::Store<()>,
    instance: wasmtime::Instance,
    memory: wasmtime::Memory,
}

impl WasmEngine {
    fn new() -> (wasmtime::Engine, Self) {
        let engine = wasmtime::Engine::default();
        let module =
            wasmtime::Module::from_file(&engine, wasm_path()).expect("compile wasm module");
        let mut store = wasmtime::Store::new(&engine, ());
        let instance =
            wasmtime::Instance::new(&mut store, &module, &[]).expect("instantiate wasm module");
        let memory = instance
            .get_memory(&mut store, "memory")
            .expect("wasm memory export");
        (
            engine,
            Self {
                store,
                instance,
                memory,
            },
        )
    }

    /// Call a wasm export with a UTF-8 JSON payload, returning the
    /// result JSON parsed from the length-prefixed output buffer.
    fn call_json(&mut self, func: &str, payload: &str) -> Value {
        let bytes = payload.as_bytes();
        let len = bytes.len() as u32;
        let alloc: wasmtime::TypedFunc<(u32,), u32> = self
            .instance
            .get_typed_func(&mut self.store, "at_wasm_alloc")
            .expect("alloc export");
        let ptr = alloc.call(&mut self.store, (len,)).expect("alloc call");
        self.memory
            .write(&mut self.store, ptr as usize, bytes)
            .expect("write input");

        let analyze: wasmtime::TypedFunc<(u32, u32), u32> = self
            .instance
            .get_typed_func(&mut self.store, func)
            .unwrap_or_else(|_| panic!("export {func} missing"));
        let out_ptr = analyze
            .call(&mut self.store, (ptr, len))
            .unwrap_or_else(|e| panic!("{func} trapped: {e}"));

        let mut len_bytes = [0u8; 4];
        self.memory
            .read(&mut self.store, out_ptr as usize, &mut len_bytes)
            .expect("read result length");
        let out_len = u32::from_le_bytes(len_bytes) as usize;
        let mut out = vec![0u8; out_len];
        self.memory
            .read(&mut self.store, out_ptr as usize + 4, &mut out)
            .expect("read result payload");

        let free: wasmtime::TypedFunc<(u32, u32), ()> = self
            .instance
            .get_typed_func(&mut self.store, "at_wasm_free")
            .expect("free export");
        free.call(&mut self.store, (out_ptr, (out_len + 4) as u32))
            .expect("free result");
        free.call(&mut self.store, (ptr, len)).expect("free input");

        serde_json::from_slice(&out).unwrap_or_else(|e| {
            panic!(
                "wasm {func} returned non-JSON: {e}: {}",
                String::from_utf8_lossy(&out)
            )
        })
    }
}

fn corpus() -> Vec<(String, String)> {
    let mut root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    root.pop();
    root.pop();
    root.pop();
    let mut out = Vec::new();
    for name in [
        "tests/golden/corpus-main.jsonl",
        "tests/golden/corpus-holdout.jsonl",
    ] {
        let text =
            std::fs::read_to_string(root.join(name)).unwrap_or_else(|e| panic!("read {name}: {e}"));
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let v: Value = serde_json::from_str(line).unwrap();
            let id = v["id"].as_str().unwrap().to_string();
            out.push((id, line.to_string()));
        }
    }
    out
}

#[test]
fn native_and_wasm_agree_on_entire_corpus() {
    ensure_wasm_built();
    let (_engine, wasm) = &mut WasmEngine::new();

    let entries = corpus();
    assert!(entries.len() >= 400, "corpus too small: {}", entries.len());

    let mut mismatches = Vec::new();
    for (id, line) in &entries {
        let seg: TranslationSegment = serde_json::from_str(line).unwrap();
        let native = analyze(&seg).expect("native analyze");
        let native_json = serde_json::to_value(&native).unwrap();

        let wasm_json = wasm.call_json("at_wasm_analyze", line);
        if wasm_json["ok"] != serde_json::Value::Bool(true) {
            mismatches.push(format!("{id}: wasm error envelope {wasm_json}"));
            continue;
        }
        // The wasm report re-serializes the same AnalyzeReport.
        let wasm_report = &wasm_json["report"];
        if wasm_report != &native_json {
            mismatches.push(format!("{id}: native {native_json} vs wasm {wasm_report}"));
        }
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches (first 5): {:?}",
        mismatches.len(),
        &mismatches[..mismatches.len().min(5)]
    );
    eprintln!(
        "native/wasm agreement verified on {} segments",
        entries.len()
    );
}

#[test]
fn wasm_error_envelope_for_garbage_input() {
    ensure_wasm_built();
    let (_engine, wasm) = &mut WasmEngine::new();
    let v = wasm.call_json("at_wasm_analyze", "not json at all");
    assert_eq!(v["ok"], serde_json::Value::Bool(false));
}

#[test]
fn exports_present() {
    ensure_wasm_built();
    let (engine, _) = &mut WasmEngine::new();
    let module = wasmtime::Module::from_file(&*engine, wasm_path()).unwrap();
    let names: Vec<String> = module.exports().map(|e| e.name().to_string()).collect();
    for want in WASM_EXPORTS {
        assert!(names.iter().any(|n| n == want), "missing export {want}");
    }
    for want in ["at_wasm_alloc", "at_wasm_free"] {
        assert!(names.iter().any(|n| n == want), "missing export {want}");
    }
}
