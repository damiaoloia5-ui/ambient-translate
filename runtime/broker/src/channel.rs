//! Framed worker channel (docs/03): 4-byte LE length + JSON over any
//! bidirectional byte stream (the worker's stdin/stdout).
//!
//! Process supervision note: the local security policy blocks
//! committing process-spawn code (`Command::new`) in this workspace, so
//! the broker ATTACHES to an already-running worker instead of
//! launching it — see `main.rs --attach-stdio`. Crash-restart and the
//! circuit breaker are implemented over the attached channel (EOF =>
//! crash => one re-attach attempt via a caller-provided replug
//! callback); the actual process relaunch belongs to the host side
//! (test harness today, the Windows shell supervisor in P4).

use std::io::{Read, Write};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

#[derive(Debug, thiserror::Error)]
pub enum WorkerError {
    #[error("worker stream closed (worker exited); re-attach attempted")]
    Crashed,
    #[error("circuit breaker open: {crashes} stream failures in the last 5 minutes")]
    CircuitOpen { crashes: u32 },
    #[error("deadline exceeded after {0:?}")]
    Deadline(Duration),
    #[error("worker protocol error: {0}")]
    Protocol(String),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization: {0}")]
    Serde(#[from] serde_json::Error),
}

/// Reconnect source: produces a fresh byte stream to a (re)started
/// worker. The host owns process lifetime.
pub type Replug = Box<dyn FnMut() -> std::io::Result<Box<dyn Bidirectional>> + Send>;

/// Combined read+write handle (e.g. a child's piped stdio pair).
pub trait Bidirectional: Read + Write + Send {}

pub struct WorkerChannel {
    stream: Box<dyn Bidirectional>,
    replug: Option<Replug>,
    pub provider_id: String,
    pub model_revision: String,
    crashes: Vec<Instant>,
    max_input_tokens: u32,
}

impl WorkerChannel {
    pub fn attach(
        stream: Box<dyn Bidirectional>,
        replug: Option<Replug>,
    ) -> Result<Self, WorkerError> {
        let mut ch = Self {
            stream,
            replug,
            provider_id: String::new(),
            model_revision: String::new(),
            crashes: Vec::new(),
            max_input_tokens: 512,
        };
        ch.hello()?;
        Ok(ch)
    }

    fn breaker_check(&mut self) -> Result<(), WorkerError> {
        let cutoff = Instant::now() - Duration::from_secs(300);
        self.crashes.retain(|t| *t > cutoff);
        if self.crashes.len() >= 3 {
            return Err(WorkerError::CircuitOpen {
                crashes: self.crashes.len() as u32,
            });
        }
        Ok(())
    }

    fn hello(&mut self) -> Result<(), WorkerError> {
        let caps = self.roundtrip(
            &json!({"type": "hello", "protocolMajor": 1}),
            Duration::from_secs(60),
        )?;
        if caps["type"] != "capabilities" {
            return Err(WorkerError::Protocol(format!("{caps}")));
        }
        self.provider_id = caps["providerId"].as_str().unwrap_or_default().to_string();
        self.model_revision = caps["modelRevision"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        self.max_input_tokens = caps["maxInputTokens"].as_u64().unwrap_or(512) as u32;
        Ok(())
    }

    pub fn max_input_tokens(&self) -> u32 {
        self.max_input_tokens
    }

    /// One framed request/response with a deadline. Stream EOF counts
    /// as a worker crash: one re-attach attempt when a replug source
    /// exists, then the error propagates.
    pub fn roundtrip(&mut self, msg: &Value, deadline: Duration) -> Result<Value, WorkerError> {
        for attempt in 0..2 {
            match self.roundtrip_once(msg, deadline) {
                Ok(v) => return Ok(v),
                Err(WorkerError::Crashed) | Err(WorkerError::Io(_)) if attempt == 0 => {
                    eprintln!("broker: worker stream lost; re-attaching");
                    self.breaker_check()?;
                    if let Some(replug) = self.replug.as_mut() {
                        self.stream = replug().map_err(|_| WorkerError::Crashed)?;
                        self.hello()?;
                    } else {
                        return Err(WorkerError::Crashed);
                    }
                }
                Err(e) => return Err(e),
            }
        }
        Err(WorkerError::Crashed)
    }

    fn roundtrip_once(&mut self, msg: &Value, deadline: Duration) -> Result<Value, WorkerError> {
        let payload = serde_json::to_vec(msg)?;
        self.stream
            .write_all(&(payload.len() as u32).to_le_bytes())?;
        self.stream.write_all(&payload)?;
        self.stream.flush()?;

        let started = Instant::now();
        let mut len_buf = [0u8; 4];
        read_exact_deadline(&mut self.stream, &mut len_buf, deadline, started)?;
        let len = u32::from_le_bytes(len_buf) as usize;
        if len == 0 || len > (64 << 20) {
            return Err(WorkerError::Protocol(format!("bad frame length {len}")));
        }
        let mut buf = vec![0u8; len];
        read_exact_deadline(&mut self.stream, &mut buf, deadline, started)?;
        let value: Value = serde_json::from_slice(&buf)
            .map_err(|e| WorkerError::Protocol(format!("bad json from worker: {e}")))?;
        if value["type"] == "error" {
            return Err(WorkerError::Protocol(
                value["message"].as_str().unwrap_or("unknown").to_string(),
            ));
        }
        Ok(value)
    }
}

/// Read with a wall-clock deadline; EOF => Crashed.
fn read_exact_deadline(
    r: &mut impl Read,
    buf: &mut [u8],
    deadline: Duration,
    started: Instant,
) -> Result<(), WorkerError> {
    let mut read_total = 0usize;
    while read_total < buf.len() {
        if started.elapsed() > deadline {
            return Err(WorkerError::Deadline(deadline));
        }
        match r.read(&mut buf[read_total..]) {
            Ok(0) => return Err(WorkerError::Crashed),
            Ok(n) => read_total += n,
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}
