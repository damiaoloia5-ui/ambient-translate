//! Session / documentEpoch / revision legality state machine.
//!
//! The Core owns which responses may still be rendered: a response is
//! legal only for the exact (session, epoch, revision) it was prepared
//! against. Route changes and content updates bump the epoch/revision
//! and make older responses stale (counted, never rendered, never
//! cached). The registry is pure state: no clocks, no IO; hosts drive
//! it via explicit events so tests can use a virtual clock.

use std::collections::BTreeMap;

use crate::contract::errors::SegmentError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionEntry {
    pub session_id: String,
    pub current_epoch: u32,
    /// Per-stable-key latest revision within the current epoch.
    pub revisions: BTreeMap<String, u32>,
}

#[derive(Debug)]
pub struct SessionRegistry {
    sessions: BTreeMap<String, SessionEntry>,
}

impl Default for SessionRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionStateError {
    UnknownSession(String),
    ResponseStale {
        session: String,
        current: u32,
        carried: u32,
    },
    RevisionStale {
        stable_key: String,
        current: u32,
        carried: u32,
    },
}

impl std::fmt::Display for SessionStateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SessionStateError::UnknownSession(s) => write!(f, "unknown session {s}"),
            SessionStateError::ResponseStale {
                session,
                current,
                carried,
            } => {
                write!(
                    f,
                    "session {session} moved to epoch {current}, response carries {carried}"
                )
            }
            SessionStateError::RevisionStale {
                stable_key,
                current,
                carried,
            } => {
                write!(
                    f,
                    "{stable_key} moved to revision {current}, response carries {carried}"
                )
            }
        }
    }
}

impl std::error::Error for SessionStateError {}

impl SessionRegistry {
    pub fn new() -> Self {
        Self {
            sessions: BTreeMap::new(),
        }
    }

    /// Register (or re-register) a session. Re-registration resets the
    /// epoch: used when a fresh session id replaces an old one.
    pub fn register(&mut self, session_id: &str) {
        self.sessions.insert(
            session_id.to_string(),
            SessionEntry {
                session_id: session_id.to_string(),
                current_epoch: 1,
                revisions: BTreeMap::new(),
            },
        );
    }

    /// Navigation / route / window-source change: bump the epoch and
    /// invalidate every tracked revision.
    pub fn bump_epoch(&mut self, session_id: &str) -> Result<u32, SessionStateError> {
        let entry = self
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| SessionStateError::UnknownSession(session_id.into()))?;
        entry.current_epoch += 1;
        entry.revisions.clear();
        Ok(entry.current_epoch)
    }

    /// Content update within the same epoch: bump the revision for one
    /// stable key, returning the new value.
    pub fn bump_revision(
        &mut self,
        session_id: &str,
        stable_key: &str,
    ) -> Result<u32, SessionStateError> {
        let entry = self
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| SessionStateError::UnknownSession(session_id.into()))?;
        let next = entry.revisions.get(stable_key).map(|r| r + 1).unwrap_or(1);
        entry.revisions.insert(stable_key.to_string(), next);
        Ok(next)
    }

    pub fn current(&self, session_id: &str) -> Result<&SessionEntry, SessionStateError> {
        self.sessions
            .get(session_id)
            .ok_or_else(|| SessionStateError::UnknownSession(session_id.into()))
    }

    /// Legality check before a response may be rendered or cached.
    pub fn admit_response(
        &self,
        session_id: &str,
        epoch: u32,
        stable_key: &str,
        revision: u32,
    ) -> Result<(), SessionStateError> {
        let entry = self
            .sessions
            .get(session_id)
            .ok_or_else(|| SessionStateError::UnknownSession(session_id.into()))?;
        if epoch != entry.current_epoch {
            return Err(SessionStateError::ResponseStale {
                session: session_id.into(),
                current: entry.current_epoch,
                carried: epoch,
            });
        }
        match entry.revisions.get(stable_key) {
            Some(&current) if current == revision => Ok(()),
            Some(&current) => Err(SessionStateError::RevisionStale {
                stable_key: stable_key.into(),
                current,
                carried: revision,
            }),
            None => Err(SessionStateError::RevisionStale {
                stable_key: stable_key.into(),
                current: 0,
                carried: revision,
            }),
        }
    }

    pub fn remove(&mut self, session_id: &str) {
        self.sessions.remove(session_id);
    }

    pub fn len(&self) -> usize {
        self.sessions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
    }
}

/// Bridge: map a registry error into the wire typed error set.
pub fn to_segment_error(e: SessionStateError) -> SegmentError {
    match e {
        SessionStateError::UnknownSession(s) => SegmentError::SessionMismatch {
            expected: s,
            got: "<unknown>".into(),
        },
        SessionStateError::ResponseStale {
            current, carried, ..
        } => SegmentError::StaleEpoch { current, carried },
        SessionStateError::RevisionStale {
            current, carried, ..
        } => SegmentError::StaleRevision { current, carried },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_bump_invalidates_old_responses() {
        let mut reg = SessionRegistry::new();
        reg.register("s1");
        let rev = reg.bump_revision("s1", "k1").unwrap();
        assert_eq!(rev, 1);
        reg.admit_response("s1", 1, "k1", 1).unwrap();

        let e2 = reg.bump_epoch("s1").unwrap();
        assert_eq!(e2, 2);
        let err = reg.admit_response("s1", 1, "k1", 1).unwrap_err();
        assert!(matches!(
            err,
            SessionStateError::ResponseStale {
                current: 2,
                carried: 1,
                ..
            }
        ));
    }

    #[test]
    fn revision_bump_rejects_old_revision_same_epoch() {
        let mut reg = SessionRegistry::new();
        reg.register("s1");
        reg.bump_revision("s1", "k1").unwrap();
        let r2 = reg.bump_revision("s1", "k1").unwrap();
        assert_eq!(r2, 2);
        let err = reg.admit_response("s1", 1, "k1", 1).unwrap_err();
        assert!(matches!(
            err,
            SessionStateError::RevisionStale {
                current: 2,
                carried: 1,
                ..
            }
        ));
        reg.admit_response("s1", 1, "k1", 2).unwrap();
    }

    #[test]
    fn epoch_reset_clears_revisions() {
        let mut reg = SessionRegistry::new();
        reg.register("s1");
        reg.bump_revision("s1", "a").unwrap();
        reg.bump_epoch("s1").unwrap();
        let e = reg.current("s1").unwrap();
        assert!(e.revisions.is_empty());
    }

    #[test]
    fn unknown_session_rejected() {
        let reg = SessionRegistry::new();
        let err = reg.admit_response("ghost", 1, "k", 1).unwrap_err();
        assert!(matches!(err, SessionStateError::UnknownSession(_)));
    }
}
