//! In-memory sessions. Only SHA-256 hashes of the random bearer tokens are stored, so a memory
//! dump or log of the map does not yield usable tokens.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::{AuthError, random};

/// A session unused for this long expires (sliding).
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(12 * 60 * 60);
/// A session never lives longer than this, however active.
pub const ABSOLUTE_TIMEOUT: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// Maximum concurrent sessions; the least recently used is evicted beyond this.
pub const MAX_SESSIONS: usize = 32;
/// Window during which a fresh passkey assertion authorizes linking/unlinking Apple Account.
pub const REAUTH_TTL: Duration = Duration::from_secs(5 * 60);
const TOKEN_HEX_LEN: usize = 64;

#[derive(Debug)]
struct Entry {
    created: Instant,
    last_seen: Instant,
    reauth_at: Option<Instant>,
}

#[derive(Debug, Default)]
pub(crate) struct Sessions {
    map: HashMap<[u8; 32], Entry>,
}

fn hash(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

impl Sessions {
    fn prune(&mut self, now: Instant) {
        self.map.retain(|_, e| alive(e, now));
    }

    /// Creates a session and returns its bearer token (shown to the client once).
    pub(crate) fn create(&mut self, now: Instant) -> Result<String, AuthError> {
        self.prune(now);
        if self.map.len() >= MAX_SESSIONS {
            let oldest = self
                .map
                .iter()
                .min_by_key(|(_, e)| e.last_seen)
                .map(|(k, _)| *k);
            if let Some(key) = oldest {
                self.map.remove(&key);
            }
        }
        let token = random::token::<32>()?;
        self.map.insert(
            hash(&token),
            Entry {
                created: now,
                last_seen: now,
                reauth_at: None,
            },
        );
        Ok(token)
    }

    /// True when the token names a live session; refreshes its idle timer.
    pub(crate) fn validate(&mut self, token: &str, now: Instant) -> bool {
        if token.len() != TOKEN_HEX_LEN {
            return false;
        }
        let key = hash(token);
        match self.map.get_mut(&key) {
            Some(entry) if alive(entry, now) => {
                entry.last_seen = now;
                true
            }
            Some(_) => {
                self.map.remove(&key);
                false
            }
            None => false,
        }
    }

    pub(crate) fn revoke(&mut self, token: &str) {
        self.map.remove(&hash(token));
    }

    /// Records a fresh passkey reauthentication on a live session.
    pub(crate) fn mark_reauthenticated(&mut self, token: &str, now: Instant) -> bool {
        if token.len() != TOKEN_HEX_LEN {
            return false;
        }
        let key = hash(token);
        if let Some(entry) = self.map.get_mut(&key)
            && alive(entry, now)
        {
            entry.last_seen = now;
            entry.reauth_at = Some(now);
            return true;
        }
        false
    }

    /// True if the session is live and reauthenticated within [`REAUTH_TTL`].
    pub(crate) fn is_reauthenticated(&mut self, token: &str, now: Instant) -> bool {
        if token.len() != TOKEN_HEX_LEN {
            return false;
        }
        let key = hash(token);
        if let Some(entry) = self.map.get_mut(&key)
            && alive(entry, now)
            && let Some(at) = entry.reauth_at
        {
            return now.saturating_duration_since(at) < REAUTH_TTL;
        }
        false
    }

    /// Consumes the reauth flag after a sensitive operation (single-use step-up).
    pub(crate) fn clear_reauth(&mut self, token: &str) {
        if token.len() == TOKEN_HEX_LEN
            && let Some(entry) = self.map.get_mut(&hash(token))
        {
            entry.reauth_at = None;
        }
    }

    /// SHA-256 hash of a session token (used to bind link transactions without storing raw tokens).
    pub(crate) fn token_hash(token: &str) -> [u8; 32] {
        hash(token)
    }

    /// True if a session with the given SHA-256 hash is still live (does not require the raw cookie,
    /// e.g. during a cross-site `form_post` callback where `SameSite=Lax` omits the session cookie).
    pub(crate) fn is_hash_alive(&mut self, key: [u8; 32], now: Instant) -> bool {
        match self.map.get_mut(&key) {
            Some(entry) if alive(entry, now) => {
                entry.last_seen = now;
                true
            }
            Some(_) => {
                self.map.remove(&key);
                false
            }
            None => false,
        }
    }

    /// Revokes a session by its SHA-256 hash.
    pub(crate) fn revoke_hash(&mut self, key: [u8; 32]) {
        self.map.remove(&key);
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.map.len()
    }
}

fn alive(e: &Entry, now: Instant) -> bool {
    now.saturating_duration_since(e.last_seen) < IDLE_TIMEOUT
        && now.saturating_duration_since(e.created) < ABSOLUTE_TIMEOUT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_then_revoked() {
        let mut s = Sessions::default();
        let now = Instant::now();
        let t = s.create(now).unwrap();
        assert_eq!(t.len(), TOKEN_HEX_LEN);
        assert!(s.validate(&t, now));
        s.revoke(&t);
        assert!(!s.validate(&t, now));
    }

    #[test]
    fn unknown_and_malformed_tokens_are_rejected() {
        let mut s = Sessions::default();
        let now = Instant::now();
        s.create(now).unwrap();
        assert!(!s.validate("", now));
        assert!(!s.validate("abc", now));
        assert!(!s.validate(&"0".repeat(TOKEN_HEX_LEN), now));
    }

    #[test]
    fn idle_expiry_slides_with_use() {
        let mut s = Sessions::default();
        let t0 = Instant::now();
        let t = s.create(t0).unwrap();
        let almost = IDLE_TIMEOUT - Duration::from_secs(1);
        assert!(s.validate(&t, t0 + almost));
        // Activity pushed the idle deadline out.
        assert!(s.validate(&t, t0 + almost + almost));
        // But a full idle period without use expires it.
        assert!(!s.validate(&t, t0 + almost + almost + IDLE_TIMEOUT));
    }

    #[test]
    fn absolute_expiry_caps_active_sessions() {
        let mut s = Sessions::default();
        let t0 = Instant::now();
        let t = s.create(t0).unwrap();
        let step = IDLE_TIMEOUT - Duration::from_secs(1);
        let mut at = t0;
        while at - t0 + step < ABSOLUTE_TIMEOUT {
            at += step;
            assert!(s.validate(&t, at));
        }
        assert!(!s.validate(&t, t0 + ABSOLUTE_TIMEOUT));
    }

    #[test]
    fn count_is_bounded_and_least_recently_used_is_evicted() {
        let mut s = Sessions::default();
        let t0 = Instant::now();
        let first = s.create(t0).unwrap();
        for i in 1..=MAX_SESSIONS {
            s.create(t0 + Duration::from_secs(i as u64)).unwrap();
        }
        assert_eq!(s.len(), MAX_SESSIONS);
        assert!(!s.validate(&first, t0 + Duration::from_secs(100)));
    }

    #[test]
    fn only_hashes_are_stored() {
        let mut s = Sessions::default();
        let t = s.create(Instant::now()).unwrap();
        assert!(s.map.contains_key(&hash(&t)));
        assert!(s.map.keys().all(|k| k.as_slice() != t.as_bytes()));
    }
}
