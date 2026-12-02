use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use chrono::{DateTime, Datelike, Duration, Months, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use super::store::{private_options, replace_private};
use crate::clock;
use crate::execution::legacy::Record;
use crate::routing::quota;

pub const INVOCATION_RETENTION_DAYS: i64 = 400;

const MAX_LINE_BYTES: usize = 4096;
const MAX_REASON_CHARS: usize = 240;
const MAX_FLAGS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InvocationOutcome {
    Spawned,
    Substituted,
    Refused,
    LaunchFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InvocationMode {
    Fresh,
    Resume,
    Replace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InvokedBy {
    Orchestrator,
    Operator,
    Horch,
    Respawn,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Invocation {
    pub ts: String,
    pub invocation_id: String,
    pub project: Option<String>,
    pub workspace: Option<String>,
    pub requested: String,
    pub ran_as: Option<String>,
    pub outcome: InvocationOutcome,
    pub reason: Option<String>,
    pub agent: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub phase: Option<String>,
    pub pool: Option<String>,
    pub pool_state: Option<String>,
    pub ran_pool: Option<String>,
    pub mode: InvocationMode,
    pub replaces: Option<String>,
    pub run: Option<String>,
    pub task: Option<String>,
    pub record_id: Option<String>,
    pub role: Option<String>,
    pub by: InvokedBy,
    pub flags: Vec<String>,
    pub launch_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub backfilled: bool,
}

impl InvocationMode {
    pub fn of(replaces: Option<&str>, resume: Option<&str>) -> Self {
        match (replaces, resume) {
            (Some(_), _) => Self::Replace,
            (None, Some(_)) => Self::Resume,
            (None, None) => Self::Fresh,
        }
    }
}

impl InvokedBy {
    pub const HORCH: &'static str = "horch";
    pub const RESPAWN: &'static str = "respawn";

    pub fn resolve(setting: Option<&str>, registered_role: bool) -> Self {
        match setting {
            Some(Self::HORCH) => Self::Horch,
            Some(Self::RESPAWN) => Self::Respawn,
            _ if registered_role => Self::Orchestrator,
            _ => Self::Operator,
        }
    }
}

impl Invocation {
    pub fn new(requested: String, mode: InvocationMode, by: InvokedBy) -> Self {
        Invocation {
            ts: crate::clock::now_stamp(),
            invocation_id: crate::mint_uuid(),
            project: None,
            workspace: None,
            requested,
            ran_as: None,
            outcome: InvocationOutcome::LaunchFailed,
            reason: None,
            agent: None,
            model: None,
            effort: None,
            phase: None,
            pool: None,
            pool_state: None,
            ran_pool: None,
            mode,
            replaces: None,
            run: None,
            task: None,
            record_id: None,
            role: None,
            by,
            flags: Vec::new(),
            launch_ms: None,
            backfilled: false,
        }
    }

    fn texts(&mut self) -> impl Iterator<Item = &mut String> {
        [
            &mut self.project,
            &mut self.workspace,
            &mut self.ran_as,
            &mut self.reason,
            &mut self.agent,
            &mut self.model,
            &mut self.effort,
            &mut self.phase,
            &mut self.pool,
            &mut self.pool_state,
            &mut self.ran_pool,
            &mut self.replaces,
            &mut self.run,
            &mut self.task,
            &mut self.record_id,
            &mut self.role,
        ]
        .into_iter()
        .flatten()
        .chain([&mut self.requested])
        .chain(self.flags.iter_mut())
    }
}

fn clip(text: &str, chars: usize) -> String {
    text.chars().take(chars).collect()
}

fn one_line(text: &str) -> Option<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    (!words.is_empty()).then(|| clip(&words.join(" "), MAX_REASON_CHARS))
}

fn line(row: &Invocation) -> Result<String> {
    let mut row = row.clone();
    row.reason = row.reason.as_deref().and_then(one_line);
    row.flags.truncate(MAX_FLAGS);
    for chars in [usize::MAX, 240, 60, 12] {
        for text in row.texts() {
            *text = clip(text, chars);
        }
        let text = serde_json::to_string(&row)? + "\n";
        if text.len() < MAX_LINE_BYTES {
            return Ok(text);
        }
    }
    bail!("the invocation line is over {MAX_LINE_BYTES} bytes")
}

pub fn append(state_root: &Path, row: &Invocation) -> Result<()> {
    let at = crate::clock::parse(&row.ts)
        .with_context(|| format!("invocation timestamp {} is not RFC 3339", row.ts))?;
    let text = line(row)?;
    let dir = super::dir(state_root);
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let path = dir.join(format!("invocations-{}.jsonl", at.format("%Y-%m")));
    let mut file = private_options()
        .create(true)
        .append(true)
        .open(&path)
        .with_context(|| format!("opening {}", path.display()))?;
    file.write_all(text.as_bytes())
        .with_context(|| format!("writing {}", path.display()))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackfillMeta {
    pub schema: u32,
    pub completed_at: String,
    pub complete_since: String,
    pub rows: u64,
}

pub const INVOCATION_MEMORY_DAYS: i64 = 35;
pub const BACKFILL_FILE: &str = "invocations-backfill.json";

fn month_start(at: DateTime<Utc>) -> NaiveDate {
    at.date_naive().with_day(1).unwrap_or(at.date_naive())
}

fn next_month(first: NaiveDate) -> NaiveDate {
    first
        .checked_add_months(Months::new(1))
        .unwrap_or(NaiveDate::MAX)
}

fn month_path(state_root: &Path, first: NaiveDate) -> PathBuf {
    super::dir(state_root).join(format!("invocations-{}.jsonl", first.format("%Y-%m")))
}

fn month_paths(state_root: &Path, from: DateTime<Utc>, to: DateTime<Utc>) -> Vec<PathBuf> {
    let last = month_start(to);
    std::iter::successors(Some(month_start(from)), |m| Some(next_month(*m)))
        .take_while(|m| *m <= last)
        .map(|m| month_path(state_root, m))
        .collect()
}

fn month_of(name: &str) -> Option<NaiveDate> {
    let month = name.strip_prefix("invocations-")?.strip_suffix(".jsonl")?;
    NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d").ok()
}

fn month_files(state_root: &Path) -> Vec<(NaiveDate, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(super::dir(state_root)) else {
        return Vec::new();
    };
    let mut files: Vec<(NaiveDate, PathBuf)> = entries
        .flatten()
        .filter_map(|e| Some((month_of(e.file_name().to_str()?)?, e.path())))
        .collect();
    files.sort();
    files
}

fn read_lines(path: &Path, offset: u64) -> std::io::Result<(Vec<Invocation>, u64)> {
    let mut file = std::fs::File::open(path)?;
    file.seek(SeekFrom::Start(offset))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let complete = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
    let rows = bytes[..complete]
        .split(|b| *b == b'\n')
        .filter_map(|l| serde_json::from_slice(l).ok())
        .collect();
    Ok((rows, complete as u64))
}

fn read_file(path: &Path) -> Vec<Invocation> {
    read_lines(path, 0)
        .map(|(rows, _)| rows)
        .unwrap_or_default()
}

fn in_range(row: &Invocation, from: DateTime<Utc>, to: DateTime<Utc>) -> bool {
    clock::parse(&row.ts).is_some_and(|t| from <= t && t <= to)
}

pub fn read_between(state_root: &Path, from: DateTime<Utc>, to: DateTime<Utc>) -> Vec<Invocation> {
    month_paths(state_root, from, to)
        .iter()
        .flat_map(|p| read_file(p))
        .filter(|r| in_range(r, from, to))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Tailed {
    identity: (u64, u64),
    offset: u64,
}

#[derive(Debug, Default)]
pub struct InvocationTail {
    files: BTreeMap<PathBuf, Tailed>,
    rows: Vec<Invocation>,
    ids: HashSet<String>,
    since: Option<DateTime<Utc>>,
}

impl InvocationTail {
    pub fn rows(&self) -> &[Invocation] {
        &self.rows
    }

    pub fn since(&self) -> Option<DateTime<Utc>> {
        self.since
    }

    pub fn tick(&mut self, state_root: &Path, now: DateTime<Utc>) -> bool {
        let since = now - Duration::days(INVOCATION_MEMORY_DAYS);
        self.since = Some(since);
        let paths = month_paths(state_root, since, now);
        self.files.retain(|p, _| paths.contains(p));
        let mut changed = false;
        for path in paths {
            changed |= self.follow(path);
        }
        self.evict(since) || changed
    }

    fn follow(&mut self, path: PathBuf) -> bool {
        let Ok(meta) = std::fs::metadata(&path) else {
            self.files.remove(&path);
            return false;
        };
        let identity = super::cursor::file_identity(&meta);
        let start = match self.files.get(&path) {
            Some(t) if t.identity == identity && t.offset == meta.len() => return false,
            Some(t) if t.identity == identity && t.offset < meta.len() => t.offset,
            _ => 0,
        };
        let Ok((rows, read)) = read_lines(&path, start) else {
            return false;
        };
        let offset = start + read;
        self.files.insert(path, Tailed { identity, offset });
        self.add(rows)
    }

    fn add(&mut self, rows: Vec<Invocation>) -> bool {
        let before = self.rows.len();
        for row in rows {
            if self.ids.insert(row.invocation_id.clone()) {
                self.rows.push(row);
            }
        }
        self.rows.len() != before
    }

    fn evict(&mut self, since: DateTime<Utc>) -> bool {
        let before = self.rows.len();
        let ids = &mut self.ids;
        self.rows.retain(|r| {
            let keep = clock::parse(&r.ts).is_some_and(|t| t >= since);
            if !keep {
                ids.remove(&r.invocation_id);
            }
            keep
        });
        self.rows.len() != before
    }
}

fn last_day(first: NaiveDate) -> NaiveDate {
    next_month(first).pred_opt().unwrap_or(first)
}

pub fn prune(state_root: &Path, now: DateTime<Utc>) -> Result<usize> {
    let cutoff = (now - Duration::days(INVOCATION_RETENTION_DAYS)).date_naive();
    let old: Vec<PathBuf> = month_files(state_root)
        .into_iter()
        .filter(|(first, _)| last_day(*first) < cutoff)
        .map(|(_, path)| path)
        .collect();
    for path in &old {
        std::fs::remove_file(path).with_context(|| format!("removing {}", path.display()))?;
    }
    Ok(old.len())
}

pub fn read_backfill(state_root: &Path) -> Option<BackfillMeta> {
    let text = std::fs::read(super::dir(state_root).join(BACKFILL_FILE)).ok()?;
    serde_json::from_slice(&text).ok()
}

fn earliest_live(rows: &[Invocation]) -> Option<String> {
    rows.iter()
        .filter(|r| !r.backfilled)
        .filter_map(|r| Some((clock::parse(&r.ts)?, &r.ts)))
        .min_by_key(|(t, _)| *t)
        .map(|(_, ts)| ts.clone())
}

fn synthesized(r: &Record) -> Invocation {
    let requested = if r.tier.is_empty() { &r.role } else { &r.tier };
    let by = if r.is_orchestrator() {
        InvokedBy::Operator
    } else {
        InvokedBy::Orchestrator
    };
    let pool = Some(quota::pool_for(&r.agent, &r.model).to_string());
    Invocation {
        ts: r.created_at.clone(),
        invocation_id: format!("backfill-{}", r.record_id),
        project: r.project.clone(),
        workspace: r.workspace_id.clone(),
        ran_as: Some(r.via.clone().unwrap_or_else(|| requested.clone())),
        outcome: if r.via.is_some() {
            InvocationOutcome::Substituted
        } else {
            InvocationOutcome::Spawned
        },
        reason: r.substitution_reason.clone(),
        agent: Some(r.agent.clone()),
        model: Some(r.model.clone()),
        effort: r.effort.clone(),
        pool: pool.clone(),
        ran_pool: pool,
        run: r.run.clone(),
        record_id: Some(r.record_id.clone()),
        role: Some(r.role.clone()),
        backfilled: true,
        ..Invocation::new(requested.clone(), InvocationMode::Fresh, by)
    }
}

pub fn backfill(
    state_root: &Path,
    records: &[Record],
    now: DateTime<Utc>,
    retention_days: i64,
) -> Result<Option<BackfillMeta>> {
    let meta_path = super::dir(state_root).join(BACKFILL_FILE);
    if meta_path.exists() {
        return Ok(None);
    }
    let existing: Vec<Invocation> = month_files(state_root)
        .iter()
        .flat_map(|(_, p)| read_file(p))
        .collect();
    let mut known: HashSet<&str> = existing
        .iter()
        .filter_map(|r| r.record_id.as_deref())
        .collect();
    let oldest = now - Duration::days(retention_days);
    let mut rows = 0;
    for r in records {
        let recent = clock::parse(&r.created_at).is_some_and(|t| t >= oldest);
        if recent && !r.record_id.is_empty() && known.insert(&r.record_id) {
            append(state_root, &synthesized(r))?;
            rows += 1;
        }
    }
    let completed_at = clock::stamp(now);
    let meta = BackfillMeta {
        schema: 1,
        complete_since: earliest_live(&existing).unwrap_or_else(|| completed_at.clone()),
        completed_at,
        rows,
    };
    replace_private(&meta_path, &serde_json::to_vec_pretty(&meta)?)
        .with_context(|| format!("writing {}", meta_path.display()))?;
    Ok(Some(meta))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn example() -> Value {
        json!({
            "ts": "2026-12-01T19:40:02Z",
            "invocation_id": "7d1a4b2c-9a8f-4e3a-b1c2-0f9e8d7c6b5a",
            "project": "/Users/x/multi-herdr",
            "workspace": "w3R",
            "requested": "frontend-developer",
            "ran_as": "codex-sol",
            "outcome": "substituted",
            "reason": "claude 7d 79%",
            "agent": "codex",
            "model": "gpt-6.2-sol",
            "effort": "medium",
            "phase": "implementation",
            "pool": "claude",
            "pool_state": "tight",
            "ran_pool": "codex",
            "mode": "fresh",
            "replaces": null,
            "run": "telemetry-ui",
            "task": "T-4",
            "record_id": "2c8b1f0a-...",
            "role": "frontend-developer-1",
            "by": "orchestrator",
            "flags": ["exact"],
            "launch_ms": 8400
        })
    }

    #[test]
    fn the_spec_invocation_round_trips() {
        let row: Invocation = serde_json::from_value(example()).unwrap();
        assert_eq!(row.outcome, InvocationOutcome::Substituted);
        assert_eq!(row.mode, InvocationMode::Fresh);
        assert_eq!(row.by, InvokedBy::Orchestrator);
        assert_eq!(row.replaces, None);
        assert!(!row.backfilled);
        assert_eq!(serde_json::to_value(&row).unwrap(), example());
    }

    #[test]
    fn only_a_backfilled_invocation_writes_the_key() {
        let mut want = example();
        want["backfilled"] = true.into();
        let row: Invocation = serde_json::from_value(want.clone()).unwrap();
        assert!(row.backfilled);
        assert_eq!(serde_json::to_value(&row).unwrap(), want);
    }

    #[test]
    fn each_enum_value_has_the_spec_spelling() {
        use InvocationMode::*;
        use InvocationOutcome::*;
        use InvokedBy::*;
        assert_eq!(
            serde_json::to_value([Spawned, Substituted, Refused, LaunchFailed]).unwrap(),
            json!(["spawned", "substituted", "refused", "launch_failed"])
        );
        assert_eq!(
            serde_json::to_value([Fresh, Resume, Replace]).unwrap(),
            json!(["fresh", "resume", "replace"])
        );
        assert_eq!(
            serde_json::to_value([Orchestrator, Operator, Horch, Respawn]).unwrap(),
            json!(["orchestrator", "operator", "horch", "respawn"])
        );
    }

    #[test]
    fn the_spec_backfill_meta_round_trips() {
        let want = json!({
            "schema": 1,
            "completed_at": "2026-12-01T18:00:00Z",
            "complete_since": "2026-12-01T18:00:00Z",
            "rows": 412
        });
        let meta: BackfillMeta = serde_json::from_value(want.clone()).unwrap();
        assert_eq!(serde_json::to_value(&meta).unwrap(), want);
    }

    fn row() -> Invocation {
        serde_json::from_value(example()).unwrap()
    }

    fn month_file(state: &Path) -> std::path::PathBuf {
        state.join("telemetry").join("invocations-2026-12.jsonl")
    }

    fn rows(state: &Path) -> Vec<Invocation> {
        std::fs::read_to_string(month_file(state))
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    fn written(row: &Invocation) -> (String, Invocation) {
        let dir = tempfile::tempdir().unwrap();
        append(dir.path(), row).unwrap();
        let text = std::fs::read_to_string(month_file(dir.path())).unwrap();
        let back = serde_json::from_str(&text).unwrap();
        (text, back)
    }

    #[test]
    fn an_append_adds_one_line_to_the_month_file_of_the_timestamp() {
        let dir = tempfile::tempdir().unwrap();
        append(dir.path(), &row()).unwrap();
        append(dir.path(), &row()).unwrap();
        assert_eq!(rows(dir.path()), [row(), row()]);
        let mut late = row();
        late.ts = "2026-12-31T23:30:00-01:00".into();
        append(dir.path(), &late).unwrap();
        assert!(dir
            .path()
            .join("telemetry/invocations-2027-01.jsonl")
            .is_file());
    }

    #[cfg(unix)]
    #[test]
    fn the_month_file_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        append(dir.path(), &row()).unwrap();
        let mode = std::fs::metadata(month_file(dir.path()))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn two_threads_append_intact_lines() {
        const EACH: usize = 100;
        let dir = tempfile::tempdir().unwrap();
        let start = std::sync::Barrier::new(2);
        std::thread::scope(|s| {
            for name in ["a", "b"] {
                let (start, state) = (&start, dir.path());
                s.spawn(move || {
                    let mut r = row();
                    r.requested = name.into();
                    r.project = Some(name.repeat(3000));
                    start.wait();
                    for _ in 0..EACH {
                        append(state, &r).unwrap();
                    }
                });
            }
        });
        let rows = rows(dir.path());
        assert_eq!(rows.len(), 2 * EACH);
        for name in ["a", "b"] {
            let project = Some(name.repeat(3000));
            let of_name = rows
                .iter()
                .filter(|r| r.requested == name && r.project == project);
            assert_eq!(of_name.count(), EACH, "{name}");
        }
    }

    #[test]
    fn a_long_reason_and_flag_list_are_truncated() {
        let mut r = row();
        r.reason = Some(format!("first\n second\t{}", "é".repeat(400)));
        r.flags = (0..40).map(|n| format!("flag-{n}")).collect();
        let (_, back) = written(&r);
        let reason = back.reason.unwrap();
        assert!(reason.starts_with("first second éé"), "{reason}");
        assert_eq!(reason.chars().count(), 240);
        assert_eq!(back.flags, r.flags[..16]);
    }

    #[test]
    fn a_reason_of_only_white_space_is_null() {
        let mut r = row();
        r.reason = Some(" \n".into());
        assert_eq!(written(&r).1.reason, None);
    }

    #[test]
    fn a_path_that_fits_is_not_cut() {
        let mut r = row();
        r.project = Some("/p".repeat(1500));
        assert_eq!(written(&r).1.project, r.project);
    }

    #[test]
    fn every_line_is_under_the_size_bound() {
        for wide in ["x", "\"", "\u{1}", "😀"] {
            let text = Some(wide.repeat(5000));
            let r = Invocation {
                project: text.clone(),
                workspace: text.clone(),
                requested: wide.repeat(5000),
                ran_as: text.clone(),
                reason: text.clone(),
                agent: text.clone(),
                model: text.clone(),
                effort: text.clone(),
                phase: text.clone(),
                pool: text.clone(),
                pool_state: text.clone(),
                ran_pool: text.clone(),
                replaces: text.clone(),
                run: text.clone(),
                task: text.clone(),
                record_id: text.clone(),
                role: text.clone(),
                flags: vec![wide.repeat(5000); 40],
                ..row()
            };
            let (line, back) = written(&r);
            assert!(line.len() < 4096, "{wide:?}: {}", line.len());
            assert_eq!(line.matches('\n').count(), 1);
            assert!(!back.requested.is_empty());
            assert_eq!(back.invocation_id, r.invocation_id);
        }
    }

    #[test]
    fn a_bad_timestamp_and_an_unwritable_folder_are_errors() {
        let dir = tempfile::tempdir().unwrap();
        let mut bad = row();
        bad.ts = "yesterday".into();
        assert!(append(dir.path(), &bad).is_err());
        let file = dir.path().join("file");
        std::fs::write(&file, "").unwrap();
        assert!(append(&file, &row()).is_err());
    }

    #[test]
    fn the_mode_comes_from_the_replaced_worker_then_the_resumed_record() {
        use InvocationMode::*;
        assert_eq!(InvocationMode::of(None, None), Fresh);
        assert_eq!(InvocationMode::of(None, Some("r1")), Resume);
        assert_eq!(InvocationMode::of(Some("w1"), None), Replace);
        assert_eq!(InvocationMode::of(Some("w1"), Some("r1")), Replace);
    }

    #[test]
    fn the_caller_comes_from_the_setting_then_the_registered_role() {
        use InvokedBy::*;
        assert_eq!(InvokedBy::resolve(Some("horch"), true), Horch);
        assert_eq!(InvokedBy::resolve(Some("respawn"), false), Respawn);
        assert_eq!(InvokedBy::resolve(None, true), Orchestrator);
        assert_eq!(InvokedBy::resolve(Some("other"), true), Orchestrator);
        assert_eq!(InvokedBy::resolve(None, false), Operator);
        assert_eq!(InvokedBy::resolve(Some("other"), false), Operator);
    }
}
