//! Contract v1 data types. Field semantics come from
//! docs/05-translation-segment-contract.md and must not drift.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const CONTRACT_SCHEMA_VERSION: &str = "1.0";
pub const CONTRACT_SCHEMA_MAJOR: u64 = 1;

/// Hard cap from the contract: 16 KiB of raw UTF-8 per segment.
pub const RAW_TEXT_MAX_BYTES: usize = 16 * 1024;
/// Metadata bounds: 64 keys, 8 KiB total encoded size.
pub const METADATA_MAX_KEYS: usize = 64;
pub const METADATA_MAX_TOTAL_BYTES: usize = 8 * 1024;
/// IPC-level message cap (docs/03) applies to serialized envelopes.
pub const IPC_MESSAGE_MAX_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SourceType {
    Dom,
    Uia,
    Ocr,
    Asr,
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SemanticKind {
    Prose,
    MixedContent,
    Code,
    Identifier,
    Locator,
    Numeric,
    Formula,
    NamedEntity,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SemanticRole {
    Body,
    Heading,
    Navigation,
    Button,
    Label,
    Tooltip,
    FormText,
    ErrorMessage,
    TableCell,
    Caption,
    Subtitle,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EntityType {
    InlineCode,
    Command,
    Path,
    Url,
    Email,
    IpAddress,
    Domain,
    Version,
    Hash,
    Uuid,
    ApiName,
    FunctionName,
    ClassName,
    VariableName,
    PackageName,
    Latex,
    PersonName,
    Brand,
    ProductName,
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticClass {
    pub kind: SemanticKind,
    pub role: SemanticRole,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entity_type: Option<EntityType>,
    pub confidence: f64,
    pub evidence: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ProtectedSpanStrategy {
    /// Byte-exact preservation (code, paths, locators, numbers).
    Exact,
    /// Glossary-driven term mapping is allowed.
    Glossary,
    /// Proper names may render bilingually.
    BilingualName,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ProtectedSpanType {
    InlineCode,
    Command,
    Path,
    Url,
    Email,
    IpAddress,
    Domain,
    Version,
    Hash,
    Uuid,
    ApiName,
    FunctionName,
    ClassName,
    VariableName,
    PackageName,
    Latex,
    Number,
    Formula,
    Entity,
    Other,
}

impl ProtectedSpanType {
    /// Span types that MUST be byte-exact regardless of glossary.
    pub fn requires_exact(&self) -> bool {
        !matches!(self, ProtectedSpanType::Entity | ProtectedSpanType::Other)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtectedSpan {
    pub id: String,
    /// Half-open start offset in UTF-8 bytes into `rawText`.
    pub start_byte: u32,
    /// Half-open end offset in UTF-8 bytes into `rawText`.
    pub end_byte: u32,
    #[serde(rename = "type")]
    pub span_type: ProtectedSpanType,
    /// The exact original bytes; must equal `rawText[start..end]`.
    pub original: String,
    pub strategy: ProtectedSpanStrategy,
    pub evidence: Vec<String>,
    pub confidence: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GeometrySpace {
    DomCssPx,
    ScreenPhysicalPx,
    WindowPhysicalPx,
    ImagePx,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Geometry {
    pub space: GeometrySpace,
    pub source_id: String,
    pub rect: Rect,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub polygon: Option<Vec<(f64, f64)>>,
    pub capture_frame_id: String,
    pub transform_version: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LanguageStatus {
    Detected,
    Explicit,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanguageTag {
    /// BCP 47 tag; `und` allowed. Validated syntactically, never guessed.
    pub tag: String,
    pub status: LanguageStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceApp {
    pub adapter_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub process_tree: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_package: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceDocument {
    /// Opaque document id; never a live handle.
    pub document_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin_scope: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum NormalizationRangeKind {
    Identity,
    Folded,
    Mapped,
}

/// One entry of the normalization map: `[normalized_start, normalized_end)`
/// maps to raw range `[raw_start, raw_end)` (both UTF-8 bytes, half-open).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NormalizationRange {
    pub normalized_start: u32,
    pub normalized_end: u32,
    pub raw_start: u32,
    pub raw_end: u32,
    #[serde(default = "default_range_kind")]
    pub kind: NormalizationRangeKind,
}

fn default_range_kind() -> NormalizationRangeKind {
    NormalizationRangeKind::Identity
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextRef {
    pub group_id: String,
    pub version: u32,
    #[serde(default)]
    pub before_ids: Vec<String>,
    #[serde(default)]
    pub after_ids: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TranscriptState {
    Partial,
    Final,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transcript {
    pub state: TranscriptState,
    pub utterance_id: String,
    pub revision: u32,
    pub audio_start_ms: u64,
    pub audio_end_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speaker_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speaker_confidence: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RenderHint {
    Original,
    ReplaceText,
    Bilingual,
    Bubble,
    Overlay,
    SidePanel,
    Subtitle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SensitivityStatus {
    Safe,
    Sensitive,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sensitivity {
    pub status: SensitivityStatus,
    #[serde(default)]
    pub reasons: Vec<String>,
    #[serde(default)]
    pub scope: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslationSegment {
    pub schema_version: String,
    pub id: String,
    pub stable_key: String,
    pub session_id: String,
    pub document_epoch: u32,
    pub revision: u32,
    pub source_type: SourceType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_app: Option<SourceApp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_document: Option<SourceDocument>,
    pub source_language: LanguageTag,
    pub target_language: String,
    pub raw_text: String,
    pub normalized_text: String,
    #[serde(default)]
    pub normalization_map: Vec<NormalizationRange>,
    pub semantic: SemanticClass,
    #[serde(default)]
    pub protected_spans: Vec<ProtectedSpan>,
    pub context_ref: ContextRef,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounds: Option<Vec<Geometry>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extraction_confidence: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transcript: Option<Transcript>,
    pub observed_at_utc: String,
    pub captured_at_mono_ms: u64,
    pub render_hint: RenderHint,
    pub sensitive: Sensitivity,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Action {
    Translate,
    PartialTranslate,
    Keep,
    Defer,
    Block,
}

/// Issue attached to an analyze report. Hard issues are contract violations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "level", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AnalyzeIssue {
    Hard { code: String, detail: String },
    Soft { code: String, detail: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalyzeReport {
    pub segment_id: String,
    pub session_id: String,
    pub document_epoch: u32,
    pub revision: u32,
    pub action: Action,
    pub covered_bytes: u32,
    pub total_bytes: u32,
    pub issues: Vec<AnalyzeIssue>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LicenseStatus {
    Approved,
    Hold,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderCapabilities {
    pub provider_id: String,
    pub languages: Vec<String>,
    pub offline: bool,
    pub supports_context: bool,
    pub supports_structured_tokens: bool,
    /// ASR only: true streaming vs rolling-window simulation.
    pub supports_partial: bool,
    pub max_input_tokens: u32,
    pub max_batch_bytes: u32,
    pub model_revision: String,
    pub license_status: LicenseStatus,
}

/// One prepared run: tokenized text with nonce-bearing placeholders.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedRun {
    pub segment_id: String,
    pub run_index: u32,
    pub text: String,
    /// Placeholder id -> protected span id (for restore verification).
    pub token_map: BTreeMap<String, String>,
    pub nonce: String,
    /// ProtectedSpanCodec id that encoded this run ("pua" | "madlad");
    /// accept() rescans with the same codec. Defaults for artifacts
    /// serialized before the field existed.
    #[serde(default = "crate::pipeline::codec::default_codec_id")]
    pub codec: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslationRequest {
    pub request_id: String,
    pub profile_id: String,
    pub segment_ids: Vec<String>,
    pub prepared_runs: Vec<PreparedRun>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<serde_json::Value>,
    pub glossary_snapshot_id: String,
    pub locale_pair: (String, String),
    pub deadline_mono_ms: u64,
    pub policy_version: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ResponseSegmentStatus {
    Ok,
    Errored,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResponseSegment {
    pub id: String,
    pub source_revision: u32,
    pub text_or_runs: String,
    pub status: ResponseSegmentStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality_evidence: Option<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslationResponse {
    pub request_id: String,
    pub provider_id: String,
    pub model_revision: String,
    pub segments: Vec<ResponseSegment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RenderMode {
    ReplaceText,
    Bilingual,
    SidePanel,
    Subtitle,
}

/// A contiguous text run in the final rendered output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderRun {
    pub text: String,
    /// True when this run is byte-identical protected original text.
    pub is_protected: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderPlan {
    pub segment_id: String,
    /// Expected source revision for compare-and-swap at the renderer.
    pub expected_revision: u32,
    pub expected_source_digest: String,
    pub mode: RenderMode,
    pub runs: Vec<RenderRun>,
    pub geometry_version: u32,
    pub restore_token: String,
}
