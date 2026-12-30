use std::collections::BTreeMap;
use std::fs::File;
use std::io::Write;
use std::path::Path;

use crate::clock::civil::{DateTime, TimeDelta, Utc};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};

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
    ensure!(
        !dir.is_symlink(),
        "{} is a link, and horch writes no hook run through it",
        dir.display()
    );
    crate::fsx::ensure_private_dir(&dir)?;
    let name = month_file(at);
    let path = dir.join(&name);
    let is_new_month = !path.exists();
    open_log(&dir, &name)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .with_context(|| format!("writing {}", path.display()))?;
    if is_new_month {
        remove_older_than(
            &dir,
            &month_file(at - TimeDelta::days(HOOK_RUN_RETENTION_DAYS)),
        )?;
    }
    Ok(())
}

#[cfg(unix)]
fn open_log(dir: &Path, name: &str) -> std::io::Result<File> {
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::fs::OpenOptionsExt;

    let folder = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(dir)?;
    let name = std::ffi::CString::new(name)?;
    let mode = libc::c_uint::from(crate::fsx::PRIVATE_FILE);
    let flags = libc::O_WRONLY | libc::O_APPEND | libc::O_CREAT | libc::O_CLOEXEC;
    let no_link_or_wait = libc::O_NOFOLLOW | libc::O_NONBLOCK;
    // SAFETY: `folder` and `name` live through the call, and `name` ends with a zero byte.
    let opened = unsafe {
        libc::openat(
            folder.as_raw_fd(),
            name.as_ptr(),
            flags | no_link_or_wait,
            mode,
        )
    };
    if opened < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: `opened` is a new descriptor that nothing else owns.
    let file = unsafe { File::from_raw_fd(opened) };
    if !file.metadata()?.is_file() {
        return Err(std::io::Error::other("it is not a regular file"));
    }
    Ok(file)
}

#[cfg(not(unix))]
fn open_log(dir: &Path, name: &str) -> std::io::Result<File> {
    super::store::private_options()
        .create(true)
        .append(true)
        .open(dir.join(name))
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

    #[cfg(unix)]
    #[test]
    fn a_link_in_place_of_the_log_or_its_folder_is_refused_and_its_target_stays_as_it_is() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let row = run("2026-12-05T00:00:00Z", "a", HookOutcome::Pass, 1);
        for linked in ["telemetry", "telemetry/hook-runs-2026-12.jsonl"] {
            let tmp = tempfile::tempdir().unwrap();
            let (state, own) = (tmp.path().join("state"), tmp.path().join("own"));
            std::fs::create_dir_all(state.join(linked).parent().unwrap()).unwrap();
            std::fs::create_dir(&own).unwrap();
            std::fs::set_permissions(&own, std::fs::Permissions::from_mode(0o755)).unwrap();
            std::fs::write(own.join("settings.json"), "{}").unwrap();
            let target = match linked {
                "telemetry" => own.clone(),
                _ => own.join("settings.json"),
            };
            symlink(target, state.join(linked)).unwrap();

            assert!(append(&state, &row).is_err(), "{linked}");

            assert_eq!(std::fs::read_dir(&own).unwrap().count(), 1, "{linked}");
            let text = std::fs::read_to_string(own.join("settings.json")).unwrap();
            assert_eq!(text, "{}", "{linked}");
            let mode = std::fs::metadata(&own).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o755, "{linked}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_log_that_is_a_pipe_is_refused() {
        let state = tempfile::tempdir().unwrap();
        let folder = super::super::dir(state.path());
        std::fs::create_dir(&folder).unwrap();
        let pipe = folder.join("hook-runs-2026-12.jsonl");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        let mut both_ends = std::fs::OpenOptions::new();
        let _reader = both_ends.read(true).write(true).open(&pipe).unwrap();
        let row = run("2026-12-05T00:00:00Z", "a", HookOutcome::Pass, 1);
        assert!(append(state.path(), &row).is_err());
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
