use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::clock::civil::{DateTime, Duration, Months, NaiveDate, Utc};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::clock;
use crate::telemetry::hooks::{HookHarness, HOOK_RETENTION_DAYS};
use crate::telemetry::store::private_options;

const PREFIX: &str = "journal-summaries-";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SummaryStatus {
    Ok,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryRecord {
    pub session_id: String,
    pub harness: HookHarness,
    pub generated_at: String,
    pub status: SummaryStatus,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

fn month_path(state_root: &Path, at: DateTime<Utc>) -> PathBuf {
    crate::telemetry::dir(state_root).join(format!("{PREFIX}{}.jsonl", at.format("%Y-%m")))
}

fn month_of(name: &str) -> Option<NaiveDate> {
    let month = name.strip_prefix(PREFIX)?.strip_suffix(".jsonl")?;
    NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d").ok()
}

fn last_day(first: NaiveDate) -> NaiveDate {
    first
        .checked_add_months(Months::new(1))
        .and_then(|next| next.pred_opt())
        .unwrap_or(first)
}

fn month_files(state_root: &Path) -> Vec<(NaiveDate, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(crate::telemetry::dir(state_root)) else {
        return Vec::new();
    };
    let mut files: Vec<(NaiveDate, PathBuf)> = entries
        .flatten()
        .filter_map(|e| Some((month_of(e.file_name().to_str()?)?, e.path())))
        .collect();
    files.sort();
    files
}

pub fn append(state_root: &Path, record: &SummaryRecord) -> Result<()> {
    let at = clock::parse(&record.generated_at).with_context(|| {
        format!(
            "the summary generated_at '{}' is not a time",
            record.generated_at
        )
    })?;
    let path = month_path(state_root, at);
    let dir = path.parent().unwrap_or(&path);
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let line = serde_json::to_string(record)? + "\n";
    let mut file = private_options()
        .create(true)
        .append(true)
        .open(&path)
        .with_context(|| format!("opening {}", path.display()))?;
    file.write_all(line.as_bytes())
        .with_context(|| format!("writing {}", path.display()))
}

pub fn load(state_root: &Path) -> Vec<SummaryRecord> {
    let mut latest: BTreeMap<String, (Option<DateTime<Utc>>, SummaryRecord)> = BTreeMap::new();
    for (_, path) in month_files(state_root) {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        for line in bytes.split(|b| *b == b'\n') {
            let Ok(record) = serde_json::from_slice::<SummaryRecord>(line) else {
                continue;
            };
            let at = clock::parse(&record.generated_at);
            let newer = latest
                .get(&record.session_id)
                .is_none_or(|(seen, _)| at >= *seen);
            if newer {
                latest.insert(record.session_id.clone(), (at, record));
            }
        }
    }
    latest.into_values().map(|(_, r)| r).collect()
}

pub fn prune(state_root: &Path, now: DateTime<Utc>) -> Result<usize> {
    let cutoff = (now - Duration::days(HOOK_RETENTION_DAYS)).date_naive();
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
