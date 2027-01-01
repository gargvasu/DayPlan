//! Process configuration from `DAYPLAN_*` environment variables.
//!
//! `Debug` output never contains secrets (the WebDAV password is read from a file and redacted).

use std::fmt;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use byos_storage::{ConsistencyMode, GuaranteeStatus, PersistenceMode, ResilienceConfig};
use dayplan_auth::Origin;

const DEFAULT_BIND: &str = "127.0.0.1:8080";
const DEFAULT_LOCAL_DIR: &str = "./.dev/storage";
const DEFAULT_AUTH_DIR: &str = "./.dev/auth";
const DEFAULT_TIMEZONE: &str = "Asia/Kolkata";
const DEFAULT_RP_ID: &str = "localhost";
const DEFAULT_ORIGIN: &str = "http://localhost:8080";
/// Application passwords are short; refuse anything absurd rather than read it all.
const MAX_SECRET_FILE: u64 = 4096;

/// A secret string that cannot leak through `Debug`.
#[derive(Clone)]
pub struct Secret(String);

impl Secret {
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(***)")
    }
}

#[derive(Debug, Clone)]
pub enum StorageConfig {
    Local {
        dir: PathBuf,
    },
    WebDav {
        url: String,
        user: String,
        password: Secret,
        conditional_create_verified: bool,
        conditional_verified: bool,
        etag_unique: GuaranteeStatus,
        mutable_cas: GuaranteeStatus,
    },
}

#[derive(Debug, Clone)]
pub struct Config {
    pub bind: SocketAddr,
    pub storage: StorageConfig,
    pub persistence_mode: PersistenceMode,
    pub consistency_mode: ConsistencyMode,
    pub require_verified_conditional: bool,
    pub resilience: ResilienceConfig,
    pub timezone: String,
    pub auth_dir: PathBuf,
    pub apple_config_file: Option<PathBuf>,
    pub origin: Origin,
}

impl Config {
    /// Reads the process environment.
    ///
    /// # Errors
    /// A human-readable message naming the offending variable (never a secret value).
    pub fn from_env() -> Result<Self, String> {
        Self::from_lookup(|name| match std::env::var(name) {
            Ok(v) => Ok(Some(v)),
            Err(std::env::VarError::NotPresent) => Ok(None),
            Err(_) => Err(format!("{name} is not valid unicode")),
        })
    }

    /// Testable core: `lookup` returns `Ok(None)` for unset variables.
    ///
    /// # Errors
    /// See [`Config::from_env`].
    pub fn from_lookup(
        lookup: impl Fn(&str) -> Result<Option<String>, String>,
    ) -> Result<Self, String> {
        let get = |name: &str, default: &str| -> Result<String, String> {
            Ok(lookup(name)?
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| default.to_owned()))
        };
        let required = |name: &str| -> Result<String, String> {
            lookup(name)?
                .filter(|v| !v.is_empty())
                .ok_or_else(|| format!("{name} is required when DAYPLAN_STORAGE=webdav"))
        };

        let raw_bind = get("DAYPLAN_BIND", DEFAULT_BIND)?;
        let bind = raw_bind
            .parse()
            .map_err(|err| format!("DAYPLAN_BIND={raw_bind:?} is not a socket address: {err}"))?;

        let storage = match get("DAYPLAN_STORAGE", "local")?.as_str() {
            "local" => StorageConfig::Local {
                dir: get("DAYPLAN_LOCAL_DIR", DEFAULT_LOCAL_DIR)?.into(),
            },
            "webdav" => {
                let url = required("DAYPLAN_WEBDAV_URL")?;
                let user = required("DAYPLAN_WEBDAV_USER")?;
                let file = required("DAYPLAN_WEBDAV_PASSWORD_FILE")?;
                let conditional_create_verified =
                    parse_bool(&lookup, "DAYPLAN_WEBDAV_CONDITIONAL_CREATE_VERIFIED", false)?;
                let conditional_verified =
                    parse_bool(&lookup, "DAYPLAN_WEBDAV_CONDITIONAL_VERIFIED", false)?;
                let etag_unique = parse_guarantee(&lookup, "DAYPLAN_WEBDAV_ETAG_UNIQUE")?;
                let mutable_cas = parse_guarantee(&lookup, "DAYPLAN_WEBDAV_MUTABLE_CAS")?;
                StorageConfig::WebDav {
                    url,
                    user,
                    password: read_secret(&file)?,
                    conditional_create_verified,
                    conditional_verified,
                    etag_unique,
                    mutable_cas,
                }
            }
            other => {
                return Err(format!(
                    "DAYPLAN_STORAGE={other:?} must be \"local\" or \"webdav\""
                ));
            }
        };

        let raw_persistence = get("DAYPLAN_PERSISTENCE", "mutable")?;
        let persistence_mode =
            PersistenceMode::parse(&raw_persistence).map_err(|e| e.to_string())?;
        let raw_mode = get("DAYPLAN_CONSISTENCY_MODE", "strict_remote")?;
        let consistency_mode = ConsistencyMode::parse(&raw_mode).map_err(|e| e.to_string())?;
        let require_verified_conditional = parse_bool(
            &lookup,
            "DAYPLAN_STORAGE_REQUIRE_VERIFIED_CONDITIONAL",
            false,
        )?;
        let resilience = load_resilience(&lookup)?;

        let rp_id = get("DAYPLAN_RP_ID", DEFAULT_RP_ID)?;
        let origin = Origin::parse(&rp_id, &get("DAYPLAN_ORIGIN", DEFAULT_ORIGIN)?)
            .map_err(|err| err.to_string())?;

        let apple_config_file = lookup("DAYPLAN_APPLE_CONFIG_FILE")?
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        Ok(Self {
            bind,
            storage,
            persistence_mode,
            consistency_mode,
            require_verified_conditional,
            resilience,
            timezone: get("DAYPLAN_TIMEZONE", DEFAULT_TIMEZONE)?,
            auth_dir: get("DAYPLAN_AUTH_DIR", DEFAULT_AUTH_DIR)?.into(),
            apple_config_file,
            origin,
        })
    }
}

fn parse_guarantee(
    lookup: &impl Fn(&str) -> Result<Option<String>, String>,
    name: &str,
) -> Result<GuaranteeStatus, String> {
    match lookup(name)?.filter(|v| !v.is_empty()).as_deref() {
        None | Some("unverified") => Ok(GuaranteeStatus::Unverified),
        Some("advertised") => Ok(GuaranteeStatus::Advertised),
        Some("verified") => Ok(GuaranteeStatus::Verified),
        Some("not_guaranteed") => Ok(GuaranteeStatus::NotGuaranteed),
        Some(other) => Err(format!(
            "{name}={other:?} must be advertised, verified, unverified or not_guaranteed"
        )),
    }
}

fn parse_bool(
    lookup: &impl Fn(&str) -> Result<Option<String>, String>,
    name: &str,
    default: bool,
) -> Result<bool, String> {
    match lookup(name)?.filter(|v| !v.is_empty()).as_deref() {
        None => Ok(default),
        Some("true" | "1" | "yes") => Ok(true),
        Some("false" | "0" | "no") => Ok(false),
        Some(other) => Err(format!("{name}={other:?} must be true or false")),
    }
}

fn parse_u64(
    lookup: &impl Fn(&str) -> Result<Option<String>, String>,
    name: &str,
    default: u64,
) -> Result<u64, String> {
    match lookup(name)?.filter(|v| !v.is_empty()) {
        None => Ok(default),
        Some(raw) => raw
            .parse::<u64>()
            .map_err(|_| format!("{name}={raw:?} must be a non-negative integer")),
    }
}

fn parse_u32(
    lookup: &impl Fn(&str) -> Result<Option<String>, String>,
    name: &str,
    default: u32,
) -> Result<u32, String> {
    match lookup(name)?.filter(|v| !v.is_empty()) {
        None => Ok(default),
        Some(raw) => raw
            .parse::<u32>()
            .map_err(|_| format!("{name}={raw:?} must be a non-negative integer")),
    }
}

fn load_resilience(
    lookup: &impl Fn(&str) -> Result<Option<String>, String>,
) -> Result<ResilienceConfig, String> {
    let mut cfg = ResilienceConfig::default();
    cfg.connect_timeout = Duration::from_millis(parse_u64(
        lookup,
        "DAYPLAN_STORAGE_CONNECT_TIMEOUT_MS",
        u64::try_from(cfg.connect_timeout.as_millis()).unwrap_or(2_000),
    )?);
    cfg.request_timeout = Duration::from_millis(parse_u64(
        lookup,
        "DAYPLAN_STORAGE_REQUEST_TIMEOUT_MS",
        u64::try_from(cfg.request_timeout.as_millis()).unwrap_or(10_000),
    )?);
    cfg.failure_threshold = parse_u32(
        lookup,
        "DAYPLAN_STORAGE_CB_FAILURE_THRESHOLD",
        cfg.failure_threshold,
    )?;
    cfg.initial_cooldown = Duration::from_millis(parse_u64(
        lookup,
        "DAYPLAN_STORAGE_CB_COOLDOWN_MS",
        u64::try_from(cfg.initial_cooldown.as_millis()).unwrap_or(15_000),
    )?);
    cfg.max_backoff = Duration::from_millis(parse_u64(
        lookup,
        "DAYPLAN_STORAGE_CB_MAX_BACKOFF_MS",
        u64::try_from(cfg.max_backoff.as_millis()).unwrap_or(300_000),
    )?);
    cfg.max_attempts = parse_u32(lookup, "DAYPLAN_STORAGE_MAX_ATTEMPTS", cfg.max_attempts)?;
    cfg.validate().map_err(|e| e.to_string())?;
    Ok(cfg)
}

fn read_secret(path: &str) -> Result<Secret, String> {
    use std::io::Read;
    // Error text names the path, never the contents.
    let file = std::fs::File::open(path)
        .map_err(|err| format!("cannot open DAYPLAN_WEBDAV_PASSWORD_FILE {path:?}: {err}"))?;
    let mut raw = String::new();
    file.take(MAX_SECRET_FILE + 1)
        .read_to_string(&mut raw)
        .map_err(|err| format!("cannot read DAYPLAN_WEBDAV_PASSWORD_FILE {path:?}: {err}"))?;
    if raw.len() as u64 > MAX_SECRET_FILE {
        return Err("DAYPLAN_WEBDAV_PASSWORD_FILE is too large".into());
    }
    let secret = raw.trim_end_matches(['\n', '\r']);
    if secret.is_empty() {
        return Err("DAYPLAN_WEBDAV_PASSWORD_FILE is empty".into());
    }
    Ok(Secret(secret.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn load(vars: &[(&str, &str)]) -> Result<Config, String> {
        let map: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        Config::from_lookup(|name| Ok(map.get(name).cloned()))
    }

    #[test]
    fn defaults_are_loopback_dev() {
        let c = load(&[]).unwrap();
        assert_eq!(c.bind.to_string(), "127.0.0.1:8080");
        assert!(matches!(c.storage, StorageConfig::Local { .. }));
        assert_eq!(c.timezone, "Asia/Kolkata");
        assert_eq!(c.origin.as_str(), "http://localhost:8080");
        assert!(!c.origin.is_secure());
    }

    #[test]
    fn http_origin_is_refused_outside_loopback() {
        let err = load(&[
            ("DAYPLAN_RP_ID", "plan.example.com"),
            ("DAYPLAN_ORIGIN", "http://plan.example.com"),
        ])
        .unwrap_err();
        assert!(err.contains("https"), "{err}");
    }

    #[test]
    fn rp_id_must_equal_origin_host() {
        assert!(
            load(&[
                ("DAYPLAN_RP_ID", "example.com"),
                ("DAYPLAN_ORIGIN", "https://plan.example.com"),
            ])
            .is_err()
        );
        let ok = load(&[
            ("DAYPLAN_RP_ID", "plan.example.com"),
            ("DAYPLAN_ORIGIN", "https://plan.example.com"),
        ])
        .unwrap();
        assert!(ok.origin.is_secure());
    }

    #[test]
    fn webdav_requires_its_settings_and_redacts_the_password() {
        assert!(load(&[("DAYPLAN_STORAGE", "webdav")]).is_err());
        let dir = std::env::temp_dir().join(format!("dayplan-cfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("pw");
        std::fs::write(&file, "hunter2-secret\n").unwrap();
        let c = load(&[
            ("DAYPLAN_STORAGE", "webdav"),
            ("DAYPLAN_WEBDAV_URL", "https://cloud.example.com/dav/"),
            ("DAYPLAN_WEBDAV_USER", "svc"),
            ("DAYPLAN_WEBDAV_PASSWORD_FILE", file.to_str().unwrap()),
        ])
        .unwrap();
        let StorageConfig::WebDav { password, .. } = &c.storage else {
            panic!("expected webdav");
        };
        assert_eq!(password.expose(), "hunter2-secret");
        assert!(!format!("{c:?}").contains("hunter2"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn unknown_storage_kind_is_rejected() {
        assert!(load(&[("DAYPLAN_STORAGE", "s3")]).is_err());
    }
}
