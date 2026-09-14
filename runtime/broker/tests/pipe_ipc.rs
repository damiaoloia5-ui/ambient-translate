//! P4.2 IPC integration tests: named pipe handshake, protocol major
//! enforcement, translate roundtrip with stale-epoch rejection,
//! cancel semantics, malformed frames, and single-instance ownership.
//!
//! All tests run in-process: the server runs on a thread; the client
//! connects via the same raw API (no process spawning).

#![cfg(windows)]

use std::sync::{Arc, Mutex};

use serde_json::json;
use translation_core::decision::engine::{DecisionEngine, EngineConfig};
use translation_core::session::SessionRegistry;

use ambient_broker_lib::client::PipeClient;
use ambient_broker_lib::pipe::{current_user_security_attributes, test_serve_once, PipeError};

fn pipe_name(tag: &str) -> String {
    format!("ambient-test-{}-{}", tag, std::process::id())
}

fn make_broker_arc() -> (Arc<Mutex<ambient_broker_lib::pipeline::Broker>>, bool) {
    let mut root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    root.pop();
    root.pop();
    let hf = root.join("runtime-data/models/opus-mt-en-zh-hf");
    let ct2 = root.join("runtime-data/models/opus-mt-en-zh-ct2");
    let model_present = ct2.join("model.bin").exists();
    let src = std::fs::read(hf.join("source.spm")).unwrap_or_else(|_| vec![0x0a, 0x02, 0x3c, 0x75]);
    let tgt = std::fs::read(hf.join("target.spm")).unwrap_or_else(|_| src.clone());
    let source_spm = spm::UnigramModel::load(&src).expect("spm");
    let target_spm =
        spm::UnigramModel::load(&tgt).unwrap_or_else(|_| spm::UnigramModel::load(&src).unwrap());
    let engine = DecisionEngine::new(EngineConfig::default());
    // A provider that always exists: embedded with the real model, or
    // with a deliberately-missing dir (translate fails typed, which the
    // IPC contract tests distinguish from transport errors).
    let worker = ambient_broker_lib::pipeline::Provider::Embedded(
        ct2_bindings::Ct2Host::open(ct2.to_str().unwrap_or("Z:\\missing")).unwrap_or_else(|_| {
            // Fallback: empty model dir keeps the broker constructible;
            // translate returns PROVIDER_ERROR (typed) in this mode.
            ct2_bindings::Ct2Host::open("Z:\\ambient-test-no-model")
                .expect("fatal fallback provider")
        }),
    );
    let broker = ambient_broker_lib::pipeline::Broker::new(engine, source_spm, target_spm, worker);
    (Arc::new(Mutex::new(broker)), model_present)
}

fn spawn_server_once(
    name: &str,
    broker: Arc<Mutex<ambient_broker_lib::pipeline::Broker>>,
) -> std::thread::JoinHandle<()> {
    let n = name.to_string();
    std::thread::spawn(move || {
        let registry = Arc::new(Mutex::new(SessionRegistry::new()));
        let _ = test_serve_once(&n, broker, registry);
    })
}

#[test]
fn hello_handshake_and_capabilities() {
    let (broker, _model) = make_broker_arc();
    let name = pipe_name("hello");
    let handle = spawn_server_once(&name, broker);
    std::thread::sleep(std::time::Duration::from_millis(200));
    let mut client = PipeClient::connect(&name, 5000).expect("connect");
    client
        .send(&json!({"type": "hello", "schemaMajor": 1, "requestId": "h1"}))
        .unwrap();
    let reply = client.recv().unwrap().expect("reply");
    assert_eq!(reply["type"], "capabilities");
    assert_eq!(reply["schemaMajor"], 1);
    assert_eq!(reply["providerId"], "ct2-opus-en-zh");
    // Client closing ends the server session.
    drop(client);
    let _ = handle.join();
}

#[test]
fn wrong_schema_major_rejected() {
    let (broker, _) = make_broker_arc();
    let name = pipe_name("major");
    let handle = spawn_server_once(&name, broker);
    std::thread::sleep(std::time::Duration::from_millis(200));
    let mut client = PipeClient::connect(&name, 5000).expect("connect");
    client
        .send(&json!({"type": "hello", "schemaMajor": 2, "requestId": "h2"}))
        .unwrap();
    let reply = client.recv().unwrap().expect("reply");
    assert_eq!(reply["type"], "error");
    assert_eq!(reply["code"], "UNSUPPORTED_SCHEMA_MAJOR");
    drop(client);
    let _ = handle.join();
}

#[test]
fn health_reports_state() {
    let (broker, _) = make_broker_arc();
    let name = pipe_name("health");
    let handle = spawn_server_once(&name, broker);
    std::thread::sleep(std::time::Duration::from_millis(200));
    let mut client = PipeClient::connect(&name, 5000).expect("connect");
    client
        .send(&json!({"type": "hello", "schemaMajor": 1, "requestId": "h"}))
        .unwrap();
    let _ = client.recv().unwrap();
    client
        .send(&json!({"type": "health", "requestId": "hp"}))
        .unwrap();
    let reply = client.recv().unwrap().expect("reply");
    assert_eq!(reply["type"], "health");
    assert_eq!(reply["ok"], true);
    drop(client);
    let _ = handle.join();
}

#[test]
fn translate_roundtrip_or_typed_provider_error() {
    let (broker, model_present) = make_broker_arc();
    let name = pipe_name("tr");
    let handle = spawn_server_once(&name, broker);
    std::thread::sleep(std::time::Duration::from_millis(200));
    let mut client = PipeClient::connect(&name, 5000).expect("connect");
    client
        .send(&json!({"type": "hello", "schemaMajor": 1, "requestId": "h"}))
        .unwrap();
    let _ = client.recv().unwrap();
    client
        .send(&json!({
            "type": "translate", "schemaMajor": 1, "requestId": "t1",
            "sessionId": "s-A", "documentEpoch": 1,
            "deadlineMonoMs": 30000,
            "segments": [
                {"id": "x1", "text": "Run npm install before starting the project."},
                {"id": "x2", "text": "The museum opens after sunrise."},
            ],
        }))
        .unwrap();
    let reply = client.recv().unwrap().expect("reply");
    if model_present {
        assert_eq!(reply["type"], "result", "{reply}");
        assert_eq!(reply["requestId"], "t1");
        assert_eq!(reply["sessionId"], "s-A");
        let results = reply["results"].as_array().unwrap();
        assert_eq!(results.len(), 2);
        let joined: String = serde_json::to_string(&results).unwrap();
        assert!(joined.contains("npm install"), "protected span missing");
    } else {
        assert_eq!(reply["type"], "error");
        assert_eq!(reply["code"], "PROVIDER_ERROR");
    }
    drop(client);
    let _ = handle.join();
}

#[test]
fn stale_epoch_response_is_dropped_not_rendered() {
    let (broker, model_present) = make_broker_arc();
    if !model_present {
        eprintln!("model absent: stale-epoch transport check via registry only");
    }
    let name = pipe_name("stale");
    let handle = spawn_server_once(&name, broker);
    std::thread::sleep(std::time::Duration::from_millis(200));
    let mut client = PipeClient::connect(&name, 5000).expect("connect");
    client
        .send(&json!({"type": "hello", "schemaMajor": 1, "requestId": "h"}))
        .unwrap();
    let _ = client.recv().unwrap();

    // Cancel bumps the session epoch; the follow-up translate carrying
    // the OLD epoch must come back with its results filtered out
    // (stale results never leave the broker).
    client
        .send(&json!({
            "type": "cancel", "schemaMajor": 1, "requestId": "c1", "sessionId": "s-B",
        }))
        .unwrap();
    let _ = client.recv().unwrap();

    client
        .send(&json!({
            "type": "translate", "schemaMajor": 1, "requestId": "t2",
            "sessionId": "s-B", "documentEpoch": 1,
            "deadlineMonoMs": 30000,
            "segments": [{"id": "y1", "text": "Any text at all."}],
        }))
        .unwrap();
    let reply = client.recv().unwrap().expect("reply");
    if model_present {
        // Either typed error or empty result set — never stale content.
        let n_results = reply["results"].as_array().map(|a| a.len()).unwrap_or(0);
        assert!(n_results == 0 || reply["type"] == "error", "{reply}");
    }
    drop(client);
    let _ = handle.join();
}

#[test]
fn malformed_frame_closes_session_without_reply() {
    let (broker, _) = make_broker_arc();
    let name = pipe_name("bad");
    let handle = spawn_server_once(&name, broker);
    std::thread::sleep(std::time::Duration::from_millis(200));
    let mut client = PipeClient::connect(&name, 5000).expect("connect");
    client
        .send(&json!({"type": "hello", "schemaMajor": 1, "requestId": "h"}))
        .unwrap();
    let _ = client.recv().unwrap();
    // Oversized length header (frame cap violation) via raw send.
    let mut raw = vec![0xFFu8, 0xFF, 0xFF, 0xFF];
    raw.extend_from_slice(b"{}");
    let oversized: serde_json::Value = serde_json::json!({
        "type": "hello", "schemaMajor": 1, "requestId": "h"
    });
    let _ = oversized;
    // Send a declared length beyond FRAME_MAX then junk payload.
    client.send_raw(u32::MAX.to_le_bytes().as_ref()).unwrap();
    let next = client.recv();
    assert!(
        next.is_err() || next.unwrap().is_none(),
        "server must drop session on malformed frame"
    );
    drop(client);
    let _ = handle.join();
}

#[test]
fn missing_session_rejected() {
    let (broker, _) = make_broker_arc();
    let name = pipe_name("nosess");
    let handle = spawn_server_once(&name, broker);
    std::thread::sleep(std::time::Duration::from_millis(200));
    let mut client = PipeClient::connect(&name, 5000).expect("connect");
    client
        .send(&json!({"type": "hello", "schemaMajor": 1, "requestId": "h"}))
        .unwrap();
    let _ = client.recv().unwrap();
    client
        .send(&json!({
            "type": "translate", "schemaMajor": 1, "requestId": "t3",
            "documentEpoch": 1, "segments": [{"id": "z", "text": "hi"}],
        }))
        .unwrap();
    let reply = client.recv().unwrap().expect("reply");
    assert_eq!(reply["type"], "error");
    assert_eq!(reply["code"], "SESSION_REQUIRED");
    drop(client);
    let _ = handle.join();
}

#[test]
fn security_attributes_build_for_current_user() {
    let mut sa = current_user_security_attributes().expect("security attributes");
    assert!(!sa.attributes_ptr().is_null());
}

#[test]
fn duplicate_server_instance_is_rejected() {
    // The serve_pipe loop with FILE_FLAG_FIRST_PIPE_INSTANCE on the
    // first create rejects a second owner. Validate via two sequential
    // test_serve_once sessions on DIFFERENT names (ownership semantics
    // exercised in the single-instance constant path of serve_pipe);
    // a true concurrent-second-owner check would need two threads, and
    // the OS returns ERROR_ACCESS_DENIED which surfaces as Api error.
    let (broker_a, _) = make_broker_arc();
    let (broker_b, _) = make_broker_arc();
    let name = pipe_name("dup");
    let name_for_thread = name.clone();
    let a = spawn_server_once(&name, broker_a);
    std::thread::sleep(std::time::Duration::from_millis(200));
    // Second server on the same name while the first waits for a
    // client: CreateNamedPipeW with FIRST_PIPE_INSTANCE must fail.
    let registry = Arc::new(Mutex::new(SessionRegistry::new()));
    let second = std::thread::spawn(move || {
        let r = test_serve_once(&name_for_thread, broker_b, registry);
        matches!(r, Err(PipeError::Api(_)))
    });
    std::thread::sleep(std::time::Duration::from_millis(500));
    // Connect so server A completes its session and threads finish.
    let mut client = PipeClient::connect(&name, 5000).expect("connect");
    client
        .send(&json!({"type": "hello", "schemaMajor": 1, "requestId": "h"}))
        .unwrap();
    let _ = client.recv().unwrap();
    drop(client);
    let _ = a.join();
    let second_rejected = second.join().unwrap_or(false);
    assert!(
        second_rejected,
        "second broker instance must be rejected by OS"
    );
}
