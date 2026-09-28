//! Native-messaging host mode (P3): the broker executable is
//! registered with the browser (com.ambient_translate host manifest)
//! and speaks Chrome/Edge native messaging on stdin/stdout — same
//! 4-byte LE length + JSON framing — with the CT2 model EMBEDDED via
//! the C-ABI DLL. No process spawn anywhere on this path.

use std::io::{Read, Write};

use serde_json::{json, Value};

use super::pipeline::{Broker, PipelineError};
use translation_core::decision::engine::{DecisionEngine, EngineConfig};

fn read_frame(stdin: &mut impl Read) -> std::io::Result<Option<Value>> {
    let mut len_buf = [0u8; 4];
    match stdin.read_exact(&mut len_buf) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_le_bytes(len_buf) as usize;
    if len == 0 || len > (16 << 20) {
        return Ok(None);
    }
    let mut buf = vec![0u8; len];
    stdin.read_exact(&mut buf)?;
    Ok(serde_json::from_slice(&buf).ok())
}

fn write_frame(stdout: &mut impl Write, msg: &Value) -> std::io::Result<()> {
    let data = serde_json::to_vec(msg)?;
    stdout.write_all(&(data.len() as u32).to_le_bytes())?;
    stdout.write_all(&data)?;
    stdout.flush()
}

fn build_segment(id: &str, text: &str) -> translation_core::TranslationSegment {
    let mut seg = translation_core::pipeline_fixture(text, vec![]);
    seg.id = id.into();
    seg.stable_key = format!("native:{id}");
    seg
}

pub fn run(hf_model_dir: &str, ct2_model_dir: &str) -> i32 {
    run_with_profile(hf_model_dir, ct2_model_dir, None)
}

/// Profile-aware entry (A11): with a QUALITY (MADLAD) dir the spm
/// sides and the CT2 model swap; broker activates the MADLAD profile
/// (tokenizer convention + MadladCodec placeholders).
pub fn run_with_profile(hf_model_dir: &str, ct2_model_dir: &str, quality_dir: Option<&str>) -> i32 {
    // Startup trace for native-messaging debugging: Edge surfaces no
    // host stderr to us, so append to %TEMP%\ambient-native.log.
    {
        let argv: Vec<String> = std::env::args().collect();
        let cwd = std::env::current_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let exe = std::env::current_exe()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let line = format!(
            "[{}] launch argv={argv:?} cwd={cwd} exe={exe} hf={hf_model_dir} ct2={ct2_model_dir}\n",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        );
        if let Ok(tmp) = std::env::var("TEMP") {
            let _ = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(std::path::Path::new(&tmp).join("ambient-native.log"))
                .and_then(|mut f| std::io::Write::write_all(&mut f, line.as_bytes()));
        }
    }
    // QUALITY profile: MADLAD tokenizer (both sides) + CT2 model swap.
    let (spm_source_path, spm_target_path, ct2_dir) = match quality_dir {
        Some(q) => (
            format!("{q}/sentencepiece.model"),
            format!("{q}/sentencepiece.model"),
            q.to_string(),
        ),
        None => (
            format!("{hf_model_dir}/source.spm"),
            format!("{hf_model_dir}/target.spm"),
            ct2_model_dir.to_string(),
        ),
    };
    let source_bytes = match std::fs::read(&spm_source_path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("native-host: {spm_source_path}: {e}");
            return 3;
        }
    };
    let target_bytes = match std::fs::read(&spm_target_path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("native-host: {spm_target_path}: {e}");
            return 3;
        }
    };
    let source_spm = match spm::UnigramModel::load(&source_bytes) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("native-host: source spm: {e}");
            return 3;
        }
    };
    let target_spm = match spm::UnigramModel::load(&target_bytes) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("native-host: target spm: {e}");
            return 3;
        }
    };
    let host = match ct2_bindings::Ct2Host::open(&ct2_dir) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("native-host: ct2 open failed: {e}");
            return 3;
        }
    };

    let engine = DecisionEngine::new(EngineConfig::default());
    let mut broker = Broker::new(
        engine,
        source_spm,
        target_spm,
        super::pipeline::Provider::Embedded(host),
    );
    if quality_dir.is_some() {
        broker = broker.with_madlad("madlad400-3b-mt@ct2-int8".to_string());
    }

    let mut stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    loop {
        let msg = match read_frame(&mut stdin) {
            Ok(Some(m)) => m,
            Ok(None) => return 0, // browser closed the port
            Err(e) => {
                eprintln!("native-host: read: {e}");
                return 1;
            }
        };
        let reply: Value = match msg["type"].as_str() {
            Some("hello") => json!({
                "type": "capabilities",
                "providerId": broker.worker.provider_id(),
                "modelRevision": broker.worker.model_revision(),
                "languages": ["en", "zh-Hans"],
                "offline": true,
            }),
            Some("ping") => json!({"type": "pong"}),
            Some("translate") => {
                let segments: Vec<translation_core::TranslationSegment> = msg["segments"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .enumerate()
                            .map(|(i, s)| {
                                build_segment(
                                    s["id"].as_str().unwrap_or(&format!("n{i}")),
                                    s["text"].as_str().unwrap_or(""),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                match broker.translate_batch(&segments) {
                    Ok(outcomes) => {
                        let results: Vec<Value> = outcomes
                            .iter()
                            .map(|o| {
                                json!({
                                    "id": o.segment_id,
                                    "action": o.action,
                                    "usedFallback": o.used_fallback,
                                    "plan": o.plan,
                                })
                            })
                            .collect();
                        json!({"type": "result", "requestId": msg["requestId"], "results": results})
                    }
                    Err(e) => {
                        json!({"type": "error", "requestId": msg["requestId"], "message": e.to_string()})
                    }
                }
            }
            _ => json!({"type": "error", "message": "unknown type"}),
        };
        let _ = msg;
        let _ = PipelineError::Core(translation_core::SegmentError::Timeout { deadline_ms: 0 });
        if write_frame(&mut stdout, &reply).is_err() {
            return 1;
        }
    }
}
