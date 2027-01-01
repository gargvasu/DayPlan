use std::collections::BTreeMap;

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};
use serde::Serialize;

use crate::error::CoreError;
use crate::model::{Document, MAX_HORIZON_DAYS, Task};

/// Largest history page.
pub const HISTORY_PAGE_MAX: usize = 100;

/// A task as shown to the client, with rollover already applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskView {
    pub id: String,
    pub title: String,
    pub notes: Option<String>,
    pub original_scheduled_date: Date,
    pub scheduled_date: Date,
    /// Pending: `max(scheduled_date, today)`. Completed: the local date of completion.
    pub effective_date: Date,
    /// Pending and scheduled before today.
    pub carried_over: bool,
    /// Days between `scheduled_date` and today for carried-over tasks, else 0.
    pub overdue_days: i32,
    pub completed: bool,
    pub completed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Completed / total task counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
pub struct Progress {
    pub completed: u32,
    pub total: u32,
}

/// One day of a plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DayPlan {
    pub date: Date,
    pub is_today: bool,
    /// Pending first (in order), then completed (by completion time).
    pub tasks: Vec<TaskView>,
    pub progress: Progress,
}

/// A planning window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Plan {
    pub today: Date,
    pub start: Date,
    pub days: Vec<DayPlan>,
    pub progress: Progress,
}

/// A page of completed tasks, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HistoryPage {
    pub items: Vec<TaskView>,
    pub total: usize,
}

/// The local calendar date of `now` in `tz`.
#[must_use]
pub fn local_today(now: Timestamp, tz: &TimeZone) -> Date {
    now.to_zoned_datetime(tz.clone()).date()
}

fn view(task: &Task, today: Date, tz: &TimeZone) -> TaskView {
    let (effective_date, carried_over, overdue_days) = match task.completed_at {
        Some(at) => (local_today(at, tz), false, 0),
        None if task.scheduled_date < today => {
            let days = (today - task.scheduled_date).get_days();
            (today, true, days)
        }
        None => (task.scheduled_date, false, 0),
    };
    TaskView {
        id: task.id.clone(),
        title: task.title.clone(),
        notes: task.notes.clone(),
        original_scheduled_date: task.original_scheduled_date,
        scheduled_date: task.scheduled_date,
        effective_date,
        carried_over,
        overdue_days,
        completed: task.completed_at.is_some(),
        completed_at: task.completed_at,
        created_at: task.created_at,
        updated_at: task.updated_at,
    }
}

/// Builds the plan for `days` days starting at `start` (default: today).
///
/// # Errors
/// [`CoreError::Validation`] if `days` is 0 or above 366, or the window leaves the supported date range.
pub fn plan(
    doc: &Document,
    tz: &TimeZone,
    now: Timestamp,
    start: Option<Date>,
    days: u32,
) -> Result<Plan, CoreError> {
    if days == 0 || days > MAX_HORIZON_DAYS {
        return Err(CoreError::Validation("days must be 1-366"));
    }
    let today = local_today(now, tz);
    let start = start.unwrap_or(today);
    let end = start
        .checked_add(Span::new().days(i64::from(days) - 1))
        .map_err(|_| CoreError::Validation("date out of range"))?;
    if !(2000..=2100).contains(&start.year()) || end.year() > 2100 {
        return Err(CoreError::Validation("date must be between 2000 and 2100"));
    }

    let mut buckets: BTreeMap<Date, Vec<(&Task, TaskView)>> = BTreeMap::new();
    for task in &doc.tasks {
        let v = view(task, today, tz);
        if v.effective_date >= start && v.effective_date <= end {
            buckets.entry(v.effective_date).or_default().push((task, v));
        }
    }

    let mut out = Vec::with_capacity(days as usize);
    let mut overall = Progress::default();
    let mut date = start;
    for _ in 0..days {
        let mut items = buckets.remove(&date).unwrap_or_default();
        items.sort_by(|(a, av), (b, bv)| {
            av.completed.cmp(&bv.completed).then_with(|| {
                if av.completed {
                    a.completed_at
                        .cmp(&b.completed_at)
                        .then_with(|| a.id.cmp(&b.id))
                } else {
                    a.sort_key
                        .cmp(&b.sort_key)
                        .then_with(|| a.created_at.cmp(&b.created_at))
                        .then_with(|| a.id.cmp(&b.id))
                }
            })
        });
        let tasks: Vec<TaskView> = items.into_iter().map(|(_, v)| v).collect();
        let completed = u32::try_from(tasks.iter().filter(|t| t.completed).count()).unwrap_or(0);
        let total = u32::try_from(tasks.len()).unwrap_or(0);
        overall.completed += completed;
        overall.total += total;
        out.push(DayPlan {
            date,
            is_today: date == today,
            tasks,
            progress: Progress { completed, total },
        });
        date = date
            .checked_add(Span::new().days(1))
            .map_err(|_| CoreError::Validation("date out of range"))?;
    }
    Ok(Plan {
        today,
        start,
        days: out,
        progress: overall,
    })
}

/// Completed tasks, newest completion first.
///
/// # Errors
/// [`CoreError::Validation`] if `limit` is 0 or above [`HISTORY_PAGE_MAX`].
pub fn history(
    doc: &Document,
    tz: &TimeZone,
    now: Timestamp,
    limit: usize,
    offset: usize,
) -> Result<HistoryPage, CoreError> {
    if limit == 0 || limit > HISTORY_PAGE_MAX {
        return Err(CoreError::Validation("limit must be 1-100"));
    }
    let today = local_today(now, tz);
    let mut done: Vec<&Task> = doc
        .tasks
        .iter()
        .filter(|t| t.completed_at.is_some())
        .collect();
    done.sort_by(|a, b| {
        b.completed_at
            .cmp(&a.completed_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    let total = done.len();
    let items = done
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|t| view(t, today, tz))
        .collect();
    Ok(HistoryPage { items, total })
}
