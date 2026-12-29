use crate::common;
use horch_core::clock::civil::{DateTime, TimeDelta, Utc};

use std::path::{Path, PathBuf};
use std::time::{Duration as StdDuration, Instant};

use common::*;
use horch_core::clock;
use horch_core::routing::quota::{QuotaFile, POOL_CLAUDE, POOL_CODEX};
use horch_core::routing::quota_override::QuotaHistoryEntry;
use horch_core::routing::quota_probe::ProbeBins;
use horch_core::routing::snapshot::{quota_history_path, read_quota_history};
use horch_core::telemetry::collect::{Collector, Probing, TICK_SAMPLES};
use horch_core::telemetry::lock::{self, LockInfo};
use horch_core::telemetry::store;

fn now() -> DateTime<Utc> {
    clock::parse("2026-09-28T18:00:00Z").unwrap()
}

fn at(seconds: i64) -> DateTime<Utc> {
    now() + TimeDelta::seconds(seconds)
}

fn collector(w: &World) -> Collector {
    Collector::open_at(&w.state, w.loc.clone(), Probing::Never, now()).unwrap()
}

fn telemetry(w: &World) -> PathBuf {
    horch_core::telemetry::dir(&w.state)
}

fn history(w: &World) -> Vec<QuotaHistoryEntry> {
    read_quota_history(&w.state, "2026-09").unwrap()
}

fn history_len(w: &World) -> u64 {
    std::fs::metadata(quota_history_path(&w.state, "2026-09")).map_or(0, |m| m.len())
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + StdDuration::from_secs(60);
    while !done() {
        assert!(Instant::now() < end, "timed out waiting: {what}");
        std::thread::sleep(StdDuration::from_millis(5));
    }
}

#[test]
fn a_reader_lock_does_not_stall_the_disk_reads_of_a_tick() {
    let w = world(Part::Whole);
    let mut c = collector(&w);
    let table = c.shared().read().unwrap().table.clone();
    let reader = table.read().unwrap();
    assert_eq!(reader.len(), 0);
    let tick = std::thread::spawn(move || {
        let snap = c.tick(now());
        (c, snap)
    });

    let dir = telemetry(&w);
    wait_until("the tick appends its events to disk", || {
        !store::read_all(&dir).is_empty()
    });
    assert!(
        !tick.is_finished(),
        "the tick waits only to append to the table"
    );
    drop(reader);

    let (c, snap) = tick.join().unwrap();
    snap.unwrap();
    let on_disk = store::read_all(&dir).len();
    assert_eq!(table.read().unwrap().len(), on_disk);
    assert_eq!(c.store.len(), on_disk);
}

#[test]
fn the_shared_state_follows_each_tick() {
    let w = world(Part::Whole);
    let mut c = collector(&w);
    let shared = c.shared();
    let snap = c.tick(now()).unwrap();
    {
        let s = shared.read().unwrap();
        assert_eq!(s.tick_count, 1);
        assert_eq!(*s.snapshot, snap);
        assert_eq!(s.records.len(), c.ledgers().len());
        assert_eq!(s.tick_samples.len(), 1);
        assert_eq!(s.tick_samples[0].ts, clock::stamp(now()));
        assert!(s.tick_samples[0].phases.contains_key("ledgers"));
        assert!(s.tick_samples[0].phases.contains_key("invocations"));
        assert_eq!(s.last_error, None);
        assert_eq!(s.policy, c.policy);
    }
    for n in 1..=TICK_SAMPLES as i64 + 5 {
        c.tick(at(n)).unwrap();
    }
    let s = shared.read().unwrap();
    assert_eq!(s.tick_count, TICK_SAMPLES as u64 + 6);
    assert_eq!(s.tick_samples.len(), TICK_SAMPLES);
    let last = s.tick_samples.back().unwrap();
    assert_eq!(last.ts, clock::stamp(at(TICK_SAMPLES as i64 + 5)));
}

#[test]
fn a_failed_tick_sets_the_last_error_and_a_good_tick_clears_it() {
    let w = world(Part::Whole);
    let mut c = collector(&w);
    let shared = c.shared();
    let overrides = telemetry(&w).join("quota-overrides.json");
    std::fs::create_dir_all(telemetry(&w)).unwrap();
    std::fs::write(&overrides, "{ not json").unwrap();
    assert!(c.tick(now()).is_err());
    let error = shared.read().unwrap().last_error.clone().unwrap();
    assert!(error.contains("quota-overrides.json"), "{error}");
    assert_eq!(shared.read().unwrap().tick_count, 1);

    std::fs::remove_file(&overrides).unwrap();
    c.tick(at(2)).unwrap();
    assert_eq!(shared.read().unwrap().last_error, None);
}

fn write_overrides(w: &World) {
    let overrides = serde_json::json!({
        "schema": 1,
        "overrides": [{
            "pool": "claude", "window": "7d", "minutes": 10080, "scope_model": null,
            "used": 0.85, "resets_at": null, "set_at": "2026-09-28T17:00:00Z",
            "hold": "pinned", "note": "settings page"
        }],
        "state_overrides": [{
            "pool": "codex", "force_state": "exhausted", "resets_at": null,
            "set_at": "2026-09-28T17:00:00Z", "hold": "pinned", "note": null
        }]
    });
    std::fs::create_dir_all(telemetry(w)).unwrap();
    std::fs::write(
        telemetry(w).join("quota-overrides.json"),
        overrides.to_string(),
    )
    .unwrap();
}

fn assert_merged(
    pools: &std::collections::BTreeMap<String, horch_core::routing::quota::PoolReading>,
) {
    let claude = &pools[POOL_CLAUDE];
    let week = claude.windows.iter().find(|w| w.name == "7d").unwrap();
    assert!(week.manual, "{claude:?}");
    assert_eq!(week.used, 0.85);
    assert_eq!(pools[POOL_CODEX].state, "exhausted");
    assert!(pools[POOL_CODEX]
        .reason
        .as_deref()
        .unwrap()
        .contains("manual override"));
}

#[test]
fn the_snapshot_shows_overrides_and_quota_json_keeps_the_measured_reading() {
    let w = world(Part::Whole);
    write_overrides(&w);
    let snap = collector(&w).tick(now()).unwrap();
    assert_merged(&snap.pools);
    let measured = QuotaFile::read(&telemetry(&w).join("quota.json")).unwrap();
    let manual = measured
        .pools
        .values()
        .any(|p| p.manual_state.is_some() || p.windows.iter().any(|w| w.manual));
    assert!(!manual, "quota.json holds no override: {measured:?}");
}

#[test]
fn the_snapshot_shows_overrides_over_a_fixed_quota_file() {
    let w = world(Part::Whole);
    write_overrides(&w);
    let fixed = w.state.join("fixed-quota.json");
    let mut file = QuotaFile::default();
    file.pools.insert(POOL_CODEX.into(), Default::default());
    std::fs::write(&fixed, serde_json::to_string(&file).unwrap()).unwrap();
    let mut c = collector(&w);
    c.quota_env.quota_file = Some(fixed);
    let snap = c.tick(now()).unwrap();
    assert_merged(&snap.pools);
    let s = c.shared();
    assert_eq!(s.read().unwrap().overrides.overrides.len(), 1);
}

fn rate_limit_line(used_percent: f64, total: u64) -> String {
    let usage = serde_json::json!({
        "input_tokens": total, "cached_input_tokens": 0, "cache_write_input_tokens": 0,
        "output_tokens": 0, "reasoning_output_tokens": 0, "total_tokens": total
    });
    serde_json::json!({
        "timestamp": "2026-09-28T17:59:00.000Z", "type": "event_msg",
        "payload": {
            "type": "token_count",
            "info": {
                "total_token_usage": usage, "last_token_usage": usage,
                "model_context_window": 400000
            },
            "rate_limits": {
                "limit_id": "codex",
                "primary": {"used_percent": used_percent, "window_minutes": 10080,
                            "resets_at": 1791054949},
                "secondary": null, "plan_type": "prolite"
            }
        }
    })
    .to_string()
}

fn append_line(path: &Path, line: &str) {
    let mut f = std::fs::OpenOptions::new().append(true).open(path).unwrap();
    std::io::Write::write_all(&mut f, format!("{line}\n").as_bytes()).unwrap();
}

fn codex_rollout(w: &World) -> PathBuf {
    let day = w.home.join(".codex/sessions/2026/09/27");
    std::fs::read_dir(day)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "jsonl"))
        .unwrap()
}

#[test]
fn a_changed_window_appends_one_history_line_and_a_quiet_tick_appends_nothing() {
    let w = world(Part::Whole);
    let mut c = collector(&w);
    c.tick(now()).unwrap();
    let first = history(&w);
    assert!(
        first
            .iter()
            .any(|e| e.pool == POOL_CODEX && e.window.as_deref() == Some("7d")),
        "{first:?}"
    );
    let len = history_len(&w);
    c.tick(at(2)).unwrap();
    assert_eq!(history_len(&w), len, "a quiet tick appends 0 bytes");

    append_line(&codex_rollout(&w), &rate_limit_line(50.0, 99_000));
    c.tick(at(4)).unwrap();
    let after = history(&w);
    assert_eq!(after.len(), first.len() + 1, "{after:?}");
    let line = after.last().unwrap();
    assert_eq!(line.pool, POOL_CODEX);
    assert_eq!(line.window.as_deref(), Some("7d"));
    assert_eq!(line.minutes, Some(10_080));
    assert_eq!(line.used, Some(0.5));
    assert_eq!(line.action, None);
    assert_eq!(line.ts, clock::stamp(at(4)));

    let len = history_len(&w);
    c.tick(at(6)).unwrap();
    assert_eq!(history_len(&w), len, "a quiet tick appends 0 bytes");
}

#[test]
fn a_state_change_without_a_window_change_appends_one_windowless_line() {
    let w = world(Part::Whole);
    let mut c = collector(&w);
    c.tick(now()).unwrap();
    let before = history(&w);
    let exhausted =
        |e: &QuotaHistoryEntry| e.pool == POOL_CLAUDE && e.state.as_str() == "exhausted";
    assert!(
        before.iter().any(exhausted),
        "the fixture refusal: {before:?}"
    );
    c.tick(at(5 * 3600)).unwrap();
    let after = history(&w);
    let added = &after[before.len()..];
    assert_eq!(added.len(), 1, "the refusal ends after 5h: {added:?}");
    assert_eq!(added[0].pool, POOL_CLAUDE);
    assert_eq!((added[0].window.as_deref(), added[0].used), (None, None));
    assert_ne!(added[0].state.as_str(), "exhausted");
    assert_eq!(added[0].ts, clock::stamp(at(5 * 3600)));
}

fn this_process() -> LockInfo {
    let pid = std::process::id();
    LockInfo {
        pid,
        pid_start: horch_core::procid::start_time(pid),
        ..LockInfo::default()
    }
}

#[test]
fn the_lock_holder_prunes_history_months_older_than_400_days() {
    let w = world(Part::Whole);
    std::fs::create_dir_all(telemetry(&w)).unwrap();
    let months = ["2025-07", "2025-08", "2026-09"];
    for month in months {
        std::fs::write(quota_history_path(&w.state, month), "").unwrap();
    }
    let held = lock::acquire(&w.state, &this_process()).unwrap().unwrap();
    collector(&w).tick(now()).unwrap();
    held.release();
    let kept: Vec<bool> = months
        .iter()
        .map(|m| quota_history_path(&w.state, m).exists())
        .collect();
    assert_eq!(kept, [false, true, true], "2025-08-31 is within 400 days");
}

fn missing_bins(w: &World) -> ProbeBins {
    let missing = w.state.join("no-such-binary");
    ProbeBins {
        claude: missing.clone(),
        codex: missing.clone(),
        antigravity: missing.clone(),
        pi: missing.clone(),
        ollama: missing,
        codex_sessions: w.loc.codex_sessions.clone(),
        harnesses: Vec::new(),
        local_timeout: StdDuration::from_millis(50),
    }
}

fn probed(w: &World) -> bool {
    let file = QuotaFile::read(&telemetry(w).join("quota.json")).unwrap();
    file.pools
        .values()
        .any(|p| p.probed_at.as_deref() == Some(clock::stamp(now()).as_str()))
}

#[test]
fn a_forced_tick_probes_and_a_plain_tick_does_not() {
    let w = world(Part::Whole);
    let mut c = collector(&w);
    c.bins = missing_bins(&w);
    c.quota_env.probe_timeout = Some(StdDuration::from_millis(200));
    c.tick(now()).unwrap();
    assert!(!probed(&w), "Probing::Never does not probe");
    c.tick_with_probe(now(), true).unwrap();
    assert!(probed(&w), "a forced tick probes");
}
