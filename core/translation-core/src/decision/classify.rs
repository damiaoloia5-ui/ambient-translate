//! Orthogonal semantic classification (docs/05: kind/role/entityType
//! are independent axes; role comes from the adapter, kind from the
//! engine, entity types from span evidence).

use crate::contract::segment::{EntityType, ProtectedSpanType, SemanticKind};

/// Classify the `kind` axis from coverage ratio and span evidence.
/// Role stays adapter-owned and is never recomputed here.
pub fn classify_kind(raw: &str, spans: &[(u32, u32, ProtectedSpanType)]) -> SemanticKind {
    let total = raw.len() as u32;
    if total == 0 {
        return SemanticKind::Unknown;
    }
    let covered: u32 = spans.iter().map(|(s, e, _)| e - s).sum();
    let ratio = covered as f64 / total as f64;

    if ratio >= 0.999 {
        // Fully covered: kind follows the dominant span type.
        return match dominant_type(spans) {
            Some(t) => span_type_to_kind(&t),
            None => SemanticKind::Unknown,
        };
    }
    if ratio > 0.0 {
        return SemanticKind::MixedContent;
    }
    // No protection: letters => prose, else punctuation/symbol only.
    let has_letter = raw.chars().any(|c| c.is_alphabetic());
    let has_cjk = raw.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c));
    if has_letter || has_cjk {
        SemanticKind::Prose
    } else {
        SemanticKind::Unknown
    }
}

fn dominant_type(spans: &[(u32, u32, ProtectedSpanType)]) -> Option<ProtectedSpanType> {
    let mut counts: std::collections::BTreeMap<String, (usize, ProtectedSpanType)> =
        Default::default();
    for (_, _, t) in spans {
        let e = counts.entry(format!("{t:?}")).or_insert((0, t.clone()));
        e.0 += 1;
    }
    counts.into_values().max_by_key(|(c, _)| *c).map(|(_, t)| t)
}

fn span_type_to_kind(t: &ProtectedSpanType) -> SemanticKind {
    use ProtectedSpanType::*;
    match t {
        InlineCode | Command => SemanticKind::Code,
        Url | Email | IpAddress | Domain | Path => SemanticKind::Locator,
        Version | Number => SemanticKind::Numeric,
        Hash | Uuid => SemanticKind::Identifier,
        Latex | Formula => SemanticKind::Formula,
        ApiName | FunctionName | ClassName | VariableName | PackageName => SemanticKind::Code,
        Entity | Other => SemanticKind::Identifier,
    }
}

/// Map a span type to the entity type axis when one applies.
pub fn entity_type_of(t: &ProtectedSpanType) -> Option<EntityType> {
    use EntityType as E;
    use ProtectedSpanType as P;
    Some(match t {
        P::InlineCode => E::InlineCode,
        P::Command => E::Command,
        P::Path => E::Path,
        P::Url => E::Url,
        P::Email => E::Email,
        P::IpAddress => E::IpAddress,
        P::Domain => E::Domain,
        P::Version => E::Version,
        P::Hash => E::Hash,
        P::Uuid => E::Uuid,
        P::ApiName => E::ApiName,
        P::FunctionName => E::FunctionName,
        P::ClassName => E::ClassName,
        P::VariableName => E::VariableName,
        P::PackageName => E::PackageName,
        P::Latex => E::Latex,
        P::Entity | P::Other | P::Number | P::Formula => return None,
    })
}
