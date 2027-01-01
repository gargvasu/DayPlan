//! The credential file: the owner's passkeys and WebAuthn user handle. Lives in the protected
//! local auth directory (never in Nextcloud), mode 0600, replaced atomically.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use webauthn_rs::prelude::{Passkey, Uuid};

use crate::{AuthError, random};

pub const FILE_NAME: &str = "credentials.json";
const FORMAT_VERSION: u32 = 1;
const MAX_FILE_BYTES: u64 = 1024 * 1024;
/// Upper bound on enrolled passkeys.
pub const MAX_PASSKEYS: usize = 16;

/// Linked Apple Account identity persisted alongside passkeys (never in Nextcloud/exports).
/// Authorization uses `issuer` + `subject` only — never `email`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppleIdentity {
    pub issuer: String,
    pub subject: String,
    #[serde(default)]
    pub email: Option<String>,
    pub linked_at_ms: u64,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Record {
    version: u32,
    pub(crate) user_id: Uuid,
    pub(crate) passkeys: Vec<Passkey>,
    #[serde(default)]
    pub(crate) apple: Option<AppleIdentity>,
}

impl Record {
    pub(crate) fn new(user_id: Uuid) -> Self {
        Self {
            version: FORMAT_VERSION,
            user_id,
            passkeys: Vec::new(),
            apple: None,
        }
    }
}

pub(crate) struct CredentialStore {
    path: PathBuf,
    record: Option<Record>,
}

fn store_err(what: &str, err: &std::io::Error) -> AuthError {
    // The path is operator-controlled and not secret; the contents never appear here.
    AuthError::Store(format!("{what}: {err}"))
}

impl CredentialStore {
    /// Opens the directory (creating it, mode 0700) and loads the credential file if present.
    /// A present-but-unreadable file is an error: silently treating it as absent would reopen
    /// enrollment.
    pub(crate) fn open(dir: &Path) -> Result<Self, AuthError> {
        create_private_dir(dir)?;
        let path = dir.join(FILE_NAME);
        let record = match File::open(&path) {
            Ok(file) => {
                let mut raw = Vec::new();
                file.take(MAX_FILE_BYTES + 1)
                    .read_to_end(&mut raw)
                    .map_err(|e| store_err("cannot read credential file", &e))?;
                if raw.len() as u64 > MAX_FILE_BYTES {
                    return Err(AuthError::Store("credential file too large".into()));
                }
                let record: Record = serde_json::from_slice(&raw)
                    .map_err(|_| AuthError::Store("credential file is corrupt".into()))?;
                if record.version != FORMAT_VERSION {
                    return Err(AuthError::Store(
                        "credential file has an unsupported version".into(),
                    ));
                }
                tighten_mode(&path);
                Some(record)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(store_err("cannot open credential file", &e)),
        };
        Ok(Self { path, record })
    }

    pub(crate) fn record(&self) -> Option<&Record> {
        self.record.as_ref()
    }

    /// True once at least one passkey is enrolled.
    pub(crate) fn has_passkeys(&self) -> bool {
        self.record.as_ref().is_some_and(|r| !r.passkeys.is_empty())
    }

    /// True once a passkey or a linked Apple Account exists.
    pub(crate) fn has_any_credential(&self) -> bool {
        self.record
            .as_ref()
            .is_some_and(|r| !r.passkeys.is_empty() || r.apple.is_some())
    }

    /// Persists `record` and only then makes it current.
    pub(crate) fn replace(&mut self, record: Record) -> Result<(), AuthError> {
        write_atomic(&self.path, &record)?;
        self.record = Some(record);
        Ok(())
    }

    /// Makes `record` current in memory and attempts to persist it; the caller decides whether a
    /// persistence failure matters.
    pub(crate) fn replace_best_effort(&mut self, record: Record) -> Result<(), AuthError> {
        let result = write_atomic(&self.path, &record);
        self.record = Some(record);
        result
    }
}

#[cfg(unix)]
fn create_private_dir(dir: &Path) -> Result<(), AuthError> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .map_err(|e| store_err("cannot create auth directory", &e))
}

#[cfg(not(unix))]
fn create_private_dir(dir: &Path) -> Result<(), AuthError> {
    fs::create_dir_all(dir).map_err(|e| store_err("cannot create auth directory", &e))
}

#[cfg(unix)]
fn tighten_mode(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Err(err) = fs::set_permissions(path, fs::Permissions::from_mode(0o600)) {
        tracing::warn!(error = %err, "cannot restrict credential file permissions");
    }
}

#[cfg(not(unix))]
fn tighten_mode(_path: &Path) {}

#[cfg(unix)]
fn open_private(path: &Path) -> std::io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}

#[cfg(not(unix))]
fn open_private(path: &Path) -> std::io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

/// Temp file (0600) in the same directory, fsync, rename, fsync the directory.
fn write_atomic(path: &Path, record: &Record) -> Result<(), AuthError> {
    let body = serde_json::to_vec(record).map_err(|_| AuthError::Internal)?;
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let suffix = random::token::<8>()?;
    let tmp = dir.join(format!("{FILE_NAME}.tmp-{suffix}"));

    let result = (|| -> std::io::Result<()> {
        let mut file = open_private(&tmp)?;
        file.write_all(&body)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)?;
        // Make the rename durable. Best effort on platforms where directories cannot be synced.
        if let Ok(d) = File::open(dir)
            && let Err(err) = d.sync_all()
        {
            tracing::debug!(error = %err, "cannot sync auth directory");
        }
        Ok(())
    })();
    if let Err(e) = result {
        if let Err(err) = fs::remove_file(&tmp) {
            tracing::debug!(error = %err, "cannot remove temporary credential file");
        }
        return Err(store_err("cannot write credential file", &e));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static N: AtomicU64 = AtomicU64::new(0);

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "dayplan-auth-store-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        fs::remove_dir_all(&dir).ok();
        dir
    }

    #[test]
    fn missing_file_means_no_credentials() {
        let dir = temp_dir();
        let store = CredentialStore::open(&dir).unwrap();
        assert!(!store.has_passkeys());
        assert!(store.record().is_none());
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn file_and_directory_are_private_and_roundtrip() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir();
        let mut store = CredentialStore::open(&dir).unwrap();
        let id = Uuid::new_v4();
        store.replace(Record::new(id)).unwrap();

        let file_mode = fs::metadata(dir.join(FILE_NAME))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(file_mode & 0o777, 0o600);
        let dir_mode = fs::metadata(&dir).unwrap().permissions().mode();
        assert_eq!(dir_mode & 0o777, 0o700);

        let reopened = CredentialStore::open(&dir).unwrap();
        assert_eq!(reopened.record().unwrap().user_id, id);
        // No temp files left behind.
        let leftovers = fs::read_dir(&dir)
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .is_ok_and(|e| e.file_name().to_string_lossy().contains(".tmp-"))
            })
            .count();
        assert_eq!(leftovers, 0);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn corrupt_file_refuses_to_open_instead_of_reopening_enrollment() {
        let dir = temp_dir();
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(FILE_NAME), b"{not json").unwrap();
        assert!(matches!(
            CredentialStore::open(&dir),
            Err(AuthError::Store(_))
        ));
        fs::remove_dir_all(dir).unwrap();
    }
}
