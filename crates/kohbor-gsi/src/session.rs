//! Session start and continuity (GSI-INTAKE-SPEC §6). Raw match and platform
//! identifiers are reduced to keyed hashes before they are stored.

use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

fn keyed(key: &[u8; 32], label: &str, value: &str) -> String {
    let mut mac = HmacSha256::new_from_slice(key).expect("any key length");
    mac.update(label.as_bytes());
    mac.update(&[0]);
    mac.update(value.as_bytes());
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrentSession {
    pub session_id: String,
    pub match_key: String,
    pub owner_key: String,
    pub epoch: u64,
}

/// Persisted runtime state (`<data_directory>/runtime-state.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedSessions {
    pub schema_version: String,
    pub last_session_epoch: u64,
    pub current_session: Option<CurrentSession>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionChange {
    /// No usable match evidence in this payload; identity and watermark are kept.
    NoEvidence,
    Unchanged {
        epoch: u64,
    },
    /// First payload after an app restart that matches the persisted session.
    Resumed {
        epoch: u64,
    },
    Started {
        epoch: u64,
    },
    OwnerChanged {
        epoch: u64,
    },
}

/// A game whose payloads name no match (for example solo bots). Memory only: with no match
/// key, nothing could show after a restart that it is still the same game.
struct LocalSession {
    owner_key: String,
    epoch: u64,
}

pub struct SessionTracker {
    key: [u8; 32],
    last_epoch: u64,
    /// The session of a match that has an id. Never set together with `local`.
    current: Option<CurrentSession>,
    local: Option<LocalSession>,
    restored: bool,
    /// The player left the game after the last observed payload.
    left: bool,
}

impl SessionTracker {
    pub fn new(key: [u8; 32]) -> Self {
        Self {
            key,
            last_epoch: 0,
            current: None,
            local: None,
            restored: false,
            left: false,
        }
    }

    /// Restore persisted state. Epochs never move backwards.
    pub fn restore(key: [u8; 32], state: PersistedSessions) -> Self {
        let last = state
            .current_session
            .as_ref()
            .map_or(state.last_session_epoch, |c| {
                c.epoch.max(state.last_session_epoch)
            });
        Self {
            key,
            last_epoch: last,
            current: state.current_session,
            local: None,
            restored: true,
            left: false,
        }
    }

    pub fn persisted(&self) -> PersistedSessions {
        PersistedSessions {
            schema_version: "1.0.0".into(),
            last_session_epoch: self.last_epoch,
            current_session: self.current.clone(),
        }
    }

    /// The session of a match that has an id; `None` in a local session.
    pub fn current(&self) -> Option<&CurrentSession> {
        self.current.as_ref()
    }

    /// The epoch of the session, with or without a match id.
    pub fn epoch(&self) -> Option<u64> {
        self.local
            .as_ref()
            .map(|local| local.epoch)
            .or_else(|| self.current.as_ref().map(|current| current.epoch))
    }

    /// The session is a game whose payloads name no match.
    pub fn is_local(&self) -> bool {
        self.local.is_some()
    }

    /// The player left the game (menu, spectating or a custom game). A match with an id can
    /// still be rejoined, but a later payload that names no match belongs to another game.
    pub fn leave(&mut self) {
        self.left = true;
    }

    /// End the admitted session. The next admitted payload starts a new session,
    /// even when it carries the same match id and owner.
    pub fn end(&mut self) -> bool {
        self.restored = false;
        self.left = false;
        let had_local = self.local.take().is_some();
        self.current.take().is_some() || had_local
    }

    /// Observe one admitted payload with verified ownership.
    /// `new_session_id` supplies an opaque 128-bit identifier when a session starts.
    pub fn observe(
        &mut self,
        match_id: Option<&str>,
        owner_steamid64: u64,
        new_session_id: impl FnOnce() -> String,
    ) -> SessionChange {
        let owner_key = keyed(&self.key, "owner", &owner_steamid64.to_string());
        let left = std::mem::replace(&mut self.left, false);
        let Some(match_id) = match_id else {
            return self.observe_unnamed(owner_key, left);
        };
        let match_key = keyed(&self.key, "match", match_id);
        self.local = None;
        let restored = std::mem::replace(&mut self.restored, false);
        if let Some(cur) = &self.current {
            if cur.match_key == match_key && cur.owner_key == owner_key {
                return if restored {
                    SessionChange::Resumed { epoch: cur.epoch }
                } else {
                    SessionChange::Unchanged { epoch: cur.epoch }
                };
            }
            if cur.match_key == match_key {
                self.last_epoch += 1;
                self.current = Some(CurrentSession {
                    session_id: new_session_id(),
                    match_key,
                    owner_key,
                    epoch: self.last_epoch,
                });
                return SessionChange::OwnerChanged {
                    epoch: self.last_epoch,
                };
            }
        }
        self.last_epoch += 1;
        self.current = Some(CurrentSession {
            session_id: new_session_id(),
            match_key,
            owner_key,
            epoch: self.last_epoch,
        });
        SessionChange::Started {
            epoch: self.last_epoch,
        }
    }

    /// A payload that names no match. Inside a match that has an id it is a gap; otherwise it
    /// belongs to a local session (GSI-INTAKE-SPEC §6).
    fn observe_unnamed(&mut self, owner_key: String, left: bool) -> SessionChange {
        let session_owner = match (&self.local, &self.current) {
            (Some(local), _) => Some(&local.owner_key),
            (None, Some(current)) => Some(&current.owner_key),
            (None, None) => None,
        };
        let same_owner = session_owner == Some(&owner_key);
        if !left && same_owner {
            if let Some(local) = &self.local {
                return SessionChange::Unchanged { epoch: local.epoch };
            }
            // A restored session is unconfirmed until a payload names it.
            if !self.restored {
                return SessionChange::NoEvidence;
            }
        }
        let owner_changed = !left && !self.restored && session_owner.is_some() && !same_owner;
        self.current = None;
        self.restored = false;
        self.last_epoch += 1;
        let epoch = self.last_epoch;
        self.local = Some(LocalSession { owner_key, epoch });
        if owner_changed {
            SessionChange::OwnerChanged { epoch }
        } else {
            SessionChange::Started { epoch }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: [u8; 32] = [7; 32];
    const OWNER: u64 = 76_561_197_960_265_729;

    fn sid(n: &str) -> impl FnOnce() -> String + '_ {
        move || n.to_owned()
    }

    #[test]
    fn new_match_starts_session_and_same_match_continues() {
        let mut t = SessionTracker::new(KEY);
        assert_eq!(
            t.observe(Some("8000000001"), OWNER, sid("a")),
            SessionChange::Started { epoch: 1 }
        );
        assert_eq!(
            t.observe(Some("8000000001"), OWNER, sid("b")),
            SessionChange::Unchanged { epoch: 1 }
        );
        assert_eq!(t.observe(None, OWNER, sid("c")), SessionChange::NoEvidence);
        assert_eq!(
            t.observe(Some("8000000002"), OWNER, sid("d")),
            SessionChange::Started { epoch: 2 }
        );
    }

    #[test]
    fn game_without_a_match_id_gets_a_local_session_that_is_not_persisted() {
        let mut t = SessionTracker::new(KEY);
        assert_eq!(
            t.observe(None, OWNER, sid("a")),
            SessionChange::Started { epoch: 1 }
        );
        assert_eq!(
            t.observe(None, OWNER, sid("b")),
            SessionChange::Unchanged { epoch: 1 }
        );
        assert!(t.is_local());
        assert_eq!(t.epoch(), Some(1));
        assert!(t.current().is_none());
        let saved = t.persisted();
        assert_eq!(saved.current_session, None);
        assert_eq!(saved.last_session_epoch, 1);
        assert!(t.end());
        assert_eq!(t.epoch(), None);
    }

    #[test]
    fn leaving_separates_two_games_without_a_match_id() {
        let mut t = SessionTracker::new(KEY);
        t.observe(None, OWNER, sid("a"));
        t.leave();
        assert_eq!(
            t.observe(None, OWNER, sid("b")),
            SessionChange::Started { epoch: 2 }
        );
    }

    #[test]
    fn reconnect_keeps_the_match_but_an_unnamed_game_after_it_does_not() {
        let mut t = SessionTracker::new(KEY);
        t.observe(Some("8000000001"), OWNER, sid("a"));
        t.leave();
        assert_eq!(
            t.observe(Some("8000000001"), OWNER, sid("b")),
            SessionChange::Unchanged { epoch: 1 }
        );
        assert_eq!(t.observe(None, OWNER, sid("c")), SessionChange::NoEvidence);
        t.leave();
        assert_eq!(
            t.observe(None, OWNER, sid("d")),
            SessionChange::Started { epoch: 2 }
        );
        assert!(t.current().is_none());
    }

    #[test]
    fn restored_session_is_not_continued_by_a_payload_without_a_match_id() {
        let mut t = SessionTracker::new(KEY);
        t.observe(Some("8000000001"), OWNER, sid("a"));
        let mut restarted = SessionTracker::restore(KEY, t.persisted());
        assert_eq!(
            restarted.observe(None, OWNER, sid("b")),
            SessionChange::Started { epoch: 2 }
        );
    }

    #[test]
    fn owner_change_without_a_match_id_bumps_epoch() {
        let mut t = SessionTracker::new(KEY);
        t.observe(None, OWNER, sid("a"));
        assert_eq!(
            t.observe(None, OWNER + 1, sid("b")),
            SessionChange::OwnerChanged { epoch: 2 }
        );
    }

    #[test]
    fn owner_change_bumps_epoch() {
        let mut t = SessionTracker::new(KEY);
        t.observe(Some("8000000001"), OWNER, sid("a"));
        assert_eq!(
            t.observe(Some("8000000001"), OWNER + 1, sid("b")),
            SessionChange::OwnerChanged { epoch: 2 }
        );
    }

    #[test]
    fn restart_resumes_same_session_and_epochs_never_regress() {
        let mut t = SessionTracker::new(KEY);
        t.observe(Some("8000000001"), OWNER, sid("a"));
        let saved = t.persisted();
        assert!(!serde_json::to_string(&saved)
            .unwrap()
            .contains("8000000001"));
        let mut r = SessionTracker::restore(KEY, saved.clone());
        assert_eq!(
            r.observe(Some("8000000001"), OWNER, sid("x")),
            SessionChange::Resumed { epoch: 1 }
        );
        assert_eq!(r.current().unwrap().session_id, "a");
        let mut r2 = SessionTracker::restore(KEY, saved);
        assert_eq!(
            r2.observe(Some("8000000009"), OWNER, sid("y")),
            SessionChange::Started { epoch: 2 }
        );
    }

    #[test]
    fn ended_session_does_not_resume_when_the_same_match_reconnects() {
        let mut tracker = SessionTracker::new(KEY);
        assert_eq!(
            tracker.observe(Some("8000000001"), OWNER, sid("old")),
            SessionChange::Started { epoch: 1 }
        );

        assert!(tracker.end());
        assert!(tracker.current().is_none());
        assert_eq!(
            tracker.observe(Some("8000000001"), OWNER, sid("new")),
            SessionChange::Started { epoch: 2 }
        );
        assert_eq!(tracker.current().unwrap().session_id, "new");
    }
}
