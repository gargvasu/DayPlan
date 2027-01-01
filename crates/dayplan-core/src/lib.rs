//! Pure DayPlan domain: documents, commands, rollover and plan queries.
//!
//! No I/O, no async, no clock reads: the current instant and time zone are always passed in.
//! Rollover is computed at read time (`max(scheduled_date, local_today)`); nothing is rewritten at midnight.

mod command;
mod error;
mod model;
mod query;

pub use command::{Command, Outcome};
pub use error::CoreError;
pub use model::{
    Document, MAX_HORIZON_DAYS, MAX_ID_LEN, MAX_NOTES_CHARS, MAX_TASKS, MAX_TITLE_CHARS,
    SCHEMA_VERSION, Settings, Task, parse_timezone,
};
pub use query::{
    DayPlan, HISTORY_PAGE_MAX, HistoryPage, Plan, Progress, TaskView, history, local_today, plan,
};

pub use jiff::Timestamp;
pub use jiff::civil::Date;
pub use jiff::tz::TimeZone;
