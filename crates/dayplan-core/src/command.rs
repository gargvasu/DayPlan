use jiff::Timestamp;
use jiff::civil::Date;

use crate::error::CoreError;
use crate::model::{
    Document, MAX_TASKS, Task, clean_notes, clean_title, validate_date, validate_id,
};

const KEY_GAP: i64 = 1024;
const MAX_REORDER: usize = 1000;

/// A mutation. Commands are absolute-state, so re-applying one that already landed is a no-op;
/// this is what makes recovery after an ambiguous write safe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Create with a client-generated id (re-sending an identical create is a no-op).
    Create {
        id: String,
        title: String,
        notes: Option<String>,
        date: Date,
    },
    /// Change title and/or notes (empty notes clear them).
    Edit {
        id: String,
        title: Option<String>,
        notes: Option<String>,
    },
    Delete {
        id: String,
    },
    Complete {
        id: String,
    },
    Reopen {
        id: String,
    },
    /// Move a pending task to another day; the original date is preserved.
    Reschedule {
        id: String,
        date: Date,
    },
    /// Give the listed tasks the given relative order (other tasks keep their slots).
    Reorder {
        ids: Vec<String>,
    },
}

/// What applying a command did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// False when the command was already in effect (nothing to persist).
    pub changed: bool,
    /// The task the command is about, if any.
    pub task_id: Option<String>,
}

impl Document {
    /// Applies `cmd` in place. On `Err` the document is unchanged. On `changed`, `revision` is bumped.
    ///
    /// # Errors
    /// Validation, not-found, state and limit errors as [`CoreError`].
    pub fn apply(&mut self, cmd: Command, now: Timestamp) -> Result<Outcome, CoreError> {
        let task_id = command_task(&cmd);
        let changed = match cmd {
            Command::Create {
                id,
                title,
                notes,
                date,
            } => self.create(id, &title, notes.as_deref(), date, now)?,
            Command::Edit { id, title, notes } => {
                let title = title.as_deref().map(clean_title).transpose()?;
                let notes = notes.as_deref().map(clean_notes).transpose()?;
                let task = self.find_mut(&id)?;
                let mut changed = false;
                if let Some(title) = title
                    && task.title != title
                {
                    task.title = title;
                    changed = true;
                }
                if let Some(notes) = notes
                    && task.notes != notes
                {
                    task.notes = notes;
                    changed = true;
                }
                if changed {
                    task.updated_at = now;
                }
                changed
            }
            Command::Delete { id } => {
                let before = self.tasks.len();
                self.tasks.retain(|t| t.id != id);
                if self.tasks.len() == before {
                    return Err(CoreError::NotFound);
                }
                true
            }
            Command::Complete { id } => {
                let task = self.find_mut(&id)?;
                if task.completed_at.is_some() {
                    false
                } else {
                    task.completed_at = Some(now);
                    task.updated_at = now;
                    true
                }
            }
            Command::Reopen { id } => {
                let task = self.find_mut(&id)?;
                if task.completed_at.is_none() {
                    false
                } else {
                    task.completed_at = None;
                    task.updated_at = now;
                    true
                }
            }
            Command::Reschedule { id, date } => {
                validate_date(date)?;
                let task = self.find_mut(&id)?;
                if task.completed_at.is_some() {
                    return Err(CoreError::InvalidState("reopen a completed task first"));
                }
                if task.scheduled_date == date {
                    false
                } else {
                    task.scheduled_date = date;
                    task.updated_at = now;
                    true
                }
            }
            Command::Reorder { ids } => self.reorder(&ids, now)?,
        };
        if changed {
            self.revision = self.revision.saturating_add(1);
        }
        Ok(Outcome { changed, task_id })
    }

    fn find_mut(&mut self, id: &str) -> Result<&mut Task, CoreError> {
        self.tasks
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or(CoreError::NotFound)
    }

    fn create(
        &mut self,
        id: String,
        title: &str,
        notes: Option<&str>,
        date: Date,
        now: Timestamp,
    ) -> Result<bool, CoreError> {
        validate_id(&id)?;
        validate_date(date)?;
        let title = clean_title(title)?;
        let notes = notes.map(clean_notes).transpose()?.flatten();
        if let Some(existing) = self.tasks.iter().find(|t| t.id == id) {
            let same = existing.title == title
                && existing.notes == notes
                && existing.original_scheduled_date == date;
            return if same {
                Ok(false)
            } else {
                Err(CoreError::Conflict)
            };
        }
        if self.tasks.len() >= MAX_TASKS {
            return Err(CoreError::LimitExceeded("too many tasks"));
        }
        let sort_key = self
            .tasks
            .iter()
            .map(|t| t.sort_key)
            .max()
            .map_or(KEY_GAP, |k| k.saturating_add(KEY_GAP));
        self.tasks.push(Task {
            id,
            title,
            notes,
            original_scheduled_date: date,
            scheduled_date: date,
            created_at: now,
            updated_at: now,
            completed_at: None,
            sort_key,
        });
        Ok(true)
    }

    fn reorder(&mut self, ids: &[String], now: Timestamp) -> Result<bool, CoreError> {
        if ids.len() > MAX_REORDER {
            return Err(CoreError::LimitExceeded("too many tasks to reorder"));
        }
        let mut indices = Vec::with_capacity(ids.len());
        for id in ids {
            let idx = self
                .tasks
                .iter()
                .position(|t| &t.id == id)
                .ok_or(CoreError::NotFound)?;
            if indices.contains(&idx) {
                return Err(CoreError::Validation("duplicate id in reorder"));
            }
            indices.push(idx);
        }
        // The listed tasks keep the set of slots (keys) they already occupy, in the requested order.
        let mut keys: Vec<i64> = indices.iter().map(|&i| self.tasks[i].sort_key).collect();
        keys.sort_unstable();
        let mut changed = false;
        for (idx, key) in indices.into_iter().zip(keys) {
            let task = &mut self.tasks[idx];
            if task.sort_key != key {
                task.sort_key = key;
                task.updated_at = now;
                changed = true;
            }
        }
        Ok(changed)
    }
}

fn command_task(cmd: &Command) -> Option<String> {
    match cmd {
        Command::Create { id, .. }
        | Command::Edit { id, .. }
        | Command::Delete { id }
        | Command::Complete { id }
        | Command::Reopen { id }
        | Command::Reschedule { id, .. } => Some(id.clone()),
        Command::Reorder { .. } => None,
    }
}
