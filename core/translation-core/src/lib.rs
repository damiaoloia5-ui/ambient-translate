//! Ambient Translate — shared Translation Core.
//!
//! Ownership boundary (docs/03-system-architecture.md):
//! this crate owns decision rules, offset conversion, context budget,
//! glossary priority, cache keys, QualityGuard and session/revision state.
//! It must not depend on platform UI, HTTP, OS APIs, databases or GPU handles.
//!
//! Phase 1 scope: contract types with strict validation, the minimal
//! `analyze -> prepare -> accept` skeleton, protected-token scheme and
//! exact restore, plus the session legality state machine. Semantic
//! classification heuristics land in Phase 2 on top of these contracts.

pub mod contract;
pub mod decision;
pub mod pipeline;
pub mod session;

pub use contract::validate_segment;
pub use contract::{
    errors::SegmentError, Action, AnalyzeIssue, AnalyzeReport, Geometry, GeometrySpace,
    NormalizationRange, NormalizationRangeKind, PreparedRun, ProtectedSpan, ProtectedSpanStrategy,
    ProtectedSpanType, ProviderCapabilities, RenderHint, RenderMode, RenderPlan, RenderRun,
    SemanticClass, SemanticKind, SemanticRole, Sensitivity, SensitivityStatus, SourceType,
    TranscriptState, TranslationRequest, TranslationResponse, TranslationSegment,
};
pub use pipeline::codec::{
    codec_by_name, default_codec_id, MadladCodec, ProtectedSpanCodec, PuaCodec, ScanItem,
    DEFAULT_CODEC,
};
pub use pipeline::{accept, analyze, pipeline_fixture, prepare, prepare_with_codec};
pub use session::{SessionRegistry, SessionStateError};
