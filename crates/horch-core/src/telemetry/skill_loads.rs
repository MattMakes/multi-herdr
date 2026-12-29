use std::io::Write;
use std::path::{Path, PathBuf};

use crate::clock::civil::{DateTime, Duration, Months, NaiveDate, Utc};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::store::private_options;

pub const SKILL_LOAD_RETENTION_DAYS: i64 = 400;

pub const SKILLS_READ: &str = "skills_read";

const PREFIX: &str = "skill-loads-";

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SkillLoadRecord {
    pub ts: String,
    pub skill: String,
    pub file: String,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persona: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
}

impl SkillLoadRecord {
    pub fn skills_read(skill: &str, file: &str) -> Self {
        SkillLoadRecord {
            ts: crate::clock::now_stamp(),
            skill: skill.to_owned(),
            file: file.to_owned(),
            source: SKILLS_READ.to_owned(),
            ..SkillLoadRecord::default()
        }
    }
}

fn month_path(state_root: &Path, at: DateTime<Utc>) -> PathBuf {
    super::dir(state_root).join(format!("{PREFIX}{}.jsonl", at.format("%Y-%m")))
}

pub fn append(state_root: &Path, row: &SkillLoadRecord) -> Result<()> {
    let at = crate::clock::parse(&row.ts)
        .with_context(|| format!("skill load timestamp {} is not RFC 3339", row.ts))?;
    let text = serde_json::to_string(row)? + "\n";
    crate::fsx::ensure_private_dir(&super::dir(state_root))?;
    let path = month_path(state_root, at);
    let mut file = private_options()
        .create(true)
        .append(true)
        .open(&path)
        .with_context(|| format!("opening {}", path.display()))?;
    file.write_all(text.as_bytes())
        .with_context(|| format!("writing {}", path.display()))?;
    prune(state_root, at)?;
    Ok(())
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

fn prune(state_root: &Path, now: DateTime<Utc>) -> Result<()> {
    let cutoff = (now - Duration::days(SKILL_LOAD_RETENTION_DAYS)).date_naive();
    let dir = super::dir(state_root);
    let entries = std::fs::read_dir(&dir).with_context(|| format!("reading {}", dir.display()))?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let old = month_of(&name.to_string_lossy()).is_some_and(|first| last_day(first) < cutoff);
        if old {
            let path = entry.path();
            std::fs::remove_file(&path).with_context(|| format!("removing {}", path.display()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(ts: &str) -> SkillLoadRecord {
        SkillLoadRecord {
            ts: ts.into(),
            skill: "tdd".into(),
            file: "SKILL.md".into(),
            source: SKILLS_READ.into(),
            worker_id: Some("w-1".into()),
            ..SkillLoadRecord::default()
        }
    }

    fn lines(path: &Path) -> Vec<SkillLoadRecord> {
        std::fs::read_to_string(path)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    #[test]
    fn an_append_adds_one_line_to_the_month_file_of_the_timestamp() {
        let dir = tempfile::tempdir().unwrap();
        append(dir.path(), &row("2026-12-07T10:00:00Z")).unwrap();
        append(dir.path(), &row("2026-12-31T23:59:59Z")).unwrap();
        append(dir.path(), &row("2027-01-01T00:00:00Z")).unwrap();
        let tel = dir.path().join("telemetry");
        assert_eq!(lines(&tel.join("skill-loads-2026-12.jsonl")).len(), 2);
        assert_eq!(
            lines(&tel.join("skill-loads-2027-01.jsonl")),
            vec![row("2027-01-01T00:00:00Z")]
        );
    }

    #[test]
    fn a_line_leaves_out_absent_context() {
        let dir = tempfile::tempdir().unwrap();
        append(dir.path(), &row("2026-12-07T10:00:00Z")).unwrap();
        let text = std::fs::read_to_string(dir.path().join("telemetry/skill-loads-2026-12.jsonl"))
            .unwrap();
        assert_eq!(
            text,
            "{\"ts\":\"2026-12-07T10:00:00Z\",\"skill\":\"tdd\",\"file\":\"SKILL.md\",\"source\":\"skills_read\",\"worker_id\":\"w-1\"}\n"
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_month_file_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        append(dir.path(), &row("2026-12-07T10:00:00Z")).unwrap();
        let path = dir.path().join("telemetry/skill-loads-2026-12.jsonl");
        let mode = std::fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn an_append_removes_month_files_past_the_retention() {
        let dir = tempfile::tempdir().unwrap();
        append(dir.path(), &row("2025-10-15T00:00:00Z")).unwrap();
        append(dir.path(), &row("2025-11-15T00:00:00Z")).unwrap();
        append(dir.path(), &row("2026-12-07T00:00:00Z")).unwrap();
        let tel = dir.path().join("telemetry");
        assert!(!tel.join("skill-loads-2025-10.jsonl").exists());
        assert!(tel.join("skill-loads-2025-11.jsonl").exists());
        assert!(tel.join("skill-loads-2026-12.jsonl").exists());
    }

    #[test]
    fn a_bad_timestamp_and_an_unwritable_folder_are_errors() {
        let dir = tempfile::tempdir().unwrap();
        assert!(append(dir.path(), &row("yesterday")).is_err());
        std::fs::write(dir.path().join("telemetry"), "file").unwrap();
        assert!(append(dir.path(), &row("2026-12-07T10:00:00Z")).is_err());
    }

    #[test]
    fn skills_read_sets_the_source_and_a_timestamp() {
        let r = SkillLoadRecord::skills_read("tdd", "SKILL.md");
        assert_eq!(r.source, "skills_read");
        assert!(crate::clock::parse(&r.ts).is_some(), "{}", r.ts);
    }
}
