# ADR-0005: Passkey-only authentication via `webauthn-rs`

Status: accepted · Date: 2027-01-01

**Context.** Single owner/administrator; passwordless, phishing-resistant login that works on iPhone, iPad and macOS
Safari; no hand-written cryptography.

**Decision.** `webauthn-rs` (0.6.x; RustCrypto-based, verified to have no OpenSSL in its dependency graph) does all
WebAuthn work. RP ID is the exact host (e.g. `dayplan.example.com` in production), never a parent domain. First enrollment
uses a one-time setup code generated at first start while no credential exists, then closes; more passkeys need an
authenticated, recently verified session. Recovery is operator-side (remove the credential file, restart). Credentials
and sessions live in a separate protected local volume, never in Nextcloud. Sessions are random tokens stored hashed,
in a `__Host-` `Secure` `HttpOnly` `SameSite=Lax` cookie, with an `Origin` check on non-GET requests. Development,
integration and production use separate stores and RP configuration; **no bypass of any kind exists or may be added**.

**Alternatives rejected.** Passwords/TOTP (weaker, more code), external IdP (out of scope), parent-domain RP ID
(lets sibling subdomains request assertions).

**Consequences.** Passkeys only work on the canonical HTTPS origin (localhost in dev). Real iPhone/installed-PWA
testing is a release gate that automation cannot replace. MPL-2.0 licence and ~210 transitive crates are accepted
and audited each milestone.
