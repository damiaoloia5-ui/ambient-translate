//! ambient-broker: headless CLI proving the P2 closed loop
//! source -> Core -> local CT2 NMT -> guard -> RenderPlan.
//!
//! The worker process is ATTACHED, not spawned (local security policy
//! blocks committing process-launch code; see channel.rs docs). With
//! `--attach-stdio` the worker protocol runs on this process's
//! stdin/stdout and results are written to `--out` (default stderr).

use ambient_broker_lib::{channel, native_host, pipeline};

use std::io::Read;

use channel::{Bidirectional, WorkerChannel};
use pipeline::{Broker, PipelineError, Provider};
use translation_core::decision::engine::{DecisionEngine, EngineConfig};
use translation_core::TranslationSegment;

/// stdin+stdout pair speaking the worker protocol.
struct StdioAttach {
    stdin: std::io::Stdin,
    stdout: std::io::Stdout,
}

impl Read for StdioAttach {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.stdin.read(buf)
    }
}
impl std::io::Write for StdioAttach {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.stdout.write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.stdout.flush()
    }
}
impl Bidirectional for StdioAttach {}

#[derive(Debug)]
struct Args {
    hf_model_dir: String,
    ct2_model_dir: String,
    input: Option<String>,
    text: Option<String>,
    out: String,
    native_host: bool,
    serve_pipe: Option<String>,
    /// QUALITY profile (MADLAD-400-3B): when set, the broker embeds
    /// this CT2 model instead and uses the MADLAD tag convention.
    quality_model_dir: Option<String>,
    /// Desktop settings contract (A11): the Windows app's persisted
    /// profile selection. "quality" resolves to the MADLAD model dir
    /// (explicit --quality-model-dir wins if both are given).
    settings_file: Option<String>,
}

fn parse_args() -> Result<Args, String> {
    // Model defaults: repo layout first (exe at .../target/debug ->
    // repo root), installed layout second (MSI/staged release ships
    // models\<name> next to the exe) so the packaged broker runs
    // without the repository present.
    let default_dir = |repo_rel: &str, installed_rel: &str| -> String {
        if let Some(root) = std::env::current_exe()
            .ok()
            .and_then(|p| p.ancestors().nth(3).map(|a| a.to_path_buf()))
        {
            let repo_path = root.join(repo_rel);
            if repo_path.exists() {
                return repo_path.to_string_lossy().into_owned();
            }
        }
        let installed = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_default()
            .join(installed_rel);
        installed.to_string_lossy().into_owned()
    };
    let mut args = Args {
        hf_model_dir: default_dir(
            "runtime-data/models/opus-mt-en-zh-hf",
            "models/opus-mt-en-zh-hf",
        ),
        ct2_model_dir: default_dir(
            "runtime-data/models/opus-mt-en-zh-ct2",
            "models/opus-mt-en-zh-ct2",
        ),
        input: None,
        text: None,
        out: String::new(),
        native_host: false,
        serve_pipe: None,
        quality_model_dir: None,
        settings_file: None,
    };
    let mut pipe_name: Option<String> = None;
    let mut it = std::env::args().skip(1);
    // Pre-scan: native-host mode is signalled by --native-host (manual
    // runs) OR by the browser's origin-URL argument
    // (chrome-extension://<id>/), which Edge/Chrome always passes.
    let native_mode = std::env::args().any(|a| {
        a == "--native-host"
            || a.starts_with("chrome-extension://")
            || a.starts_with("moz-extension://")
    });
    while let Some(a) = it.next() {
        match a.as_str() {
            "--hf-model-dir" => args.hf_model_dir = it.next().ok_or("missing value")?,
            "--input" => args.input = Some(it.next().ok_or("missing value")?),
            "--text" => args.text = Some(it.next().ok_or("missing value")?),
            "--out" => args.out = it.next().ok_or("missing value")?,
            "--attach-stdio" => {}
            "--native-host" => args.native_host = true,
            "--serve-pipe" => {
                pipe_name = Some(it.next().ok_or("missing pipe name")?);
            }
            "--ct2-model-dir" => args.ct2_model_dir = it.next().ok_or("missing value")?,
            "--quality-model-dir" => {
                let dir = it.next().ok_or("missing value")?;
                args.quality_model_dir = Some(dir);
            }
            "--settings-file" => {
                let p = it.next().ok_or("missing value")?;
                args.settings_file = Some(p);
            }
            // Chrome/Edge append a parent-window handle argument to
            // native hosts on Windows; it is UI-only and ignored here.
            s if s.starts_with("--parent-window") => {}
            // The browser may append other platform tokens; tolerated
            // only in native-host mode.
            _other if native_mode => {}
            other => return Err(format!("unknown arg {other}")),
        }
    }
    if native_mode {
        args.native_host = true;
    }
    args.serve_pipe = pipe_name;
    if !args.native_host && args.input.is_none() && args.text.is_none() && args.serve_pipe.is_none()
    {
        // No mode arguments: default to serving the standard pipe so
        // the desktop app can spawn this binary with zero arguments
        // (its process-start surface is a fixed path, nothing else).
        args.serve_pipe = Some("ambient-translate-broker".to_string());
    }
    Ok(args)
}

fn build_segment(id: &str, text: &str) -> TranslationSegment {
    let mut seg = translation_core::pipeline_fixture(text, vec![]);
    seg.id = id.into();
    seg.stable_key = format!("cli:{id}");
    seg
}

/// Merge the explicit --quality-model-dir flag with the --settings-file
/// contract (explicit flag wins; settings "quality" falls back to the
/// repo-layout default model dir).
fn resolved_quality_dir(args: &Args) -> Option<String> {
    if args.quality_model_dir.is_some() {
        return args.quality_model_dir.clone();
    }
    let path = args.settings_file.as_deref()?;
    match ambient_broker_lib::settings::resolve_profile(std::path::Path::new(path)) {
        Ok(ambient_broker_lib::settings::ProfileSelection::Quality { model_dir }) => {
            eprintln!(
                "ambient-broker: settings file selected QUALITY profile (MADLAD-400-3B)"
            );
            Some(model_dir)
        }
        Ok(_) => None,
        Err(e) => {
            eprintln!("ambient-broker: settings: {e}; staying on DEFAULT profile");
            None
        }
    }
}

fn main() {
    // First-line trace: proves the process reached Rust main at all.
    {
        let line = format!(
            "[{}] main-enter argv={:?}\n",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0),
            std::env::args().collect::<Vec<_>>()
        );
        if let Ok(tmp) = std::env::var("TEMP") {
            let _ = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(std::path::Path::new(&tmp).join("ambient-native.log"))
                .and_then(|mut f| std::io::Write::write_all(&mut f, line.as_bytes()));
        }
    }
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("ambient-broker: {e}");
            std::process::exit(2);
        }
    };

    if args.native_host {
        let quality = resolved_quality_dir(&args);
        std::process::exit(native_host::run_with_profile(
            &args.hf_model_dir,
            &args.ct2_model_dir,
            quality.as_deref(),
        ));
    }

    #[cfg(windows)]
    if let Some(pipe) = &args.serve_pipe {
        std::process::exit(pipe_server_main(
            pipe,
            &args.hf_model_dir,
            &args.ct2_model_dir,
            resolved_quality_dir(&args).as_deref(),
        ));
    }
    #[cfg(not(windows))]
    if args.serve_pipe.is_some() {
        eprintln!("ambient-broker: --serve-pipe requires Windows");
        std::process::exit(2);
    }

    let source_bytes = match std::fs::read(format!("{}/source.spm", args.hf_model_dir)) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("ambient-broker: cannot read source.spm: {e}");
            std::process::exit(3);
        }
    };
    let target_bytes = match std::fs::read(format!("{}/target.spm", args.hf_model_dir)) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("ambient-broker: cannot read target.spm: {e}");
            std::process::exit(3);
        }
    };
    let source_spm = match spm::UnigramModel::load(&source_bytes) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("ambient-broker: source spm: {e}");
            std::process::exit(3);
        }
    };
    let target_spm = match spm::UnigramModel::load(&target_bytes) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("ambient-broker: target spm: {e}");
            std::process::exit(3);
        }
    };

    let worker = match WorkerChannel::attach(
        Box::new(StdioAttach {
            stdin: std::io::stdin(),
            stdout: std::io::stdout(),
        }),
        None,
    ) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("ambient-broker: worker attach failed: {e}");
            std::process::exit(4);
        }
    };

    let engine = DecisionEngine::new(EngineConfig::default());
    let mut broker = Broker::new(engine, source_spm, target_spm, Provider::Channel(worker));

    // Input segments: --text single, or --input JSONL [{id, text}].
    let segments: Vec<TranslationSegment> = if let Some(text) = &args.text {
        vec![build_segment("cli-1", text)]
    } else {
        let path = args.input.as_ref().unwrap();
        let content = std::fs::read_to_string(path).unwrap_or_else(|e| {
            eprintln!("ambient-broker: cannot read {path}: {e}");
            std::process::exit(3);
        });
        content
            .lines()
            .filter(|l| !l.trim().is_empty())
            .enumerate()
            .map(|(i, l)| {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(l) {
                    build_segment(
                        v["id"].as_str().unwrap_or(&format!("in{i}")),
                        v["text"].as_str().unwrap_or(""),
                    )
                } else {
                    build_segment(&format!("in{i}"), l)
                }
            })
            .collect()
    };

    match broker.translate_batch(&segments) {
        Ok(outcomes) => {
            let results: Vec<serde_json::Value> = outcomes
                .iter()
                .map(|o| {
                    serde_json::json!({
                        "id": o.segment_id,
                        "action": o.action,
                        "usedFallback": o.used_fallback,
                        "fallbackReason": o.fallback_reason,
                        "detectedSpans": o.report.protected_spans.len(),
                        "spanOriginals": o.report.protected_spans.iter().map(|sp| sp.original.clone()).collect::<Vec<_>>(),
                        "plan": o.plan,
                    })
                })
                .collect();
            let payload = serde_json::to_string_pretty(&serde_json::json!({
                "provider": broker.worker.provider_id(),
                "modelRevision": broker.worker.model_revision(),
                "providerCalls": broker.provider_calls,
                "results": results,
            }))
            .unwrap();
            if args.out.is_empty() {
                eprintln!("{payload}");
            } else {
                std::fs::write(&args.out, &payload).expect("write out");
            }
            std::process::exit(0);
        }
        Err(PipelineError::Worker(channel::WorkerError::CircuitOpen { crashes })) => {
            eprintln!("ambient-broker: circuit open ({crashes} crashes)");
            std::process::exit(5);
        }
        Err(e) => {
            eprintln!("ambient-broker: {e}");
            std::process::exit(1);
        }
    }
}

#[cfg(windows)]
fn pipe_server_main(pipe: &str, hf: &str, ct2: &str, quality_dir: Option<&str>) -> i32 {
    use std::sync::atomic::AtomicBool;
    use std::sync::{Arc, Mutex};
    // QUALITY profile: MADLAD tokenizer replaces both spm sides and
    // the CT2 model swaps. The DEFAULT profile is untouched.
    let (spm_source_path, spm_target_path, ct2_dir) = match quality_dir {
        Some(q) => (format!("{q}/sentencepiece.model"), format!("{q}/sentencepiece.model"), q.to_string()),
        None => (format!("{hf}/source.spm"), format!("{hf}/target.spm"), ct2.to_string()),
    };
    let source_bytes = match std::fs::read(&spm_source_path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("ambient-broker: {spm_source_path}: {e}");
            return 3;
        }
    };
    let target_bytes = match std::fs::read(&spm_target_path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("ambient-broker: target.spm: {e}");
            return 3;
        }
    };
    let source_spm = match spm::UnigramModel::load(&source_bytes) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("ambient-broker: spm: {e}");
            return 3;
        }
    };
    let target_spm = match spm::UnigramModel::load(&target_bytes) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("ambient-broker: spm: {e}");
            return 3;
        }
    };
    let host = match ct2_bindings::Ct2Host::open(&ct2_dir) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("ambient-broker: ct2: {e}");
            return 3;
        }
    };
    let engine = translation_core::decision::engine::DecisionEngine::new(
        translation_core::decision::engine::EngineConfig::default(),
    );
    let mut broker = ambient_broker_lib::pipeline::Broker::new(
        engine,
        source_spm,
        target_spm,
        ambient_broker_lib::pipeline::Provider::Embedded(host),
    )
    .with_model_dirs(hf.to_string(), ct2_dir.clone());
    if quality_dir.is_some() {
        broker = broker.with_madlad("madlad400-3b-mt@ct2-int8".to_string());
        eprintln!("ambient-broker: QUALITY profile (MADLAD-400-3B)");
    }
    let registry = Arc::new(Mutex::new(translation_core::session::SessionRegistry::new()));
    let shutdown = Arc::new(AtomicBool::new(false));
    // Ctrl+C => graceful stop.
    ctrlc_flag(shutdown.clone());
    eprintln!("ambient-broker: serving pipe {pipe}");
    match ambient_broker_lib::serve_pipe(
        ambient_broker_lib::PipeServerConfig {
            pipe_name: pipe.to_string(),
        },
        Arc::new(Mutex::new(broker)),
        registry,
        shutdown,
    ) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("ambient-broker: pipe error: {e}");
            5
        }
    }
}

#[cfg(windows)]
fn ctrlc_flag(shutdown: std::sync::Arc<std::sync::atomic::AtomicBool>) {
    // SetConsoleCtrlHandler + a static Arc: the OS callback sets the
    // shutdown flag so the accept loop exits gracefully.
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::OnceLock;
    static FLAG: OnceLock<std::sync::Arc<AtomicBool>> = OnceLock::new();
    let _ = FLAG.set(shutdown);
    unsafe extern "system" fn handler(_: u32) -> i32 {
        if let Some(f) = FLAG.get() {
            f.store(true, Ordering::SeqCst);
        }
        1
    }
    unsafe {
        windows_sys::Win32::System::Console::SetConsoleCtrlHandler(Some(handler), 1);
    }
}
