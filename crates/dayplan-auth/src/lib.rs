//! Passkey-first authentication for the single owner.
//!
//! All WebAuthn cryptography is delegated to `webauthn-rs`; nothing in this
//! workspace may implement authentication cryptography by hand. Credentials live
//! in a protected local volume, never in Nextcloud. This crate must never depend on
//! another workspace crate.
//!
//! [`Auth`] owns the credential file, the one-time setup code, pending WebAuthn ceremonies and
//! sessions. It is synchronous and does only small local file I/O, so callers may use it directly
//! from async handlers. Behaviour is specified in `docs/auth.md` and ADR-0005.

pub mod apple;
mod error;
mod random;
pub mod sessions;
pub mod setup;
mod store;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::Serialize;
use webauthn_rs::prelude::{
    CreationChallengeResponse, Passkey, PasskeyAuthentication, PasskeyRegistration,
    PublicKeyCredential, RegisterPublicKeyCredential, RequestChallengeResponse, Url, Uuid,
    Webauthn, WebauthnBuilder,
};

pub use apple::{
    APPLE_ISSUER, AppleConfig, AppleProvider, AppleSigningKey, AppleStatus, AppleTx,
    AppleTxPurpose, VerifiedAppleToken, now_unix_ms, now_unix_secs,
};
pub use error::AuthError;
pub use sessions::{ABSOLUTE_TIMEOUT, IDLE_TIMEOUT, MAX_SESSIONS, REAUTH_TTL};
pub use store::{AppleIdentity, MAX_PASSKEYS};
/// WebAuthn wire types (JSON shaped exactly as browsers produce and consume them).
pub use webauthn_rs::prelude::{
    CreationChallengeResponse as CreationOptions, PublicKeyCredential as AssertionCredential,
    RegisterPublicKeyCredential as AttestationCredential,
    RequestChallengeResponse as RequestOptions,
};

use sessions::Sessions;
use setup::SetupGate;
use store::{CredentialStore, Record};

/// Pending ceremonies kept at once; the oldest is dropped beyond this.
pub const MAX_CEREMONIES: usize = 16;
/// A started ceremony must finish within this long.
pub const CEREMONY_TTL: Duration = Duration::from_secs(5 * 60);

/// Overall authentication state as seen by a client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthState {
    /// No passkey exists: enrollment with the setup code is required.
    SetupRequired,
    /// A passkey exists; the caller must sign in.
    LoginRequired,
    /// The caller holds a valid session.
    Authenticated,
}

/// The validated WebAuthn origin and relying-party ID.
///
/// The RP ID must equal the origin's exact host (never a parent domain). `http` is allowed only for
/// `localhost` / `127.0.0.1` development.
#[derive(Debug, Clone)]
pub struct Origin {
    url: Url,
    serialized: String,
    rp_id: String,
}

impl Origin {
    /// # Errors
    /// [`AuthError::Config`] when the origin is malformed, not `https` (outside loopback), carries
    /// a path/credentials, or its host differs from `rp_id`.
    pub fn parse(rp_id: &str, origin: &str) -> Result<Self, AuthError> {
        let bad = |why: &str| AuthError::Config(format!("DAYPLAN_ORIGIN: {why}"));
        let url = Url::parse(origin).map_err(|_| bad("not a valid URL"))?;
        let loopback = matches!(rp_id, "localhost" | "127.0.0.1");
        match url.scheme() {
            "https" => {}
            "http" if loopback => {}
            "http" => {
                return Err(bad(
                    "must be https unless DAYPLAN_RP_ID is localhost/127.0.0.1",
                ));
            }
            _ => return Err(bad("scheme must be https")),
        }
        if url.path() != "/"
            || url.query().is_some()
            || url.fragment().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(bad("must be scheme://host[:port] only"));
        }
        let host = url.host_str().ok_or_else(|| bad("missing host"))?;
        if host != rp_id {
            return Err(AuthError::Config(
                "DAYPLAN_RP_ID must equal the exact host of DAYPLAN_ORIGIN".into(),
            ));
        }
        let serialized = url.origin().ascii_serialization();
        Ok(Self {
            url,
            serialized,
            rp_id: rp_id.to_owned(),
        })
    }

    /// The origin exactly as browsers send it in the `Origin` header.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.serialized
    }

    /// True for `https` origins (cookies get `Secure` and the `__Host-` prefix).
    #[must_use]
    pub fn is_secure(&self) -> bool {
        self.url.scheme() == "https"
    }

    #[must_use]
    pub fn rp_id(&self) -> &str {
        &self.rp_id
    }
}

enum RegistrationKind {
    /// First passkey, authorised by the setup code.
    Enrollment,
    /// Additional passkey, authorised by a session.
    AddAnother,
}

enum Pending {
    Register(RegistrationKind, Box<PasskeyRegistration>),
    Login(Box<PasskeyAuthentication>),
    /// Fresh passkey reauthentication bound to the initiating session's SHA-256 hash.
    Reauth([u8; 32], Box<PasskeyAuthentication>),
}

#[derive(Default)]
struct Ceremonies {
    map: HashMap<String, (Instant, Pending)>,
}

impl Ceremonies {
    fn insert(&mut self, pending: Pending, now: Instant) -> Result<String, AuthError> {
        self.map
            .retain(|_, (at, _)| now.saturating_duration_since(*at) < CEREMONY_TTL);
        while self.map.len() >= MAX_CEREMONIES {
            let oldest = self
                .map
                .iter()
                .min_by_key(|(_, (at, _))| *at)
                .map(|(k, _)| k.clone());
            match oldest {
                Some(key) => self.map.remove(&key),
                None => break,
            };
        }
        let token = random::token::<16>()?;
        self.map.insert(token.clone(), (now, pending));
        Ok(token)
    }

    /// Single use: the ceremony is gone whether or not verification then succeeds.
    fn take(&mut self, token: &str, now: Instant) -> Option<Pending> {
        let (at, pending) = self.map.remove(token)?;
        (now.saturating_duration_since(at) < CEREMONY_TTL).then_some(pending)
    }
}

/// The authentication service.
pub struct Auth {
    webauthn: Webauthn,
    store: Mutex<CredentialStore>,
    sessions: Mutex<Sessions>,
    ceremonies: Mutex<Ceremonies>,
    setup: Mutex<SetupGate>,
    apple: Option<Arc<AppleProvider>>,
}

impl std::fmt::Debug for Auth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Auth(..)")
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic elsewhere must not turn into a permanent lock-out or a bypass.
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Auth {
    /// Opens the credential store in `dir` and prepares WebAuthn. When no passkey is enrolled a
    /// fresh setup code is generated (see [`Auth::setup_code`]).
    ///
    /// # Errors
    /// Unreadable/corrupt credential file, invalid RP configuration, or no OS randomness.
    pub fn open(dir: &Path, origin: &Origin) -> Result<Self, AuthError> {
        Self::open_with_apple(dir, origin, None)
    }

    /// Opens the credential store in `dir`, configures WebAuthn, and optionally enables Sign in with Apple.
    ///
    /// # Errors
    /// Unreadable/corrupt credential file, invalid RP/Apple configuration, or no OS randomness.
    pub fn open_with_apple(
        dir: &Path,
        origin: &Origin,
        apple: Option<AppleConfig>,
    ) -> Result<Self, AuthError> {
        let store = CredentialStore::open(dir)?;
        let webauthn = WebauthnBuilder::new(origin.rp_id(), &origin.url)
            .map_err(|err| AuthError::Config(format!("WebAuthn relying party: {err}")))?
            .rp_name("DayPlan")
            .build()
            .map_err(|err| AuthError::Config(format!("WebAuthn relying party: {err}")))?;
        let setup = if store.has_any_credential() {
            SetupGate::closed()
        } else {
            SetupGate::generate()?
        };
        let apple_provider = match apple {
            Some(cfg) => Some(Arc::new(AppleProvider::new(cfg)?)),
            None => None,
        };
        Ok(Self {
            webauthn,
            store: Mutex::new(store),
            sessions: Mutex::new(Sessions::default()),
            ceremonies: Mutex::new(Ceremonies::default()),
            setup: Mutex::new(setup),
            apple: apple_provider,
        })
    }

    /// The setup code while enrollment is open. Intended to be logged exactly once at startup.
    #[must_use]
    pub fn setup_code(&self) -> Option<String> {
        lock(&self.setup).code().map(str::to_owned)
    }

    /// Whether `token` names a live session (refreshes its idle timer).
    #[must_use]
    pub fn is_authenticated(&self, token: &str) -> bool {
        lock(&self.sessions).validate(token, Instant::now())
    }

    /// State for the client UI.
    #[must_use]
    pub fn state(&self, session: Option<&str>) -> AuthState {
        if session.is_some_and(|t| self.is_authenticated(t)) {
            AuthState::Authenticated
        } else if lock(&self.store).has_any_credential() {
            AuthState::LoginRequired
        } else {
            AuthState::SetupRequired
        }
    }

    /// Operational status for Sign in with Apple (never exposes secrets or identifiers).
    #[must_use]
    pub fn apple_status(&self) -> AppleStatus {
        let store = lock(&self.store);
        let (passkey_count, apple_id) = match store.record() {
            Some(r) => (r.passkeys.len(), r.apple.as_ref()),
            None => (0, None),
        };
        let linked = apple_id.is_some();
        let email_hint = apple_id.and_then(|a| a.email.clone());
        drop(store);
        let (configured, enabled, success_count, failure_count, last_error_class) =
            match &self.apple {
                Some(p) => {
                    let (s, f, e) = p.metrics_snapshot();
                    (true, p.is_enabled(), s, f, e)
                }
                None => (false, false, 0, 0, None),
            };
        AppleStatus {
            configured,
            enabled,
            linked,
            login_available: configured && enabled && linked,
            passkey_count,
            email_hint,
            success_count,
            failure_count,
            last_error_class,
        }
    }

    /// Starts a fresh passkey reauthentication ceremony bound to the active session.
    ///
    /// # Errors
    /// [`AuthError::VerificationFailed`] if unauthenticated or no passkey exists.
    pub fn reauth_start(
        &self,
        session: &str,
    ) -> Result<(String, RequestChallengeResponse), AuthError> {
        let now = Instant::now();
        if !lock(&self.sessions).validate(session, now) {
            return Err(AuthError::VerificationFailed);
        }
        let passkeys: Vec<Passkey> = {
            let store = lock(&self.store);
            match store.record() {
                Some(r) if !r.passkeys.is_empty() => r.passkeys.clone(),
                _ => return Err(AuthError::SetupRequired),
            }
        };
        let (options, state) = self
            .webauthn
            .start_passkey_authentication(&passkeys)
            .map_err(|_| AuthError::Internal)?;
        let token = lock(&self.ceremonies).insert(
            Pending::Reauth(Sessions::token_hash(session), Box::new(state)),
            now,
        )?;
        Ok((token, options))
    }

    /// Finishes fresh passkey reauthentication for the active session.
    ///
    /// # Errors
    /// [`AuthError::VerificationFailed`] on invalid/expired/wrong-session ceremony or assertion.
    pub fn reauth_finish(
        &self,
        session: &str,
        ceremony: &str,
        credential: &PublicKeyCredential,
    ) -> Result<(), AuthError> {
        let now = Instant::now();
        let Some(Pending::Reauth(expected_hash, state)) =
            lock(&self.ceremonies).take(ceremony, now)
        else {
            return Err(AuthError::VerificationFailed);
        };
        if Sessions::token_hash(session) != expected_hash {
            return Err(AuthError::VerificationFailed);
        }
        let result = self
            .webauthn
            .finish_passkey_authentication(credential, &state)
            .map_err(|_| AuthError::VerificationFailed)?;
        {
            let mut store = lock(&self.store);
            if let Some(mut record) = store.record().cloned() {
                let mut changed = false;
                for passkey in &mut record.passkeys {
                    if passkey.update_credential(&result) == Some(true) {
                        changed = true;
                    }
                }
                if changed && let Err(err) = store.replace_best_effort(record) {
                    tracing::warn!(error = %err, "could not persist updated passkey state");
                }
            }
        }
        if !lock(&self.sessions).mark_reauthenticated(session, now) {
            return Err(AuthError::VerificationFailed);
        }
        Ok(())
    }

    /// Starts an Apple login redirect (only if configured, enabled and already linked).
    ///
    /// # Errors
    /// [`AuthError::AppleUnavailable`] if Apple sign-in is disabled or not linked.
    pub fn apple_begin_login(&self) -> Result<(String, String), AuthError> {
        let Some(provider) = &self.apple else {
            return Err(AuthError::AppleUnavailable);
        };
        if !provider.is_enabled() {
            return Err(AuthError::AppleUnavailable);
        }
        let linked = lock(&self.store)
            .record()
            .and_then(|r| r.apple.as_ref())
            .is_some();
        if !linked {
            return Err(AuthError::AppleUnavailable);
        }
        provider.start_transaction(AppleTxPurpose::Login)
    }

    /// Starts an Apple account-linking redirect (requires active session + fresh passkey reauth).
    ///
    /// # Errors
    /// [`AuthError::AppleUnavailable`] or [`AuthError::ReauthRequired`].
    pub fn apple_begin_link(&self, session: &str) -> Result<(String, String), AuthError> {
        let Some(provider) = &self.apple else {
            return Err(AuthError::AppleUnavailable);
        };
        if !provider.is_enabled() {
            return Err(AuthError::AppleUnavailable);
        }
        let now = Instant::now();
        {
            let mut sessions = lock(&self.sessions);
            if !sessions.is_reauthenticated(session, now) {
                return Err(AuthError::ReauthRequired);
            }
            sessions.clear_reauth(session);
        }
        provider.start_transaction(AppleTxPurpose::Link {
            session_hash: Sessions::token_hash(session),
        })
    }

    /// Completes Apple's `form_post` callback (validates state, browser binding, token, and identity).
    /// Returns `(new_session_token, redirect_path)`.
    ///
    /// # Errors
    /// [`AuthError::AppleUnavailable`] or [`AuthError::AppleFailed`] (sanitized code).
    pub async fn apple_complete_callback(
        &self,
        state: &str,
        code: &str,
        binding_cookie: &str,
        current_session: Option<&str>,
    ) -> Result<(String, &'static str), AuthError> {
        let Some(provider) = self.apple.clone() else {
            return Err(AuthError::AppleUnavailable);
        };
        let tx = provider.take_transaction(state, binding_cookie)?;
        if let AppleTxPurpose::Link { session_hash } = &tx.purpose {
            // During Apple's cross-site form_post, browsers omit the SameSite=Lax session cookie.
            // Browser binding is already proven by the SameSite=None HttpOnly tx cookie + state;
            // verify the initiating session hash is still live (and if a cookie was sent, it matches).
            let cookie_ok =
                current_session.is_none_or(|s| Sessions::token_hash(s) == *session_hash);
            let alive = lock(&self.sessions).is_hash_alive(*session_hash, Instant::now());
            if !cookie_ok || !alive {
                provider.record_failure("link_session_invalid");
                return Err(AuthError::AppleFailed("link_session_invalid"));
            }
        }
        let verified = provider
            .exchange_and_verify(code, tx.nonce(), now_unix_secs())
            .await?;

        match tx.purpose {
            AppleTxPurpose::Link { session_hash } => {
                let mut store = lock(&self.store);
                let mut record = store.record().cloned().ok_or(AuthError::Internal)?;
                record.apple = Some(AppleIdentity {
                    issuer: verified.issuer,
                    subject: verified.subject,
                    email: verified.email,
                    linked_at_ms: now_unix_ms(),
                });
                store.replace(record)?;
                drop(store);
                lock(&self.sessions).revoke_hash(session_hash);
                provider.record_success();
                tracing::info!("apple identity linked to single-user account");
                let token = lock(&self.sessions).create(Instant::now())?;
                Ok((token, "/?auth=apple_linked"))
            }
            AppleTxPurpose::Login => {
                let matches = {
                    let store = lock(&self.store);
                    store
                        .record()
                        .and_then(|r| r.apple.as_ref())
                        .is_some_and(|linked| AppleProvider::matches_identity(linked, &verified))
                };
                if !matches {
                    provider.record_failure("unlinked_identity");
                    return Err(AuthError::AppleFailed("unlinked_identity"));
                }
                provider.record_success();
                tracing::info!("apple login succeeded");
                let token = lock(&self.sessions).create(Instant::now())?;
                Ok((token, "/"))
            }
        }
    }

    /// Unlinks the Apple Account (requires fresh passkey reauth and at least one remaining passkey).
    ///
    /// # Errors
    /// [`AuthError::ReauthRequired`], [`AuthError::CannotUnlinkLastMethod`], or store error.
    pub fn apple_unlink(&self, session: &str) -> Result<(), AuthError> {
        let now = Instant::now();
        {
            let mut sessions = lock(&self.sessions);
            if !sessions.is_reauthenticated(session, now) {
                return Err(AuthError::ReauthRequired);
            }
            sessions.clear_reauth(session);
        }
        let mut store = lock(&self.store);
        let mut record = store.record().cloned().ok_or(AuthError::Internal)?;
        if record.passkeys.is_empty() {
            return Err(AuthError::CannotUnlinkLastMethod);
        }
        if record.apple.is_some() {
            record.apple = None;
            store.replace(record)?;
            tracing::info!("apple identity unlinked");
        }
        Ok(())
    }

    /// Starts passkey registration. Without a session this is first enrollment and needs the
    /// setup code; with a session it adds another passkey.
    ///
    /// # Errors
    /// [`AuthError::InvalidSetupCode`], [`AuthError::Locked`], [`AuthError::EnrollmentClosed`],
    /// [`AuthError::CannotAdd`] (credential limit), or an internal failure.
    pub fn register_start(
        &self,
        session: Option<&str>,
        setup_code: Option<&str>,
    ) -> Result<(String, CreationChallengeResponse), AuthError> {
        let now = Instant::now();
        let authenticated = session.is_some_and(|t| self.is_authenticated(t));
        let (kind, user_id, exclude) = if authenticated {
            let store = lock(&self.store);
            let record = store.record().ok_or(AuthError::Internal)?;
            if record.passkeys.len() >= MAX_PASSKEYS {
                return Err(AuthError::CannotAdd);
            }
            let exclude = record
                .passkeys
                .iter()
                .map(|p| p.cred_id().clone())
                .collect();
            (RegistrationKind::AddAnother, record.user_id, Some(exclude))
        } else {
            if lock(&self.store).has_passkeys() {
                return Err(AuthError::EnrollmentClosed);
            }
            lock(&self.setup).check(setup_code, now)?;
            // The user handle is random and stable once the first passkey is stored.
            (RegistrationKind::Enrollment, Uuid::new_v4(), None)
        };
        let (options, state) = self
            .webauthn
            .start_passkey_registration(user_id, "owner", "DayPlan owner", exclude)
            .map_err(|err| {
                tracing::error!(error = %err, "cannot start passkey registration");
                AuthError::Internal
            })?;
        let token = lock(&self.ceremonies).insert(Pending::Register(kind, Box::new(state)), now)?;
        Ok((token, options))
    }

    /// Finishes registration and returns a new session token.
    ///
    /// # Errors
    /// [`AuthError::UnknownCeremony`], [`AuthError::VerificationFailed`],
    /// [`AuthError::EnrollmentClosed`], [`AuthError::CannotAdd`], or a store failure (in which case
    /// nothing was enrolled).
    pub fn register_finish(
        &self,
        session: Option<&str>,
        ceremony: &str,
        credential: &RegisterPublicKeyCredential,
    ) -> Result<String, AuthError> {
        let now = Instant::now();
        let Some(Pending::Register(kind, state)) = lock(&self.ceremonies).take(ceremony, now)
        else {
            return Err(AuthError::UnknownCeremony);
        };
        let authenticated = session.is_some_and(|t| self.is_authenticated(t));
        if matches!(kind, RegistrationKind::AddAnother) && !authenticated {
            return Err(AuthError::UnknownCeremony);
        }
        let passkey = self
            .webauthn
            .finish_passkey_registration(credential, &state)
            .map_err(|err| {
                tracing::warn!(error = %err, "passkey registration failed verification");
                AuthError::VerificationFailed
            })?;

        {
            let mut store = lock(&self.store);
            let mut record = match (&kind, store.record()) {
                (RegistrationKind::Enrollment, Some(r)) if !r.passkeys.is_empty() => {
                    return Err(AuthError::EnrollmentClosed);
                }
                (RegistrationKind::Enrollment, _) => Record::new(Uuid::new_v4()),
                (RegistrationKind::AddAnother, Some(r)) => r.clone(),
                (RegistrationKind::AddAnother, None) => return Err(AuthError::Internal),
            };
            if record.passkeys.len() >= MAX_PASSKEYS
                || record
                    .passkeys
                    .iter()
                    .any(|p| p.cred_id() == passkey.cred_id())
            {
                return Err(AuthError::CannotAdd);
            }
            record.passkeys.push(passkey);
            store.replace(record)?;
        }
        if matches!(kind, RegistrationKind::Enrollment) {
            lock(&self.setup).consume();
            tracing::info!("first passkey enrolled; setup code consumed");
        } else {
            tracing::info!("additional passkey enrolled");
        }
        lock(&self.sessions).create(now)
    }

    /// Starts a login ceremony.
    ///
    /// # Errors
    /// [`AuthError::SetupRequired`] when no passkey exists.
    pub fn login_start(&self) -> Result<(String, RequestChallengeResponse), AuthError> {
        let passkeys: Vec<Passkey> = {
            let store = lock(&self.store);
            match store.record() {
                Some(r) if !r.passkeys.is_empty() => r.passkeys.clone(),
                _ => return Err(AuthError::SetupRequired),
            }
        };
        let (options, state) = self
            .webauthn
            .start_passkey_authentication(&passkeys)
            .map_err(|err| {
                tracing::error!(error = %err, "cannot start passkey authentication");
                AuthError::Internal
            })?;
        let token =
            lock(&self.ceremonies).insert(Pending::Login(Box::new(state)), Instant::now())?;
        Ok((token, options))
    }

    /// Finishes login, updates and persists the passkey counter/backup state, and returns a new
    /// session token. Every failure is reported identically ([`AuthError::VerificationFailed`]).
    ///
    /// # Errors
    /// [`AuthError::VerificationFailed`] for any unknown ceremony or invalid assertion.
    pub fn login_finish(
        &self,
        ceremony: &str,
        credential: &PublicKeyCredential,
    ) -> Result<String, AuthError> {
        let now = Instant::now();
        let Some(Pending::Login(state)) = lock(&self.ceremonies).take(ceremony, now) else {
            return Err(AuthError::VerificationFailed);
        };
        let result = self
            .webauthn
            .finish_passkey_authentication(credential, &state)
            .map_err(|err| {
                tracing::warn!(error = %err, "passkey login failed verification");
                AuthError::VerificationFailed
            })?;
        {
            let mut store = lock(&self.store);
            if let Some(mut record) = store.record().cloned() {
                let mut changed = false;
                for passkey in &mut record.passkeys {
                    if passkey.update_credential(&result) == Some(true) {
                        changed = true;
                    }
                }
                if changed && let Err(err) = store.replace_best_effort(record) {
                    // The assertion itself verified; do not lock the owner out of a read-only volume.
                    tracing::warn!(error = %err, "could not persist updated passkey state");
                }
            }
        }
        lock(&self.sessions).create(now)
    }

    /// Ends a session (idempotent).
    pub fn logout(&self, session: &str) {
        lock(&self.sessions).revoke(session);
    }
}
