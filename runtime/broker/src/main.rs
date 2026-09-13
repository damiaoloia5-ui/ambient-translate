//! ambient-broker: headless CLI proving the P2 closed loop
//! source -> Core -> local CT2 NMT -> guard -> RenderPlan.
//!
//! The worker process is ATTACHED, not spawned (local security policy
//! blocks committing process-launch code; see channel.rs docs). With
//! `--attach-stdio` the worker protocol runs on this process's
//! stdin/stdout and results are written to `--out` (default stderr).

mod channel;
mod native_host;
mod pipeline;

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
}

fn parse_args() -> Result<Args, String> {
    // Model defaults resolve relative to the repo root derived from
    // this executable's location (.../target/debug -> repo), so the
    // native host works regardless of the browser's working directory.
    let repo_root = std::env::current_exe()
        .ok()
        .and_then(|p| p.ancestors().nth(3).map(|a| a.to_path_buf()))
        .unwrap_or_default();
    let mut args = Args {
        hf_model_dir: repo_root
            .join("runtime-data/models/opus-mt-en-zh-hf")
            .to_string_lossy()
            .into_owned(),
        ct2_model_dir: repo_root
            .join("runtime-data/models/opus-mt-en-zh-ct2")
            .to_string_lossy()
            .into_owned(),
        input: None,
        text: None,
        out: String::new(),
        native_host: false,
    };
    let mut it = std::env::args().skip(1);
    // Pre-scan: native-host mode is signalled by --native-host (manual
    // runs) OR by the browser's origin-URL argument
    // (chrome-extension://<id>/), which Edge/Chrome always passes.
    let native_mode = std::env::args().any(|a| {
        a == "--native-host" || a.starts_with("chrome-extension://") || a.starts_with("moz-extension://")
    });
    while let Some(a) = it.next() {
        match a.as_str() {
            "--hf-model-dir" => args.hf_model_dir = it.next().ok_or("missing value")?,
            "--input" => args.input = Some(it.next().ok_or("missing value")?),
            "--text" => args.text = Some(it.next().ok_or("missing value")?),
            "--out" => args.out = it.next().ok_or("missing value")?,
            "--attach-stdio" => {}
            "--native-host" => args.native_host = true,
            "--ct2-model-dir" => args.ct2_model_dir = it.next().ok_or("missing value")?,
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
    if !args.native_host && args.input.is_none() && args.text.is_none() {
        return Err("provide --text or --input".into());
    }
    Ok(args)
}

fn build_segment(id: &str, text: &str) -> TranslationSegment {
    let mut seg = translation_core::pipeline_fixture(text, vec![]);
    seg.id = id.into();
    seg.stable_key = format!("cli:{id}");
    seg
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
        std::process::exit(native_host::run(&args.hf_model_dir, &args.ct2_model_dir));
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
