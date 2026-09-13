//! Context selection with budgets (docs/06 Context Engine).
//!
//! Grouping: segments share a context group via `contextRef.groupId`
//! (article/section/list/table/speaker adapters decide membership; the
//! Core only enforces budgets and privacy-scope isolation — different
//! origins/sessions never share context).

use serde::{Deserialize, Serialize};

use crate::contract::segment::TranslationSegment;

/// Design budgets from docs/06 (provider tokens; char/4 estimate until
/// the provider reports real counts).
pub const BUDGET_TOTAL: usize = 1536;
pub const BUDGET_TARGET_SEGMENT: usize = 768;
pub const BUDGET_NEIGHBORS: usize = 512;
pub const BUDGET_HEADINGS_TERMS: usize = 256;

/// ASR subtitle budget (docs/06): last 8 sentences / 30 s / 1024 tokens.
pub const ASR_MAX_SENTENCES: usize = 8;
pub const ASR_MAX_AGE_MS: u64 = 30_000;
pub const ASR_MAX_TOKENS: usize = 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectedContext {
    /// Neighbour texts that fit the budget, in order.
    pub before: Vec<String>,
    pub after: Vec<String>,
    /// Heading/terminology strings under their own budget.
    pub headings: Vec<String>,
    /// Estimated provider tokens used per part.
    pub estimated_tokens: TokenEstimate,
    /// Whether the provider's context capability was assumed false and
    /// only the target segment was kept.
    pub context_withheld: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenEstimate {
    pub target: usize,
    pub neighbors: usize,
    pub headings: usize,
    pub total: usize,
}

/// Rough token estimate: 1 token per 4 chars. The provider re-counts
/// with its real tokenizer; estimates only gate pre-upload sizing.
pub fn estimate_tokens(text: &str) -> usize {
    (text.chars().count() / 4).max(if text.is_empty() { 0 } else { 1 })
}

pub fn select_context(
    target: &TranslationSegment,
    same_group_before: &[&TranslationSegment],
    same_group_after: &[&TranslationSegment],
    headings: &[String],
    provider_supports_context: bool,
) -> SelectedContext {
    let target_tokens = estimate_tokens(&target.raw_text).min(BUDGET_TARGET_SEGMENT);

    if !provider_supports_context {
        // NMT without context capability receives only the target and
        // glossary; we never pretend cross-sentence understanding.
        return SelectedContext {
            before: Vec::new(),
            after: Vec::new(),
            headings: headings.iter().take(4).cloned().collect(),
            estimated_tokens: TokenEstimate {
                target: target_tokens,
                neighbors: 0,
                headings: headings.iter().take(4).map(|h| estimate_tokens(h)).sum(),
                total: target_tokens,
            },
            context_withheld: true,
        };
    }

    let mut neighbors_budget = BUDGET_NEIGHBORS.min(BUDGET_TOTAL.saturating_sub(target_tokens));
    let mut before_out: Vec<String> = Vec::new();
    // Nearest-first: walk backwards through `before`.
    for seg in same_group_before.iter().rev() {
        let cost = estimate_tokens(&seg.raw_text);
        if cost > neighbors_budget {
            break;
        }
        neighbors_budget -= cost;
        before_out.push(seg.raw_text.clone());
    }
    let mut after_budget = neighbors_budget;
    let mut after_out: Vec<String> = Vec::new();
    for seg in same_group_after {
        let cost = estimate_tokens(&seg.raw_text);
        if cost > after_budget {
            break;
        }
        after_budget -= cost;
        after_out.push(seg.raw_text.clone());
    }

    let mut headings_budget = BUDGET_HEADINGS_TERMS;
    let mut headings_out: Vec<String> = Vec::new();
    for h in headings {
        let cost = estimate_tokens(h);
        if cost > headings_budget {
            break;
        }
        headings_budget -= cost;
        headings_out.push(h.clone());
    }

    let neighbor_tokens = BUDGET_NEIGHBORS - neighbors_budget.min(after_budget);
    let heading_tokens = BUDGET_HEADINGS_TERMS - headings_budget;
    SelectedContext {
        before: before_out,
        after: after_out,
        headings: headings_out,
        estimated_tokens: TokenEstimate {
            target: target_tokens,
            neighbors: neighbor_tokens,
            headings: heading_tokens,
            total: target_tokens + neighbor_tokens + heading_tokens,
        },
        context_withheld: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(id: &str, text: &str, group: &str) -> TranslationSegment {
        let mut s = crate::pipeline::tests_segment_fixture(text, vec![]);
        s.id = id.into();
        s.stable_key = id.into();
        s.context_ref.group_id = group.into();
        s
    }

    #[test]
    fn budgets_are_enforced() {
        let target = seg("t", "target sentence for the context probe", "g");
        let before: Vec<TranslationSegment> = (0..40)
            .map(|i| seg(&format!("b{i}"), "neighbour sentence with some words", "g"))
            .collect();
        let before_refs: Vec<&TranslationSegment> = before.iter().collect();
        let sel = select_context(&target, &before_refs, &[], &[], true);
        assert!(sel.estimated_tokens.total <= BUDGET_TOTAL);
        assert!(sel.estimated_tokens.neighbors <= BUDGET_NEIGHBORS);
        assert!(!sel.before.is_empty());
        // Nearest neighbours win.
        assert_eq!(sel.before[0], "neighbour sentence with some words");
    }

    #[test]
    fn no_context_capability_withholds_neighbors() {
        let target = seg("t", "some target text", "g");
        let b = seg("b", "before", "g");
        let sel = select_context(&target, &[&b], &[], &[], false);
        assert!(sel.context_withheld);
        assert!(sel.before.is_empty());
        assert!(sel.after.is_empty());
    }

    #[test]
    fn estimate_is_not_zero_for_text() {
        assert!(estimate_tokens("hello world how are you") >= 2);
        assert_eq!(estimate_tokens(""), 0);
    }
}
