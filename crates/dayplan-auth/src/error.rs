//! Authentication errors. Messages never contain secrets, tokens or credential material.

/// Why an authentication operation failed.
#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    /// No passkey is enrolled yet; enrollment (with the setup code) is required.
    #[error("no passkey is enrolled yet")]
    SetupRequired,
    /// A passkey exists but the caller has no valid session.
    #[error("enrollment is closed; sign in first")]
    EnrollmentClosed,
    /// The setup code was missing or wrong.
    #[error("invalid setup code")]
    InvalidSetupCode,
    /// Too many wrong setup codes; try again later or restart the server.
    #[error("too many failed setup code attempts")]
    Locked,
    /// The ceremony token is unknown, expired or already used.
    #[error("unknown or expired ceremony")]
    UnknownCeremony,
    /// The authenticator response did not verify.
    #[error("passkey verification failed")]
    VerificationFailed,
    /// The passkey is already registered or the credential limit is reached.
    #[error("passkey cannot be added")]
    CannotAdd,
    /// Fresh passkey verification is required before changing security links.
    #[error("fresh passkey verification required")]
    ReauthRequired,
    /// Refused to remove the last usable authentication method.
    #[error("cannot remove the last usable authentication method")]
    CannotUnlinkLastMethod,
    /// Sign in with Apple is not configured or disabled.
    #[error("apple sign-in is not available")]
    AppleUnavailable,
    /// Sign in with Apple verification failed (sanitized, never exposes tokens/codes).
    #[error("apple sign-in verification failed: {0}")]
    AppleFailed(&'static str),
    /// The relying-party configuration is invalid.
    #[error("invalid configuration: {0}")]
    Config(String),
    /// The credential file could not be read, parsed or written.
    #[error("credential store: {0}")]
    Store(String),
    /// Randomness or WebAuthn setup failed unexpectedly.
    #[error("internal authentication error")]
    Internal,
}
