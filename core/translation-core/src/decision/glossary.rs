//! Three-level glossary (docs/06): GLOBAL / DOMAIN / USER scopes,
//! priority User > Domain > Global; security rules always outrank
//! glossaries; same-level conflicts at same specificity are rejected at
//! snapshot build time.

use serde::{Deserialize, Serialize};

use crate::contract::errors::SegmentError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GlossaryScope {
    Global,
    Domain,
    User,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MatchMode {
    Exact,
    WholeWord,
    Prefix,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GlossaryAction {
    /// Keep the term untranslated.
    Keep,
    /// Force translation using the target field.
    ForceTranslation,
    /// Render bilingually: "Settings（设置）".
    Bilingual,
    /// Map to a custom target term.
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlossaryEntry {
    pub id: String,
    pub scope: GlossaryScope,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    pub source_pattern: String,
    pub match_mode: MatchMode,
    pub case_sensitive: bool,
    pub action: GlossaryAction,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    pub priority: u32,
    pub version: u32,
}

impl GlossaryEntry {
    fn specificity(&self) -> u32 {
        match self.match_mode {
            MatchMode::Exact => 3,
            MatchMode::WholeWord => 2,
            MatchMode::Prefix => 1,
        }
    }

    fn sort_key(&self) -> (GlossaryScope, u32, u32, String) {
        // Higher scope/specificity/priority sorts first; id stabilizes.
        (
            self.scope,
            self.specificity(),
            self.priority,
            self.id.clone(),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlossarySnapshot {
    pub version: u32,
    pub entries: Vec<GlossaryEntry>,
}

impl GlossarySnapshot {
    /// Build a snapshot; rejects same-level same-specificity conflicts
    /// (identical pattern + scope) instead of silently choosing.
    pub fn build(version: u32, mut entries: Vec<GlossaryEntry>) -> Result<Self, SegmentError> {
        let mut seen: std::collections::BTreeSet<(GlossaryScope, String, bool)> =
            Default::default();
        for e in &entries {
            let key = (e.scope, e.source_pattern.to_lowercase(), e.case_sensitive);
            if !seen.insert(key) {
                return Err(SegmentError::InvalidSegment {
                    field: "glossary".into(),
                    detail: format!(
                        "conflicting duplicate entry {} for pattern {:?} in scope {:?}",
                        e.id, e.source_pattern, e.scope
                    ),
                });
            }
        }
        entries.sort_by_key(|e| std::cmp::Reverse(e.sort_key()));
        Ok(Self { version, entries })
    }

    pub fn snapshot_id(&self) -> String {
        format!("gloss-v{}", self.version)
    }

    /// Find the winning entry for a whole text token. Security rules are
    /// applied by the decision engine *before* glossary lookup, so a
    /// glossary match can never unprotect a hard span.
    pub fn lookup(&self, word: &str) -> Option<&GlossaryEntry> {
        self.entries.iter().find(|e| self.matches(e, word))
    }

    fn matches(&self, e: &GlossaryEntry, word: &str) -> bool {
        // ASCII-only case folding keeps this bounded and predictable.
        let pat_lower = e.source_pattern.to_ascii_lowercase();
        let word_lower = word.to_ascii_lowercase();
        let (pat, w): (&str, &str) = if e.case_sensitive {
            (e.source_pattern.as_str(), word)
        } else {
            (pat_lower.as_str(), word_lower.as_str())
        };
        match e.match_mode {
            MatchMode::Exact => pat == w,
            MatchMode::WholeWord => {
                // word-level equality after trimming punctuation edges
                let trimmed = w.trim_matches(|c: char| !c.is_alphanumeric());
                pat == trimmed
            }
            MatchMode::Prefix => w.starts_with(pat) && pat.len() >= 3,
        }
    }
}

/// Default software-engineering domain terms (docs/06 examples).
pub fn default_domain_entries(version: u32) -> Vec<GlossaryEntry> {
    let mk =
        |id: &str, pattern: &str, action: GlossaryAction, target: Option<&str>| GlossaryEntry {
            id: id.into(),
            scope: GlossaryScope::Domain,
            domain: Some("Software Engineering".into()),
            source_pattern: pattern.into(),
            match_mode: MatchMode::WholeWord,
            case_sensitive: false,
            action,
            target: target.map(str::to_string),
            priority: 1,
            version,
        };
    vec![
        mk("g-dep", "dependency", GlossaryAction::Custom, Some("依赖")),
        mk("g-mw", "middleware", GlossaryAction::Custom, Some("中间件")),
        mk("g-repo", "repository", GlossaryAction::Custom, Some("仓库")),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_scope_beats_domain() {
        let snap = GlossarySnapshot::build(
            1,
            vec![
                GlossaryEntry {
                    id: "u1".into(),
                    scope: GlossaryScope::User,
                    domain: None,
                    source_pattern: "repository".into(),
                    match_mode: MatchMode::WholeWord,
                    case_sensitive: false,
                    action: GlossaryAction::Keep,
                    target: None,
                    priority: 1,
                    version: 1,
                },
                default_domain_entries(1).into_iter().next().unwrap(),
            ],
        )
        .unwrap();
        let hit = snap.lookup("repository").unwrap();
        assert_eq!(hit.scope, GlossaryScope::User);
    }

    #[test]
    fn conflicts_rejected() {
        let e = default_domain_entries(1).into_iter().next().unwrap();
        let dup = GlossaryEntry {
            id: "dup".into(),
            ..e.clone()
        };
        let err = GlossarySnapshot::build(1, vec![e, dup]).unwrap_err();
        assert!(matches!(err, SegmentError::InvalidSegment { field, .. } if field == "glossary"));
    }

    #[test]
    fn generic_type_stays_code() {
        // Glossary matches whole words; "Repository<T>" is not a whole
        // word match for "repository" (punctuation trimming keeps the
        // angle bracket content out of the trimmed token).
        let snap = GlossarySnapshot::build(1, default_domain_entries(1)).unwrap();
        assert!(snap.lookup("Repository<T>").is_none());
        assert!(snap.lookup("repository").is_some());
        assert!(snap.lookup("The repository contains middleware.").is_none());
    }
}
