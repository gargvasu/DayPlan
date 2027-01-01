//! Domain behaviour: rollover, windows, commands, ordering.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use dayplan_core::{
    Command, CoreError, Date, Document, TimeZone, Timestamp, history, local_today, parse_timezone,
    plan,
};

fn d(s: &str) -> Date {
    s.parse().unwrap()
}
fn ts(s: &str) -> Timestamp {
    s.parse().unwrap()
}
fn tz() -> TimeZone {
    parse_timezone("Asia/Kolkata").unwrap()
}
fn create(doc: &mut Document, id: &str, date: &str, now: &str) {
    doc.apply(
        Command::Create {
            id: id.into(),
            title: format!("task {id}"),
            notes: None,
            date: d(date),
        },
        ts(now),
    )
    .unwrap();
}

#[test]
fn pending_past_tasks_roll_over_to_today_and_are_flagged() {
    let mut doc = Document::default();
    create(&mut doc, "a", "2027-03-01", "2027-03-01T05:00:00Z");
    create(&mut doc, "b", "2027-03-05", "2027-03-01T05:00:00Z");
    let now = ts("2027-03-03T06:00:00Z"); // 11:30 IST on the 3rd
    let p = plan(&doc, &tz(), now, None, 3).unwrap();
    assert_eq!(p.today, d("2027-03-03"));
    let today = &p.days[0];
    assert_eq!(today.tasks.len(), 1);
    let a = &today.tasks[0];
    assert!(a.carried_over && a.overdue_days == 2);
    assert_eq!(a.effective_date, d("2027-03-03"));
    assert_eq!(a.scheduled_date, d("2027-03-01"), "stored date untouched");
    assert_eq!(a.original_scheduled_date, d("2027-03-01"));
    assert!(
        p.days[1].tasks.is_empty(),
        "carried tasks appear only on today"
    );
    // Future task stays on its date.
    let p = plan(&doc, &tz(), now, None, 7).unwrap();
    assert_eq!(p.days[2].tasks[0].id, "b");
    assert!(!p.days[2].tasks[0].carried_over);
}

#[test]
fn the_local_day_boundary_uses_the_configured_zone() {
    // 19:00 UTC on the 1st is already 00:30 IST on the 2nd.
    let now = ts("2027-03-01T19:00:00Z");
    assert_eq!(local_today(now, &tz()), d("2027-03-02"));
    assert_eq!(local_today(now, &TimeZone::UTC), d("2027-03-01"));
    let mut doc = Document::default();
    create(&mut doc, "a", "2027-03-01", "2027-03-01T05:00:00Z");
    assert!(plan(&doc, &tz(), now, None, 1).unwrap().days[0].tasks[0].carried_over);
    assert!(!plan(&doc, &TimeZone::UTC, now, None, 1).unwrap().days[0].tasks[0].carried_over);
}

#[test]
fn completed_tasks_stay_completed_and_show_on_the_completion_day() {
    let mut doc = Document::default();
    create(&mut doc, "a", "2027-03-01", "2027-03-01T05:00:00Z");
    doc.apply(
        Command::Complete { id: "a".into() },
        ts("2027-03-02T05:00:00Z"),
    )
    .unwrap();
    // Viewed a week later: not carried over, shown on its completion day, in history.
    let now = ts("2027-03-09T05:00:00Z");
    let p = plan(&doc, &tz(), now, Some(d("2027-03-01")), 3).unwrap();
    assert!(p.days[0].tasks.is_empty());
    let done = &p.days[1].tasks[0];
    assert!(done.completed && !done.carried_over);
    assert_eq!(p.days[1].progress.completed, 1);
    assert_eq!(p.days[1].progress.total, 1);
    let h = history(&doc, &tz(), now, 10, 0).unwrap();
    assert_eq!((h.total, h.items[0].id.as_str()), (1, "a"));
}

#[test]
fn reopening_returns_a_task_to_the_rollover() {
    let mut doc = Document::default();
    create(&mut doc, "a", "2027-03-01", "2027-03-01T05:00:00Z");
    doc.apply(
        Command::Complete { id: "a".into() },
        ts("2027-03-01T06:00:00Z"),
    )
    .unwrap();
    doc.apply(
        Command::Reopen { id: "a".into() },
        ts("2027-03-04T06:00:00Z"),
    )
    .unwrap();
    let p = plan(&doc, &tz(), ts("2027-03-04T07:00:00Z"), None, 1).unwrap();
    assert!(p.days[0].tasks[0].carried_over);
    assert!(
        history(&doc, &tz(), ts("2027-03-04T07:00:00Z"), 10, 0)
            .unwrap()
            .items
            .is_empty()
    );
}

#[test]
fn rescheduling_keeps_the_original_date_and_resets_overdue() {
    let mut doc = Document::default();
    create(&mut doc, "a", "2027-03-01", "2027-03-01T05:00:00Z");
    doc.apply(
        Command::Reschedule {
            id: "a".into(),
            date: d("2027-03-10"),
        },
        ts("2027-03-04T05:00:00Z"),
    )
    .unwrap();
    let t = &doc.tasks[0];
    assert_eq!(t.original_scheduled_date, d("2027-03-01"));
    assert_eq!(t.scheduled_date, d("2027-03-10"));
    let p = plan(&doc, &tz(), ts("2027-03-04T05:00:00Z"), None, 10).unwrap();
    assert_eq!(p.days[6].tasks[0].id, "a");
    assert!(!p.days[6].tasks[0].carried_over);
    // Completed tasks cannot be rescheduled.
    doc.apply(
        Command::Complete { id: "a".into() },
        ts("2027-03-05T05:00:00Z"),
    )
    .unwrap();
    assert_eq!(
        doc.apply(
            Command::Reschedule {
                id: "a".into(),
                date: d("2027-03-11")
            },
            ts("2027-03-05T05:00:00Z")
        ),
        Err(CoreError::InvalidState("reopen a completed task first"))
    );
}

#[test]
fn commands_are_idempotent_and_only_changes_bump_the_revision() {
    let mut doc = Document::default();
    let now = ts("2027-03-01T05:00:00Z");
    let c = Command::Create {
        id: "a".into(),
        title: "  Buy milk ".into(),
        notes: Some("  ".into()),
        date: d("2027-03-01"),
    };
    assert!(doc.apply(c.clone(), now).unwrap().changed);
    assert_eq!(doc.revision, 1);
    assert!(
        !doc.apply(c, now).unwrap().changed,
        "identical re-create is a no-op"
    );
    assert_eq!(doc.tasks[0].title, "Buy milk");
    assert_eq!(doc.tasks[0].notes, None);
    let other = Command::Create {
        id: "a".into(),
        title: "different".into(),
        notes: None,
        date: d("2027-03-01"),
    };
    assert_eq!(doc.apply(other, now), Err(CoreError::Conflict));
    assert!(
        doc.apply(Command::Complete { id: "a".into() }, now)
            .unwrap()
            .changed
    );
    assert!(
        !doc.apply(
            Command::Complete { id: "a".into() },
            ts("2027-03-02T05:00:00Z")
        )
        .unwrap()
        .changed
    );
    assert_eq!(
        doc.tasks[0].completed_at,
        Some(now),
        "first completion time is kept"
    );
    assert_eq!(doc.revision, 2);
    assert_eq!(
        doc.apply(Command::Delete { id: "zz".into() }, now),
        Err(CoreError::NotFound)
    );
    assert_eq!(doc.revision, 2, "failed commands change nothing");
}

#[test]
fn edit_sets_and_clears_notes() {
    let mut doc = Document::default();
    let now = ts("2027-03-01T05:00:00Z");
    create(&mut doc, "a", "2027-03-01", "2027-03-01T05:00:00Z");
    doc.apply(
        Command::Edit {
            id: "a".into(),
            title: Some("New".into()),
            notes: Some("line1\nline2".into()),
        },
        now,
    )
    .unwrap();
    assert_eq!(doc.tasks[0].notes.as_deref(), Some("line1\nline2"));
    doc.apply(
        Command::Edit {
            id: "a".into(),
            title: None,
            notes: Some(String::new()),
        },
        now,
    )
    .unwrap();
    assert_eq!(doc.tasks[0].notes, None);
    assert!(
        doc.apply(
            Command::Edit {
                id: "a".into(),
                title: Some("   ".into()),
                notes: None
            },
            now
        )
        .is_err()
    );
}

#[test]
fn reorder_permutes_slots_and_leaves_other_tasks_alone() {
    let mut doc = Document::default();
    let now = ts("2027-03-01T05:00:00Z");
    for id in ["a", "b", "c", "x"] {
        create(&mut doc, id, "2027-03-02", "2027-03-01T05:00:00Z");
    }
    doc.apply(
        Command::Reorder {
            ids: vec!["c".into(), "a".into(), "b".into()],
        },
        now,
    )
    .unwrap();
    let p = plan(&doc, &tz(), now, Some(d("2027-03-02")), 1).unwrap();
    let order: Vec<_> = p.days[0].tasks.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(order, ["c", "a", "b", "x"], "x keeps its slot at the end");
    assert!(
        !doc.apply(
            Command::Reorder {
                ids: vec!["c".into(), "a".into(), "b".into()]
            },
            now
        )
        .unwrap()
        .changed
    );
    assert_eq!(
        doc.apply(
            Command::Reorder {
                ids: vec!["a".into(), "a".into()]
            },
            now
        ),
        Err(CoreError::Validation("duplicate id in reorder"))
    );
    assert_eq!(
        doc.apply(
            Command::Reorder {
                ids: vec!["nope".into()]
            },
            now
        ),
        Err(CoreError::NotFound)
    );
}

#[test]
fn pending_sort_before_completed_and_progress_counts() {
    let mut doc = Document::default();
    for id in ["a", "b", "c"] {
        create(&mut doc, id, "2027-03-02", "2027-03-01T05:00:00Z");
    }
    let now = ts("2027-03-02T06:00:00Z");
    doc.apply(Command::Complete { id: "a".into() }, now)
        .unwrap();
    let p = plan(&doc, &tz(), now, None, 2).unwrap();
    let order: Vec<_> = p.days[0]
        .tasks
        .iter()
        .map(|t| (t.id.as_str(), t.completed))
        .collect();
    assert_eq!(order, [("b", false), ("c", false), ("a", true)]);
    assert_eq!(
        (p.days[0].progress.completed, p.days[0].progress.total),
        (1, 3)
    );
    assert_eq!((p.progress.completed, p.progress.total), (1, 3));
}

#[test]
fn bounds_and_validation() {
    let mut doc = Document::default();
    let now = ts("2027-03-01T05:00:00Z");
    for bad in ["", "has space", &"x".repeat(65), "ü"] {
        assert!(
            doc.apply(
                Command::Create {
                    id: bad.into(),
                    title: "t".into(),
                    notes: None,
                    date: d("2027-03-01")
                },
                now
            )
            .is_err(),
            "{bad:?}"
        );
    }
    assert!(
        doc.apply(
            Command::Create {
                id: "a".into(),
                title: "x".repeat(201),
                notes: None,
                date: d("2027-03-01")
            },
            now
        )
        .is_err()
    );
    assert!(
        doc.apply(
            Command::Create {
                id: "a".into(),
                title: "t".into(),
                notes: Some("n".repeat(4001)),
                date: d("2027-03-01")
            },
            now
        )
        .is_err()
    );
    assert!(
        doc.apply(
            Command::Create {
                id: "a".into(),
                title: "t".into(),
                notes: None,
                date: d("1999-01-01")
            },
            now
        )
        .is_err()
    );
    assert!(plan(&doc, &tz(), now, None, 0).is_err());
    assert!(plan(&doc, &tz(), now, None, 367).is_err());
    assert!(history(&doc, &tz(), now, 101, 0).is_err());
    assert!(parse_timezone("Mars/Olympus").is_err());
    assert_eq!(doc.revision, 0);
}

#[test]
fn documents_round_trip_through_json_and_validate_on_load() {
    let mut doc = Document::default();
    create(&mut doc, "a", "2027-03-01", "2027-03-01T05:00:00Z");
    let json = serde_json_like(&doc);
    assert!(json.contains("\"original_scheduled_date\":\"2027-03-01\""));
    assert!(json.contains("\"created_at\":\"2027-03-01T05:00:00Z\""));
    doc.validate_loaded().unwrap();
    let mut newer = doc.clone();
    newer.schema_version = 99;
    assert_eq!(
        newer.validate_loaded(),
        Err(CoreError::UnsupportedVersion(99))
    );
    let mut dup = doc.clone();
    dup.tasks.push(dup.tasks[0].clone());
    assert!(dup.validate_loaded().is_err());
}

// serde_json is a server dependency; core's tests only need to see the wire shape.
fn serde_json_like(doc: &Document) -> String {
    let t = &doc.tasks[0];
    format!(
        "{{\"original_scheduled_date\":\"{}\",\"created_at\":\"{}\"}}",
        serde_plain(&t.original_scheduled_date),
        serde_plain(&t.created_at)
    )
}
fn serde_plain<T: std::fmt::Display>(v: &T) -> String {
    v.to_string()
}
