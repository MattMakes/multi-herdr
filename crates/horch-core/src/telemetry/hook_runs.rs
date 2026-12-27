use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use super::store::private_options;
use crate::harness::HarnessKind;
use crate::hooks::spec::Session;
use crate::hooks::Level;
use crate::roster::hooks::HookEvent;

const HOOK_RUN_RETENTION_DAYS: i64 = 400;
const PREFIX: &str = "hook-runs-";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookRun {
    pub time: String,
    pub event: HookEvent,
    pub hook: String,
    pub level: Option<Level>,
    pub persona: Option<String>,
    pub harness: Option<HarnessKind>,
    pub worker_id: Option<String>,
    pub task: Option<String>,
    pub outcome: HookOutcome,
    pub ms: u64,
}

impl HookRun {
    pub(crate) fn new(
        event: HookEvent,
        hook: &str,
        session: Option<&Session>,
        outcome: HookOutcome,
    ) -> HookRun {
        let spec = session.map(|session| &session.spec);
        let task = session.and_then(|session| session.task.as_ref());
        HookRun {
            time: crate::clock::now_stamp(),
            event,
            hook: hook.to_string(),
            level: None,
            persona: spec.map(|spec| spec.persona.clone()),
            harness: spec.map(|spec| spec.harness),
            worker_id: spec.and_then(|spec| spec.worker_id.clone()),
            task: task.map(|task| task.task.clone()),
            outcome,
            ms: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HookOutcome {
    Pass,
    Block,
    Warn,
    Error,
    Off,
    Unsupported,
}

impl HookOutcome {
    pub const ALL: [HookOutcome; 6] = [
        HookOutcome::Pass,
        HookOutcome::Block,
        HookOutcome::Warn,
        HookOutcome::Error,
        HookOutcome::Off,
        HookOutcome::Unsupported,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            HookOutcome::Pass => "pass",
            HookOutcome::Block => "block",
            HookOutcome::Warn => "warn",
            HookOutcome::Error => "error",
            HookOutcome::Off => "off",
            HookOutcome::Unsupported => "unsupported",
        }
    }

    fn has_run(self) -> bool {
        !matches!(self, HookOutcome::Off | HookOutcome::Unsupported)
    }
}

pub fn append(state_root: &Path, run: &HookRun) -> Result<()> {
    let at = crate::clock::parse(&run.time)
        .with_context(|| format!("hook run time {} is not RFC 3339", run.time))?;
    let text = serde_json::to_string(run)? + "\n";
    let dir = super::dir(state_root);
    crate::fsx::ensure_private_dir(&dir)?;
    let path = dir.join(month_file(at));
    let is_new_month = !path.exists();
    private_options()
        .create(true)
        .append(true)
        .open(&path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .with_context(|| format!("writing {}", path.display()))?;
    if is_new_month {
        remove_older_than(
            &dir,
            &month_file(at - Duration::days(HOOK_RUN_RETENTION_DAYS)),
        )?;
    }
    Ok(())
}

fn month_file(at: DateTime<Utc>) -> String {
    format!("{PREFIX}{}.jsonl", at.format("%Y-%m"))
}

fn remove_older_than(dir: &Path, oldest_kept: &str) -> Result<()> {
    for name in month_files(dir)? {
        if name.as_str() < oldest_kept {
            let path = dir.join(name);
            std::fs::remove_file(&path).with_context(|| format!("removing {}", path.display()))?;
        }
    }
    Ok(())
}

fn month_files(dir: &Path) -> Result<Vec<String>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e).with_context(|| format!("reading {}", dir.display())),
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.starts_with(PREFIX) && name.ends_with(".jsonl"))
        .collect();
    names.sort();
    Ok(names)
}

pub fn read_all(state_root: &Path) -> Result<Vec<HookRun>> {
    let dir = super::dir(state_root);
    let mut runs = Vec::new();
    for name in month_files(&dir)? {
        let path = dir.join(name);
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("reading {}", path.display()))?;
        runs.extend(text.lines().filter_map(|l| serde_json::from_str(l).ok()));
    }
    Ok(runs)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HookSummary {
    pub counts: BTreeMap<HookOutcome, usize>,
    pub median_ms: Option<u64>,
}

pub fn summarize(runs: &[HookRun]) -> BTreeMap<String, HookSummary> {
    let mut summaries: BTreeMap<String, HookSummary> = BTreeMap::new();
    let mut times: BTreeMap<&str, Vec<u64>> = BTreeMap::new();
    for run in runs {
        let summary = summaries.entry(run.hook.clone()).or_default();
        *summary.counts.entry(run.outcome).or_default() += 1;
        if run.outcome.has_run() {
            times.entry(&run.hook).or_default().push(run.ms);
        }
    }
    for (hook, mut ms) in times {
        ms.sort_unstable();
        if let Some(summary) = summaries.get_mut(hook) {
            summary.median_ms = ms.get(ms.len() / 2).copied();
        }
    }
    summaries
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(time: &str, hook: &str, outcome: HookOutcome, ms: u64) -> HookRun {
        HookRun {
            time: time.into(),
            ms,
            ..HookRun::new(HookEvent::PreFinish, hook, None, outcome)
        }
    }

    #[test]
    fn a_new_month_removes_the_files_past_the_retention() {
        let state = tempfile::tempdir().unwrap();
        for time in ["2025-01-05T00:00:00Z", "2025-12-05T00:00:00Z"] {
            append(state.path(), &run(time, "a", HookOutcome::Pass, 1)).unwrap();
        }
        append(
            state.path(),
            &run("2026-12-05T00:00:00Z", "b", HookOutcome::Pass, 1),
        )
        .unwrap();
        let kept: Vec<String> = read_all(state.path())
            .unwrap()
            .into_iter()
            .map(|r| r.time)
            .collect();
        assert_eq!(kept, ["2025-12-05T00:00:00Z", "2026-12-05T00:00:00Z"]);
    }

    #[test]
    fn a_broken_line_hides_no_other_line() {
        let state = tempfile::tempdir().unwrap();
        let row = run("2026-12-05T00:00:00Z", "a", HookOutcome::Warn, 3);
        append(state.path(), &row).unwrap();
        let path = super::super::dir(state.path()).join("hook-runs-2026-12.jsonl");
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, format!("{{\"time\":\n{text}")).unwrap();
        assert_eq!(read_all(state.path()).unwrap(), [row]);
    }

    #[test]
    fn a_summary_counts_outcomes_and_takes_the_median_of_the_hooks_that_ran() {
        let at = "2026-12-05T00:00:00Z";
        let rows = [
            run(at, "a", HookOutcome::Pass, 30),
            run(at, "a", HookOutcome::Pass, 10),
            run(at, "a", HookOutcome::Block, 20),
            run(at, "a", HookOutcome::Off, 0),
            run(at, "b", HookOutcome::Off, 0),
        ];
        let found = summarize(&rows);
        assert_eq!(found["a"].median_ms, Some(20));
        assert_eq!(found["a"].counts[&HookOutcome::Pass], 2);
        assert_eq!(found["a"].counts[&HookOutcome::Off], 1);
        assert_eq!(found["b"].median_ms, None);
    }
}
