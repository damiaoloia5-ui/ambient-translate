//! Broker pipeline: segments -> Core analyze/prepare -> spm tokenize ->
//! CT2 worker -> spm detokenize -> QualityGuard accept -> RenderPlan,
//! with the designed safe-subspan fallback when the model cannot
//! preserve protected tokens (docs/06 failure ladder).

use std::time::Duration;

use serde_json::{json, Value};
use translation_core::contract::segment::{LicenseStatus, ResponseSegment, ResponseSegmentStatus};
use translation_core::decision::engine::{DecisionEngine, EngineReport};
use translation_core::{
    Action, PreparedRun, ProviderCapabilities, RenderMode, RenderPlan, SegmentError,
    TranslationResponse, TranslationSegment,
};

use crate::channel::{WorkerChannel, WorkerError};
use spm::UnigramModel;

#[derive(Debug, thiserror::Error)]
pub enum PipelineError {
    #[error("worker: {0}")]
    Worker(#[from] WorkerError),
    #[error("embedded provider: {0}")]
    Embedded(#[from] ct2_bindings::HostError),
    #[error("core: {0}")]
    Core(#[from] SegmentError),
    #[error("model io: {0}")]
    ModelIo(#[from] std::io::Error),
}

/// Provider transport: framed child process (P2 attach mode) or the
/// embedded C-ABI DLL (P3 native host; no process spawn).
pub enum Provider {
    Channel(WorkerChannel),
    Embedded(ct2_bindings::Ct2Host),
}

impl Provider {
    pub fn roundtrip(&mut self, msg: &Value, deadline: Duration) -> Result<Value, PipelineError> {
        match self {
            Provider::Channel(ch) => Ok(ch.roundtrip(msg, deadline)?),
            Provider::Embedded(host) => Ok(host.translate_json(msg)?),
        }
    }

    pub fn provider_id(&self) -> &str {
        match self {
            Provider::Channel(ch) => &ch.provider_id,
            Provider::Embedded(_) => "ct2-opus-en-zh",
        }
    }

    pub fn model_revision(&self) -> &str {
        match self {
            Provider::Channel(ch) => &ch.model_revision,
            Provider::Embedded(_) => "opus-mt-en-zh@408d9bc-int8",
        }
    }

    pub fn max_input_tokens(&self) -> u32 {
        match self {
            Provider::Channel(ch) => ch.max_input_tokens(),
            Provider::Embedded(_) => 512,
        }
    }
}

/// Worker lifecycle (docs/04 P4.4): the broker owns provider state;
/// the UI is a projection only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerState {
    Starting,
    Ready,
    Busy,
    Degraded,
    Restarting,
    Failed,
    Stopped,
}

pub struct Broker {
    pub engine: DecisionEngine,
    pub source_spm: UnigramModel,
    #[allow(dead_code)]
    pub target_spm: UnigramModel,
    pub worker: Provider,
    /// Session RAM translation memory: repeated segments hit the cache
    /// and never reach the provider (P2 gate: 1000 repeats => 1 call).
    pub memory: translation_core::decision::memory::TranslationMemory,
    /// Provider calls actually issued (for the dedup gate test).
    pub provider_calls: u64,
    /// Lifecycle state projected to the shell.
    pub state: WorkerState,
    /// Consecutive provider failures (reset on success).
    pub consecutive_failures: u32,
    /// Model dirs so a Restarting cycle can rebuild the embedded host.
    pub model_dirs: Option<(String, String)>,
    /// Provider profile: determines the tokenization convention.
    /// Marian (OPUS): pieces + </s>. MADLAD: <2zh> prefix + pieces,
    /// no eos (tag carries the direction).
    pub profile: ProviderProfile,
    deadline: Duration,
}

/// Tokenization + provider identity for the active model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderProfile {
    /// OPUS-MT (Marian): DEFAULT interactive profile.
    Marian { model_revision: String },
    /// MADLAD-400: desktop QUALITY profile. The target-language tag
    /// rides the source side ("<2zh> text"), no eos suffix.
    Madlad { model_revision: String },
}

impl ProviderProfile {
    /// Wrap prepared-run text into the tokens the model expects.
    pub fn to_tokens(&self, spm: &UnigramModel, text: &str) -> Vec<String> {
        let pieces: Vec<String> = spm
            .encode(text, false)
            .into_iter()
            .filter_map(|id| spm.piece(id).ok().map(str::to_string))
            .collect();
        match self {
            ProviderProfile::Marian { .. } => {
                let mut out = pieces;
                out.push("</s>".to_string());
                out
            }
            ProviderProfile::Madlad { .. } => {
                // MADLAD source convention, EXACTLY as the reference
                // tokenizer encodes "<2zh> text": a leading ▁ piece
                // BEFORE the tag, then pieces, then </s>. Dropping the
                // leading ▁ (or the eos) collapses the decode into
                // repetition garbage — verified token-by-token against
                // desktop python ctranslate2 2026-09-28.
                let mut out = vec!["\u{2581}".to_string(), "<2zh>".to_string()];
                out.extend(pieces);
                out.push("</s>".to_string());
                out
            }
        }
    }

    /// Protected-span codec for this profile: Marian carries PUA
    /// placeholders (its spm round-trips them byte-exactly); MADLAD's
    /// tokenizer mangles PUA, so it gets ASCII no-punctuation
    /// sentinels (probe: tools/e2e/madlad_placeholder_probe2.py).
    pub fn codec(&self) -> &'static dyn translation_core::ProtectedSpanCodec {
        match self {
            ProviderProfile::Marian { .. } => &translation_core::PuaCodec,
            ProviderProfile::Madlad { .. } => &translation_core::MadladCodec,
        }
    }

    pub fn provider_id(&self) -> &str {
        match self {
            ProviderProfile::Marian { .. } => "ct2-opus-en-zh",
            ProviderProfile::Madlad { .. } => "ct2-madlad400-3b",
        }
    }

    pub fn model_revision(&self) -> &str {
        match self {
            ProviderProfile::Marian { model_revision } => model_revision,
            ProviderProfile::Madlad { model_revision } => model_revision,
        }
    }
}

pub struct TranslationOutcome {
    pub segment_id: String,
    pub action: Action,
    pub report: EngineReport,
    pub plan: Option<RenderPlan>,
    /// True when the guarded full-text path was rejected and the
    /// safe-subspan fallback produced the plan.
    pub used_fallback: bool,
    pub fallback_reason: Option<String>,
}

impl Broker {
    pub fn new(
        engine: DecisionEngine,
        source_spm: UnigramModel,
        target_spm: UnigramModel,
        worker: Provider,
    ) -> Self {
        Self {
            engine,
            source_spm,
            target_spm,
            worker,
            memory: translation_core::decision::memory::TranslationMemory::new(),
            provider_calls: 0,
            state: WorkerState::Ready,
            consecutive_failures: 0,
            model_dirs: None,
            profile: ProviderProfile::Marian {
                model_revision: "opus-mt-en-zh@408d9bc-int8".to_string(),
            },
            deadline: Duration::from_secs(120),
        }
    }

    pub fn with_model_dirs(mut self, hf: String, ct2: String) -> Self {
        self.model_dirs = Some((hf, ct2));
        self
    }

    /// Activate the QUALITY profile (MADLAD-400-3B CT2 model).
    pub fn with_madlad(mut self, model_revision: String) -> Self {
        self.profile = ProviderProfile::Madlad { model_revision };
        self
    }

    /// Restart cycle for the embedded provider: rebuild the Ct2Host
    /// from the recorded model dirs. Channel providers re-attach via
    /// their own replug. Returns false when dirs are unknown.
    pub fn restart_provider(&mut self) -> bool {
        let Some((hf, ct2)) = self.model_dirs.clone() else {
            return false;
        };
        self.state = WorkerState::Restarting;
        match ct2_bindings::Ct2Host::open(&ct2) {
            Ok(host) => {
                self.worker = Provider::Embedded(host);
                let _ = hf;
                self.consecutive_failures = 0;
                self.state = WorkerState::Ready;
                true
            }
            Err(_) => {
                self.consecutive_failures += 1;
                self.state = if self.consecutive_failures >= 3 {
                    WorkerState::Failed
                } else {
                    WorkerState::Degraded
                };
                false
            }
        }
    }

    pub fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            provider_id: self.profile.provider_id().to_string(),
            languages: vec!["en".into(), "zh-Hans".into()],
            offline: true,
            supports_context: false,
            supports_structured_tokens: true,
            supports_partial: false,
            max_input_tokens: self.worker.max_input_tokens(),
            max_batch_bytes: 65536,
            model_revision: self.profile.model_revision().to_string(),
            license_status: LicenseStatus::Approved,
        }
    }

    /// Full pipeline for a batch of segments.
    pub fn translate_batch(
        &mut self,
        segments: &[TranslationSegment],
    ) -> Result<Vec<TranslationOutcome>, PipelineError> {
        let mut outcomes = Vec::new();
        // 1) Analyze + prepare.
        let mut translatable: Vec<(usize, EngineReport)> = Vec::new();
        for (idx, seg) in segments.iter().enumerate() {
            let report = self.engine.analyze(seg)?;
            let action = report.action;
            outcomes.push(TranslationOutcome {
                segment_id: seg.id.clone(),
                action,
                report,
                plan: None,
                used_fallback: false,
                fallback_reason: None,
            });
            if matches!(action, Action::Translate | Action::PartialTranslate) {
                translatable.push((idx, outcomes.last().unwrap().report.clone()));
            }
        }
        if translatable.is_empty() {
            return Ok(outcomes);
        }

        // 2) Build segments WITH engine-produced spans for prepare.
        let mut enriched: Vec<TranslationSegment> = Vec::with_capacity(translatable.len());
        let mut outcome_slots: Vec<usize> = Vec::with_capacity(translatable.len());
        for (idx, report) in &translatable {
            let mut seg = segments[*idx].clone();
            seg.protected_spans = report.protected_spans.clone();
            // TM lookup: a FINAL, quality-passed hit skips the provider.
            let key_inputs = translation_core::decision::memory::key_inputs_for(
                &seg,
                report,
                "session",
                self.profile.provider_id(),
                self.profile.model_revision(),
                1,
                "",
            );
            let key = translation_core::decision::memory::cache_key(&key_inputs);
            if let Some(entry) = self.memory.get(&key, 30 * 24 * 3600 * 1000) {
                let slot = outcomes
                    .iter()
                    .position(|o| o.segment_id == seg.id)
                    .unwrap_or(0);
                outcomes[slot].plan = Some(RenderPlan {
                    segment_id: seg.id.clone(),
                    expected_revision: seg.revision,
                    expected_source_digest: format!("tm:{}", entry.key),
                    mode: RenderMode::ReplaceText,
                    runs: vec![translation_core::RenderRun {
                        text: entry.translated_text,
                        is_protected: false,
                    }],
                    geometry_version: 0,
                    restore_token: format!("rt-tm:{}", entry.key),
                });
                continue;
            }
            enriched.push(seg);
            outcome_slots.push(
                outcomes
                    .iter()
                    .position(|o| o.segment_id == segments[*idx].id)
                    .unwrap_or(0),
            );
        }
        if enriched.is_empty() {
            return Ok(outcomes);
        }
        let translatable_len = enriched.len();
        let _ = translatable_len;

        let caps = self.capabilities();
        let request_id = format!("req-{}", chrono_free_now());
        let request = translation_core::prepare_with_codec(
            &request_id,
            "cpu-baseline",
            &enriched,
            &caps,
            "gloss-v1",
            120_000,
            "pv1",
            self.profile.codec(),
        )?;

        // 3) Tokenize prepared runs per the active profile (Marian:
        // pieces + </s>; MADLAD: <2zh> + pieces, no eos).
        let runs_json: Vec<Value> = request
            .prepared_runs
            .iter()
            .map(|r| {
                let pieces = self.profile.to_tokens(&self.source_spm, &r.text);
                json!({"id": r.segment_id, "tokens": pieces})
            })
            .collect();

        // 4) Worker roundtrip.
        self.provider_calls += 1;
        let result = self.worker.roundtrip(
            &json!({"type": "translate", "requestId": request_id, "runs": runs_json}),
            self.deadline,
        )?;

        // 5) Detokenize each run and rebuild the response.
        let mut response_segments = Vec::with_capacity(request.segment_ids.len());
        for run in result["runs"].as_array().unwrap_or(&vec![]) {
            let id = run["id"].as_str().unwrap_or_default().to_string();
            let pieces: Vec<String> = run["outputTokens"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let text = decode_pieces(&pieces);
            response_segments.push(ResponseSegment {
                id,
                source_revision: 1,
                text_or_runs: text,
                status: ResponseSegmentStatus::Ok,
                error: None,
                quality_evidence: None,
            });
        }
        let response = TranslationResponse {
            request_id: request_id.clone(),
            provider_id: self.profile.provider_id().to_string(),
            model_revision: self.profile.model_revision().to_string(),
            segments: response_segments,
            error: None,
        };

        // 6) Guard + render plan; per-segment fallback on rejection.
        //    FINAL, guard-passed results enter the TM. The response
        //    carries the WHOLE batch, so accept() must see the whole
        //    originals slice (per-segment originals only match
        //    single-segment requests — a batched response then fails
        //    the id multiset check for every segment).
        let guard_outcome =
            translation_core::accept(&response, &request, &enriched, RenderMode::ReplaceText);
        let plans_by_id: std::collections::BTreeMap<String, translation_core::RenderPlan> =
            match guard_outcome {
                Ok(plans) => plans
                    .into_iter()
                    .map(|p| (p.segment_id.clone(), p))
                    .collect(),
                Err(err) => {
                    // Guard rejected (request-level): every segment
                    // falls back with the same reason.
                    for (slot, seg) in outcome_slots.iter().zip(enriched.iter()) {
                        let run = request
                            .prepared_runs
                            .iter()
                            .find(|r| r.segment_id == seg.id)
                            .cloned()
                            .unwrap_or_else(|| PreparedRun {
                                segment_id: seg.id.clone(),
                                run_index: 0,
                                text: seg.raw_text.clone(),
                                token_map: Default::default(),
                                nonce: String::new(),
                                codec: self.profile.codec().name().to_string(),
                            });
                        let (fallback_text, covered) = self.translate_unprotected_chunks(&run, seg)?;
                        let _ = covered;
                        outcomes[*slot].used_fallback = true;
                        outcomes[*slot].fallback_reason = Some(format!("{err}"));
                        outcomes[*slot].plan = Some(RenderPlan {
                            segment_id: seg.id.clone(),
                            expected_revision: seg.revision,
                            expected_source_digest: format!("fb:{}", seg.raw_text.len()),
                            mode: RenderMode::ReplaceText,
                            runs: vec![translation_core::RenderRun {
                                text: fallback_text,
                                is_protected: false,
                            }],
                            geometry_version: 0,
                            restore_token: format!("rt-fb:{request_id}:{}", seg.id),
                        });
                    }
                    Default::default()
                }
            };
        for (slot, seg) in outcome_slots.iter().zip(enriched.iter()) {
            let outcome_idx = *slot;
            if let Some(plan) = plans_by_id.get(&seg.id) {
                let rendered: String = plan.runs.iter().map(|r| r.text.as_str()).collect();
                self.memory
                    .put(translation_core::decision::memory::TmEntry {
                        key: translation_core::decision::memory::cache_key(
                            &translation_core::decision::memory::key_inputs_for(
                                seg,
                                &outcomes[outcome_idx].report,
                                "session",
                                self.profile.provider_id(),
                                self.profile.model_revision(),
                                1,
                                "",
                            ),
                        ),
                        translated_text: rendered,
                        segment_id: seg.id.clone(),
                        created_at_mono_ms: mono_now(),
                        quality_pass: true,
                    });
                outcomes[outcome_idx].plan = Some(plan.clone());
            }
        }
        Ok(outcomes)
    }

    /// Fallback ladder rung (docs/06): protected run split/reassemble.
    /// Split the prepared text on its codec placeholders, translate
    /// only the text chunks (no placeholders at all), splice the
    /// protected originals byte-exactly between them. Protected bytes
    /// never enter a path that could modify them. Profile-aware: the
    /// chunk tokenization follows the active profile's convention
    /// (Marian: pieces + </s>; MADLAD: <2zh> + pieces).
    fn translate_unprotected_chunks(
        &mut self,
        run: &PreparedRun,
        seg: &TranslationSegment,
    ) -> Result<(String, usize), PipelineError> {
        let codec = translation_core::codec_by_name(&run.codec)
            .unwrap_or(&translation_core::PuaCodec as &dyn translation_core::ProtectedSpanCodec);

        // Protected span originals by span id.
        let originals: std::collections::BTreeMap<String, String> = seg
            .protected_spans
            .iter()
            .map(|s| (s.id.clone(), s.original.clone()))
            .collect();

        // Split the prepared text on the placeholder tokens. token_map
        // keys are ascending seq strings (BTreeMap order == span
        // order), matching how tokenize() emitted them.
        let mut chunks: Vec<Chunk> = Vec::new();
        let mut rest = run.text.as_str();
        let mut covered_spans = 0usize;
        for (seq, span_id) in run.token_map.iter() {
            let seq_num: u32 = seq.parse().unwrap_or(u32::MAX);
            let token = codec.placeholder(&run.nonce, seq_num);
            if let Some(pos) = rest.find(&token) {
                if pos > 0 {
                    chunks.push(Chunk::Text(rest[..pos].to_string()));
                }
                chunks.push(Chunk::Protected(
                    originals.get(span_id).cloned().unwrap_or_default(),
                ));
                covered_spans += 1;
                rest = &rest[pos + token.len()..];
            }
        }
        if !rest.is_empty() {
            chunks.push(Chunk::Text(rest.to_string()));
        }

        // Translate only text chunks (batch), profile tokenization.
        let text_indices: Vec<usize> = chunks
            .iter()
            .enumerate()
            .filter(|(_, c)| matches!(c, Chunk::Text(_)))
            .map(|(i, _)| i)
            .collect();
        if !text_indices.is_empty() {
            let runs_json: Vec<Value> = text_indices
                .iter()
                .filter_map(|&i| match &chunks[i] {
                    Chunk::Text(t) if !t.trim().is_empty() => {
                        let pieces = self.profile.to_tokens(&self.source_spm, t);
                        Some(json!({"id": i.to_string(), "tokens": pieces}))
                    }
                    _ => None,
                })
                .collect();
            if !runs_json.is_empty() {
                let fb_req = format!("fb-{}", chrono_free_now());
                let result = self.worker.roundtrip(
                    &json!({"type": "translate", "requestId": fb_req, "runs": runs_json}),
                    self.deadline,
                )?;
                for run in result["runs"].as_array().unwrap_or(&vec![]) {
                    let id = run["id"].as_str().unwrap_or_default().to_string();
                    let pieces: Vec<String> = run["outputTokens"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|v| v.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    if let Ok(i) = id.parse::<usize>() {
                        if let Some(chunk) = chunks.get_mut(i) {
                            *chunk = Chunk::Text(decode_pieces(&pieces));
                        }
                    }
                }
            }
        }
        Ok((chunks_render(&chunks), covered_spans))
    }
}

enum Chunk {
    Text(String),
    Protected(String),
}

fn chunks_render(chunks: &[Chunk]) -> String {
    chunks
        .iter()
        .map(|c| match c {
            Chunk::Text(t) => t.as_str(),
            Chunk::Protected(original) => original.as_str(),
        })
        .collect()
}

fn decode_pieces(pieces: &[String]) -> String {
    const SPECIALS: [&str; 5] = ["<s>", "</s>", "<unk>", "<pad>", "<mask>"];
    let joined: String = pieces
        .iter()
        .filter(|p| {
            !SPECIALS.contains(&p.as_str()) && !p.starts_with("<2")
        })
        .cloned()
        .collect::<Vec<_>>()
        .concat();
    let decoded = joined.replace('\u{2581}', " ").trim().to_string();
    // Shared-core repetition fold: breaks opus-mt greedy whole-phrase
    // loops on short inputs (translation-core::pipeline::tokens).
    translation_core::pipeline::tokens::fold_repetition(&decoded)
}

fn mono_now() -> u64 {
    use std::time::SystemTime;
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn chrono_free_now() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}
