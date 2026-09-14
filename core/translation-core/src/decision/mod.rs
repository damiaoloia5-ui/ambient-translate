//! Decision engine (docs/06): sensitive pre-filter, normalization,
//! language candidates, DOM+parser protection, orthogonal semantic
//! classification, TRANSLATE/PARTIAL_TRANSLATE/KEEP/DEFER/BLOCK.
//!
//! Rules and bounded parsers handle the deterministic cases; DOM hints
//! (adapter-annotated spans) outrank lexical heuristics; heuristics
//! never override security exclusions. No LLM per-node classification.

pub mod classify;
pub mod context;
pub mod engine;
pub mod glossary;
pub mod language;
pub mod memory;
pub mod model_store;
pub mod normalize;
pub mod protect;
pub mod sensitive;

pub use engine::{DecisionEngine, EngineConfig};
pub use memory::{cache_key, CacheKeyInputs, TranslationMemory};
pub use model_store::{ManifestFile, ModelFiles, ModelStore, StoreError};
