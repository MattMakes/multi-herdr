use crate::common;
use horch_core::clock::civil::{DateTime, TimeDelta, Utc};

use std::collections::BTreeSet;
use std::path::PathBuf;

use common::*;
use horch_core::clock;
use horch_core::telemetry::collect::{self, Collector, Snapshot, QUIET_RECENT_IDS};
use horch_core::telemetry::hooks::{self, Hints, HookHarness};
use horch_core::telemetry::lock::{self, LockInfo};
use horch_core::telemetry::store;
use horch_core::telemetry::Event;

fn now() -> DateTime<Utc> {
    clock::parse("2026-09-28T18:00:00Z").unwrap()
}

fn tick(w: &World) -> Snapshot {
    let mut c = open_collector(&w.state, w.loc.clone(), now());
    c.tick(now()).unwrap()
}

fn events(w: &World) -> Vec<Event> {
    store::read_all(&horch_core::telemetry::dir(&w.state))
}

fn cost_of(events: &[Event], record: &str) -> f64 {
    events
        .iter()
        .filter(|e| e.record_id == record)
        .map(|e| e.cost_usd.unwrap_or(0.0))
        .sum()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn tel_01_every_agent_is_read() {
    let w = world(Part::Whole);
    let snap = tick(&w);
    let ev = events(&w);
    let agents: BTreeSet<&str> = ev.iter().map(|e| e.agent.as_str()).collect();
    let mut want: BTreeSet<&str> = ["claude", "codex", "pi", "prime"].into();
    if sqlite3().is_some() {
        want.insert("opencode");
    }
    assert_eq!(agents, want);
    let unread: Vec<(&str, &str)> = snap
        .unread
        .iter()
        .map(|u| (u.record_id.as_str(), u.reason.as_str()))
        .collect();
    assert!(
        unread.contains(&("rec-a6", "no session id yet")),
        "{unread:?}"
    );
    assert!(
        unread.contains(&("rec-b4", "agent none is not read")),
        "{unread:?}"
    );
    if sqlite3().is_none() {
        assert!(
            unread.contains(&("rec-b3", "sqlite3 not found")),
            "{unread:?}"
        );
    }
    assert!(!ev
        .iter()
        .any(|e| e.record_id == "rec-a6" || e.record_id == "rec-b4"));
}

#[test]
fn tel_09_two_projects_both_counted() {
    let w = world(Part::Whole);
    tick(&w);
    let projects: BTreeSet<String> = events(&w)
        .iter()
        .filter_map(|e| e.project.clone())
        .collect();
    assert_eq!(
        projects,
        ["/work/alpha".to_string(), "/work/beta".to_string()].into()
    );
}

#[test]
fn the_run_of_a_record_is_on_its_events_and_its_live_row() {
    const SID: &str = "66666666-6666-4666-8666-666666666666";
    let w = world(Part::Whole);
    copied_session(&w, "in-run", SID, "working", "2026-09-28T17:59:00Z");
    let path = w.state.join("-in-run.json");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        text.replace("\"task\":", "\"run\":\"telemetry-ui\",\"task\":"),
    )
    .unwrap();

    let snap = tick(&w);
    let (in_run, rest): (Vec<_>, Vec<_>) =
        (snap.live.iter()).partition(|l| l.record_id == "rec-in-run");
    assert_eq!(in_run[0].run.as_deref(), Some("telemetry-ui"));
    assert!(!rest.is_empty() && rest.iter().all(|l| l.run.is_none()));

    let (mine, others): (Vec<Event>, Vec<Event>) =
        (events(&w).into_iter()).partition(|e| e.record_id == "rec-in-run");
    assert!(!mine.is_empty() && !others.is_empty());
    assert!(mine
        .iter()
        .all(|e| e.run.as_deref() == Some("telemetry-ui")));
    assert!(others
        .iter()
        .all(|e| e.run.is_none() && !serde_json::to_string(e).unwrap().contains("\"run\"")));
}

#[test]
fn tel_08_kind_and_phase_on_events() {
    let w = world(Part::Whole);
    tick(&w);
    let ev = events(&w);
    let o1 = ev.iter().find(|e| e.record_id == "rec-o1").unwrap();
    assert_eq!(
        (o1.kind.as_str(), o1.phase.as_deref()),
        ("orchestrator", Some("plan"))
    );
    let a2 = ev.iter().find(|e| e.record_id == "rec-a2").unwrap();
    assert_eq!(a2.kind, "worker");
    assert_eq!(a2.phase.as_deref(), Some("implementation"));
    assert_eq!(a2.plan.as_deref(), Some("golden-prompts-whitespace"));
    assert_eq!(a2.teammate, "sonnet");
    assert_eq!(a2.effort.as_deref(), Some("medium"));
}

#[test]
fn expected_md_whole_file_totals() {
    let w = world(Part::Whole);
    let snap = tick(&w);
    let ev = events(&w);
    for (record, cost) in [
        ("rec-o1", 0.067428),
        ("rec-a2", 0.0641806),
        ("rec-a3", 0.007680),
        ("rec-a4", 0.009800),
        ("rec-a5", 0.000744),
        ("rec-b1", 0.003550),
        ("rec-b2", 0.003120),
        ("rec-b3", 0.0),
    ] {
        assert!(
            close(cost_of(&ev, record), cost),
            "{record}: {}",
            cost_of(&ev, record)
        );
    }
    assert_eq!(ev.iter().filter(|e| e.record_id == "rec-o1").count(), 7);
    let total: f64 = ev.iter().map(|e| e.cost_usd.unwrap_or(0.0)).sum();
    assert!(close(total, 0.1565026), "{total}");
    let seven: f64 = snap.rollups["7d"].by_kind.iter().map(|r| r.cost_usd).sum();
    assert!(close(seven, 0.1459586), "{seven}");
    let five: f64 = snap.rollups["5h"].by_agent.iter().map(|r| r.cost_usd).sum();
    assert!(close(five, 0.1347286), "{five}");
    let orch = snap.rollups["7d"]
        .by_kind
        .iter()
        .find(|r| r.key == "orchestrator")
        .unwrap();
    assert!(close(orch.cost_usd, 0.067428));
    assert_eq!(snap.live[0].record_id, "rec-o1");
    assert!(snap.live.iter().any(|l| l.record_id == "rec-a6" && l.idle));
    assert_eq!(
        snap.insights.top_plan.as_deref(),
        Some("golden-prompts-whitespace")
    );
    let share = snap.insights.orchestrator_share.unwrap();
    assert!(close(share, 0.067428 / 0.1459586), "{share}");
    assert_eq!(
        snap.pools["claude"].refusal_seen_at.as_deref(),
        Some("2026-09-28T17:05:00Z")
    );
}

#[test]
fn expected_md_stage_one_then_stage_two() {
    let w = world(Part::FirstHalf);
    tick(&w);
    let total: f64 = events(&w).iter().map(|e| e.cost_usd.unwrap_or(0.0)).sum();
    let opencode = 0.0;
    assert!(close(total, 0.0783506 + opencode), "stage 1: {total}");
    for (from, to) in targets(&w.home, &w.state) {
        copy(&from, &to, Part::Whole);
    }
    tick(&w);
    let ev = events(&w);
    let total: f64 = ev.iter().map(|e| e.cost_usd.unwrap_or(0.0)).sum();
    assert!(close(total, 0.1565026), "stage 2: {total}");
    let keys: BTreeSet<_> = ev.iter().map(|e| e.key()).collect();
    assert_eq!(keys.len(), ev.len(), "no duplicate event key");
}

#[test]
fn tel_07_crash_between_append_and_cursor() {
    let w = world(Part::Whole);
    let mut c = open_collector(&w.state, w.loc.clone(), now());
    c.fail_after_append = true;
    assert!(c.tick(now()).is_err(), "the injected fault stops the tick");
    drop(c);
    let dir = horch_core::telemetry::dir(&w.state);
    assert!(
        store::load_cursors(&dir).is_empty(),
        "cursors were never saved"
    );
    tick(&w);
    tick(&w);
    let ev = events(&w);
    let lines: usize = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("events-"))
        .map(|e| std::fs::read_to_string(e.path()).unwrap().lines().count())
        .sum();
    assert_eq!(lines, ev.len(), "no duplicate line on disk");
    let total: f64 = ev.iter().map(|e| e.cost_usd.unwrap_or(0.0)).sum();
    assert!(close(total, 0.1565026), "{total}");
}

#[test]
fn a_ledger_mid_write_keeps_its_last_good_copy() {
    let w = world(Part::Whole);
    let mut c = open_collector(&w.state, w.loc.clone(), now());
    let shared = c.shared();
    c.tick(now()).unwrap();
    let before = shared.read().unwrap().records.len();
    assert!(before > 0);
    std::fs::write(w.state.join("-work-alpha.json"), "[{\"record_id\": ").unwrap();
    c.tick(now()).unwrap();
    assert_eq!(shared.read().unwrap().records.len(), before);
}

#[test]
fn tel_11_no_content_or_identity_in_the_state_dir() {
    let w = world(Part::Whole);
    tick(&w);
    let dir = horch_core::telemetry::dir(&w.state);
    for e in std::fs::read_dir(&dir).unwrap().flatten() {
        let text = std::fs::read_to_string(e.path()).unwrap();
        for s in [
            "SENTINEL-CONTENT",
            "sentinel@example.invalid",
            "acct_",
            "user.email",
        ] {
            assert!(!text.contains(s), "{s} in {}", e.path().display());
        }
    }
}

fn ledger_with(w: &World, name: &str, sid: &str, updated: &str) {
    let ledger = serde_json::json!([{
        "record_id": format!("rec-{name}"), "session_id": sid, "agent": "claude", "tier": "sonnet",
        "model": "claude-sonnet-5", "role": name, "status": "working", "task": "t", "history": [],
        "created_at": updated, "updated_at": updated
    }]);
    std::fs::write(w.state.join(format!("-{name}.json")), ledger.to_string()).unwrap();
}

fn assistant_line(w: &World, id: &str) -> String {
    let text = std::fs::read_to_string(
        w.home
            .join(format!(".claude/projects/-work-alpha/{A2}.jsonl")),
    )
    .unwrap();
    let line = text
        .lines()
        .find(|l| l.contains("\"assistant\"") && l.contains("\"usage\""))
        .unwrap();
    let mut v: serde_json::Value = serde_json::from_str(line).unwrap();
    v["message"]["id"] = id.into();
    v.to_string() + "\n"
}

fn at(seconds: i64) -> DateTime<Utc> {
    now() + TimeDelta::seconds(seconds)
}

#[test]
fn nfr_02_a_record_with_no_transcript_is_not_searched_every_tick() {
    use horch_core::telemetry::collect::SEARCH_AGAIN_S;
    let w = world(Part::Whole);
    let fresh = "44444444-4444-4444-8444-444444444444";
    ledger_with(
        &w,
        "old",
        "55555555-5555-4555-8555-555555555555",
        "2026-09-28T17:00:00Z",
    );
    ledger_with(&w, "new", fresh, "2026-09-28T17:59:00Z");
    let mut c = open_collector(&w.state, w.loc.clone(), now());
    c.tick(now()).unwrap();
    let first = c.searches;
    for s in [2, 4] {
        c.tick(at(s)).unwrap();
        assert_eq!(
            c.searches - first,
            (s / 2) as u64,
            "only the fresh record, at +{s} s"
        );
    }
    let before = c.searches;
    c.tick(at(SEARCH_AGAIN_S + 1)).unwrap();
    let again = c.searches - before;
    assert!(again >= 2, "the fresh one and the old one: {again}");
    c.tick(at(SEARCH_AGAIN_S + 3)).unwrap();
    assert_eq!(c.searches - before, again + 1, "the old one waits again");

    let dir = w.home.join(".claude/projects/-work-new");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(format!("{fresh}.jsonl")),
        assistant_line(&w, "msg_w15_new"),
    )
    .unwrap();
    let snap = c.tick(at(SEARCH_AGAIN_S + 5)).unwrap();
    assert!(events(&w).iter().any(|e| e.record_id == "rec-new"));
    assert!(!snap.unread.iter().any(|u| u.record_id == "rec-new"));
}

fn failed_launch_ledger(w: &World, name: &str, sid: &str, stage: &str, history: &[&str]) {
    let at = "2026-09-28T17:59:00Z";
    let history: Vec<_> = history
        .iter()
        .map(|event| serde_json::json!({"at": at, "event": event, "text": "t"}))
        .collect();
    let ledger = serde_json::json!([{
        "record_id": format!("rec-{name}"), "session_id": sid, "agent": "claude", "tier": "sonnet",
        "model": "claude-sonnet-5", "role": name, "status": "done", "task": "t",
        "state": {"state": "launch_failed", "stage": stage, "reason": "no such pane"},
        "history": history, "created_at": at, "updated_at": at
    }]);
    std::fs::write(w.state.join(format!("-{name}.json")), ledger.to_string()).unwrap();
}

#[test]
fn a_launch_that_failed_before_its_agent_ran_is_not_searched() {
    let w = world(Part::Whole);
    let mut c = open_collector(&w.state, w.loc.clone(), now());
    c.tick(now()).unwrap();
    let before = c.searches;

    failed_launch_ledger(&w, "brief", "launch-brief", "brief", &["spawned"]);
    failed_launch_ledger(&w, "split", "launch-split", "split", &["spawned"]);
    let snap = c.tick(at(2)).unwrap();
    assert_eq!(c.searches - before, 0);
    for record in ["rec-brief", "rec-split"] {
        let row = snap.unread.iter().find(|u| u.record_id == record).unwrap();
        assert_eq!(row.reason, "no transcript found");
    }

    failed_launch_ledger(&w, "run", "launch-run", "run", &["spawned"]);
    c.tick(at(4)).unwrap();
    assert_eq!(c.searches - before, 1, "its agent can have started");
}

#[test]
fn a_failed_resume_still_reads_the_transcript_of_the_earlier_launch() {
    let w = world(Part::Whole);
    let sid = "66666666-6666-4666-8666-666666666666";
    copied_session(&w, "resumed", sid, "done", "2026-09-28T17:59:00Z");
    failed_launch_ledger(&w, "resumed", sid, "split", &["spawned", "resumed"]);
    tick(&w);
    assert!(!session_events(&w, sid).is_empty());
}

#[test]
fn a_cached_transcript_that_moves_is_found_again() {
    let w = world(Part::Whole);
    let mut c = open_collector(&w.state, w.loc.clone(), now());
    c.tick(now()).unwrap();
    let stored = events(&w).len();
    let searches = c.searches;
    c.tick(at(2)).unwrap();
    assert_eq!(
        c.searches, searches,
        "a found transcript is not searched again"
    );

    let line = assistant_line(&w, "msg_w15_moved");
    let moved = w.home.join(".claude/projects/-work-moved");
    std::fs::create_dir_all(&moved).unwrap();
    let to = moved.join(format!("{A2}.jsonl"));
    std::fs::rename(
        w.home
            .join(format!(".claude/projects/-work-alpha/{A2}.jsonl")),
        &to,
    )
    .unwrap();
    c.tick(at(4)).unwrap();
    assert_eq!(
        c.searches,
        searches + 1,
        "the moved transcript is searched for"
    );
    assert_eq!(events(&w).len(), stored, "no event twice");

    let mut f = std::fs::OpenOptions::new().append(true).open(&to).unwrap();
    std::io::Write::write_all(&mut f, line.as_bytes()).unwrap();
    c.tick(at(6)).unwrap();
    let ev = events(&w);
    assert_eq!(ev.len(), stored + 1);
    assert!(ev
        .iter()
        .any(|e| e.event_id == "msg_w15_moved" && e.record_id == "rec-a2"));
}

#[cfg(unix)]
#[test]
fn a_quiet_tick_does_not_rewrite_the_cursors() {
    let w = world(Part::Whole);
    let mut c = open_collector(&w.state, w.loc.clone(), now());
    c.tick(now()).unwrap();
    let path = horch_core::telemetry::dir(&w.state).join("cursors.json");
    let ino = |p: &std::path::Path| {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(p).unwrap().ino()
    };
    let before = ino(&path);
    c.tick(at(2)).unwrap();
    assert_eq!(ino(&path), before, "a quiet tick keeps the cursor file");
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(
            w.home
                .join(format!(".claude/projects/-work-alpha/{A2}.jsonl")),
        )
        .unwrap();
    std::io::Write::write_all(&mut f, assistant_line(&w, "msg_w15_more").as_bytes()).unwrap();
    c.tick(at(4)).unwrap();
    assert_ne!(
        ino(&path),
        before,
        "new input saves the cursors (temp file + rename)"
    );
}

#[cfg(unix)]
#[test]
fn nfr_02_an_unchanged_snapshot_is_not_rewritten() {
    let w = world(Part::Whole);
    let mut c = open_collector(&w.state, w.loc.clone(), now());
    let first = c.tick(now()).unwrap();
    let path = horch_core::telemetry::collect::snapshot_path(&w.state);
    let ino = |p: &std::path::Path| {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(p).unwrap().ino()
    };
    let before = ino(&path);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("\n  "), "compact JSON");
    let read = Snapshot::read(&path).unwrap();
    assert_eq!(
        (read.generated_at, read.live.len()),
        (first.generated_at.clone(), first.live.len())
    );

    let quiet = c.tick(at(-1)).unwrap();
    assert_eq!(ino(&path), before, "a quiet tick keeps the snapshot file");
    let timing = c.timing.line();
    assert!(timing.contains(" snapshot=0B"), "{timing}");
    assert_eq!(
        quiet.generated_at,
        clock::stamp(at(-1)),
        "the tick returns now"
    );
    let mut same = quiet.clone();
    same.generated_at = first.generated_at.clone();
    assert_eq!(same, first);

    let mut again = open_collector(&w.state, w.loc.clone(), now());
    again.info = c.info.clone();
    again.tick(at(-1)).unwrap();
    assert_eq!(
        ino(&path),
        before,
        "a restart over the same content keeps it"
    );

    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(
            w.home
                .join(format!(".claude/projects/-work-alpha/{A2}.jsonl")),
        )
        .unwrap();
    std::io::Write::write_all(&mut f, assistant_line(&w, "msg_nfr02_snap").as_bytes()).unwrap();
    let grown = again.tick(at(-1)).unwrap();
    assert_ne!(ino(&path), before, "new content rewrites the snapshot");
    assert_eq!(
        Snapshot::read(&path).unwrap().generated_at,
        grown.generated_at
    );
}

#[cfg(unix)]
#[test]
fn nfr_02_a_quiet_tick_writes_nothing() {
    let w = world(Part::Whole);
    let mut c = open_collector(&w.state, w.loc.clone(), now());
    c.tick(now()).unwrap();
    let quota = horch_core::telemetry::dir(&w.state).join("quota.json");
    assert!(quota.is_file(), "the first tick writes quota.json");
    let ino = |p: &std::path::Path| {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(p).unwrap().ino()
    };
    let before = ino(&quota);
    c.tick(at(-1)).unwrap();
    assert_eq!(c.timing.bytes, [0; 5], "{}", c.timing.line());
    assert_eq!(ino(&quota), before, "a quiet tick keeps quota.json");

    let refusal = serde_json::json!({
        "type": "assistant", "timestamp": "2026-09-28T17:59:30Z", "error": "rate_limit",
        "message": {"model": "<synthetic>", "id": "msg_nfr02_quota", "content": []}
    });
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(
            w.home
                .join(format!(".claude/projects/-work-alpha/{A2}.jsonl")),
        )
        .unwrap();
    std::io::Write::write_all(&mut f, format!("{refusal}\n").as_bytes()).unwrap();
    c.tick(at(-1)).unwrap();
    let timing = c.timing.line();
    assert!(!timing.contains(" quota=0B"), "{timing}");
    assert_ne!(ino(&quota), before, "a refusal rewrites quota.json");
}

#[test]
fn nfr_02_a_moving_window_drops_old_events_without_new_input() {
    let w = world(Part::Whole);
    let mut c = open_collector(&w.state, w.loc.clone(), now());
    let first = c.tick(now()).unwrap();
    let stored = events(&w).len();
    let later = at(3600);
    let moved = c.tick(later).unwrap();
    let timing = c.timing.line();
    assert!(timing.contains(" events=0B"), "no new input: {timing}");
    assert_eq!(events(&w).len(), stored);

    let total = |s: &Snapshot| -> u64 {
        s.rollups["5h"]
            .by_kind
            .iter()
            .map(|r| r.tokens.total())
            .sum()
    };
    assert_eq!(total(&first), 160_772 + 188_675 + 1_290 + 1_250);
    assert_eq!(total(&moved), 160_772 + 188_675, "the prime events leave");
    let on_disk = Snapshot::read(&collect::snapshot_path(&w.state)).unwrap();
    assert_eq!(on_disk.generated_at, clock::stamp(later), "rewritten");
    assert_eq!(total(&on_disk), total(&moved));
}

fn copied_session(w: &World, name: &str, sid: &str, status: &str, updated: &str) -> PathBuf {
    let from = w
        .home
        .join(format!(".claude/projects/-work-alpha/{A2}.jsonl"));
    let to = w
        .home
        .join(format!(".claude/projects/-work-alpha/{sid}.jsonl"));
    std::fs::copy(from, &to).unwrap();
    session_ledger(w, name, sid, status, updated);
    to
}

fn session_ledger(w: &World, name: &str, sid: &str, status: &str, updated: &str) {
    let ledger = serde_json::json!([{
        "record_id": format!("rec-{name}"), "session_id": sid, "agent": "claude", "tier": "sonnet",
        "model": "claude-sonnet-5", "role": name, "status": status, "task": "t", "history": [],
        "created_at": "2026-09-01T00:00:00Z", "updated_at": updated
    }]);
    std::fs::write(w.state.join(format!("-{name}.json")), ledger.to_string()).unwrap();
}

fn age(path: &std::path::Path, when: DateTime<Utc>) {
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(when.into())
        .unwrap();
}

fn cursor_json(w: &World, sid: &str) -> Option<serde_json::Value> {
    let path = horch_core::telemetry::dir(&w.state).join("cursors.json");
    let all: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let (_, c) = all
        .as_object()
        .unwrap()
        .iter()
        .find(|(k, _)| k.starts_with(&format!("claude|{sid}|")))?;
    Some(c.clone())
}

fn session_events(w: &World, sid: &str) -> Vec<Event> {
    events(w)
        .into_iter()
        .filter(|e| e.session_id == sid)
        .collect()
}

#[test]
fn nfr_02_a_quiet_done_cursor_forgets_its_older_ids() {
    const SID: &str = "44444444-4444-4444-8444-444444444444";
    let w = world(Part::Whole);
    let path = copied_session(&w, "t2c", SID, "done", "2026-09-28T17:00:00Z");
    let more: Vec<String> = (0..6)
        .map(|i| assistant_line(&w, &format!("msg_old_{i}")))
        .collect();
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap();
    std::io::Write::write_all(&mut f, more.concat().as_bytes()).unwrap();
    let mut c = open_collector(&w.state, w.loc.clone(), now());
    c.tick(now()).unwrap();
    let stored = session_events(&w, SID).len();
    assert!(stored > 0);
    let recent = |w: &World| -> Vec<String> {
        let cursor = cursor_json(w, SID).expect("kept: its record is in the window");
        (cursor["recent"].as_array().into_iter().flatten())
            .map(|s| s["id"].as_str().unwrap().to_string())
            .collect()
    };
    assert!(recent(&w).len() > QUIET_RECENT_IDS, "{:?}", recent(&w));

    age(&path, now() - TimeDelta::hours(25));
    let later = at(60 * horch_core::telemetry::collect::TIDY_EVERY_MIN);
    c.tick(later).unwrap();
    let newest: Vec<String> = (2..6).map(|i| format!("msg_old_{i}")).collect();
    assert_eq!(recent(&w), newest);
    let cursor = cursor_json(&w, SID).unwrap();
    assert!(
        cursor["offset"].as_u64().unwrap() > 0,
        "still where it stopped"
    );

    let text = std::fs::read_to_string(&path).unwrap();
    let last = text
        .lines()
        .rfind(|l| l.contains("\"assistant\"") && l.contains("\"usage\""))
        .unwrap();
    let grown = format!("{last}\n{}", assistant_line(&w, "msg_nfr02_tidy"));
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap();
    std::io::Write::write_all(&mut f, grown.as_bytes()).unwrap();
    c.tick(later + TimeDelta::seconds(collect::SEARCH_AGAIN_S))
        .unwrap();
    let ids: Vec<String> = session_events(&w, SID)
        .into_iter()
        .map(|e| e.event_id)
        .collect();
    assert_eq!(ids.len(), stored + 1, "{ids:?}");
    assert_eq!(ids.iter().filter(|i| *i == "msg_nfr02_tidy").count(), 1);
}

#[test]
fn r2_a_correction_after_recent_ids_are_forgotten_is_not_lost() {
    const SID: &str = "77777777-7777-4777-8777-777777777777";
    let w = world(Part::Whole);
    let path = copied_session(&w, "r2-correction", SID, "done", "2026-09-28T17:00:00Z");
    let mut c = open_collector(&w.state, w.loc.clone(), now());
    c.tick(now()).unwrap();
    let total = |w: &World| -> u64 {
        session_events(w, SID)
            .iter()
            .map(|e| e.tokens.total())
            .sum()
    };
    let before = total(&w);

    age(&path, now() - TimeDelta::hours(25));
    let later = at(60 * horch_core::telemetry::collect::TIDY_EVERY_MIN);
    c.tick(later).unwrap();

    let text = std::fs::read_to_string(&path).unwrap();
    let last = text
        .lines()
        .rfind(|l| l.contains("\"assistant\"") && l.contains("\"usage\""))
        .unwrap();
    let mut corrected: serde_json::Value = serde_json::from_str(last).unwrap();
    let output = corrected["message"]["usage"]["output_tokens"]
        .as_u64()
        .unwrap();
    assert!(output < 600);
    corrected["message"]["usage"]["output_tokens"] = 600.into();
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap();
    std::io::Write::write_all(&mut f, format!("{corrected}\n").as_bytes()).unwrap();
    c.tick(later + TimeDelta::seconds(collect::SEARCH_AGAIN_S))
        .unwrap();
    assert_eq!(total(&w), before + 600 - output, "the correction is stored");
}

#[test]
fn nfr_02_a_pruned_cursor_reads_again_from_the_start_without_double_counting() {
    const SID: &str = "55555555-5555-4555-8555-555555555555";
    const GONE: &str = "66666666-6666-4666-8666-666666666666";
    let w = world(Part::Whole);
    let path = copied_session(&w, "t2p", SID, "done", "2026-09-28T17:00:00Z");
    let gone = copied_session(&w, "t2g", GONE, "working", "2026-09-28T17:00:00Z");
    let mut c = open_collector(&w.state, w.loc.clone(), now());
    c.tick(now()).unwrap();
    let stored = session_events(&w, SID).len();
    assert!(stored > 0);
    assert!(cursor_json(&w, SID).is_some() && cursor_json(&w, GONE).is_some());

    session_ledger(&w, "t2p", SID, "done", "2026-08-01T00:00:00Z");
    age(&path, now() - TimeDelta::days(2));
    std::fs::remove_file(&gone).unwrap();
    let later = at(60 * horch_core::telemetry::collect::TIDY_EVERY_MIN);
    c.tick(later).unwrap();
    assert!(cursor_json(&w, SID).is_none(), "pruned");
    assert!(cursor_json(&w, GONE).is_none(), "its file is gone");

    session_ledger(&w, "t2p", SID, "done", "2026-09-28T19:00:00Z");
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap();
    std::io::Write::write_all(&mut f, assistant_line(&w, "msg_nfr02_back").as_bytes()).unwrap();
    c.tick(later + TimeDelta::seconds(2)).unwrap();
    let cursor = cursor_json(&w, SID).expect("read again");
    let len = std::fs::metadata(&path).unwrap().len();
    assert_eq!(cursor["offset"].as_u64(), Some(len), "read to the end");
    let ids: Vec<String> = session_events(&w, SID)
        .into_iter()
        .map(|e| e.event_id)
        .collect();
    assert_eq!(ids.len(), stored + 1, "{ids:?}");
    let unique: BTreeSet<&String> = ids.iter().collect();
    assert_eq!(unique.len(), ids.len(), "no event twice");
}

#[test]
fn r2_a_pruned_cursor_does_not_restore_events_outside_retention() {
    const SID: &str = "88888888-8888-4888-8888-888888888888";
    let w = world(Part::Whole);
    let path = copied_session(&w, "r2-retention", SID, "done", "2026-09-28T17:00:00Z");
    let mut first = open_collector(&w.state, w.loc.clone(), now());
    first.tick(now()).unwrap();
    assert!(session_events(&w, SID).len() > 1);
    drop(first);

    let far = now() + TimeDelta::days(40);
    age(&path, far - TimeDelta::hours(25));
    let mut c = open_collector(&w.state, w.loc.clone(), far);
    c.tick(far).unwrap();
    assert!(cursor_json(&w, SID).is_none(), "the old cursor is pruned");
    assert!(
        session_events(&w, SID).is_empty(),
        "the old event file is pruned"
    );

    session_ledger(&w, "r2-retention", SID, "working", &clock::stamp(far));
    let mut fresh: serde_json::Value =
        serde_json::from_str(&assistant_line(&w, "msg_r2_fresh")).unwrap();
    fresh["timestamp"] = clock::stamp(far).into();
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap();
    std::io::Write::write_all(&mut f, format!("{fresh}\n").as_bytes()).unwrap();
    c.tick(far + TimeDelta::seconds(2)).unwrap();

    let stored = session_events(&w, SID);
    let ids: Vec<&str> = stored.iter().map(|e| e.event_id.as_str()).collect();
    assert_eq!(ids, ["msg_r2_fresh"], "only the new event is stored");
    assert!(c.store.expired_dropped > 0);
}

#[test]
fn a_live_record_with_an_old_update_keeps_its_cursor() {
    const SID: &str = "99999999-9999-4999-8999-999999999999";
    let w = world(Part::Whole);
    let path = copied_session(&w, "live-old", SID, "working", "2026-09-28T17:00:00Z");
    let mut c = open_collector(&w.state, w.loc.clone(), now());
    c.tick(now()).unwrap();
    assert!(cursor_json(&w, SID).is_some());

    session_ledger(&w, "live-old", SID, "working", "2026-08-01T00:00:00Z");
    age(&path, now() - TimeDelta::hours(25));
    c.tick(at(60 * horch_core::telemetry::collect::TIDY_EVERY_MIN))
        .unwrap();
    assert!(
        cursor_json(&w, SID).is_some(),
        "the live record's cursor is kept"
    );
}

#[test]
fn r2_a_prime_cursor_survives_when_its_session_path_contains_a_pipe() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("has|pipe");
    let home = root.join("home");
    let state = root.join("state");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&state).unwrap();
    for (from, to) in targets(&home, &state) {
        copy(&from, &to, Part::Whole);
    }
    install_ledgers(&state);
    let loc = locations(&home);
    let w = World {
        _tmp: tmp,
        home,
        state,
        loc,
    };
    let prime = PathBuf::from(prime_sid(&w.state));
    age(&prime, now() - TimeDelta::hours(25));

    let mut c = open_collector(&w.state, w.loc.clone(), now());
    c.tick(now()).unwrap();
    let path = horch_core::telemetry::dir(&w.state).join("cursors.json");
    let all: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let key = format!("prime|{}|{}", prime.display(), prime.display());
    assert!(
        all.get(&key).is_some(),
        "the tidy kept the live Prime cursor: {:?}",
        all.as_object().unwrap().keys().collect::<Vec<_>>()
    );
}

fn skill_load(ts: &str, skill: &str) -> horch_core::telemetry::skill_loads::SkillLoadRecord {
    horch_core::telemetry::skill_loads::SkillLoadRecord {
        ts: ts.into(),
        skill: skill.into(),
        file: "SKILL.md".into(),
        source: "skills_read".into(),
        role: Some("sonnet-1".into()),
        ..Default::default()
    }
}

fn load_log(w: &World, month: &str) -> PathBuf {
    horch_core::telemetry::dir(&w.state).join(format!("skill-loads-{month}.jsonl"))
}

fn load_ids(c: &Collector) -> Vec<(String, String)> {
    let mut ids: Vec<(String, String)> = (c.skill_loads().into_iter())
        .map(|l| (l.id, l.skill))
        .collect();
    ids.sort();
    ids
}

#[test]
fn the_collector_tails_each_skill_load_log_once_and_keeps_its_ids() {
    use horch_core::telemetry::skill_loads::append;
    let w = world(Part::Whole);
    append(&w.state, &skill_load("2026-09-28T17:00:00Z", "tdd")).unwrap();
    let mut c = open_collector(&w.state, w.loc.clone(), now());
    c.tick(now()).unwrap();
    let first = load_ids(&c);
    assert_eq!(first.len(), 1, "{first:?}");
    assert_eq!(first[0].0, "skill-loads-2026-09.jsonl:0");

    append(&w.state, &skill_load("2026-09-28T17:30:00Z", "horch:check")).unwrap();
    append(&w.state, &skill_load("2026-08-30T10:00:00Z", "trace")).unwrap();
    let mut log = std::fs::OpenOptions::new()
        .append(true)
        .open(load_log(&w, "2026-09"))
        .unwrap();
    std::io::Write::write_all(&mut log, b"not json\n{\"ts\":\"2026-09-28T17:40").unwrap();
    c.tick(now()).unwrap();
    c.tick(now()).unwrap();
    let skills: Vec<String> = load_ids(&c).into_iter().map(|(_, s)| s).collect();
    assert_eq!(skills.len(), 3, "a re-tick adds no copy: {skills:?}");
    assert!(skills.contains(&"check".to_string()), "{skills:?}");

    let mut again = open_collector(&w.state, w.loc.clone(), now());
    again.tick(now()).unwrap();
    assert_eq!(
        load_ids(&again),
        load_ids(&c),
        "the ids are stable across re-reads"
    );
}

#[test]
fn a_removed_skill_load_log_drops_its_loads() {
    use horch_core::telemetry::skill_loads::append;
    let w = world(Part::Whole);
    append(&w.state, &skill_load("2026-09-28T17:00:00Z", "tdd")).unwrap();
    let mut c = open_collector(&w.state, w.loc.clone(), now());
    c.tick(now()).unwrap();
    assert_eq!(load_ids(&c).len(), 1);
    std::fs::remove_file(load_log(&w, "2026-09")).unwrap();
    c.tick(now()).unwrap();
    assert_eq!(load_ids(&c).len(), 0);
}

fn skill_call(at: &str, id: &str, skill: &str) -> String {
    serde_json::json!({
        "type": "assistant", "timestamp": at,
        "message": {
            "id": id, "role": "assistant", "model": "claude-opus-5-5",
            "content": [{"type": "tool_use", "id": format!("tu-{id}"), "name": "Skill",
                         "input": {"skill": skill}}],
            "usage": {"input_tokens": 2, "output_tokens": 3},
        },
    })
    .to_string()
}

#[test]
fn transcript_skill_loads_are_read_through_the_cost_reader_and_cached_by_stamp() {
    use horch_core::telemetry::query::skill_graph::{LoadSource, TranscriptLoads};
    let w = world(Part::Whole);
    let sid = "77777777-7777-4777-8777-777777777777";
    let dir = w.loc.claude_projects.join("-skill");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{sid}.jsonl"));
    std::fs::write(
        &path,
        skill_call("2026-09-28T17:00:00Z", "m1", "tdd") + "\n",
    )
    .unwrap();
    let record = horch_core::execution::legacy::Record {
        record_id: "rec-skill".into(),
        session_id: Some(sid.into()),
        agent: "claude".into(),
        role: "opus-1".into(),
        ..Default::default()
    };
    let records = vec![record];
    let mut cache = TranscriptLoads::default();
    let first = cache.refresh(&w.loc, &records);
    assert_eq!(first.len(), 1, "{first:?}");
    assert_eq!(
        (
            first[0].id.as_str(),
            first[0].skill.as_str(),
            first[0].source
        ),
        ("rec-skill#0", "tdd", LoadSource::Transcript)
    );
    assert_eq!(cache.refresh(&w.loc, &records), first);

    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap();
    let line = skill_call("2026-09-28T17:05:00Z", "m2", "horch:check") + "\n";
    std::io::Write::write_all(&mut f, line.as_bytes()).unwrap();
    let mut skills: Vec<String> = (cache.refresh(&w.loc, &records).into_iter())
        .map(|l| l.skill)
        .collect();
    skills.sort();
    assert_eq!(skills, ["check", "tdd"]);
    assert!(
        cache.refresh(&w.loc, &[]).is_empty(),
        "a gone record drops its loads"
    );
}

fn hook_prompt(state: &std::path::Path, session: &str, when: DateTime<Utc>) {
    let payload = serde_json::json!({"hook_event_name": "UserPromptSubmit", "session_id": session});
    let bytes = serde_json::to_vec(&payload).unwrap();
    hooks::record(
        state,
        HookHarness::Claude,
        None,
        &bytes,
        &Hints::default(),
        when,
    )
    .unwrap();
}

fn shared_hook_sessions(c: &Collector) -> Vec<String> {
    let shared = c.shared();
    let shared = shared.read().unwrap();
    shared.hooks.iter().map(|e| e.session_id.clone()).collect()
}

#[test]
fn the_collector_tails_hook_events_into_the_shared_state() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join("state");
    hook_prompt(&state, "s-1", now() - TimeDelta::hours(1));
    let mut c = open_collector(&state, locations(tmp.path()), now());
    c.tick(now()).unwrap();
    assert_eq!(shared_hook_sessions(&c), ["s-1"]);
    hook_prompt(&state, "s-2", now());
    c.tick(now() + TimeDelta::seconds(2)).unwrap();
    assert_eq!(shared_hook_sessions(&c), ["s-1", "s-2"]);
}

fn this_process() -> LockInfo {
    let pid = std::process::id();
    LockInfo {
        pid,
        pid_start: horch_core::procid::start_time(pid),
        ..LockInfo::default()
    }
}

fn telemetry_files(state: &std::path::Path) -> BTreeSet<String> {
    std::fs::read_dir(horch_core::telemetry::dir(state))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("hooks-") || n.starts_with("journal-summaries-"))
        .collect()
}

#[test]
fn the_lock_holder_prunes_hook_and_summary_months_at_start_and_once_per_utc_day() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join("state");
    let dir = horch_core::telemetry::dir(&state);
    std::fs::create_dir_all(&dir).unwrap();
    let old = ["hooks-2025-07.jsonl", "journal-summaries-2025-07.jsonl"];
    let kept = ["hooks-2025-08.jsonl", "journal-summaries-2025-08.jsonl"];
    for name in old.iter().chain(&kept) {
        std::fs::write(dir.join(name), "").unwrap();
    }
    let held = lock::acquire(&state, &this_process()).unwrap().unwrap();
    let mut c = open_collector(&state, locations(tmp.path()), now());
    c.tick(now()).unwrap();
    assert_eq!(telemetry_files(&state), kept.map(String::from).into());

    for name in old {
        std::fs::write(dir.join(name), "").unwrap();
    }
    c.tick(now() + TimeDelta::hours(5)).unwrap();
    assert_eq!(telemetry_files(&state).len(), 4, "1 prune per UTC day");
    c.tick(now() + TimeDelta::hours(6)).unwrap();
    held.release();
    assert_eq!(telemetry_files(&state), kept.map(String::from).into());
}

fn hook(state: &std::path::Path, payload: serde_json::Value, when: DateTime<Utc>) {
    let bytes = serde_json::to_vec(&payload).unwrap();
    hooks::record(
        state,
        HookHarness::Claude,
        None,
        &bytes,
        &Hints::default(),
        when,
    )
    .unwrap();
}

struct Summing {
    home: PathBuf,
    state: PathBuf,
    calls: PathBuf,
    ctx: horch_core::runtime::RuntimeContext,
    _tmp: tempfile::TempDir,
}

impl Summing {
    fn new(answer: &str) -> Summing {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        let calls = tmp.path().join("calls");
        let fake = tmp.path().join("fake-claude");
        let script = format!(
            "#!/bin/sh\necho \"$*\" >> '{}'\n[ \"$1\" = warm ] && exit 0\n\
             [ \"$1\" = --help ] && {{ echo '  --no-session-persistence'; exit 0; }}\n\
             cat >/dev/null\n{answer}\n",
            calls.display()
        );
        crate::warm::write_warmed(&fake, &script, &["warm"]);
        std::fs::create_dir_all(tmp.path().join("tmp")).unwrap();
        let env = horch_core::runtime::MapEnv::new("/")
            .with("HORCH_STATE_DIR", &state.to_string_lossy())
            .with("HOME", &tmp.path().join("home").to_string_lossy())
            .with("TMPDIR", &tmp.path().join("tmp").to_string_lossy())
            .with("HORCH_CLAUDE_BIN", &fake.to_string_lossy());
        let ctx = horch_core::runtime::RuntimeContext::from_env(&env).unwrap();
        let when = now() - TimeDelta::hours(2);
        let session = "s-operator";
        hook(
            &state,
            serde_json::json!({"hook_event_name": "UserPromptSubmit", "session_id": session,
                               "prompt": "fix the login redirect"}),
            when,
        );
        hook(
            &state,
            serde_json::json!({"hook_event_name": "SessionEnd", "session_id": session}),
            when + TimeDelta::minutes(30),
        );
        Summing {
            home: tmp.path().join("home"),
            state,
            calls,
            ctx,
            _tmp: tmp,
        }
    }

    fn collector(&self) -> (Collector, std::sync::mpsc::Receiver<()>) {
        let mut c = open_collector(&self.state, locations(&self.home), now());
        let (tx, rx) = std::sync::mpsc::channel();
        c.start_summaries(
            &self.ctx,
            Box::new(move || {
                let _ = tx.send(());
            }),
        )
        .unwrap();
        (c, rx)
    }

    fn summary_calls(&self) -> usize {
        std::fs::read_to_string(&self.calls)
            .unwrap_or_default()
            .lines()
            .filter(|l| l.starts_with("-p "))
            .count()
    }

    fn records(&self) -> Vec<horch_core::telemetry::journal::summaries::SummaryRecord> {
        horch_core::telemetry::journal::summaries::load(&self.state)
    }
}

const NOTIFY: std::time::Duration = std::time::Duration::from_secs(20);
const QUIET: std::time::Duration = std::time::Duration::from_millis(800);

#[cfg(unix)]
#[test]
fn the_collector_summarizes_an_ended_operator_session_once_in_the_background() {
    use horch_core::telemetry::journal::summaries::SummaryStatus;
    let s = Summing::new("echo 'Fixed the login redirect.'");
    let (mut c, notified) = s.collector();

    c.tick(now()).unwrap();
    notified
        .recv_timeout(NOTIFY)
        .expect("the summarizer notifies");

    let records = s.records();
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!(records[0].session_id, "s-operator");
    assert_eq!(records[0].status, SummaryStatus::Ok);
    assert_eq!(
        records[0].summary.as_deref(),
        Some("Fixed the login redirect.")
    );
    c.tick(now() + TimeDelta::minutes(2)).unwrap();
    assert!(notified.recv_timeout(QUIET).is_err());
    assert_eq!(s.summary_calls(), 1);
}

#[cfg(unix)]
#[test]
fn a_failed_summary_is_stored_once_and_never_retried() {
    use horch_core::telemetry::journal::summaries::SummaryStatus;
    let s = Summing::new("exit 1");
    let (mut c, notified) = s.collector();

    c.tick(now()).unwrap();
    notified
        .recv_timeout(NOTIFY)
        .expect("the summarizer notifies");
    c.tick(now() + TimeDelta::minutes(2)).unwrap();
    assert!(notified.recv_timeout(QUIET).is_err());
    drop(c);

    let (mut again, notified) = s.collector();
    again.tick(now() + TimeDelta::minutes(4)).unwrap();
    assert!(notified.recv_timeout(QUIET).is_err());

    let records = s.records();
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!(records[0].status, SummaryStatus::Failed);
    assert_eq!(s.summary_calls(), 1);
}
