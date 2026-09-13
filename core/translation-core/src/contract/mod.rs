//! Wire contract types (docs/05-translation-segment-contract.md v1).
//!
//! All span offsets are **half-open UTF-8 byte ranges** into `rawText`.
//! Validation enforces: char boundaries, `slice == original`, no overlap,
//! bounded sizes, bounded metadata, and `schemaVersion` major match.

pub mod errors;
pub mod geometry;
pub mod segment;
pub mod validate;

pub use geometry::{TransformError, TransformSnapshot};
pub use segment::*;
pub use validate::validate_segment;
