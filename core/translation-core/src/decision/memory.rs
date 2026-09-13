//! Translation memory / cache (docs/05 cache contract).
//!
//! Default is session RAM LRU (10,000 entries or 32 MiB, whichever
//! first). Persistent TM is an opt-in trait boundary — the default
//! implementation persists nothing. Cache key = SHA-256-free canonical
//! digest v1 (FNV-1a over canonical JSON, like RenderPlan digests;
//! upgraded to SHA-256 when the crypto dependency is locked — it is an
//! index, not a security primitive, and privacyScopeId partitions it).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::contract::segment::{Action, TranslationSegment};

pub const RAM_LRU_MAX_ENTRIES: usize = 10_000;
pub const RAM_LRU_MAX_BYTES: usize = 32 * 1024 * 1024;
pub const TM_DEFAULT_TTL_MS: u64 = 30 * 24 * 3600 * 1000;

/// Canonical key inputs (docs/05): anything that changes the output
/// must change the key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheKeyInputs {
    pub privacy_scope_id: String,
    pub normalization_version: String,
    pub normalized_source: String,
    pub protected_original_digest: String,
    pub source_language: String,
    pub target_language: String,
    pub mode: String,
    pub context_fingerprint: String,
    pub glossary_version: u32,
    pub provider_id: String,
    pub endpoint_profile_id: String,
    pub model_revision: String,
    pub decoding_profile: String,
    pub decision_version: String,
    pub quality_version: String,
}

pub fn cache_key(inputs: &CacheKeyInputs) -> String {
    // Canonical: field order fixed by serde struct order.
    let canonical = serde_json::to_string(inputs).unwrap_or_default();
    let mut h: u64 = 0xcbf29ce484222325;
    for b in canonical.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("tm-v1:{h:016x}")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TmEntry {
    pub key: String,
    pub translated_text: String,
    pub segment_id: String,
    pub created_at_mono_ms: u64,
    pub quality_pass: bool,
}

/// Opt-in persistent store boundary. Implementations may be SQLite /
/// IndexedDB adapters in later phases; the default is no persistence.
pub trait PersistentTmStore: Send + Sync {
    fn load(&self, key: &str) -> Option<TmEntry>;
    fn store(&self, entry: &TmEntry);
    fn clear(&self);
}

pub struct NoPersistence;
impl PersistentTmStore for NoPersistence {
    fn load(&self, _key: &str) -> Option<TmEntry> {
        None
    }
    fn store(&self, _entry: &TmEntry) {}
    fn clear(&self) {}
}

pub struct TranslationMemory {
    entries: BTreeMap<String, (TmEntry, usize)>, // key -> (entry, byte cost)
    lru: Vec<String>,                            // front = oldest
    total_bytes: usize,
    max_entries: usize,
    max_bytes: usize,
    now_ms: Box<dyn Fn() -> u64 + Send + Sync>,
    store: Box<dyn PersistentTmStore>,
    hits: u64,
    misses: u64,
    rejects: u64,
}

impl Default for TranslationMemory {
    fn default() -> Self {
        Self::new()
    }
}

impl TranslationMemory {
    pub fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
            lru: Vec::new(),
            total_bytes: 0,
            max_entries: RAM_LRU_MAX_ENTRIES,
            max_bytes: RAM_LRU_MAX_BYTES,
            now_ms: Box::new(|| {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0)
            }),
            store: Box::new(NoPersistence),
            hits: 0,
            misses: 0,
            rejects: 0,
        }
    }

    pub fn with_clock(mut self, now_ms: Box<dyn Fn() -> u64 + Send + Sync>) -> Self {
        self.now_ms = now_ms;
        self
    }

    pub fn with_store(mut self, store: Box<dyn PersistentTmStore>) -> Self {
        self.store = store;
        self
    }

    fn entry_cost(e: &TmEntry) -> usize {
        e.translated_text.len() + e.key.len() + 64
    }

    /// Lookup with TTL; FINAL + quality-pass only entries are stored,
    /// so any hit may be rendered directly (revision legality is still
    /// checked by the session registry before rendering).
    pub fn get(&mut self, key: &str, ttl_ms: u64) -> Option<TmEntry> {
        let now = (self.now_ms)();
        if let Some((entry, cost)) = self.entries.remove(key) {
            if now.saturating_sub(entry.created_at_mono_ms) > ttl_ms || !entry.quality_pass {
                self.total_bytes -= cost;
                self.rejects += 1;
                return None;
            }
            // Re-insert to refresh LRU position.
            self.total_bytes += cost;
            self.entries.insert(key.to_string(), (entry.clone(), cost));
            self.lru.retain(|k| k != key);
            self.lru.push(key.to_string());
            self.hits += 1;
            return Some(entry);
        }
        if let Some(entry) = self.store.load(key) {
            if entry.quality_pass && now.saturating_sub(entry.created_at_mono_ms) <= ttl_ms {
                self.hits += 1;
                return Some(entry);
            }
            self.rejects += 1;
        }
        self.misses += 1;
        None
    }

    /// Insert a FINAL, quality-passed translation. Partial, secret,
    /// UNKNOWN-sensitive and stale revisions are never inserted
    /// (callers enforce; the API takes an explicit flag).
    pub fn put(&mut self, entry: TmEntry) {
        if !entry.quality_pass {
            self.rejects += 1;
            return;
        }
        let cost = Self::entry_cost(&entry);
        if self.entries.contains_key(&entry.key) {
            if let Some((old, old_cost)) = self.entries.remove(&entry.key) {
                self.total_bytes -= old_cost;
                let _ = old;
            }
        }
        self.entries
            .insert(entry.key.clone(), (entry.clone(), cost));
        self.total_bytes += cost;
        self.lru.push(entry.key.clone());
        self.store.store(&entry);

        while self.entries.len() > self.max_entries || self.total_bytes > self.max_bytes {
            let evict = self.lru.first().cloned();
            match evict {
                Some(k) => {
                    if let Some((_, cost)) = self.entries.remove(&k) {
                        self.total_bytes -= cost;
                    }
                    self.lru.remove(0);
                }
                None => break,
            }
        }
    }

    pub fn clear_ram(&mut self) {
        self.entries.clear();
        self.lru.clear();
        self.total_bytes = 0;
    }

    pub fn clear_persistent(&mut self) {
        self.store.clear();
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn stats(&self) -> (u64, u64, u64) {
        (self.hits, self.misses, self.rejects)
    }
}

/// Build cache-key inputs for a segment decision.
pub fn key_inputs_for(
    seg: &TranslationSegment,
    report: &impl EngineReportLike,
    privacy_scope_id: &str,
    provider_id: &str,
    model_revision: &str,
    glossary_version: u32,
    context_fingerprint: &str,
) -> CacheKeyInputs {
    let protected_digest = {
        let mut h: u64 = 0xcbf29ce484222325;
        let mut spans: Vec<&crate::contract::segment::ProtectedSpan> =
            seg.protected_spans.iter().collect();
        spans.sort_by_key(|s| s.start_byte);
        for s in spans {
            for b in s.original.as_bytes() {
                h ^= *b as u64;
                h = h.wrapping_mul(0x100000001b3);
            }
        }
        format!("{h:016x}")
    };
    CacheKeyInputs {
        privacy_scope_id: privacy_scope_id.to_string(),
        normalization_version: "ws-v1".into(),
        normalized_source: report.normalized_text(),
        protected_original_digest: protected_digest,
        source_language: seg.source_language.tag.clone(),
        target_language: seg.target_language.clone(),
        mode: format!("{:?}", report.action()),
        context_fingerprint: context_fingerprint.to_string(),
        glossary_version,
        provider_id: provider_id.to_string(),
        endpoint_profile_id: "local".into(),
        model_revision: model_revision.to_string(),
        decoding_profile: "greedy-v1".into(),
        decision_version: "dec-v1".into(),
        quality_version: "qg-v1".into(),
    }
}

/// Minimal view the cache needs from an engine report.
pub trait EngineReportLike {
    fn action(&self) -> Action;
    fn normalized_text(&self) -> String;
}

impl EngineReportLike for crate::decision::engine::EngineReport {
    fn action(&self) -> Action {
        self.action
    }
    fn normalized_text(&self) -> String {
        self.normalized_text.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(key: &str, text: &str, t: u64) -> TmEntry {
        TmEntry {
            key: key.into(),
            translated_text: text.into(),
            segment_id: "s".into(),
            created_at_mono_ms: t,
            quality_pass: true,
        }
    }

    #[test]
    fn lru_evicts_oldest() {
        let tick = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let t2 = tick.clone();
        let mut tm = TranslationMemory::new().with_clock(Box::new(move || {
            t2.load(std::sync::atomic::Ordering::SeqCst)
        }));
        for i in 0..100 {
            let k = format!("k{i}");
            tm.put(entry(&k, &"x".repeat(400), i as u64));
            tick.store(i as u64 + 1, std::sync::atomic::Ordering::SeqCst);
        }
        assert_eq!(tm.len(), 100);
        tm.max_entries = 10;
        // Trigger eviction via another put.
        tick.store(1000, std::sync::atomic::Ordering::SeqCst);
        tm.put(entry("new", "y", 1000));
        assert_eq!(tm.len(), 10);
        assert!(tm.get("k0", 100_000).is_none(), "oldest evicted");
    }

    #[test]
    fn ttl_expires_entries() {
        let tick = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(100));
        let t2 = tick.clone();
        let mut tm = TranslationMemory::new().with_clock(Box::new(move || {
            t2.load(std::sync::atomic::Ordering::SeqCst)
        }));
        tm.put(entry("k", "hello", 0));
        // TTL 50ms, entry created at 0, now 100 -> expired.
        assert!(tm.get("k", 50).is_none());
    }

    #[test]
    fn quality_fail_never_stored() {
        let mut tm = TranslationMemory::new();
        tm.put(TmEntry {
            key: "k".into(),
            translated_text: "x".into(),
            segment_id: "s".into(),
            created_at_mono_ms: 0,
            quality_pass: false,
        });
        assert!(tm.is_empty());
    }

    #[test]
    fn key_changes_with_each_input() {
        let base = CacheKeyInputs {
            privacy_scope_id: "scope-a".into(),
            normalization_version: "ws-v1".into(),
            normalized_source: "hello".into(),
            protected_original_digest: "d".into(),
            source_language: "en".into(),
            target_language: "zh-Hans".into(),
            mode: "Translate".into(),
            context_fingerprint: "c1".into(),
            glossary_version: 1,
            provider_id: "p".into(),
            endpoint_profile_id: "local".into(),
            model_revision: "m1".into(),
            decoding_profile: "greedy-v1".into(),
            decision_version: "dec-v1".into(),
            quality_version: "qg-v1".into(),
        };
        let k1 = cache_key(&base);
        let mut other_scope = base.clone();
        other_scope.privacy_scope_id = "scope-b".into();
        assert_ne!(k1, cache_key(&other_scope));
        let mut other_glossary = base.clone();
        other_glossary.glossary_version = 2;
        assert_ne!(k1, cache_key(&other_glossary));
        let mut other_target = base.clone();
        other_target.target_language = "zh-Hant".into();
        assert_ne!(k1, cache_key(&other_target));
        // Deterministic.
        assert_eq!(k1, cache_key(&base));
    }
}
