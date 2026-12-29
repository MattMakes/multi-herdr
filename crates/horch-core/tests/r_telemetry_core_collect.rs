use crate::common;
use horch_core::clock::civil::{DateTime, TimeDelta, Utc};

use common::*;
use horch_core::clock;
use horch_core::routing::quota::{PoolReading, QuotaFile, Window, POOL_CLAUDE};
use horch_core::telemetry::collect::{Collector, TIDY_EVERY_MIN};

fn now() -> DateTime<Utc> {
    clock::parse("2026-09-28T18:00:00Z").unwrap()
}

fn collector(w: &World) -> Collector {
    open_collector(&w.state, w.loc.clone(), now())
}

fn ledger(w: &World, file: &str, records: &[(&str, &str, &str, &str)]) {
    let rows: Vec<_> = records
        .iter()
        .map(|(name, kind, status, task)| {
            serde_json::json!({
                "record_id": format!("rec-{name}"), "agent": "claude", "tier": "sonnet",
                "model": "claude-sonnet-5", "role": name, "kind": kind, "status": status,
                "task": task, "history": [], "created_at": "2026-09-28T17:00:00Z",
                "updated_at": "2026-09-28T17:59:00Z", "project": "/p"
            })
        })
        .collect();
    std::fs::write(
        w.state.join(file),
        serde_json::Value::Array(rows).to_string(),
    )
    .unwrap();
}

#[test]
fn a_quota_file_override_is_read_and_never_written() {
    let w = world(Part::Whole);
    let over = w.state.join("override-quota.json");
    let mut file = QuotaFile::default();
    file.pools.insert(
        POOL_CLAUDE.to_string(),
        PoolReading {
            observed_at: Some("2026-09-28T18:00:00Z".into()),
            windows: vec![Window::new(10_080, 0.25, None, None)],
            ..PoolReading::default()
        },
    );
    let text = serde_json::to_string(&file).unwrap();
    std::fs::write(&over, &text).unwrap();
    let mut c = collector(&w);
    c.quota_env.quota_file = Some(over.clone());
    let snap = c.tick(now()).unwrap();
    let shown: Vec<_> = snap
        .pools
        .iter()
        .map(|(name, p)| (name.as_str(), p.windows[0].used))
        .collect();
    assert_eq!(shown, [(POOL_CLAUDE, 0.25)]);
    assert_eq!(std::fs::read_to_string(&over).unwrap(), text);
    assert!(
        !horch_core::telemetry::dir(&w.state)
            .join("quota.json")
            .exists(),
        "the state's own file is not made"
    );

    let mut c = collector(&w);
    c.tick(now()).unwrap();
    assert!(horch_core::telemetry::dir(&w.state)
        .join("quota.json")
        .is_file());
}

#[test]
fn a_cursor_whose_input_file_is_gone_is_dropped_by_the_tidy() {
    const SID: &str = "55555555-5555-4555-8555-555555555555";
    let w = world(Part::Whole);
    let from = w
        .home
        .join(format!(".claude/projects/-work-alpha/{A2}.jsonl"));
    let path = w
        .home
        .join(format!(".claude/projects/-work-alpha/{SID}.jsonl"));
    std::fs::copy(from, &path).unwrap();
    let rows = serde_json::json!([{
        "record_id": "rec-gone", "session_id": SID, "agent": "claude", "tier": "sonnet",
        "model": "claude-sonnet-5", "role": "gone", "status": "done", "task": "t",
        "history": [], "created_at": "2026-09-01T00:00:00Z", "updated_at": "2026-09-28T17:00:00Z"
    }]);
    std::fs::write(w.state.join("-gone.json"), rows.to_string()).unwrap();
    let cursors = |w: &World| {
        std::fs::read_to_string(horch_core::telemetry::dir(&w.state).join("cursors.json")).unwrap()
    };
    let mut c = collector(&w);
    c.tick(now()).unwrap();
    assert!(cursors(&w).contains(SID));
    std::fs::remove_file(&path).unwrap();
    c.tick(now() + TimeDelta::minutes(TIDY_EVERY_MIN)).unwrap();
    assert!(!cursors(&w).contains(SID), "{}", cursors(&w));
}

#[test]
fn live_rows_show_working_records_and_hide_finished_ones_with_no_recent_event() {
    let w = world(Part::Whole);
    ledger(
        &w,
        "-live.json",
        &[
            ("zeta", "worker", "working", "z task"),
            ("alpha", "worker", "working", "a task"),
            ("boss", "orchestrator", "working", "o task"),
            ("old", "worker", "done", "finished long ago"),
            (
                "waiting",
                "worker",
                "working",
                horch_core::execution::records::IDLE_TASK,
            ),
        ],
    );
    let snap = collector(&w).tick(now()).unwrap();
    let rows: Vec<_> = snap
        .live
        .iter()
        .filter(|l| l.project.as_deref() == Some("/p"))
        .map(|l| (l.role.as_str(), l.idle, l.task_head.as_str()))
        .collect();
    assert_eq!(
        rows,
        vec![
            ("boss", true, "o task"),
            ("alpha", true, "a task"),
            ("waiting", true, horch_core::execution::records::IDLE_TASK),
            ("zeta", true, "z task"),
        ]
    );
}

fn quota_path(w: &World) -> std::path::PathBuf {
    horch_core::telemetry::dir(&w.state).join("quota.json")
}

fn set_aside(w: &World) -> Vec<Vec<u8>> {
    let files = std::fs::read_dir(horch_core::telemetry::dir(&w.state)).unwrap();
    files
        .map(|f| f.unwrap())
        .filter(|f| {
            f.file_name()
                .to_string_lossy()
                .starts_with("quota.damaged-")
        })
        .map(|f| std::fs::read(f.path()).unwrap())
        .collect()
}

#[test]
fn a_damaged_quota_file_is_set_aside_before_a_new_one_is_written() {
    let w = world(Part::Whole);
    let mut c = collector(&w);
    for damaged in [&b"{\"schema\": 1, \"pools\": {"[..], &[0xff, 0xfe][..]] {
        std::fs::write(quota_path(&w), damaged).unwrap();
        c.tick(now()).unwrap();
        c.tick(now()).unwrap();
        assert!(set_aside(&w).contains(&damaged.to_vec()));
        QuotaFile::read(&quota_path(&w)).unwrap();
    }
    assert_eq!(set_aside(&w).len(), 2);
}

#[cfg(unix)]
#[test]
fn a_quota_file_that_cannot_be_read_stays_and_the_tick_goes_on() {
    use std::os::unix::fs::PermissionsExt;
    let w = world(Part::Whole);
    collector(&w).tick(now()).unwrap();
    let path = quota_path(&w);
    let before = std::fs::read(&path).unwrap();
    let mode = |mode| {
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    mode(0o000);

    let ticked = collector(&w).tick(now());

    mode(0o600);
    ticked.unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert!(set_aside(&w).is_empty());
}
