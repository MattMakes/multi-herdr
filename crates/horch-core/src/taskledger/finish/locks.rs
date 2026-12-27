use std::path::Path;
use std::time::Duration;

use anyhow::Result;

use super::check::{step_timeout, CHECK_TIMEOUT, MAX_CHECK_TIMEOUT};
use super::land::about;
use super::{Ctx, WorktreeRow};
use crate::taskledger::git::Git;
use crate::taskledger::model::{Actor, EventKind};
use crate::taskledger::store::Store;
use crate::taskledger::util;

pub const LAND_LOCK_TIMEOUT: Duration = Duration::from_secs(60 * 60);

const LOCK_STALE_MARGIN: Duration = Duration::from_secs(10 * 60);

const LOCK_NOTICE_EVERY: Duration = Duration::from_secs(30);

const STOP_CHECK_EVERY: Duration = Duration::from_millis(500);

pub(super) const LAND_LOCK: &str = "land";

pub(super) const PUSH_LOCK: &str = "push";

const PR_LOCK: &str = "pr";

pub(super) fn lock_stale_age(check_timeout: Duration) -> Duration {
    check_timeout.min(MAX_CHECK_TIMEOUT) + LOCK_STALE_MARGIN
}

fn lock_wait() -> Duration {
    #[cfg(test)]
    if let Some(wait) = tests::LOCK_WAIT.with(std::cell::Cell::get) {
        return wait;
    }
    LAND_LOCK_TIMEOUT
}

fn lock_notice_every() -> Duration {
    #[cfg(test)]
    if let Some(every) = tests::LOCK_NOTICE.with(std::cell::Cell::get) {
        return every;
    }
    LOCK_NOTICE_EVERY
}

pub(super) fn pr_lock(cx: &Ctx<'_>) -> Result<crate::fsx::DirLockGuard> {
    task_lock(PR_LOCK, cx, |_| Ok(()))
}

pub(super) fn land_lock_noted(
    store: &Store,
    cx: &Ctx<'_>,
    log: &Path,
) -> Result<crate::fsx::DirLockGuard> {
    let mut noted = false;
    task_lock(LAND_LOCK, cx, |line| {
        append_line(log, line)?;
        if !std::mem::replace(&mut noted, true) {
            util::event(
                store.conn(),
                &about(cx),
                Actor::Worker,
                EventKind::Progress,
                line,
            )?;
        }
        Ok(())
    })
}

fn task_lock(
    kind: &str,
    cx: &Ctx<'_>,
    tell: impl FnMut(&str) -> Result<()>,
) -> Result<crate::fsx::DirLockGuard> {
    let holder = format!(
        "{} of {} (PID {})",
        cx.task.short(),
        cx.worker.label(),
        std::process::id()
    );
    let stale = lock_stale_age(step_timeout(cx));
    lock_of_repo(
        kind,
        &cx.tools.evidence_root,
        &cx.root,
        &holder,
        stale,
        tell,
    )
}

pub(crate) fn repo_land_lock(
    evidence_root: &Path,
    root: &Path,
    holder: &str,
) -> Result<crate::fsx::DirLockGuard> {
    lock_of_repo(
        LAND_LOCK,
        evidence_root,
        root,
        holder,
        lock_stale_age(CHECK_TIMEOUT),
        |_| Ok(()),
    )
}

fn lock_of_repo(
    kind: &str,
    evidence_root: &Path,
    root: &Path,
    holder: &str,
    stale: Duration,
    mut tell: impl FnMut(&str) -> Result<()>,
) -> Result<crate::fsx::DirLockGuard> {
    take_lock(
        &evidence_root.join("locks"),
        &lock_name(kind, root),
        holder,
        stale,
        lock_notice_every(),
        lock_wait(),
        |held_by| {
            tell_wait(kind, held_by);
            tell(&wait_line(kind, held_by))
        },
    )
}

pub(super) fn broker_lock(
    git: &Git,
    evidence_root: &Path,
    wt: &WorktreeRow,
    kind: &str,
    stale: Duration,
) -> Result<crate::fsx::DirLockGuard> {
    let mut told = std::time::Instant::now();
    take_lock(
        &evidence_root.join("locks"),
        &lock_name(kind, Path::new(&wt.repo_root)),
        &format!("the broker of {} (PID {})", wt.branch, std::process::id()),
        stale,
        STOP_CHECK_EVERY,
        lock_wait(),
        |held_by| {
            git.require_running()?;
            if told.elapsed() >= LOCK_NOTICE_EVERY {
                told = std::time::Instant::now();
                tell_wait(kind, held_by);
            }
            Ok(())
        },
    )
}

fn lock_name(kind: &str, root: &Path) -> String {
    let key = sha_hex(&root.to_string_lossy());
    format!("{kind}-{}", &key[..16])
}

fn wait_line(kind: &str, held_by: &str) -> String {
    format!("waiting for the {kind} lock; {held_by} holds it")
}

fn tell_wait(kind: &str, held_by: &str) {
    eprintln!("horch ledger: {}", wait_line(kind, held_by));
}

fn append_line(log: &Path, line: &str) -> Result<()> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)?;
    writeln!(file, "{line}")?;
    Ok(())
}

pub(super) fn write_note_keeping_waits(log: &Path, note: &str) -> Result<()> {
    let prefix = format!("waiting for the {LAND_LOCK} lock; ");
    let waits: String = std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .filter(|l| l.starts_with(&prefix))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(log, format!("{waits}{note}\n"))?;
    Ok(())
}

fn take_lock(
    dir: &Path,
    name: &str,
    holder: &str,
    stale: Duration,
    every: Duration,
    timeout: Duration,
    mut notice: impl FnMut(&str) -> Result<()>,
) -> Result<crate::fsx::DirLockGuard> {
    let start = std::time::Instant::now();
    loop {
        let left = timeout.saturating_sub(start.elapsed());
        match crate::fsx::DirLock::acquire(dir, name, stale, every.min(left)) {
            Ok(guard) => {
                std::fs::write(guard.path().join("holder"), format!("{holder}\n"))?;
                return Ok(guard);
            }
            Err(crate::fsx::FsxError::LockTimeout { .. }) if !left.is_zero() => {
                let path = dir.join(format!("{name}.lock")).join("holder");
                let held_by = std::fs::read_to_string(path)
                    .map(|s| s.trim().to_string())
                    .unwrap_or_else(|_| "another process".into());
                notice(&held_by)?;
            }
            Err(e) => return Err(e.into()),
        }
    }
}

fn sha_hex(s: &str) -> String {
    use sha2::{Digest, Sha256};
    let d = Sha256::digest(s.as_bytes());
    d.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests;
