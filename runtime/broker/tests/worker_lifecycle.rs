//! P4.4 Worker lifecycle tests: crash -> restart -> capability recovery,
//! model missing, model corrupted, rapid restart circuit, stale
//! responses never re-rendered.

use std::sync::{Arc, Mutex};

use translation_core::decision::engine::{DecisionEngine, EngineConfig};
use translation_core::session::SessionRegistry;

use ambient_broker_lib::pipeline::{Broker, Provider, WorkerState};

fn make_broker(ct2_dir: &str) -> Arc<Mutex<Broker>> {
    let mut root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    root.pop();
    root.pop();
    let hf = root.join("runtime-data/models/opus-mt-en-zh-hf");
    let src = std::fs::read(hf.join("source.spm")).unwrap_or_else(|_| vec![0x0a, 0x02, 0x3c, 0x75]);
    let tgt = std::fs::read(hf.join("target.spm")).unwrap_or_else(|_| src.clone());
    let source_spm = spm::UnigramModel::load(&src).expect("spm");
    let target_spm =
        spm::UnigramModel::load(&tgt).unwrap_or_else(|_| spm::UnigramModel::load(&src).unwrap());
    let engine = DecisionEngine::new(EngineConfig::default());
    let worker = Provider::Embedded(
        ct2_bindings::Ct2Host::open(ct2_dir).expect("provider must open for lifecycle test"),
    );
    Arc::new(Mutex::new(
        Broker::new(engine, source_spm, target_spm, worker)
            .with_model_dirs(hf.to_string_lossy().into_owned(), ct2_dir.to_string()),
    ))
}

fn repo_root() -> std::path::PathBuf {
    let mut root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    root.pop();
    root.pop();
    root
}

#[test]
fn lifecycle_happy_path_states() {
    let ct2 = repo_root().join("runtime-data/models/opus-mt-en-zh-ct2");
    if !ct2.join("model.bin").exists() {
        eprintln!("model absent; NOT_RUN");
        return;
    }
    let broker = make_broker(ct2.to_str().unwrap());
    let b = broker.lock().unwrap();
    assert_eq!(b.state, WorkerState::Ready);
}

#[test]
fn restart_with_missing_model_degrades_then_fails() {
    // Point at a nonexistent model dir: restart_provider must fail and
    // walk Degraded -> Failed after repeated attempts.
    let ct2 = repo_root().join("runtime-data/models/opus-mt-en-zh-ct2");
    if !ct2.join("model.bin").exists() {
        eprintln!("model absent; NOT_RUN");
        return;
    }
    let broker = make_broker(ct2.to_str().unwrap());
    // Corrupt the model dirs to a nonexistent path.
    broker.lock().unwrap().model_dirs = Some((
        repo_root()
            .join("runtime-data/models/opus-mt-en-zh-hf")
            .to_string_lossy()
            .into_owned(),
        "Z:\\ambient-lifecycle-no-model".into(),
    ));

    let ok1 = broker.lock().unwrap().restart_provider();
    assert!(!ok1);
    assert_eq!(broker.lock().unwrap().state, WorkerState::Degraded);

    let ok2 = broker.lock().unwrap().restart_provider();
    assert!(!ok2);
    let ok3 = broker.lock().unwrap().restart_provider();
    assert!(!ok3);
    assert_eq!(
        broker.lock().unwrap().state,
        WorkerState::Failed,
        "3 consecutive failures must reach Failed (circuit breaker)"
    );
    let _ = ok2;
}

#[test]
fn restart_with_valid_model_recovers_ready() {
    let ct2 = repo_root().join("runtime-data/models/opus-mt-en-zh-ct2");
    if !ct2.join("model.bin").exists() {
        eprintln!("model absent; NOT_RUN");
        return;
    }
    let broker = make_broker(ct2.to_str().unwrap());
    // Simulate a crash: mark degraded, then restart with the VALID dir.
    broker.lock().unwrap().state = WorkerState::Degraded;
    broker.lock().unwrap().consecutive_failures = 1;
    let ok = broker.lock().unwrap().restart_provider();
    assert!(ok, "restart with valid model must succeed");
    assert_eq!(broker.lock().unwrap().state, WorkerState::Ready);
    assert_eq!(broker.lock().unwrap().consecutive_failures, 0);
}

#[test]
fn stale_epoch_never_admitted_after_bump() {
    let mut reg = SessionRegistry::new();
    reg.register("lcs");
    reg.bump_revision("lcs", "k1").unwrap();
    reg.admit_response("lcs", 1, "k1", 1).unwrap();
    // Route change bumps epoch; old response must be refused.
    reg.bump_epoch("lcs").unwrap();
    let err = reg.admit_response("lcs", 1, "k1", 1).unwrap_err();
    assert!(matches!(
        err,
        translation_core::session::SessionStateError::ResponseStale { .. }
    ));
    // New epoch: bump_revision restarts at 1 after the clear.
    reg.bump_revision("lcs", "k1").unwrap();
    reg.admit_response("lcs", 2, "k1", 1).unwrap();
}

#[test]
fn stale_request_never_replaces_newer() {
    let mut reg = SessionRegistry::new();
    reg.register("lcs2");
    reg.bump_revision("lcs2", "k").unwrap(); // rev 1
    reg.bump_revision("lcs2", "k").unwrap(); // rev 2
    let err = reg.admit_response("lcs2", 1, "k", 1).unwrap_err();
    assert!(matches!(
        err,
        translation_core::session::SessionStateError::RevisionStale {
            current: 2,
            carried: 1,
            ..
        }
    ));
    reg.admit_response("lcs2", 1, "k", 2).unwrap();
}
