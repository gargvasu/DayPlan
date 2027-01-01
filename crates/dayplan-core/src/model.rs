use std::collections::HashSet;

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};

use crate::error::CoreError;

/// Format version written to `tasks.json` / `settings.json`; newer documents are refused.
pub const SCHEMA_VERSION: u32 = 1;
/// Longest task title, in characters.
pub const MAX_TITLE_CHARS: usize = 200;
/// Longest task note, in characters.
pub const MAX_NOTES_CHARS: usize = 4000;
/// Most tasks in the single document.
pub const MAX_TASKS: usize = 5000;
/// Longest client-generated task id.
pub const MAX_ID_LEN: usize = 64;
/// Longest planning horizon in days.
pub const MAX_HORIZON_DAYS: u32 = 366;

/// One task. `original_scheduled_date` never changes; `scheduled_date` changes on manual reschedule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    pub original_scheduled_date: Date,
    pub scheduled_date: Date,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    #[serde(default)]
    pub completed_at: Option<Timestamp>,
    /// Explicit ordering key (ascending); reorder permutes existing keys.
    pub sort_key: i64,
}

/// The single `tasks.json` document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
    pub schema_version: u32,
    /// +1 per persisted mutation; orders versions independently of the provider's ETag.
    pub revision: u64,
    pub tasks: Vec<Task>,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            revision: 0,
            tasks: Vec::new(),
        }
    }
}

impl Document {
    /// Checks a document that was just loaded from storage.
    ///
    /// # Errors
    /// [`CoreError::UnsupportedVersion`] for newer formats, [`CoreError::Corrupt`] for duplicates or oversize.
    pub fn validate_loaded(&self) -> Result<(), CoreError> {
        if self.schema_version > SCHEMA_VERSION || self.schema_version == 0 {
            return Err(CoreError::UnsupportedVersion(self.schema_version));
        }
        if self.tasks.len() > MAX_TASKS {
            return Err(CoreError::Corrupt("too many tasks"));
        }
        let mut seen = HashSet::with_capacity(self.tasks.len());
        if !self.tasks.iter().all(|t| seen.insert(t.id.as_str())) {
            return Err(CoreError::Corrupt("duplicate task id"));
        }
        Ok(())
    }
}

/// `settings.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub schema_version: u32,
    /// IANA time zone name, e.g. `Asia/Kolkata`.
    pub timezone: String,
    pub default_horizon_days: u32,
}

impl Settings {
    /// Defaults for a fresh installation.
    #[must_use]
    pub fn new(timezone: impl Into<String>) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            timezone: timezone.into(),
            default_horizon_days: 7,
        }
    }

    /// Validates user-editable fields.
    ///
    /// # Errors
    /// [`CoreError::Validation`] for an unknown zone or an out-of-range horizon;
    /// [`CoreError::UnsupportedVersion`] for newer formats.
    pub fn validate(&self) -> Result<(), CoreError> {
        if self.schema_version > SCHEMA_VERSION || self.schema_version == 0 {
            return Err(CoreError::UnsupportedVersion(self.schema_version));
        }
        parse_timezone(&self.timezone)?;
        if !(1..=MAX_HORIZON_DAYS).contains(&self.default_horizon_days) {
            return Err(CoreError::Validation("default horizon must be 1-366 days"));
        }
        Ok(())
    }
}

/// Resolves an IANA zone name.
///
/// # Errors
/// [`CoreError::Validation`] if the name is unknown.
pub fn parse_timezone(name: &str) -> Result<TimeZone, CoreError> {
    if name.len() > 64 {
        return Err(CoreError::Validation("unknown time zone"));
    }
    TimeZone::get(name).map_err(|_| CoreError::Validation("unknown time zone"))
}

pub(crate) fn validate_id(id: &str) -> Result<(), CoreError> {
    let ok = !id.is_empty()
        && id.len() <= MAX_ID_LEN
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if ok {
        Ok(())
    } else {
        Err(CoreError::Validation("invalid task id"))
    }
}

pub(crate) fn clean_title(title: &str) -> Result<String, CoreError> {
    let title = title.trim();
    if title.is_empty() {
        return Err(CoreError::Validation("title is empty"));
    }
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(CoreError::Validation("title is too long"));
    }
    if title.chars().any(char::is_control) {
        return Err(CoreError::Validation("title contains control characters"));
    }
    Ok(title.to_owned())
}

/// Empty or whitespace-only notes mean "no notes".
pub(crate) fn clean_notes(notes: &str) -> Result<Option<String>, CoreError> {
    let notes = notes.trim();
    if notes.is_empty() {
        return Ok(None);
    }
    if notes.chars().count() > MAX_NOTES_CHARS {
        return Err(CoreError::Validation("notes are too long"));
    }
    if notes
        .chars()
        .any(|c| c.is_control() && c != '\n' && c != '\t')
    {
        return Err(CoreError::Validation("notes contain control characters"));
    }
    Ok(Some(notes.to_owned()))
}

pub(crate) fn validate_date(date: Date) -> Result<(), CoreError> {
    if (2000..=2100).contains(&date.year()) {
        Ok(())
    } else {
        Err(CoreError::Validation("date must be between 2000 and 2100"))
    }
}
