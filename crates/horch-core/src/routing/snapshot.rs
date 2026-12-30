use std::collections::BTreeMap;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration as StdDuration, Instant};

use crate::clock::civil::{DateTime, Months, NaiveDate, TimeDelta, Utc};
use anyhow::{Context, Result};

use crate::clock;
use crate::routing::policy::{self, Policy};
use crate::routing::quota::{
    probe_due, quota_path, PoolReading, QuotaFile, QuotaView, POOL_CLAUDE, POOL_CODEX, POOL_GOOGLE,
};
use crate::routing::quota_override::{
    merge_overrides, OverrideChange, QuotaHistoryEntry, QuotaOverrides,
    QUOTA_HISTORY_RETENTION_DAYS,
};
use crate::routing::quota_probe::{probe_all, probe_budget, ProbeBins};

#[derive(Debug, Clone)]
pub struct QuotaEnv {
    pub quota_file: Option<PathBuf>,
    pub probe_timeout: Option<StdDuration>,
    pub temp_root: PathBuf,
    pub bins: ProbeBins,
}

impl QuotaEnv {
    pub fn from_context(ctx: &crate::runtime::RuntimeContext) -> QuotaEnv {
        QuotaEnv {
            quota_file: ctx.settings.quota_file.clone(),
            probe_timeout: ctx.settings.probe_timeout,
            temp_root: ctx.paths.temp_root.clone(),
            bins: ProbeBins::from_context(ctx),
        }
    }
}

impl Policy {
    pub fn load(state_root: &Path, balance_override: Option<&str>) -> Result<Policy> {
        let mut policy = match std::fs::read_to_string(policy::path(state_root)) {
            Ok(text) => Self::parse(&text)
                .with_context(|| format!("in {}", policy::path(state_root).display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Policy::default(),
            Err(e) => {
                return Err(e).context(format!("reading {}", policy::path(state_root).display()))
            }
        };
        if let Some(mode) = balance_override {
            if !mode.trim().is_empty() {
                policy.balance_mode = mode
                    .parse()
                    .map_err(|e: String| anyhow::anyhow!("HORCH_BALANCE: {e}"))?;
            }
        }
        Ok(policy)
    }
}

impl QuotaFile {
    pub fn read(path: &Path) -> Result<QuotaFile> {
        let text =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))
    }

    pub fn load(state_root: &Path, quota_file: Option<&Path>) -> Result<QuotaFile> {
        if let Some(p) = quota_file {
            return QuotaFile::read(p);
        }
        Ok(QuotaFile::stored(state_root)?.unwrap_or_default())
    }

    fn stored(state_root: &Path) -> Result<Option<QuotaFile>> {
        match QuotaFile::read(&quota_path(state_root)) {
            Err(e) if io_kind(&e) == Some(ErrorKind::NotFound) => Ok(None),
            read => read.map(Some),
        }
    }

    pub(crate) fn stored_or_set_aside(state_root: &Path) -> Result<Option<QuotaFile>> {
        let path = quota_path(state_root);
        let mut read = QuotaFile::stored(state_root);
        let _held = match &read {
            Err(cause) if is_damaged(cause) => {
                let held = lock(state_root, "quota.lock")?;
                read = QuotaFile::stored(state_root);
                Some(held)
            }
            _ => None,
        };
        match read {
            Err(cause) if is_damaged(&cause) => {
                let aside = set_aside(&path)?;
                eprintln!(
                    "horch: the quota file is damaged: {cause:#}. horch moved it to {} and writes a new one",
                    aside.display()
                );
                Ok(None)
            }
            read => read.with_context(|| {
                format!(
                    "horch keeps the quota file and writes no new one. Make {} readable, or remove it",
                    path.display()
                )
            }),
        }
    }

    pub fn write(&mut self, state_root: &Path, now: DateTime<Utc>, policy: &Policy) -> Result<()> {
        self.written_at = Some(clock::stamp(now));
        let view = QuotaView::new(self.clone(), now, policy.clone(), false);
        for (name, reading) in self.pools.iter_mut() {
            let a = view.assess_shown(name);
            reading.state = a.state.as_str().to_string();
            reading.reason = Some(a.reason);
        }
        let path = quota_path(state_root);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_vec_pretty(self)?;
        crate::telemetry::store::replace_private(&path, &json)
            .with_context(|| format!("writing {}", path.display()))
    }
}

fn io_kind(error: &anyhow::Error) -> Option<ErrorKind> {
    error.downcast_ref::<std::io::Error>().map(|e| e.kind())
}

fn is_damaged(error: &anyhow::Error) -> bool {
    error.is::<serde_json::Error>() || io_kind(error) == Some(ErrorKind::InvalidData)
}

fn set_aside(path: &Path) -> Result<PathBuf> {
    let id = crate::mint_uuid();
    let aside = path.with_file_name(format!("quota.damaged-{id}.json"));
    std::fs::rename(path, &aside)
        .with_context(|| format!("moving {} to {}", path.display(), aside.display()))?;
    Ok(aside)
}

pub(crate) fn warn_unread_quota(state_root: &Path, cause: &anyhow::Error) {
    let warning = format!("horch: the usage limits are unknown: {cause:#}");
    crate::fsx::warn_once_per_file(&quota_path(state_root), &warning);
}

pub fn obtain(
    state_root: &Path,
    now: DateTime<Utc>,
    policy: &Policy,
    allow_probe: bool,
    env: &QuotaEnv,
) -> Result<QuotaView> {
    let mut file = measured(state_root, env)?;
    if env.quota_file.is_none()
        && allow_probe
        && !crate::telemetry::lock::collector_live(state_root)
        && probe_due(&file, now, policy.probe_on_demand_age_min)
    {
        match QuotaFile::stored_or_set_aside(state_root) {
            Ok(_) => {
                probe_all(&mut file, &env.bins, now, env.probe_timeout, &env.temp_root);
                file.write(state_root, now, policy)?;
            }
            Err(e) => warn_unread_quota(state_root, &e),
        }
    }
    let overrides = QuotaOverrides::load(state_root)?;
    Ok(merged_view(&file, &overrides, now, policy, env))
}

pub fn measured(state_root: &Path, env: &QuotaEnv) -> Result<QuotaFile> {
    match &env.quota_file {
        Some(p) => QuotaFile::read(p),
        None => Ok(QuotaFile::load(state_root, None).unwrap_or_default()),
    }
}

fn merged_view(
    file: &QuotaFile,
    overrides: &QuotaOverrides,
    now: DateTime<Utc>,
    policy: &Policy,
    env: &QuotaEnv,
) -> QuotaView {
    let merged = merge_overrides(file, overrides, now);
    QuotaView::new(merged, now, policy.clone(), env.quota_file.is_some())
}

#[derive(Debug, Clone)]
pub struct CommittedOverride {
    pub view: QuotaView,
    pub overrides: QuotaOverrides,
    pub history: Vec<QuotaHistoryEntry>,
}

pub fn commit_override(
    state_root: &Path,
    change: OverrideChange,
    now: DateTime<Utc>,
    policy: &Policy,
    env: &QuotaEnv,
) -> Result<CommittedOverride> {
    let _held = lock(state_root, "quota-overrides.lock")?;
    let mut overrides = QuotaOverrides::load(state_root)?;
    let effects = overrides.apply(change);
    let view = merged_view(&measured(state_root, env)?, &overrides, now, policy, env);
    let history: Vec<QuotaHistoryEntry> = effects.iter().map(|e| e.history(&view)).collect();
    if !history.is_empty() {
        overrides.save(state_root)?;
        append_quota_history(state_root, &history)?;
    }
    Ok(CommittedOverride {
        view,
        overrides,
        history,
    })
}

fn lock(state_root: &Path, name: &str) -> Result<std::fs::File> {
    let dir = crate::telemetry::dir(state_root);
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let path = dir.join(name);
    let file = crate::telemetry::store::private_options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .with_context(|| format!("opening {}", path.display()))?;
    file.lock()
        .with_context(|| format!("locking {}", path.display()))?;
    Ok(file)
}

fn overrides_path(state_root: &Path) -> PathBuf {
    crate::telemetry::dir(state_root).join("quota-overrides.json")
}

impl QuotaOverrides {
    pub fn load(state_root: &Path) -> Result<QuotaOverrides> {
        let path = overrides_path(state_root);
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(QuotaOverrides::default()),
            Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
        }
    }

    fn save(&self, state_root: &Path) -> Result<()> {
        let path = overrides_path(state_root);
        let json = serde_json::to_vec_pretty(self)?;
        crate::telemetry::store::replace_private(&path, &json)
            .with_context(|| format!("writing {}", path.display()))
    }
}

pub fn quota_history_path(state_root: &Path, month: &str) -> PathBuf {
    crate::telemetry::dir(state_root).join(format!("quota-history-{month}.jsonl"))
}

pub fn append_quota_history(state_root: &Path, entries: &[QuotaHistoryEntry]) -> Result<()> {
    let mut months: BTreeMap<&str, String> = BTreeMap::new();
    for e in entries {
        let month = e.ts.get(..7).context("a quota history time has a month")?;
        let lines = months.entry(month).or_default();
        lines.push_str(&serde_json::to_string(e)?);
        lines.push('\n');
    }
    for (month, lines) in months {
        let path = quota_history_path(state_root, month);
        crate::telemetry::store::private_options()
            .append(true)
            .create(true)
            .open(&path)
            .and_then(|mut file| file.write_all(lines.as_bytes()))
            .with_context(|| format!("appending to {}", path.display()))?;
    }
    Ok(())
}

pub fn prune_quota_history(state_root: &Path, now: DateTime<Utc>) -> Result<usize> {
    let dir = crate::telemetry::dir(state_root);
    let cutoff = (now - TimeDelta::days(QUOTA_HISTORY_RETENTION_DAYS)).date_naive();
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(e).with_context(|| format!("reading {}", dir.display())),
    };
    let old: Vec<PathBuf> = (entries.flatten())
        .filter(|e| history_month_end(&e.file_name()).is_some_and(|end| end < cutoff))
        .map(|e| e.path())
        .collect();
    for path in &old {
        std::fs::remove_file(path).with_context(|| format!("removing {}", path.display()))?;
    }
    Ok(old.len())
}

fn history_month_end(name: &std::ffi::OsStr) -> Option<NaiveDate> {
    let month = name
        .to_str()?
        .strip_prefix("quota-history-")?
        .strip_suffix(".jsonl")?;
    let first = NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d").ok()?;
    first.checked_add_months(Months::new(1))?.pred_opt()
}

pub fn read_quota_history(state_root: &Path, month: &str) -> Result<Vec<QuotaHistoryEntry>> {
    let path = quota_history_path(state_root, month);
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(text
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

const REFRESH_POLL: StdDuration = StdDuration::from_millis(50);

pub fn refresh(
    state_root: &Path,
    now: DateTime<Utc>,
    policy: &Policy,
    env: &QuotaEnv,
) -> Result<(QuotaView, bool)> {
    if env.quota_file.is_some() {
        return Ok((obtain(state_root, now, policy, false, env)?, true));
    }
    if crate::telemetry::lock::collector_live(state_root) {
        let tick = StdDuration::from_millis(policy.tick_ms);
        let wait = (tick + probe_budget(&env.bins, env.probe_timeout)) * 2;
        return refresh_through_collector(state_root, now, policy, wait);
    }
    let mut file = QuotaFile::stored_or_set_aside(state_root)?.unwrap_or_default();
    let before = file.clone();
    probe_all(&mut file, &env.bins, now, env.probe_timeout, &env.temp_root);
    file.write(state_root, now, policy)?;
    refresh_result(state_root, &before, file, now, policy)
}

fn observed_at(reading: &PoolReading) -> Option<DateTime<Utc>> {
    reading.observed_at.as_deref().and_then(clock::parse)
}

fn refresh_result(
    state_root: &Path,
    before: &QuotaFile,
    file: QuotaFile,
    now: DateTime<Utc>,
    policy: &Policy,
) -> Result<(QuotaView, bool)> {
    let succeeded = [POOL_CLAUDE, POOL_CODEX, POOL_GOOGLE]
        .into_iter()
        .any(|pool| observation_advanced(before, &file, pool));
    let overrides = QuotaOverrides::load(state_root)?;
    let merged = merge_overrides(&file, &overrides, now);
    Ok((
        QuotaView::new(merged, now, policy.clone(), false),
        succeeded,
    ))
}

fn observation_advanced(before: &QuotaFile, file: &QuotaFile, pool: &str) -> bool {
    let Some(reading) = file.pools.get(pool) else {
        return false;
    };
    reading.error.is_none()
        && !reading.windows.is_empty()
        && observed_at(reading) > before.pools.get(pool).and_then(observed_at)
}

pub(crate) fn refresh_through_collector(
    state_root: &Path,
    now: DateTime<Utc>,
    policy: &Policy,
    wait: StdDuration,
) -> Result<(QuotaView, bool)> {
    let before = match QuotaFile::load(state_root, None) {
        Err(e) if is_damaged(&e) => QuotaFile::default(),
        read => read?,
    };
    let request = crate::telemetry::refresh::request(state_root)?;
    let deadline = Instant::now() + wait;
    while Instant::now() < deadline {
        if !request.exists() {
            let file = QuotaFile::load(state_root, None)?;
            if file.latest_probe().is_some() {
                return refresh_result(state_root, &before, file, now, policy);
            }
        }
        std::thread::sleep(REFRESH_POLL);
    }
    crate::telemetry::refresh::clear(&[request]);
    anyhow::bail!(
        "quota refresh failed: the collector published no new reading within {} s",
        wait.as_secs()
    )
}

#[cfg(test)]
mod tests {
    use std::sync::Barrier;

    use super::*;

    const DAMAGED: &str = "{\"schema\": 1,";
    const READERS: usize = 8;

    fn set_aside_in(state_root: &Path) -> Vec<String> {
        std::fs::read_dir(crate::telemetry::dir(state_root))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.to_string_lossy().contains("quota.damaged-"))
            .map(|path| std::fs::read_to_string(path).unwrap())
            .collect()
    }

    fn replace_the_damaged_file(state_root: &Path, start: &Barrier) {
        start.wait();
        QuotaFile::stored_or_set_aside(state_root).unwrap();
        let new = state_root.join(crate::mint_uuid());
        std::fs::write(&new, serde_json::to_vec(&QuotaFile::default()).unwrap()).unwrap();
        std::fs::rename(new, quota_path(state_root)).unwrap();
    }

    #[test]
    fn readers_of_the_same_damaged_file_set_only_that_file_aside() {
        for _ in 0..50 {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path();
            std::fs::create_dir_all(crate::telemetry::dir(root)).unwrap();
            std::fs::write(quota_path(root), DAMAGED).unwrap();
            let start = Barrier::new(READERS);

            std::thread::scope(|scope| {
                for _ in 0..READERS {
                    scope.spawn(|| replace_the_damaged_file(root, &start));
                }
            });

            assert_eq!(set_aside_in(root), [DAMAGED]);
            QuotaFile::read(&quota_path(root)).unwrap();
        }
    }
}
