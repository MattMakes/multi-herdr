use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result};

use crate::execution::store::ExecutionStore;

pub const EVENT_STARTUP_FAILED: &str = "startup-failed";

pub const EVENT_EXITED: &str = "exited";

pub fn record_early_exit(store: &ExecutionStore, key: &str, code: Option<i32>) -> Result<()> {
    let text = match code {
        Some(code) => format!("agent exited with code {code} before horch done"),
        None => "agent was ended by a signal before horch done".to_string(),
    };
    store.append(key, EVENT_EXITED, &text)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupKey<'a> {
    Record(&'a str),
    Pane(&'a str),
}

impl StartupKey<'_> {
    fn file_name(&self) -> Option<String> {
        match *self {
            StartupKey::Record(id) => is_plain(id).then(|| format!("record-{id}.txt")),
            StartupKey::Pane(pane) => {
                let name = pane.replace(':', "_");
                is_plain(&name).then(|| format!("pane-{name}.txt"))
            }
        }
    }
}

fn is_plain(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub fn startup_error_path(data_root: &Path, key: StartupKey<'_>) -> Option<PathBuf> {
    Some(data_root.join("startup-errors").join(key.file_name()?))
}

pub fn write_startup_error(data_root: &Path, key: StartupKey<'_>, error: &str) -> Result<()> {
    let path = startup_error_path(data_root, key)
        .with_context(|| format!("{key:?} does not name a startup error file"))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    crate::fsx::write_atomic(&path, error.as_bytes(), 0o600)
        .with_context(|| format!("writing {}", path.display()))
}

pub fn take_startup_error(
    data_root: &Path,
    key: StartupKey<'_>,
    since: SystemTime,
) -> Option<String> {
    let path = startup_error_path(data_root, key)?;
    let written = std::fs::metadata(&path).and_then(|m| m.modified()).ok()?;
    let since = since
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| SystemTime::UNIX_EPOCH + Duration::from_secs(d.as_secs()))
        .unwrap_or(since);
    let text = (written >= since)
        .then(|| std::fs::read_to_string(&path).ok())
        .flatten();
    let _ = std::fs::remove_file(&path);
    text.map(|t| t.trim_end().to_string())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkerStart {
    Registered,
    Failed(String),
    Waiting,
}

pub fn await_worker(
    data_root: &Path,
    keys: &[StartupKey<'_>],
    since: SystemTime,
    limit: Duration,
    poll: Duration,
    registered: &mut dyn FnMut() -> bool,
) -> WorkerStart {
    let until = Instant::now() + limit;
    loop {
        if let Some(start) = poll_start(data_root, keys, since, registered) {
            break start;
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break WorkerStart::Waiting;
        }
        std::thread::sleep(poll.min(left));
    }
}

fn poll_start(
    data_root: &Path,
    keys: &[StartupKey<'_>],
    since: SystemTime,
    registered: &mut dyn FnMut() -> bool,
) -> Option<WorkerStart> {
    let error = keys
        .iter()
        .find_map(|key| take_startup_error(data_root, *key, since));
    match error {
        Some(error) => Some(WorkerStart::Failed(error)),
        None => registered().then_some(WorkerStart::Registered),
    }
}

#[cfg(test)]
mod tests;
