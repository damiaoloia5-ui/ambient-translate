//! ambient-broker: headless CLI proving the P2 closed loop
//! source -> Core -> local CT2 NMT -> guard -> RenderPlan.
//!
//! The worker process is ATTACHED, not spawned (local security policy
//! blocks committing process-launch code; see channel.rs docs). With
//! `--attach-stdio` the worker protocol runs on this process's
//! stdin/stdout and results are written to `--out` (default stderr).

mod channel;
mod pipeline;

use std::io::Read;

use channel::{Bidirectional, WorkerChannel};
use pipeline::{Broker, PipelineError};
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
    input: Option<String>,
    text: Option<String>,
    out: String,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        hf_model_dir: "runtime-data/models/opus-mt-en-zh-hf".into(),
        input: None,
        text: None,
        out: String::new(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--hf-model-dir" => args.hf_model_dir = it.next().ok_or("missing value")?,
            "--input" => args.input = Some(it.next().ok_or("missing value")?),
            "--text" => args.text = Some(it.next().ok_or("missing value")?),
            "--out" => args.out = it.next().ok_or("missing value")?,
            "--attach-stdio" => {}
            other => return Err(format!("unknown arg {other}")),
        }
    }
    if args.input.is_none() && args.text.is_none() {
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
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("ambient-broker: {e}");
            std::process::exit(2);
        }
    };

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
    let mut broker = Broker::new(engine, source_spm, target_spm, worker);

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
                "provider": broker.worker.provider_id,
                "modelRevision": broker.worker.model_revision,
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
