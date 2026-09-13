//! Typed errors shared across bindings and IPC.
//!
//! The distinctions in docs/03 (typed error table) are load-bearing:
//! retry policy, user messaging, and privacy handling differ per variant.

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Error)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SegmentError {
    #[error("invalid segment: {field}: {detail}")]
    InvalidSegment { field: String, detail: String },
    #[error("unsupported schema version: {major}")]
    UnsupportedSchemaVersion { major: u64 },
    #[error("segment id mismatch: expected {expected}, got {got}")]
    SegmentIdMismatch { expected: String, got: String },
    #[error("request id mismatch: expected {expected}, got {got}")]
    RequestIdMismatch { expected: String, got: String },
    #[error("session mismatch: expected {expected}, got {got}")]
    SessionMismatch { expected: String, got: String },
    #[error("stale revision: current {current}, response carries {carried}")]
    StaleRevision { current: u32, carried: u32 },
    #[error("stale epoch: current {current}, response carries {carried}")]
    StaleEpoch { current: u32, carried: u32 },
    #[error("unsupported language pair: {from} -> {to}")]
    UnsupportedLanguage { from: String, to: String },
    #[error("permission denied: {reason}")]
    PermissionDenied { reason: String },
    #[error("protected content: {reason}")]
    ProtectedContent { reason: String },
    #[error("model unavailable: {reason}")]
    ModelUnavailable { reason: String },
    #[error("provider overloaded")]
    Overloaded,
    #[error("quality rejected: {code}: {detail}")]
    QualityRejected { code: String, detail: String },
    #[error("timeout after {deadline_ms} ms")]
    Timeout { deadline_ms: u64 },
    #[error("no audio or unknown audio source")]
    NoAudioOrUnknown,
    #[error("message exceeds IPC limit: {bytes} > {limit}")]
    MessageTooLarge { bytes: usize, limit: usize },
    #[error("serialization failed: {detail}")]
    Serialization { detail: String },
}
