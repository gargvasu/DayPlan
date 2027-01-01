//! The one-time setup code that authorises the first passkey enrollment.
//!
//! Generated at first start while no credential exists, compared in constant time, rate limited,
//! and consumed when the first passkey is registered. It is logged once at startup (documented
//! trade-off: anyone who can read the server log can enroll; see `docs/auth.md`).

use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::{AuthError, random};

/// Unambiguous alphabet (no 0, 1, I, O): 32 symbols, so a masked random byte is uniform.
const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const HALF: usize = 5;
/// Wrong attempts allowed before enrollment is locked.
pub const MAX_FAILURES: u32 = 10;
/// How long a lock lasts (a restart also clears it).
pub const LOCK_DURATION: Duration = Duration::from_secs(15 * 60);
/// Inputs longer than this are rejected without comparison.
const MAX_INPUT: usize = 64;

#[derive(Debug)]
pub(crate) struct SetupGate {
    /// Canonical `XXXXX-XXXXX`; `None` once enrollment is closed.
    code: Option<String>,
    failures: u32,
    locked_until: Option<Instant>,
}

/// Uppercase, strip separators and whitespace.
fn normalize(input: &str) -> String {
    input
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

fn digest(s: &str) -> [u8; 32] {
    Sha256::digest(s.as_bytes()).into()
}

impl SetupGate {
    pub(crate) fn closed() -> Self {
        Self {
            code: None,
            failures: 0,
            locked_until: None,
        }
    }

    pub(crate) fn generate() -> Result<Self, AuthError> {
        let raw = random::bytes::<{ HALF * 2 }>()?;
        let mut code = String::with_capacity(HALF * 2 + 1);
        for (i, b) in raw.iter().enumerate() {
            if i == HALF {
                code.push('-');
            }
            code.push(char::from(ALPHABET[usize::from(b & 31)]));
        }
        Ok(Self {
            code: Some(code),
            failures: 0,
            locked_until: None,
        })
    }

    #[cfg(test)]
    pub(crate) fn with_code(code: &str) -> Self {
        Self {
            code: Some(code.to_owned()),
            failures: 0,
            locked_until: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn is_open(&self) -> bool {
        self.code.is_some()
    }

    /// The code, for the single startup log line.
    pub(crate) fn code(&self) -> Option<&str> {
        self.code.as_deref()
    }

    /// Verifies a presented code, counting failures.
    pub(crate) fn check(&mut self, presented: Option<&str>, now: Instant) -> Result<(), AuthError> {
        let Some(code) = self.code.as_deref() else {
            return Err(AuthError::EnrollmentClosed);
        };
        if let Some(until) = self.locked_until {
            if now < until {
                return Err(AuthError::Locked);
            }
            self.locked_until = None;
            self.failures = 0;
        }
        let Some(presented) = presented else {
            return Err(AuthError::InvalidSetupCode);
        };
        let ok = presented.len() <= MAX_INPUT && {
            let a = digest(&normalize(presented));
            let b = digest(&normalize(code));
            bool::from(a.ct_eq(&b))
        };
        if ok {
            self.failures = 0;
            return Ok(());
        }
        self.failures += 1;
        if self.failures >= MAX_FAILURES {
            self.locked_until = Some(now + LOCK_DURATION);
            tracing::warn!("setup code locked after too many failed attempts");
        }
        Err(AuthError::InvalidSetupCode)
    }

    /// Closes enrollment for good (until the credential file is removed and the server restarted).
    pub(crate) fn consume(&mut self) {
        self.code = None;
        self.failures = 0;
        self.locked_until = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_code_has_the_documented_shape() {
        let gate = SetupGate::generate().unwrap();
        let code = gate.code().unwrap();
        assert_eq!(code.len(), HALF * 2 + 1);
        assert_eq!(code.as_bytes()[HALF], b'-');
        assert!(
            code.bytes()
                .filter(|b| *b != b'-')
                .all(|b| ALPHABET.contains(&b))
        );
    }

    #[test]
    fn correct_code_is_accepted_in_any_case_and_separator() {
        let mut gate = SetupGate::with_code("ABCDE-23456");
        let now = Instant::now();
        assert!(gate.check(Some("ABCDE-23456"), now).is_ok());
        assert!(gate.check(Some("abcde23456"), now).is_ok());
        assert!(gate.check(Some(" abcde-23456 "), now).is_ok());
    }

    #[test]
    fn wrong_or_missing_code_is_rejected() {
        let mut gate = SetupGate::with_code("ABCDE-23456");
        let now = Instant::now();
        assert!(matches!(
            gate.check(Some("ABCDE-23457"), now),
            Err(AuthError::InvalidSetupCode)
        ));
        assert!(matches!(
            gate.check(None, now),
            Err(AuthError::InvalidSetupCode)
        ));
        assert!(matches!(
            gate.check(Some(&"A".repeat(1000)), now),
            Err(AuthError::InvalidSetupCode)
        ));
    }

    #[test]
    fn ten_failures_lock_even_the_right_code_until_the_lock_expires() {
        let mut gate = SetupGate::with_code("ABCDE-23456");
        let t0 = Instant::now();
        for _ in 0..MAX_FAILURES {
            assert!(matches!(
                gate.check(Some("WRONG"), t0),
                Err(AuthError::InvalidSetupCode)
            ));
        }
        assert!(matches!(
            gate.check(Some("ABCDE-23456"), t0),
            Err(AuthError::Locked)
        ));
        let later = t0 + LOCK_DURATION - Duration::from_secs(1);
        assert!(matches!(
            gate.check(Some("ABCDE-23456"), later),
            Err(AuthError::Locked)
        ));
        let after = t0 + LOCK_DURATION;
        assert!(gate.check(Some("ABCDE-23456"), after).is_ok());
    }

    #[test]
    fn consumed_code_closes_enrollment() {
        let mut gate = SetupGate::with_code("ABCDE-23456");
        gate.consume();
        assert!(!gate.is_open());
        assert!(matches!(
            gate.check(Some("ABCDE-23456"), Instant::now()),
            Err(AuthError::EnrollmentClosed)
        ));
    }
}
