use std::collections::{BTreeSet, HashMap};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLockReadGuard};

use horch_core::clock::civil::NaiveDate;
use horch_core::execution::legacy::Record;
use horch_core::routing::policy::Policy;
use horch_core::routing::quota::{pool_for, POOLS};
use horch_core::routing::quota_override::QuotaOverrides;
use horch_core::telemetry::collect::{SharedState, Snapshot};
use horch_core::telemetry::query::last_events;
use horch_core::telemetry::store::read_table;
use horch_core::telemetry::timing::TickSample;
use horch_core::telemetry::Unread;
use serde_json::{json, Value};

use super::{Ctx, Reply};

const GROUPS: [(&str, &str); 3] = [
    ("events-", "events-*.jsonl"),
    ("invocations-", "invocations-*.jsonl"),
    ("quota-history-", "quota-history-*.jsonl"),
];
const SINGLES: [&str; 4] = [
    "cursors.json",
    "snapshot.json",
    "quota.json",
    "quota-overrides.json",
];
const FIRST_LINE_LIMIT: u64 = 64 * 1024;

pub(super) struct Held {
    snapshot: Arc<Snapshot>,
    overrides: QuotaOverrides,
    tick_count: u64,
    tick_samples: Vec<TickSample>,
    last_error: Option<String>,
    policy: Policy,
    complete_since: Option<String>,
    options: Value,
    unread: Vec<Value>,
}

pub(super) fn read(ctx: &Ctx) -> RwLockReadGuard<'_, SharedState> {
    ctx.live
        .shared
        .read()
        .unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn hold(s: &SharedState) -> Held {
    Held {
        snapshot: Arc::clone(&s.snapshot),
        overrides: s.overrides.clone(),
        tick_count: s.tick_count,
        tick_samples: s.tick_samples.iter().cloned().collect(),
        last_error: s.last_error.clone(),
        policy: s.policy.clone(),
        complete_since: s.invocations_complete_since.clone(),
        options: filter_options(s),
        unread: unread_rows(s),
    }
}

fn unread_rows(s: &SharedState) -> Vec<Value> {
    if s.snapshot.unread.is_empty() {
        return Vec::new();
    }
    let table = read_table(&s.table);
    let last = last_events(&table);
    let records: HashMap<&str, &Record> = (s.records.iter().rev())
        .map(|r| (r.record_id.as_str(), r))
        .collect();
    let row = |u: &Unread| {
        let record = records.get(u.record_id.as_str()).copied();
        unread_row(u, record, last.get(u.record_id.as_str()).copied())
    };
    s.snapshot.unread.iter().map(row).collect()
}

fn unread_row(u: &Unread, record: Option<&Record>, last_event_at: Option<&str>) -> Value {
    let pool = record
        .map(|r| pool_for(&r.agent, &r.model))
        .filter(|p| POOLS.contains(p));
    json!({
        "record_id": u.record_id,
        "role": u.role,
        "agent": u.agent,
        "reason": u.reason,
        "project": record.and_then(|r| r.project.as_deref()),
        "teammate": record.map(|r| r.tier.as_str()).filter(|t| !t.is_empty()),
        "pool": pool,
        "last_event_at": last_event_at,
    })
}

#[derive(Default)]
struct Group {
    bytes: u64,
    count: usize,
    first: Option<(String, PathBuf)>,
}

impl Group {
    fn add(&mut self, path: PathBuf, date: Option<String>) {
        self.count += 1;
        self.bytes += std::fs::metadata(&path).map_or(0, |m| m.len());
        if let Some(date) = date {
            if self.first.as_ref().is_none_or(|(d, _)| date < *d) {
                self.first = Some((date, path));
            }
        }
    }

    fn starts_at(&self) -> Option<&str> {
        self.first.as_ref().map(|(d, _)| d.as_str())
    }

    fn first_path(&self) -> Option<&Path> {
        self.first.as_ref().map(|(_, p)| p.as_path())
    }
}

fn dated(name: &str, prefix: &str) -> Option<Option<String>> {
    let middle = name.strip_prefix(prefix)?.strip_suffix(".jsonl")?;
    let day = if middle.len() == 7 {
        format!("{middle}-01")
    } else {
        middle.to_string()
    };
    Some(
        NaiveDate::parse_from_str(&day, "%Y-%m-%d")
            .ok()
            .map(|_| day),
    )
}

fn groups(dir: &Path) -> [Group; 3] {
    let mut out: [Group; 3] = Default::default();
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        for (group, (prefix, _)) in out.iter_mut().zip(GROUPS) {
            if let Some(date) = dated(&name, prefix) {
                group.add(entry.path(), date);
            }
        }
    }
    out
}

fn files_json(dir: &Path, groups: &[Group; 3]) -> Vec<Value> {
    let grouped = groups.iter().zip(GROUPS).map(|(g, (_, label))| {
        json!({ "name": label, "bytes": g.bytes, "file_count": g.count, "starts_at": g.starts_at() })
    });
    let singles = SINGLES.iter().map(|name| {
        let meta = std::fs::metadata(dir.join(name)).ok();
        json!({
            "name": name,
            "bytes": meta.as_ref().map_or(0, std::fs::Metadata::len),
            "file_count": usize::from(meta.is_some()),
            "starts_at": null,
        })
    });
    grouped.chain(singles).collect()
}

fn first_ts(path: Option<&Path>) -> Option<String> {
    let file = std::fs::File::open(path?).ok()?;
    let line = BufReader::new(file.take(FIRST_LINE_LIMIT))
        .lines()
        .next()?
        .ok()?;
    let row: Value = serde_json::from_str(&line).ok()?;
    row.get("ts")?.as_str().map(str::to_string)
}

fn coverage(groups: &[Group; 3], complete_since: Option<String>) -> Value {
    let [events, invocations, history] = groups;
    json!({
        "events_since": events.starts_at().map(|d| format!("{d}T00:00:00Z")),
        "invocations_since": first_ts(invocations.first_path()),
        "invocations_complete_since": complete_since,
        "quota_history_since": first_ts(history.first_path()),
    })
}

fn sorted(set: BTreeSet<String>) -> Vec<String> {
    set.into_iter().filter(|s| !s.is_empty()).collect()
}

fn filter_options(s: &SharedState) -> Value {
    let (mut projects, mut teammates, mut runs) =
        (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    for r in s.records.iter() {
        projects.extend(r.project.clone());
        teammates.insert(r.tier.clone());
        runs.extend(r.run.clone());
    }
    for i in &s.invocations {
        projects.extend(i.project.clone());
        teammates.insert(i.requested.clone());
        runs.extend(i.run.clone());
    }
    for l in &s.snapshot.live {
        projects.extend(l.project.clone());
        teammates.insert(l.teammate.clone());
        runs.extend(l.run.clone());
    }
    json!({
        "projects": sorted(projects),
        "pools": pools(&s.snapshot),
        "teammates": sorted(teammates),
        "runs": sorted(runs),
    })
}

fn pools(snapshot: &Snapshot) -> Vec<String> {
    let known = POOLS.iter().map(|p| p.to_string());
    let extra = snapshot
        .pools
        .keys()
        .filter(|k| !POOLS.contains(&k.as_str()))
        .cloned();
    known.chain(extra).collect()
}

fn server_json(ctx: &Ctx, held: &Held, dir: &Path) -> Value {
    let groups = groups(dir);
    json!({
        "url": ctx.info.url,
        "port": ctx.info.port,
        "pid": ctx.info.pid,
        "version": env!("CARGO_PKG_VERSION"),
        "started_at": ctx.info.started_at,
        "uptime_sec": ctx.started.elapsed().as_secs(),
        "tick_count": held.tick_count,
        "last_tick_ms": held.tick_samples.last().map(|s| s.total_ms),
        "last_error": held.last_error,
        "tick_samples": held.tick_samples,
        "files": files_json(dir, &groups),
        "policy": held.policy,
        "data_coverage": coverage(&groups, held.complete_since.clone()),
    })
}

pub(super) fn body(ctx: &Ctx, held: Held) -> Value {
    let dir = horch_core::telemetry::dir(&ctx.state_root);
    let mut snapshot = json!(*held.snapshot);
    snapshot["unread"] = Value::from(held.unread.clone());
    json!({
        "snapshot": snapshot,
        "overrides": held.overrides,
        "server": server_json(ctx, &held, &dir),
        "filter_options": held.options,
    })
}

pub fn reply(ctx: &Ctx) -> Reply {
    let held = hold(&read(ctx));
    Reply::json(200, &body(ctx, held))
}
