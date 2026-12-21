use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection};

use super::group::Part;
use super::{cleaned_worktree, set_worktree, Ctx, Outcome, WorktreeRow};
use crate::messaging::broker::{self, Reply, Request};
use crate::taskledger::evidence::{self, Evidence, EvidenceError, NewRunFile};
use crate::taskledger::git::{dir_bytes, Git, Out};
use crate::taskledger::model::{Actor, EventKind, RunFileKind, StepName, WorktreeStatus};
use crate::taskledger::sql_words::{word, WORKTREES_OPEN};
use crate::taskledger::store::Store;
use crate::taskledger::tasks::Task;
use crate::taskledger::util::{self, About};
use crate::taskledger::worktree_ops;
use crate::vcs::network::PUSH_BOUND;

pub const LAND_LOCK_TIMEOUT: Duration = Duration::from_secs(60 * 60);

const LOCK_STALE_MARGIN: Duration = Duration::from_secs(10 * 60);

const MAX_LAND_TRIES: u32 = 5;

pub const CHECK_TIMEOUT: Duration = Duration::from_secs(20 * 60);

pub const MAX_CHECK_TIMEOUT: Duration = Duration::from_secs(24 * 60 * 60);

const REAP_WAIT: Duration = Duration::from_secs(5);

const LOCK_NOTICE_EVERY: Duration = Duration::from_secs(30);

const STOP_CHECK_EVERY: Duration = Duration::from_millis(500);

const LAND_LOCK: &str = "land";

const PUSH_LOCK: &str = "push";

const MAX_PUSH_TRIES: u32 = 3;

const OUTPUT_FOLDER: &str = "ai_docs";

const BUILD_CACHES: [&str; 2] = ["target", "node_modules"];

pub const RESOLVE_REBASE: &str = "edit the files and remove the conflict markers, then run \
     horch ledger rebase-continue -- <paths>, or go back with horch ledger rebase-abort";

fn check_timeout_path(evidence_root: &Path, task_id: &str) -> PathBuf {
    super::task_dir(evidence_root, task_id).join("check-timeout-s")
}

pub fn set_check_timeout(evidence_root: &Path, task_id: &str, timeout: Duration) -> Result<()> {
    if timeout.is_zero() || timeout > MAX_CHECK_TIMEOUT {
        bail!(
            "a check timeout is 1 to {} s, not {} s",
            MAX_CHECK_TIMEOUT.as_secs(),
            timeout.as_secs()
        );
    }
    let path = check_timeout_path(evidence_root, task_id);
    std::fs::create_dir_all(path.parent().expect("a task folder"))?;
    std::fs::write(&path, format!("{}\n", timeout.as_secs()))?;
    Ok(())
}

pub fn check_timeout(evidence_root: &Path, task_id: &str) -> Duration {
    std::fs::read_to_string(check_timeout_path(evidence_root, task_id))
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .filter(|s| *s > 0)
        .map(|s| Duration::from_secs(s).min(MAX_CHECK_TIMEOUT))
        .unwrap_or(CHECK_TIMEOUT)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Checked {
    Passed,
    Failed,
    TimedOut(Duration),
}

fn run_check(
    mut cmd: Command,
    dir: &Path,
    command: &str,
    log: &Path,
    timeout: Duration,
) -> Result<Checked> {
    use std::io::Write;
    let mut file = std::fs::File::create(log)?;
    writeln!(file, "$ {command}\n# in {}", dir.display())?;
    cmd.current_dir(dir)
        .stdin(std::process::Stdio::null())
        .stdout(file.try_clone()?)
        .stderr(file.try_clone()?);
    crate::runtime::process::scrub_child_env(&mut cmd);
    cmd.env_remove(broker::ENV);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let child = cmd
        .spawn()
        .with_context(|| format!("running the check `{command}`"))?;
    let mut group = CheckGroup::new(child);
    let deadline = std::time::Instant::now()
        .checked_add(timeout.min(MAX_CHECK_TIMEOUT))
        .context("the check deadline")?;
    let status = loop {
        if let Some(st) = group.child.try_wait()? {
            break st;
        }
        if std::time::Instant::now() >= deadline {
            group.kill();
            let reaped = group.reap(REAP_WAIT);
            writeln!(file, "\n# timed out after {} s", timeout.as_secs())?;
            if !reaped {
                writeln!(file, "# the check did not exit after the kill")?;
            }
            return Ok(Checked::TimedOut(timeout));
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    group.done = true;
    signals::forget();
    writeln!(file, "\n# exit: {:?}", status.code())?;
    Ok(if status.success() {
        Checked::Passed
    } else {
        Checked::Failed
    })
}

struct CheckGroup {
    child: std::process::Child,
    done: bool,
}

impl CheckGroup {
    fn new(child: std::process::Child) -> Self {
        signals::watch(child.id());
        Self { child, done: false }
    }

    fn kill(&mut self) {
        if !crate::runtime::process::kill_pgid(self.child.id()) {
            let _ = self.child.kill();
        }
    }

    fn reap(&mut self, limit: Duration) -> bool {
        let until = std::time::Instant::now() + limit;
        loop {
            if matches!(self.child.try_wait(), Ok(Some(_)) | Err(_)) {
                self.done = true;
                signals::forget();
                return true;
            }
            if std::time::Instant::now() >= until {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for CheckGroup {
    fn drop(&mut self) {
        if !self.done {
            self.kill();
            self.reap(REAP_WAIT);
        }
        signals::forget();
    }
}

#[cfg(unix)]
mod signals {
    use std::sync::atomic::{AtomicI32, Ordering};
    use std::sync::Once;

    static GROUP: AtomicI32 = AtomicI32::new(0);
    static INSTALL: Once = Once::new();

    extern "C" fn on_signal(sig: libc::c_int) {
        let pgid = GROUP.swap(0, Ordering::SeqCst);
        // SAFETY: killpg, signal and raise are async-signal-safe. The
        // default action is put back and the signal raised again, so horch
        // ends as it would have without this handler.
        unsafe {
            if pgid > 0 {
                libc::killpg(pgid, libc::SIGKILL);
            }
            libc::signal(sig, libc::SIG_DFL);
            libc::raise(sig);
        }
    }

    pub(super) fn watch(pgid: u32) {
        GROUP.store(pgid as i32, Ordering::SeqCst);
        INSTALL.call_once(|| {
            // SAFETY: the handler only calls async-signal-safe functions.
            unsafe {
                let handler = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
                libc::signal(libc::SIGINT, handler);
                libc::signal(libc::SIGTERM, handler);
                libc::signal(libc::SIGHUP, handler);
            }
        });
    }

    pub(super) fn forget() {
        GROUP.store(0, Ordering::SeqCst);
    }
}

#[cfg(not(unix))]
mod signals {
    pub(super) fn watch(_pgid: u32) {}
    pub(super) fn forget() {}
}

fn check_command<'a>(cx: &'a Ctx<'_>) -> Result<Option<&'a str>> {
    check_of(cx.task, cx.default_check.as_deref())
}

pub(super) fn check_of<'a>(task: &'a Task, default: Option<&'a str>) -> Result<Option<&'a str>> {
    let usable = |c: &&str| !c.trim().is_empty();
    if let Some(cmd) = task.land_check.as_deref().filter(usable) {
        return Ok(Some(cmd));
    }
    if task.check_none {
        return Ok(None);
    }
    if let Some(cmd) = default.filter(usable) {
        return Ok(Some(cmd));
    }
    bail!(
        "{} has no check command, and the run has no default check. Give the task a check \
         (horch ledger add --check), give the run one (horch ledger run new --check), \
         or write `**Check:** none` in the ticket",
        task.short()
    )
}

fn step_timeout(cx: &Ctx<'_>) -> Duration {
    let of = |task: &Task| check_timeout(&cx.tools.evidence_root, &task.task_id);
    match &cx.part {
        Part::Close(members) => members.iter().map(|m| of(&m.task)).sum(),
        Part::Alone | Part::Member(_) => of(cx.task),
    }
}

fn check_process(cx: &Ctx<'_>, dir: &Path, command: &str, sandboxed: bool) -> Result<Command> {
    let codex = &cx.tools.codex;
    let mut cmd = if sandboxed {
        let role = cx.worker.role.as_deref().unwrap_or(&cx.worker.worker_id);
        let tmpdir = crate::harness::codex::pane_tmpdir(&codex.state_root, role);
        std::fs::create_dir_all(&tmpdir)
            .with_context(|| format!("creating {}", tmpdir.display()))?;
        let mut tmp_pair = std::ffi::OsString::from("TMPDIR=");
        tmp_pair.push(&tmpdir);
        let mut cmd = Command::new(&codex.bin);
        cmd.args(crate::harness::codex::sandbox_args(&codex.state_root, dir))
            .arg("/usr/bin/env")
            .arg(tmp_pair)
            .arg(&cx.tools.shell)
            .env_remove("TMPDIR");
        cmd
    } else {
        Command::new(&cx.tools.shell)
    };
    cmd.arg("-c").arg(command);
    Ok(cmd)
}

pub(super) fn check_in(cx: &Ctx<'_>, dir: &Path, log: &Path) -> Result<Option<(Checked, String)>> {
    let Some(cmd) = check_command(cx)? else {
        return Ok(None);
    };
    let timeout = step_timeout(cx);
    let sandboxed = cx.tools.codex.runs(cx.worker);
    let process = check_process(cx, dir, cmd, sandboxed)?;
    let checked = run_check(process, dir, cmd, log, timeout)?;
    let why = match checked {
        Checked::Passed => return Ok(None),
        Checked::Failed if sandboxed => format!(
            "`{cmd}` failed in the codex sandbox, which lets it write only {} and \
             the horch state dir; read {}",
            dir.display(),
            log.display()
        ),
        Checked::Failed => format!("`{cmd}` failed; read {}", log.display()),
        Checked::TimedOut(t) => format!(
            "`{cmd}` timed out after {} s and was killed; read {}",
            t.as_secs(),
            log.display()
        ),
    };
    Ok(Some((checked, why)))
}

fn require_clean(git: &Git, dir: &Path, shared: bool) -> Result<()> {
    let dirty = if shared {
        git.dirty_tracked(dir)?
    } else {
        git.dirty(dir)?
    };
    if !dirty.is_empty() {
        bail!(
            "{} has uncommitted changes ({} files, e.g. {}). Commit your work, then run horch ledger finish again",
            dir.display(),
            dirty.len(),
            dirty[0].trim()
        );
    }
    Ok(())
}

pub fn check(cx: &Ctx<'_>, name: StepName) -> Result<Outcome> {
    if let Some(o) = cx.without_worktree() {
        return Ok(o);
    }
    let cmd = match checked_command(cx) {
        Ok(cmd) => cmd,
        Err(outcome) => return Ok(*outcome),
    };
    if cx.tools.broker.is_some() {
        require_no_rebase(&cx.tools.git, &cx.dir)?;
    }
    require_clean(&cx.tools.git, &cx.dir, !cx.task.uses_worktree())?;
    let log = cx
        .evidence_dir
        .join(format!("{}-{}.log", cx.seq, name.as_str()));
    let tree = cx.tools.git.tree(&cx.dir).ok();
    let red = check_in(cx, &cx.dir, &log)?;
    Ok(check_outcome(cmd, log, red).judged(tree))
}

pub(super) fn checked_command<'a>(cx: &'a Ctx<'_>) -> std::result::Result<&'a str, Box<Outcome>> {
    let outcome = match check_command(cx) {
        Ok(Some(cmd)) => return Ok(cmd),
        Ok(None) => Outcome::not_applicable("the ticket says `**Check:** none`"),
        Err(e) => Outcome::fail("no check", None, &format!("{e:#}")),
    };
    Err(Box::new(outcome))
}

pub(super) fn check_outcome(cmd: &str, log: PathBuf, red: Option<(Checked, String)>) -> Outcome {
    let Some((checked, why)) = red else {
        return Outcome::pass("exit 0", Some(log), &format!("`{cmd}` passed"));
    };
    let verdict = match checked {
        Checked::TimedOut(_) => "timed out",
        _ => "red",
    };
    Outcome::fail(verdict, Some(log), &format!("{why}; fix it"))
}

pub(crate) fn lock_stale_age(check_timeout: Duration) -> Duration {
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

pub(crate) fn land_lock(cx: &Ctx<'_>) -> Result<crate::fsx::DirLockGuard> {
    task_land_lock(cx, |_| Ok(()))
}

fn land_lock_noted(store: &Store, cx: &Ctx<'_>, log: &Path) -> Result<crate::fsx::DirLockGuard> {
    let mut noted = false;
    task_land_lock(cx, |line| {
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

fn task_land_lock(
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
    lock_of_repo(&cx.tools.evidence_root, &cx.root, &holder, stale, tell)
}

pub(crate) fn repo_land_lock(
    evidence_root: &Path,
    root: &Path,
    holder: &str,
) -> Result<crate::fsx::DirLockGuard> {
    lock_of_repo(
        evidence_root,
        root,
        holder,
        lock_stale_age(CHECK_TIMEOUT),
        |_| Ok(()),
    )
}

fn lock_of_repo(
    evidence_root: &Path,
    root: &Path,
    holder: &str,
    stale: Duration,
    mut tell: impl FnMut(&str) -> Result<()>,
) -> Result<crate::fsx::DirLockGuard> {
    take_lock(
        &evidence_root.join("locks"),
        &lock_name(LAND_LOCK, root),
        holder,
        stale,
        lock_notice_every(),
        lock_wait(),
        |held_by| {
            tell_wait(LAND_LOCK, held_by);
            tell(&wait_line(LAND_LOCK, held_by))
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

fn write_note_keeping_waits(log: &Path, note: &str) -> Result<()> {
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

pub fn land(store: &mut Store, cx: &Ctx<'_>) -> Result<Outcome> {
    let run_branch = cx
        .run
        .run_branch
        .clone()
        .context("the run has no run branch")?;
    let log = cx.evidence_dir.join(format!("{}-land.log", cx.seq));
    if let Some(wt) = cx.worktree.as_ref() {
        if no_commits_since_claim(&cx.tools.git, wt)? {
            return Ok(Outcome::not_applicable("no commits")
                .judged(cx.tools.git.tree(Path::new(&wt.path)).ok()));
        }
    }
    if let Err(e) = check_command(cx) {
        return Ok(Outcome::fail("no check", None, &format!("{e:#}")));
    }
    let Some(wt) = cx.worktree.clone() else {
        if let Some(o) = cx.without_worktree() {
            return Ok(o);
        }
        return land_shared(store, cx, &run_branch, &log);
    };
    if is_landed(&wt) && !reopen_if_new_commits(store, &cx.tools.git, &cx.root, &wt, &run_branch)? {
        return land_again(store, cx, &wt, &run_branch, &log);
    }
    let dir = PathBuf::from(&wt.path);
    if let Some(socket) = &cx.tools.broker {
        return land_by_broker(store, cx, &wt, socket, log);
    }
    match land_stages(store, cx, &wt, &dir, &run_branch, &log) {
        Ok((_lock, landed)) => {
            record_changed_files(store, cx, &landed.files)?;
            finish_landed(store, cx, &wt, &run_branch, &landed.commit, log)
        }
        Err(Stop::Red(why)) => red(store, cx, &wt, log, why, &[]),
        Err(Stop::Conflict { why, files }) => red(store, cx, &wt, log, why, &files),
        Err(Stop::NotMine(o)) => Ok(*o),
        Err(Stop::Error(e)) => {
            let _ = reopen_landing(store, &wt, &format!("{e:#}"));
            Err(e)
        }
    }
}

pub(crate) fn no_commits_since_claim(git: &Git, wt: &WorktreeRow) -> Result<bool> {
    let Some(base) = wt.base_commit.as_deref() else {
        return Ok(false);
    };
    let dir = Path::new(&wt.path);
    Ok(dir.exists() && git.dirty(dir)?.is_empty() && git.rev(dir, "HEAD")? == base)
}

fn reopen_landing(store: &Store, wt: &WorktreeRow, why: &str) -> Result<()> {
    store.conn().execute(
        &format!(
            "UPDATE worktrees SET status = {open}, reason = ?2
             WHERE worktree_id = ?1 AND status = {landing}",
            open = word(WorktreeStatus::Open),
            landing = word(WorktreeStatus::Landing)
        ),
        params![wt.worktree_id, why],
    )?;
    Ok(())
}

enum Stop {
    Red(String),
    Conflict { why: String, files: Vec<String> },
    NotMine(Box<Outcome>),
    Error(anyhow::Error),
}

impl From<anyhow::Error> for Stop {
    fn from(e: anyhow::Error) -> Self {
        Stop::Error(e)
    }
}

fn about<'a>(cx: &'a Ctx<'_>) -> About<'a> {
    About {
        run: Some(&cx.run.run_id),
        task: Some(&cx.task.task_id),
        worker: Some(&cx.worker.worker_id),
    }
}

struct LandedWork {
    commit: String,
    files: Vec<String>,
}

fn record_changed_files(store: &mut Store, cx: &Ctx<'_>, files: &[String]) -> Result<()> {
    let changed: Vec<(&str, &str, &[String])> = match &cx.part {
        Part::Close(members) => members
            .iter()
            .map(|m| (&*m.task.task_id, &*m.worker_id, &*m.files))
            .collect(),
        Part::Alone | Part::Member(_) => vec![(&cx.task.task_id, &cx.worker.worker_id, files)],
    };
    store.immediate(|tx| {
        let mut insert = tx.prepare(
            "INSERT OR IGNORE INTO task_changed_files (task_id, worker_id, path)
             VALUES (?1, ?2, ?3)",
        )?;
        for (task, worker, files) in changed {
            for file in files {
                insert.execute(params![task, worker, file])?;
            }
        }
        Ok(())
    })
}

fn sorted_once(mut files: Vec<String>) -> Vec<String> {
    files.sort();
    files.dedup();
    files
}

fn record_conflict(
    store: &Store,
    cx: &Ctx<'_>,
    run_branch: &str,
    target: &str,
    files: &[String],
) -> Result<()> {
    store.conn().execute(
        "INSERT INTO task_conflicts
            (run_id, task_id, worker_id, target_branch, target_sha, files_json, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            cx.run.run_id,
            cx.task.task_id,
            cx.worker.worker_id,
            run_branch,
            target,
            util::json_list(files),
            util::now()
        ],
    )?;
    Ok(())
}

fn land_stages(
    store: &Store,
    cx: &Ctx<'_>,
    wt: &WorktreeRow,
    dir: &Path,
    run_branch: &str,
    log: &Path,
) -> Result<(crate::fsx::DirLockGuard, LandedWork), Stop> {
    require_clean(&cx.tools.git, dir, false)?;
    still_mine(store, cx)?;
    set_worktree(store.conn(), &wt.worktree_id, WorktreeStatus::Landing, None)?;
    land_started(store, cx, wt, run_branch)?;
    let tip = cx.tools.git.rev(dir, "HEAD")?;
    std::fs::write(log, "").map_err(anyhow::Error::from)?;
    let landed = rebase_and_check(store, cx, dir, run_branch, log).and_then(
        |(lock, target_before, commit)| {
            let git = &cx.tools.git;
            let files = git.changed_files_range(&cx.root, &target_before, &commit)?;
            still_mine(store, cx)?;
            fast_forward(cx, run_branch, &commit)?;
            Ok((lock, LandedWork { commit, files }))
        },
    );
    landed.map_err(|stop| undo_rebase(&cx.tools.git, dir, &tip, stop))
}

fn land_by_broker(
    store: &mut Store,
    cx: &Ctx<'_>,
    wt: &WorktreeRow,
    socket: &Path,
    log: PathBuf,
) -> Result<Outcome> {
    match broker_stages(store, cx, wt, socket, &log) {
        Ok((reply, files)) => {
            record_changed_files(store, cx, &files)?;
            advanced(cx, wt, reply, log)
        }
        Err(Stop::Red(why) | Stop::Conflict { why, .. }) => red(store, cx, wt, log, why, &[]),
        Err(Stop::NotMine(o)) => Ok(*o),
        Err(Stop::Error(e)) => Err(e),
    }
}

fn advanced(cx: &Ctx<'_>, wt: &WorktreeRow, reply: Reply, log: PathBuf) -> Result<Outcome> {
    let run_branch = cx.run.run_branch.as_deref().unwrap_or_default();
    match pushed_by_broker(cx, run_branch, &reply) {
        Pushed::Failed(why) => Ok(Outcome::fail("landed, not pushed", Some(log), &why)),
        Pushed::Done(pushed) => {
            let new = reply.landed.context("the broker reply has no landed")?;
            let note = landed_note(wt, run_branch, &new);
            landed_outcome(&new, log, &format!("{note}{pushed}"))
        }
    }
}

fn pushed_by_broker(cx: &Ctx<'_>, run_branch: &str, reply: &Reply) -> Pushed {
    let remote = cx.run.remote.as_deref().unwrap_or_default();
    match reply.pushed {
        None => Pushed::Done(String::new()),
        Some(true) => Pushed::Done(format!("; pushed to {remote}")),
        Some(false) => Pushed::Failed(push_failed(
            run_branch,
            remote,
            reply.push_error.as_deref().unwrap_or_default(),
        )),
    }
}

fn push_failed(run_branch: &str, remote: &str, git: &str) -> String {
    format!("push of {run_branch} to {remote} failed: {git}")
}

fn broker_stages(
    store: &Store,
    cx: &Ctx<'_>,
    wt: &WorktreeRow,
    socket: &Path,
    log: &Path,
) -> Result<(Reply, Vec<String>), Stop> {
    let dir = Path::new(&wt.path);
    let run_branch = cx.run.run_branch.as_deref().unwrap_or_default();
    require_no_rebase(&cx.tools.git, dir)?;
    require_clean(&cx.tools.git, dir, false)?;
    still_mine(store, cx)?;
    land_started(store, cx, wt, run_branch)?;
    for _ in 0..MAX_LAND_TRIES {
        let head = broker_rebase(store, cx, socket, run_branch, log)?;
        if let Some((_, why)) = check_in(cx, dir, log)? {
            return Err(Stop::Red(format!("after the rebase: {why}")));
        }
        still_mine(store, cx)?;
        let git = &cx.tools.git;
        let target_before = git.rev(&cx.root, run_branch)?;
        let files = git.changed_files_range(&cx.root, &target_before, &head)?;
        if let Some(reply) = broker_advance(cx, socket, run_branch, &head)? {
            return Ok((reply, files));
        }
    }
    Err(moved_too_often(run_branch))
}

fn broker_rebase(
    store: &Store,
    cx: &Ctx<'_>,
    socket: &Path,
    run_branch: &str,
    log: &Path,
) -> Result<String, Stop> {
    let reply = broker::send(socket, &Request::LandRebase {})?;
    if reply.conflict {
        let files = sorted_once(reply.files);
        let target = cx.tools.git.rev(&cx.root, run_branch)?;
        record_conflict(store, cx, run_branch, &target, &files)?;
        let files = files.join(", ");
        std::fs::write(log, format!("conflicts in: {files}\n")).map_err(anyhow::Error::from)?;
        return Err(Stop::Red(format!(
            "rebase on {run_branch} conflicts in: {files}; {RESOLVE_REBASE}, then run finish again"
        )));
    }
    let head = reply.head.context("the broker reply has no head")?;
    Ok(head)
}

fn broker_advance(
    cx: &Ctx<'_>,
    socket: &Path,
    run_branch: &str,
    head: &str,
) -> Result<Option<Reply>, Stop> {
    let request = Request::LandAdvance {
        tested: head.to_string(),
    };
    match broker::send(socket, &request) {
        Ok(reply) => Ok(Some(reply)),
        Err(_) if !cx.tools.git.is_ancestor(&cx.root, run_branch, head) => Ok(None),
        Err(e) => Err(Stop::Error(e)),
    }
}

fn moved_too_often(run_branch: &str) -> Stop {
    Stop::Red(format!(
        "{run_branch} moved during each of {MAX_LAND_TRIES} checks; run finish again"
    ))
}

fn land_started(store: &Store, cx: &Ctx<'_>, wt: &WorktreeRow, run_branch: &str) -> Result<()> {
    util::event(
        store.conn(),
        &about(cx),
        Actor::Worker,
        EventKind::LandStarted,
        &format!("Landing {} on {run_branch}.", wt.branch),
    )
}

fn undo_rebase(git: &Git, dir: &Path, tip: &str, stop: Stop) -> Stop {
    if matches!(stop, Stop::NotMine(_)) {
        return stop;
    }
    let Err(e) = reset_to(git, dir, tip) else {
        return stop;
    };
    let failed = format!(
        "resetting the branch to its tip before the land, {}, failed: {e:#}",
        &tip[..tip.len().min(12)]
    );
    match stop {
        Stop::Red(why) => Stop::Red(format!("{why}; {failed}")),
        Stop::Conflict { why, files } => Stop::Conflict {
            why: format!("{why}; {failed}"),
            files,
        },
        Stop::Error(err) => Stop::Error(err.context(failed)),
        other => other,
    }
}

fn reset_to(git: &Git, dir: &Path, tip: &str) -> Result<()> {
    if git.rev(dir, "HEAD")? == tip {
        return Ok(());
    }
    let out = git.try_run(dir, &["reset", "--hard", "--quiet", tip])?;
    if !out.ok {
        bail!("git reset --hard: {}", out.stderr.trim());
    }
    Ok(())
}

fn still_mine(store: &Store, cx: &Ctx<'_>) -> Result<(), Stop> {
    let t = super::tasks::get(store.conn(), &cx.task.task_id)?;
    let is_same_claim = t.current_worker_id == cx.task.current_worker_id;
    if t.status == "landing" && is_same_claim {
        Ok(())
    } else {
        let why = format!(
            "{} is {}: nothing landed. Stop work, then run horch done",
            t.short(),
            t.status
        );
        Err(Stop::NotMine(Box::new(Outcome::fail(
            "not landed",
            None,
            &why,
        ))))
    }
}

fn rebase_and_check(
    store: &Store,
    cx: &Ctx<'_>,
    dir: &Path,
    run_branch: &str,
    log: &Path,
) -> Result<(crate::fsx::DirLockGuard, String, String), Stop> {
    let mut held: Option<crate::fsx::DirLockGuard> = None;
    for _ in 0..MAX_LAND_TRIES {
        if let Some(lock) = &held {
            lock.refresh().map_err(anyhow::Error::from)?;
        }
        let (target_before, new) = rebased_and_checked(store, cx, dir, run_branch, log)?;
        let lock = match held.take() {
            Some(lock) => lock,
            None => land_lock_noted(store, cx, log).map_err(lock_wait_stop)?,
        };
        if cx.tools.git.rev(&cx.root, run_branch)? == target_before {
            return Ok((lock, target_before, new));
        }
        held = Some(lock);
    }
    Err(moved_too_often(run_branch))
}

fn lock_wait_stop(e: anyhow::Error) -> Stop {
    match e.downcast_ref::<crate::fsx::FsxError>() {
        Some(crate::fsx::FsxError::LockTimeout { waited, .. }) => Stop::Red(format!(
            "the land lock stayed held for the whole {} s wait; run finish again",
            waited.as_secs()
        )),
        _ => Stop::Error(e),
    }
}

fn rebased_and_checked(
    store: &Store,
    cx: &Ctx<'_>,
    dir: &Path,
    run_branch: &str,
    log: &Path,
) -> Result<(String, String), Stop> {
    let git = &cx.tools.git;
    let target_before = git.rev(&cx.root, run_branch)?;
    rebase(store, cx, dir, run_branch, &target_before, log)?;
    if let Some((_, why)) = check_in(cx, dir, log)? {
        return Err(Stop::Red(format!("after the rebase: {why}")));
    }
    let new = git.rev(dir, "HEAD")?;
    if git.is_ancestor(&cx.root, &target_before, &new) {
        Ok((target_before, new))
    } else {
        Err(Stop::Red(
            "the rebased branch does not contain the run branch".into(),
        ))
    }
}

fn rebase(
    store: &Store,
    cx: &Ctx<'_>,
    dir: &Path,
    run_branch: &str,
    target: &str,
    log: &Path,
) -> Result<(), Stop> {
    let Some(stopped) = rebase_onto(&cx.tools.git, dir, target)? else {
        return Ok(());
    };
    std::fs::write(log, stopped.output).map_err(anyhow::Error::from)?;
    if !stopped.conflicts.is_empty() {
        record_conflict(store, cx, run_branch, target, &stopped.conflicts)?;
    }
    Err(Stop::Conflict {
        why: format!(
            "rebase on {run_branch} conflicts; resolve it with git rebase {run_branch} in {}, commit, then run finish again",
            dir.display()
        ),
        files: stopped.conflicts,
    })
}

struct StoppedRebase {
    output: String,
    conflicts: Vec<String>,
}

fn rebase_onto(git: &Git, dir: &Path, target: &str) -> Result<Option<StoppedRebase>> {
    if git.is_ancestor(dir, target, "HEAD") {
        return Ok(None);
    }
    let rebase = git.try_run(dir, &["rebase", target])?;
    if rebase.ok {
        return Ok(None);
    }
    let conflicts = git.conflicts(dir);
    let _ = git.try_run(dir, &["rebase", "--abort"]);
    Ok(Some(StoppedRebase {
        output: format!("{}\n{}", rebase.stdout, rebase.stderr),
        conflicts: sorted_once(conflicts?),
    }))
}

fn fast_forward(cx: &Ctx<'_>, run_branch: &str, new: &str) -> Result<(), Stop> {
    let git = &cx.tools.git;
    let from = git.rev(&cx.root, run_branch)?;
    match BranchMove::of(git, &cx.root, run_branch).run(&from, new)? {
        Some(why) => Err(Stop::Red(why)),
        None => Ok(()),
    }
}

struct BranchMove<'a> {
    git: &'a Git,
    root: &'a Path,
    run_branch: &'a str,
    checked_out: bool,
}

impl<'a> BranchMove<'a> {
    fn of(git: &'a Git, root: &'a Path, run_branch: &'a str) -> BranchMove<'a> {
        BranchMove {
            git,
            root,
            run_branch,
            checked_out: git.current_branch(root).as_deref() == Some(run_branch),
        }
    }

    fn run(&self, from: &str, new: &str) -> Result<Option<String>> {
        let run_branch = self.run_branch;
        if self.checked_out {
            let ff = self.git.try_run(self.root, &["merge", "--ff-only", new])?;
            return Ok(
                (!ff.ok).then(|| format!("fast-forward of {run_branch} failed: {}", ff.stderr))
            );
        }
        let to = format!("refs/heads/{run_branch}");
        let cas = self
            .git
            .try_run(self.root, &["update-ref", &to, new, from])?;
        Ok((!cas.ok).then(|| format!("{run_branch} moved during the land; run finish again")))
    }
}

fn require_landable(git: &Git, wt: &WorktreeRow) -> Result<String> {
    if !WORKTREES_OPEN.iter().any(|s| s.as_str() == wt.status) {
        bail!("the worktree {} is {}", wt.path, wt.status);
    }
    require_recorded_branch(git, wt)
}

pub(crate) fn require_recorded_branch(git: &Git, wt: &WorktreeRow) -> Result<String> {
    let dir = Path::new(&wt.path);
    let on = git.current_branch(dir);
    if on.as_deref() != Some(wt.branch.as_str()) {
        bail!(
            "{} is on {}, not its recorded branch {}",
            wt.path,
            on.as_deref().unwrap_or("a detached HEAD"),
            wt.branch
        );
    }
    branch_head(git, Path::new(&wt.repo_root), &wt.branch)
}

fn branch_head(git: &Git, root: &Path, branch: &str) -> Result<String> {
    git.rev(root, &format!("refs/heads/{branch}"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rebased {
    Head(String),
    Conflict(Vec<String>),
}

const REBASE: [&str; 7] = [
    "-c",
    "rebase.backend=merge",
    "-c",
    "rebase.updateRefs=false",
    "-c",
    "rerere.enabled=false",
    "rebase",
];

fn run_rebase(git: &Git, dir: &Path, what: &str) -> Result<Out> {
    let mut args = REBASE.to_vec();
    args.push(what);
    git.try_run(dir, &args)
}

pub(crate) fn require_no_rebase(git: &Git, dir: &Path) -> Result<()> {
    if git.rebasing(dir)?.is_some() {
        bail!(
            "a rebase is in progress in {}; {RESOLVE_REBASE}",
            dir.display()
        );
    }
    Ok(())
}

fn require_own_rebase(git: &Git, wt: &WorktreeRow) -> Result<()> {
    if !WORKTREES_OPEN.iter().any(|s| s.as_str() == wt.status) {
        bail!("the worktree {} is {}", wt.path, wt.status);
    }
    let Some(branch) = git.rebasing(Path::new(&wt.path))? else {
        bail!("no rebase is in progress in {}", wt.path);
    };
    if branch != wt.branch {
        bail!(
            "{} rebases {branch}, not its recorded branch {}",
            wt.path,
            wt.branch
        );
    }
    Ok(())
}

fn stopped_files(git: &Git, dir: &Path) -> Result<Vec<String>> {
    match git.rebasing(dir)? {
        Some(_) => git.conflicts(dir),
        None => Ok(Vec::new()),
    }
}

pub fn land_rebase(git: &Git, wt: &WorktreeRow, run_branch: &str) -> Result<Rebased> {
    let dir = Path::new(&wt.path);
    let root = Path::new(&wt.repo_root);
    require_no_rebase(git, dir)?;
    require_landable(git, wt)?;
    require_clean(git, dir, false)?;
    let target = branch_head(git, root, run_branch)?;
    if !git.is_ancestor(dir, &target, "HEAD") {
        let out = run_rebase(git, dir, &target)?;
        if !out.ok {
            return stopped_or_undone(git, wt, run_branch, &out);
        }
    }
    let head = require_recorded_branch(git, wt)?;
    if !git.is_ancestor(root, &target, &head) {
        bail!("the rebased branch does not contain {run_branch}");
    }
    Ok(Rebased::Head(head))
}

fn stopped_or_undone(git: &Git, wt: &WorktreeRow, run_branch: &str, out: &Out) -> Result<Rebased> {
    let dir = Path::new(&wt.path);
    let files = stopped_files(git, dir)?;
    if !files.is_empty() {
        return Ok(Rebased::Conflict(files));
    }
    let _ = run_rebase(git, dir, "--abort");
    bail!(
        "the rebase of {} on {run_branch} failed, and nothing moved: {}\n{}",
        wt.branch,
        out.stdout,
        out.stderr
    )
}

pub fn rebase_continue(git: &Git, wt: &WorktreeRow, paths: &[String]) -> Result<Rebased> {
    let dir = Path::new(&wt.path);
    require_own_rebase(git, wt)?;
    git.stage_resolved(dir, paths)?;
    let out = run_rebase(git, dir, "--continue")?;
    let files = stopped_files(git, dir)?;
    if !files.is_empty() {
        return Ok(Rebased::Conflict(files));
    }
    if !out.ok {
        bail!(
            "the rebase did not continue: {}\n{}",
            out.stdout,
            out.stderr
        );
    }
    require_recorded_branch(git, wt).map(Rebased::Head)
}

pub fn rebase_abort(git: &Git, wt: &WorktreeRow) -> Result<String> {
    let dir = Path::new(&wt.path);
    require_own_rebase(git, wt)?;
    let out = run_rebase(git, dir, "--abort")?;
    if !out.ok {
        bail!("git rebase --abort: {}", out.stderr);
    }
    require_recorded_branch(git, wt)
}

fn broker_lock(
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

pub(crate) fn landed_at(wt: &WorktreeRow, commit: &str) -> bool {
    is_landed(wt) && wt.landed_commit.as_deref() == Some(commit)
}

pub(crate) fn push_advanced(
    git: &Git,
    evidence_root: &Path,
    wt: &WorktreeRow,
    run_branch: &str,
    remote: &str,
) -> Result<Out> {
    let root = Path::new(&wt.repo_root);
    let stale = lock_stale_age(PUSH_BOUND * MAX_PUSH_TRIES);
    let _lock = broker_lock(git, evidence_root, wt, PUSH_LOCK, stale)?;
    for _ in 1..MAX_PUSH_TRIES {
        let tip = branch_head(git, root, run_branch)?;
        let out = git.push_branch(root, remote, run_branch)?;
        if out.ok || branch_head(git, root, run_branch)? == tip {
            return Ok(out);
        }
    }
    git.push_branch(root, remote, run_branch)
}

pub struct Advance<'a> {
    pub store: &'a Store,
    pub git: &'a Git,
    pub evidence_root: &'a Path,
    pub wt: &'a WorktreeRow,
    pub run_branch: &'a str,
}

pub fn land_advance(
    advance: &Advance<'_>,
    tested: &str,
    still_claimed: impl FnOnce() -> Result<()>,
) -> Result<String> {
    let Advance {
        store,
        git,
        evidence_root,
        wt,
        run_branch,
    } = *advance;
    let root = Path::new(&wt.repo_root);
    let stale = lock_stale_age(CHECK_TIMEOUT);
    let _lock = broker_lock(git, evidence_root, wt, LAND_LOCK, stale)?;
    require_no_rebase(git, Path::new(&wt.path))?;
    let head = require_landable(git, wt)?;
    if tested != head {
        bail!("{tested} is not the head of {}, {head}", wt.branch);
    }
    let base = branch_head(git, root, run_branch)?;
    if !git.is_ancestor(root, &base, &head) {
        bail!("{head} is not a fast-forward of {run_branch} at {base}; rebase and check it again");
    }
    let branch = BranchMove::of(git, root, run_branch);
    still_claimed()?;
    match branch.run(&base, &head)? {
        Some(why) => bail!(why),
        None => record_advanced(store, wt, run_branch, &head)?,
    }
    Ok(head)
}

fn record_advanced(store: &Store, wt: &WorktreeRow, run_branch: &str, head: &str) -> Result<()> {
    record_landed(store, wt, head)?;
    let task = wt
        .task_id
        .as_deref()
        .map(|id| super::tasks::get(store.conn(), id))
        .transpose()?;
    let about = About {
        run: task.as_ref().map(|t| t.run_id.as_str()),
        ..about_worktree(wt)
    };
    util::event(
        store.conn(),
        &about,
        Actor::Worker,
        EventKind::Landed,
        &landed_note(wt, run_branch, head),
    )
}

fn landed_note(wt: &WorktreeRow, run_branch: &str, new: &str) -> String {
    format!(
        "{} landed on {run_branch} at {}",
        wt.branch,
        &new[..new.len().min(12)]
    )
}

fn red(
    store: &Store,
    cx: &Ctx<'_>,
    wt: &WorktreeRow,
    log: PathBuf,
    why: String,
    conflicts: &[String],
) -> Result<Outcome> {
    set_worktree(
        store.conn(),
        &wt.worktree_id,
        WorktreeStatus::Open,
        Some(&why),
    )?;
    let told = match conflicts {
        [] => why.clone(),
        files => format!("{why}; conflicts in: {}", files.join(", ")),
    };
    util::event(
        store.conn(),
        &about(cx),
        Actor::Worker,
        EventKind::LandRed,
        &told,
    )?;
    Ok(Outcome::fail("not landed", Some(log), &why))
}

fn record_landed(store: &Store, wt: &WorktreeRow, new: &str) -> Result<()> {
    store.conn().execute(
        &format!(
            "UPDATE worktrees SET status = {landed}, landed_commit = ?2, landed_at = ?3, reason = NULL
             WHERE worktree_id = ?1",
            landed = word(WorktreeStatus::Landed)
        ),
        params![wt.worktree_id, new, util::now()],
    )?;
    Ok(())
}

fn finish_landed(
    store: &Store,
    cx: &Ctx<'_>,
    wt: &WorktreeRow,
    run_branch: &str,
    new: &str,
    log: PathBuf,
) -> Result<Outcome> {
    let mut note = landed_note(wt, run_branch, new);
    match push_landed(cx, run_branch)? {
        Pushed::Failed(why) => {
            record_landed(store, wt, new)?;
            return Ok(Outcome::fail("landed, not pushed", Some(log), &why));
        }
        Pushed::Done(pushed) => note.push_str(&pushed),
    }
    record_landed(store, wt, new)?;
    util::event(
        store.conn(),
        &about(cx),
        Actor::Worker,
        EventKind::Landed,
        &note,
    )?;
    write_note_keeping_waits(&log, &note)?;
    Ok(Outcome::pass(new, Some(log), &note))
}

fn landed_outcome(new: &str, log: PathBuf, note: &str) -> Result<Outcome> {
    std::fs::write(&log, format!("{note}\n"))?;
    Ok(Outcome::pass(new, Some(log), note))
}

enum Pushed {
    Done(String),
    Failed(String),
}

fn push_landed(cx: &Ctx<'_>, run_branch: &str) -> Result<Pushed> {
    let Some(remote) = &cx.run.remote else {
        return Ok(Pushed::Done(String::new()));
    };
    let push = cx.tools.git.push_branch(&cx.root, remote, run_branch)?;
    Ok(if push.ok {
        Pushed::Done(format!("; pushed to {remote}"))
    } else {
        Pushed::Failed(push_failed(run_branch, remote, &push.stderr))
    })
}

fn is_landed(wt: &WorktreeRow) -> bool {
    wt.status == WorktreeStatus::Landed.as_str()
        || wt.status == WorktreeStatus::CleanupFailed.as_str()
}

pub(crate) fn reopen_if_new_commits(
    store: &Store,
    git: &Git,
    root: &Path,
    wt: &WorktreeRow,
    run_branch: &str,
) -> Result<bool> {
    if !is_landed(wt) {
        return Ok(false);
    }
    let new = git
        .commits_missing_from(root, &wt.branch, run_branch)
        .with_context(|| format!("listing the commits of {} after its land", wt.branch))?;
    if new.is_empty() {
        return Ok(false);
    }
    set_worktree(
        store.conn(),
        &wt.worktree_id,
        WorktreeStatus::Open,
        Some(&format!("{} commits after the land", new.len())),
    )?;
    Ok(true)
}

fn remote_has(git: &Git, root: &Path, remote: &str, run_branch: &str, commit: &str) -> bool {
    let _ = git.try_network(root, &["fetch", remote, run_branch]);
    let remote_ref = format!("refs/remotes/{remote}/{run_branch}");
    git.rev(root, &remote_ref).is_ok() && git.is_ancestor(root, commit, &remote_ref)
}

fn land_again(
    store: &Store,
    cx: &Ctx<'_>,
    wt: &WorktreeRow,
    run_branch: &str,
    log: &Path,
) -> Result<Outcome> {
    let git = &cx.tools.git;
    let landed = wt.landed_commit.clone().unwrap_or_default();
    let Some(remote) = cx.run.remote.as_deref() else {
        return Ok(Outcome::pass(&landed, None, "already landed"));
    };
    if landed.is_empty() {
        return Ok(Outcome::pass(&landed, None, "already landed"));
    }
    if let Some(socket) = &cx.tools.broker {
        return push_again_by_broker(cx, socket, &landed, run_branch, log);
    }
    if remote_has(git, &cx.root, remote, run_branch, &landed) {
        return Ok(Outcome::pass(&landed, None, "already landed"));
    }
    std::fs::write(log, "")?;
    let _lock = land_lock_noted(store, cx, log)?;
    let push = git.push_branch(&cx.root, remote, run_branch)?;
    if !push.ok {
        return Ok(Outcome::fail(
            "landed, not pushed",
            None,
            &format!(
                "push of {run_branch} to {remote} failed again: {}",
                push.stderr
            ),
        ));
    }
    let note = pushed_note(run_branch, remote, &landed);
    write_note_keeping_waits(log, &note)?;
    Ok(Outcome::pass(&landed, Some(log.to_path_buf()), &note))
}

fn pushed_note(run_branch: &str, remote: &str, landed: &str) -> String {
    format!("{run_branch} pushed to {remote}; it holds {landed}")
}

fn pushed_again(run_branch: &str, remote: &str, landed: &str, log: &Path) -> Result<Outcome> {
    let note = pushed_note(run_branch, remote, landed);
    std::fs::write(log, format!("{note}\n"))?;
    Ok(Outcome::pass(landed, Some(log.to_path_buf()), &note))
}

fn push_again_by_broker(
    cx: &Ctx<'_>,
    socket: &Path,
    landed: &str,
    run_branch: &str,
    log: &Path,
) -> Result<Outcome> {
    let request = Request::LandAdvance {
        tested: landed.to_string(),
    };
    let reply = broker::send(socket, &request)?;
    let remote = cx.run.remote.as_deref().unwrap_or_default();
    match pushed_by_broker(cx, run_branch, &reply) {
        Pushed::Failed(why) => Ok(Outcome::fail("landed, not pushed", None, &why)),
        Pushed::Done(_) => pushed_again(run_branch, remote, landed, log),
    }
}

fn land_shared(store: &mut Store, cx: &Ctx<'_>, run_branch: &str, log: &Path) -> Result<Outcome> {
    let git = &cx.tools.git;
    require_clean(git, &cx.root, true)?;
    if git.current_branch(&cx.root).as_deref() != Some(run_branch) {
        bail!("a shared-checkout task lands only when the checkout is on {run_branch}");
    }
    let head = git.rev(&cx.root, "HEAD")?;
    let start = super::shared_start(&cx.tools.evidence_root, &cx.task.task_id);
    if let Some(start) = &start {
        if &head == start || !git.is_ancestor(&cx.root, start, &head) {
            bail!(
                "{run_branch} has no commit since the claim (it started at {}). Commit your work on {run_branch}, then run horch ledger finish again",
                &start[..start.len().min(12)]
            );
        }
    }
    if let Some(remote) = &cx.run.remote {
        let push = git.try_network(
            &cx.root,
            &["push", remote, &format!("{run_branch}:{run_branch}")],
        )?;
        if !push.ok {
            return Ok(Outcome::fail("not pushed", None, &push.stderr));
        }
    }
    if let Some(start) = &start {
        let files = git.changed_files_without_merges(&cx.root, start, &head)?;
        record_changed_files(store, cx, &files)?;
    }
    std::fs::write(log, format!("{run_branch} at {head}\n"))?;
    Ok(Outcome::pass(
        &head,
        Some(log.to_path_buf()),
        "on the run branch",
    ))
}

struct Removal<'a> {
    git: &'a Git,
    root: &'a Path,
    dir: &'a Path,
    wt: &'a WorktreeRow,
    run_branch: &'a str,
    remote: Option<&'a str>,
}

impl Removal<'_> {
    fn dirty(&self) -> Result<Option<String>> {
        let dirty = self.git.dirty(self.dir)?;
        Ok((!dirty.is_empty()).then(|| {
            format!(
                "{} uncommitted or untracked files, e.g. {}",
                dirty.len(),
                dirty[0].trim()
            )
        }))
    }

    fn stashed(&self) -> Result<Option<String>> {
        let stashes = self.git.stashes_on(self.root, &self.wt.branch)?;
        Ok(stashes
            .first()
            .map(|s| format!("a stash names {}: {s}", self.wt.branch)))
    }

    fn unlanded(&self) -> Result<Option<String>> {
        let missing = self
            .git
            .commits_missing_from(self.root, &self.wt.branch, self.run_branch)?;
        Ok((!missing.is_empty()).then(|| {
            format!(
                "{} commits on {} are not on {}",
                missing.len(),
                self.wt.branch,
                self.run_branch
            )
        }))
    }

    fn unpushed(&self) -> Result<Option<String>> {
        let (Some(remote), Some(landed)) = (self.remote, self.wt.landed_commit.as_deref()) else {
            return Ok(None);
        };
        let pushed = remote_has(self.git, self.root, remote, self.run_branch, landed);
        Ok((!pushed).then(|| format!("{remote}/{} does not have {landed} yet", self.run_branch)))
    }
}

pub fn unsafe_to_remove(
    git: &Git,
    root: &Path,
    wt: &WorktreeRow,
    run_branch: &str,
    remote: Option<&str>,
) -> Result<Option<String>> {
    let dir = Path::new(&wt.path);
    let removal = Removal {
        git,
        root,
        dir,
        wt,
        run_branch,
        remote,
    };
    if !dir.exists() {
        return Ok(None);
    }
    let checks = [
        Removal::dirty,
        Removal::stashed,
        Removal::unlanded,
        Removal::unpushed,
    ];
    checks
        .iter()
        .map(|check| check(&removal))
        .find_map(Result::transpose)
        .transpose()
}

pub fn remove(
    store: &Store,
    git: &Git,
    wt: &WorktreeRow,
    run_branch: &str,
    remote: Option<&str>,
) -> Result<Outcome> {
    let root = PathBuf::from(&wt.repo_root);
    if let Some(why) = unsafe_to_remove(git, &root, wt, run_branch, remote)? {
        return Ok(Outcome::fail(
            "kept",
            None,
            &format!("the worktree stays: {why}"),
        ));
    }
    let dir = PathBuf::from(&wt.path);
    let bytes = dir_bytes(&dir) as i64;
    match delete_worktree(git, &root, wt, &dir, run_branch)? {
        None => removed(store, wt, bytes),
        Some(why) => cleanup_failed(store, wt, &why),
    }
}

fn delete_worktree(
    git: &Git,
    root: &Path,
    wt: &WorktreeRow,
    dir: &Path,
    run_branch: &str,
) -> Result<Option<String>> {
    if dir.exists() {
        let out = git.remove_worktree(root, &wt.path)?;
        if !out.ok {
            return Ok(Some(format!("git worktree remove: {}", out.stderr)));
        }
    } else if let Some(why) = worktree_ops::remove_stale_entry(git, root, &wt.path)? {
        return Ok(Some(why));
    }
    if git.branch_exists(root, &wt.branch) {
        let _ = git.try_run(
            root,
            &["branch", "--set-upstream-to", run_branch, &wt.branch],
        );
        let out = git.try_run(root, &["branch", "-d", &wt.branch])?;
        if !out.ok {
            return Ok(Some(format!("git branch -d: {}", out.stderr)));
        }
    }
    Ok(dir
        .exists()
        .then(|| format!("{} still exists", dir.display())))
}

fn about_worktree(wt: &WorktreeRow) -> About<'_> {
    About {
        task: wt.task_id.as_deref(),
        worker: wt.worker_id.as_deref(),
        ..Default::default()
    }
}

fn cleanup_failed(store: &Store, wt: &WorktreeRow, why: &str) -> Result<Outcome> {
    set_worktree(
        store.conn(),
        &wt.worktree_id,
        WorktreeStatus::CleanupFailed,
        Some(why),
    )?;
    util::event(
        store.conn(),
        &about_worktree(wt),
        Actor::Horch,
        EventKind::CleanupFailed,
        why,
    )?;
    Ok(Outcome::fail(
        "cleanup failed",
        None,
        &format!("{why}; the watchdog retries it"),
    ))
}

fn removed(store: &Store, wt: &WorktreeRow, bytes: i64) -> Result<Outcome> {
    store.conn().execute(
        &format!(
            "UPDATE worktrees SET status = {cleaned}, cleaned_at = ?2, bytes_on_disk = ?3, reason = NULL
             WHERE worktree_id = ?1",
            cleaned = word(WorktreeStatus::Cleaned)
        ),
        params![wt.worktree_id, util::now(), bytes],
    )?;
    util::event(
        store.conn(),
        &about_worktree(wt),
        Actor::Horch,
        EventKind::Cleaned,
        &format!("Removed {} ({} bytes freed).", wt.path, bytes),
    )?;
    Ok(Outcome::pass(
        &format!("{bytes} bytes freed"),
        None,
        &format!("{} is gone", wt.path),
    ))
}

pub fn cleanup(store: &mut Store, cx: &Ctx<'_>) -> Result<Outcome> {
    if let Some(o) = cx.without_worktree() {
        return Ok(o);
    }
    let Some(wt) = cx.worktree.clone() else {
        return Ok(match cleaned_worktree(store.conn(), cx.task)? {
            Some(gone) => Outcome::pass("removed", None, &format!("{} is gone", gone.path)),
            None => Outcome::not_applicable("the task has no worktree"),
        });
    };
    archive_ignored_outputs(store, cx, &wt)?;
    if let Some(socket) = &cx.tools.broker {
        return cleanup_by_broker(&cx.tools.git, &wt, socket);
    }
    let run_branch = cx
        .run
        .run_branch
        .clone()
        .context("the run has no run branch")?;
    remove(
        store,
        &cx.tools.git,
        &wt,
        &run_branch,
        cx.run.remote.as_deref(),
    )
}

fn archive_ignored_outputs(store: &mut Store, cx: &Ctx<'_>, wt: &WorktreeRow) -> Result<()> {
    let dir = Path::new(&wt.path);
    if !dir.exists() {
        return Ok(());
    }
    let mut copies = Vec::new();
    let mut not_kept = Vec::new();
    for file in ignored_outputs(&cx.tools.git, dir)? {
        match archive_output(cx, dir, &file)? {
            Some(copy) => copies.push((dir.join(file), copy)),
            None => not_kept.push(file),
        }
    }
    store.immediate(|tx| {
        for (original, copy) in &copies {
            record_output(tx, cx, original, copy)?;
        }
        tell_not_kept(tx, cx, &not_kept)
    })
}

fn ignored_outputs(git: &Git, dir: &Path) -> Result<Vec<String>> {
    let in_a_build_cache = |file: &String| file.split('/').any(|part| BUILD_CACHES.contains(&part));
    let mut files = git.ignored_files_under(dir, OUTPUT_FOLDER)?;
    files.retain(|file| !in_a_build_cache(file));
    Ok(files)
}

fn archive_output(cx: &Ctx<'_>, dir: &Path, file: &str) -> Result<Option<Evidence>> {
    let source = dir.join(file);
    if std::fs::symlink_metadata(&source).is_ok_and(|m| !m.is_file()) {
        return Ok(None);
    }
    let copy = Path::new(&cx.task.task_id).join("artifacts").join(file);
    match evidence::archive_file(&cx.tools.evidence_root, &copy, &source) {
        Ok(copy) => Ok(Some(copy)),
        Err(EvidenceError::TooLarge { .. }) => Ok(None),
        Err(e) => Err(e)
            .with_context(|| format!("the worktree stays: archiving {} failed", source.display())),
    }
}

fn record_output(conn: &Connection, cx: &Ctx<'_>, original: &Path, copy: &Evidence) -> Result<()> {
    conn.execute(
        "DELETE FROM run_files WHERE task_id = ?1 AND evidence_path = ?2",
        params![cx.task.task_id, copy.path.to_string_lossy()],
    )?;
    let is_report = original.extension().is_some_and(|e| e == "md");
    evidence::record_run_file(
        conn,
        &NewRunFile {
            run_id: &cx.run.run_id,
            task_id: Some(&cx.task.task_id),
            worker_id: Some(&cx.worker.worker_id),
            kind: if is_report {
                RunFileKind::Report
            } else {
                RunFileKind::Other
            },
            original_path: original,
            evidence_path: Some(&copy.path),
            sha256: &copy.sha256,
        },
    )?;
    Ok(())
}

fn tell_not_kept(conn: &Connection, cx: &Ctx<'_>, files: &[String]) -> Result<()> {
    if files.is_empty() {
        return Ok(());
    }
    let text = format!(
        "Cleanup keeps no copy of {}: it archives only regular files of at most {} MiB.",
        files.join(", "),
        evidence::MAX_EVIDENCE_BYTES / (1024 * 1024)
    );
    util::event(conn, &about(cx), Actor::Horch, EventKind::Progress, &text)
}

fn cleanup_by_broker(git: &Git, wt: &WorktreeRow, socket: &Path) -> Result<Outcome> {
    let request = removal_request(git, wt)?;
    Ok(match broker::send(socket, &request) {
        Ok(_) => Outcome::pass("removed", None, &format!("{} is gone", wt.path)),
        Err(e) => Outcome::fail("kept", None, &format!("the worktree stays: {e:#}")),
    })
}

fn removal_request(git: &Git, wt: &WorktreeRow) -> Result<Request> {
    let name = Path::new(&wt.path).file_name().and_then(|n| n.to_str());
    if is_landed(wt) || !no_commits_since_claim(git, wt)? {
        return Ok(Request::WorktreeRemove {});
    }
    Ok(Request::WorktreeDrop {
        name: name.context("the worktree has no folder name")?.to_string(),
        reason: "no commits".into(),
        keep_branch: false,
    })
}

fn retry_one(store: &Store, git: &Git, wt: WorktreeRow) -> Result<Option<(String, Outcome)>> {
    let Some(task) = &wt.task_id else {
        return Ok(None);
    };
    let t = crate::taskledger::tasks::get(store.conn(), task)?;
    let run = crate::taskledger::runs::get(store.conn(), &t.run_id)?;
    let Some(rb) = run.run_branch.as_deref() else {
        return Ok(None);
    };
    let o = remove(store, git, &wt, rb, run.remote.as_deref())?;
    Ok(Some((wt.path, o)))
}

pub fn retry_cleanup(store: &mut Store, git: &Git) -> Result<Vec<(String, Outcome)>> {
    let mut out = Vec::new();
    for wt in super::worktrees_with(store.conn(), WorktreeStatus::CleanupFailed)? {
        out.extend(retry_one(store, git, wt)?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskledger::finish::{self, CodexSandbox, FinishReport, Tools};
    use crate::taskledger::model::{Actor, StepStatus};
    use crate::taskledger::runs::{self, NewRun, Run};
    use crate::taskledger::tasks::{self, NewTask};
    use crate::taskledger::workers::{self, NewWorker};

    thread_local! {
        pub(super) static LOCK_WAIT: std::cell::Cell<Option<Duration>> =
            const { std::cell::Cell::new(None) };
        pub(super) static LOCK_NOTICE: std::cell::Cell<Option<Duration>> =
            const { std::cell::Cell::new(None) };
    }

    const RUN_BRANCH: &str = "fleet/r1";

    fn git(dir: &Path, args: &[&str]) -> String {
        let o = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .env("LC_ALL", "C")
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    }

    fn commit(dir: &Path, file: &str) -> String {
        std::fs::write(dir.join(file), format!("{file}\n")).unwrap();
        git(dir, &["add", file]);
        git(dir, &["commit", "--quiet", "-m", file]);
        git(dir, &["rev-parse", "HEAD"])
    }

    struct World {
        _tmp: tempfile::TempDir,
        root: PathBuf,
        store: Store,
        run: Run,
        tools: Tools,
        worker: String,
        wt: PathBuf,
    }

    impl World {
        fn new(check: &str) -> World {
            World::shaped(|t| t.land_check = Some(check.into()))
        }

        fn shaped(shape: impl FnOnce(&mut NewTask)) -> World {
            let tmp = tempfile::tempdir().unwrap();
            let top = tmp.path().canonicalize().unwrap();
            let root = top.join("repo");
            std::fs::create_dir_all(&root).unwrap();
            git(&root, &["init", "--quiet", "-b", "main"]);
            for (k, v) in [
                ("user.name", "t"),
                ("user.email", "t@example.com"),
                ("commit.gpgsign", "false"),
            ] {
                git(&root, &["config", k, v]);
            }
            commit(&root, "README.md");
            git(&root, &["branch", RUN_BRANCH]);
            let mut store = Store::open(&top.join("ledger.sqlite3")).unwrap();
            let run = store
                .immediate(|tx| {
                    runs::create(
                        tx,
                        &root,
                        &NewRun {
                            slug: "r1".into(),
                            base_branch: Some("main".into()),
                            run_branch: Some(RUN_BRANCH.into()),
                            finish_steps: vec![StepName::Land],
                            ..Default::default()
                        },
                    )
                })
                .unwrap();
            let tools = Tools {
                git: Git::new("git"),
                gh: top.join("gh"),
                node: "/bin/sh".into(),
                complexity_cli: None,
                gdcomplexity_cli: None,
                code_sweep_dir: None,
                evidence_root: top.join("evidence"),
                shell: "/bin/sh".into(),
                reviewers_down: Vec::new(),
                codex: CodexSandbox::default(),
                broker: None,
            };
            let mut t = NewTask::work("feature", "t.md", "opus");
            shape(&mut t);
            let worker = store
                .immediate(|tx| {
                    tasks::add(tx, &run, &t, Actor::Orchestrator)?;
                    let id = workers::insert(
                        tx,
                        &NewWorker {
                            run_id: run.run_id.clone(),
                            persona: "opus".into(),
                            role: Some("opus-1".into()),
                            ..Default::default()
                        },
                    )?;
                    workers::supervisor_started(tx, &id, 4242, Some(1))?;
                    workers::agent_started(tx, &id, 4243, Some(2))?;
                    tasks::claim(tx, &id)?;
                    Ok(id)
                })
                .unwrap();
            let row = finish::worktree_new(&mut store, &tools.git, &worker, "feat").unwrap();
            let wt = PathBuf::from(&row.path);
            commit(&wt, "feature.txt");
            World {
                _tmp: tmp,
                root,
                store,
                run,
                tools,
                worker,
                wt,
            }
        }

        fn move_run_branch(&self) -> String {
            let tree = format!("{RUN_BRANCH}^{{tree}}");
            let c = git(
                &self.root,
                &["commit-tree", "-p", RUN_BRANCH, "-m", "moved", &tree],
            );
            git(
                &self.root,
                &["update-ref", &format!("refs/heads/{RUN_BRANCH}"), &c],
            );
            c
        }

        fn finish(&mut self) -> FinishReport {
            finish::finish(&mut self.store, &self.tools, &self.worker).unwrap()
        }

        fn head(&self) -> String {
            git(&self.wt, &["rev-parse", "HEAD"])
        }

        fn task_id(&self) -> String {
            workers::get(self.store.conn(), &self.worker)
                .unwrap()
                .task_id
                .unwrap()
        }

        fn row(&self) -> WorktreeRow {
            finish::worktree_of(self.store.conn(), &self.task_id())
                .unwrap()
                .unwrap()
        }

        fn remove_feature_commit(&self) {
            let base = self.row().base_commit.unwrap();
            git(&self.wt, &["reset", "--hard", "--quiet", &base]);
        }

        fn set_steps(&self, steps: &[StepName]) {
            let words: Vec<&str> = steps.iter().map(|s| s.as_str()).collect();
            self.store
                .conn()
                .execute(
                    "UPDATE runs SET finish_steps = ?2 WHERE run_id = ?1",
                    params![self.run.run_id, serde_json::to_string(&words).unwrap()],
                )
                .unwrap();
        }

        fn remote(&self, reject: bool) -> (PathBuf, PathBuf) {
            use std::os::unix::fs::PermissionsExt;

            let remote = self._tmp.path().join("remote.git");
            let marker = self._tmp.path().join("push-attempted");
            std::fs::create_dir_all(&remote).unwrap();
            git(&remote, &["init", "--quiet", "--bare"]);
            git(
                &self.root,
                &["remote", "add", "origin", remote.to_str().unwrap()],
            );
            self.store
                .conn()
                .execute(
                    "UPDATE runs SET remote = 'origin' WHERE run_id = ?1",
                    [&self.run.run_id],
                )
                .unwrap();
            if reject {
                let hook = remote.join("hooks/pre-receive");
                std::fs::write(
                    &hook,
                    format!("#!/bin/sh\ntouch '{}'\nexit 1\n", marker.display()),
                )
                .unwrap();
                let mut permissions = std::fs::metadata(&hook).unwrap().permissions();
                permissions.set_mode(0o755);
                std::fs::set_permissions(hook, permissions).unwrap();
            }
            (remote, marker)
        }
    }

    fn land_note(r: &FinishReport) -> (String, String) {
        let s = r.steps.iter().find(|s| s.name == "land").unwrap();
        (
            s.verdict.clone().unwrap_or_default(),
            s.note.clone().unwrap_or_default(),
        )
    }

    #[test]
    fn a_codex_workers_check_gets_the_pane_tmpdir_and_codex_does_not() {
        let mut w = World::new("echo \"$TMPDIR\" > check-tmpdir");
        let top = w.root.parent().unwrap().to_path_buf();
        let state = top.join("state");
        let pane_tmp = crate::harness::codex::pane_tmpdir(&state, "opus-1");
        let fake = top.join("codex");
        std::fs::write(
            &fake,
            format!(
                "#!/bin/sh\necho \"${{TMPDIR-unset}}\" > '{}'\n\
                 while [ \"$1\" != -- ]; do shift; done\nshift\nexec \"$@\"\n",
                top.join("codex-tmpdir").display()
            ),
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        assert!(Command::new(&fake)
            .args(["--", "true"])
            .status()
            .unwrap()
            .success());
        w.tools.codex = CodexSandbox {
            bin: fake,
            state_root: state,
            personas: vec!["opus".into()],
        };
        let seen = w.wt.join("check-tmpdir");
        let r = w.finish();
        assert!(r.complete, "{r:?}");
        let read = |p: &Path| std::fs::read_to_string(p).unwrap().trim().to_string();
        assert_eq!(
            read(&seen),
            pane_tmp.to_string_lossy(),
            "the check's TMPDIR"
        );
        assert_ne!(
            read(&top.join("codex-tmpdir")),
            pane_tmp.to_string_lossy(),
            "codex itself must not get the pane TMPDIR"
        );
    }

    #[test]
    fn trf_16_a_task_with_no_check_runs_the_run_default_check() {
        let mut w = World::shaped(|_| {});
        finish::set_default_check(w.store.conn(), &w.run.run_id, "false").unwrap();
        w.move_run_branch();
        let r = w.finish();
        let (verdict, note) = land_note(&r);
        assert_eq!(verdict, "not landed", "{note}");
        assert!(note.contains("`false` failed"), "{note}");

        finish::set_default_check(w.store.conn(), &w.run.run_id, "touch ran-default").unwrap();
        let r = w.finish();
        assert!(r.complete, "{r:?}");
        assert!(w.wt.join("ran-default").exists(), "the default check ran");
        assert_eq!(w.row().status, "landed");
    }

    #[test]
    fn trf_16_the_task_check_wins_over_the_run_default() {
        let mut w = World::new("true");
        finish::set_default_check(w.store.conn(), &w.run.run_id, "false").unwrap();
        w.move_run_branch();
        let r = w.finish();
        assert!(r.complete, "{r:?}");
        assert_eq!(w.row().status, "landed");
    }

    #[test]
    fn trf_17_land_refuses_a_task_with_no_check() {
        let mut w = World::shaped(|_| {});
        let tip = w.head();
        let r = w.finish();
        assert!(!r.complete, "{r:?}");
        let (verdict, note) = land_note(&r);
        assert_eq!(verdict, "no check");
        assert!(note.contains("`**Check:** none`"), "{note}");
        assert!(note.contains("run new --check"), "{note}");
        assert_eq!(w.row().status, "open", "nothing landed");
        assert_eq!(w.head(), tip);
        assert_ne!(git(&w.root, &["rev-parse", RUN_BRANCH]), tip);
    }

    #[test]
    fn fu_a14_check_none_beats_the_run_default_check() {
        let mut w = World::shaped(|t| t.check_none = true);
        finish::set_default_check(w.store.conn(), &w.run.run_id, "touch ran-default").unwrap();
        let r = w.finish();
        assert!(r.complete, "{r:?}");
        assert!(!w.wt.join("ran-default").exists(), "the run default ran");
        assert_eq!(w.row().status, "landed");
    }

    #[test]
    fn fu_a14_a_task_check_beats_check_none() {
        let mut w = World::shaped(|t| {
            t.check_none = true;
            t.land_check = Some("touch ran-task".into());
        });
        finish::set_default_check(w.store.conn(), &w.run.run_id, "touch ran-default").unwrap();
        assert!(w.finish().complete);
        assert!(w.wt.join("ran-task").exists(), "the task check ran");
        assert!(!w.wt.join("ran-default").exists(), "the run default ran");
    }

    #[test]
    fn trf_17_a_ticket_with_check_none_lands_without_a_check() {
        let mut w = World::shaped(|t| t.check_none = true);
        let r = w.finish();
        assert!(r.complete, "{r:?}");
        assert_eq!(w.row().status, "landed");
    }

    #[test]
    fn a_clean_zero_commit_task_skips_push_and_pr_then_cleans_up_and_finishes() {
        let mut w = World::shaped(|_| {});
        w.remove_feature_commit();
        w.set_steps(&[StepName::Land, StepName::Pr, StepName::Cleanup]);
        let row = w.row();
        let (_, push_attempted) = w.remote(true);

        let r = w.finish();
        assert!(r.complete, "{r:?}");
        for name in ["land", "pr"] {
            let step = r.steps.iter().find(|s| s.name == name).unwrap();
            assert_eq!(step.status, "not_applicable", "{step:?}");
            assert_eq!(step.note.as_deref(), Some("no commits"), "{step:?}");
        }
        assert_eq!(
            r.steps.iter().find(|s| s.name == "cleanup").unwrap().status,
            "passed"
        );
        assert!(
            !push_attempted.exists(),
            "no push reached the rejecting hook"
        );
        assert!(!w.wt.exists(), "cleanup removed the worktree");
        assert_eq!(
            finish::worktree(w.store.conn(), &row.worktree_id)
                .unwrap()
                .status,
            "cleaned"
        );
        assert!(!w.tools.git.branch_exists(&w.root, &row.branch));

        let done = finish::complete(&mut w.store, &w.worker, "no changes required", None).unwrap();
        assert!(!done.unlanded);
        assert_eq!(
            tasks::get(w.store.conn(), &w.task_id()).unwrap().status,
            "done"
        );
        assert_eq!(
            tasks::requeue(w.store.conn(), &w.task_id(), "worker ended").unwrap(),
            tasks::Requeue::Skipped,
            "a completed zero-commit task never re-queues"
        );
    }

    #[test]
    fn a_task_with_one_commit_still_lands_and_pushes() {
        let mut w = World::new("true");
        let head = w.head();
        let (remote, _) = w.remote(false);

        let r = w.finish();
        assert!(r.complete, "{r:?}");
        assert_eq!(git(&w.root, &["rev-parse", RUN_BRANCH]), head);
        assert_eq!(git(&remote, &["rev-parse", RUN_BRANCH]), head);
    }

    #[test]
    fn a_dirty_zero_commit_worktree_still_fails_land_and_parks() {
        let mut w = World::new("true");
        w.remove_feature_commit();
        std::fs::write(w.wt.join("dirty.txt"), "dirty\n").unwrap();

        let r = w.finish();
        assert!(!r.complete, "{r:?}");
        let (verdict, note) = land_note(&r);
        assert_eq!(verdict, "error");
        assert!(note.contains("has uncommitted changes"), "{note}");
        let done = finish::complete(
            &mut w.store,
            &w.worker,
            "dirty worktree kept",
            Some("uncommitted work"),
        )
        .unwrap();
        assert!(done.unlanded);
        assert!(tasks::get(w.store.conn(), &w.task_id())
            .unwrap()
            .is_parked());
        assert_eq!(w.row().status, "unlanded");
    }

    #[test]
    fn trf_05_a_red_check_after_a_rebase_resets_the_branch_to_its_tip() {
        let mut w = World::new("false");
        let tip = w.head();
        let moved = w.move_run_branch();
        let r = w.finish();
        let (verdict, note) = land_note(&r);
        assert_eq!(verdict, "not landed");
        assert!(
            note.starts_with("after the rebase: `false` failed"),
            "{note}"
        );
        assert_eq!(w.head(), tip, "the rebased branch is reset to its tip");
        assert_eq!(git(&w.wt, &["status", "--porcelain"]), "");
        assert_eq!(git(&w.root, &["rev-parse", RUN_BRANCH]), moved);
        assert_eq!(w.row().status, "open");
    }

    #[test]
    fn trf_05_a_green_land_keeps_the_rebased_branch() {
        let mut w = World::new("true");
        let tip = w.head();
        let moved = w.move_run_branch();
        let r = w.finish();
        assert!(r.complete, "{r:?}");
        let head = w.head();
        assert_ne!(head, tip);
        assert_eq!(git(&w.wt, &["rev-parse", "HEAD~1"]), moved);
        assert_eq!(git(&w.root, &["rev-parse", RUN_BRANCH]), head);
    }

    #[test]
    fn trf_06_a_land_lock_wait_timeout_reopens_the_worktree() {
        let mut w = World::new("true");
        let tip = w.head();
        let moved = w.move_run_branch();
        let held = repo_land_lock(&w.tools.evidence_root, &w.root, "T-9 of other (PID 1)").unwrap();
        LOCK_WAIT.with(|c| c.set(Some(Duration::from_millis(200))));
        let r = w.finish();
        LOCK_WAIT.with(|c| c.set(None));
        let (verdict, note) = land_note(&r);
        assert_eq!(verdict, "not landed");
        assert!(
            note.starts_with("the land lock stayed held for the whole 0 s wait; run finish again"),
            "{note}"
        );
        let row = w.row();
        assert_eq!(row.status, "open", "no landing row is left");
        assert_eq!(row.reason.as_deref(), Some(note.as_str()));
        assert_eq!(w.head(), tip, "the rebase is undone");
        assert_eq!(git(&w.root, &["rev-parse", RUN_BRANCH]), moved);
        drop(held);
        let r = w.finish();
        assert!(r.complete, "{r:?}");
        assert_eq!(w.row().status, "landed");
    }

    const WAITED: &str = "waiting for the land lock; T-9 of other (PID 1) holds it";

    fn land_log(w: &World) -> PathBuf {
        w.tools
            .evidence_root
            .join(w.task_id())
            .join(&w.worker)
            .join("1-land.log")
    }

    fn waits_in(text: &str) -> usize {
        text.lines().filter(|l| *l == WAITED).count()
    }

    fn release_after_waits(
        held: crate::fsx::DirLockGuard,
        log: PathBuf,
        waits: usize,
    ) -> std::thread::JoinHandle<()> {
        std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            while waits_in(&std::fs::read_to_string(&log).unwrap_or_default()) < waits
                && std::time::Instant::now() < deadline
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            drop(held);
        })
    }

    fn land_after_a_held_lock(w: &mut World) -> FinishReport {
        let held = repo_land_lock(&w.tools.evidence_root, &w.root, "T-9 of other (PID 1)").unwrap();
        let release = release_after_waits(held, land_log(w), 2);
        LOCK_WAIT.with(|c| c.set(Some(Duration::from_secs(30))));
        LOCK_NOTICE.with(|c| c.set(Some(Duration::from_millis(20))));
        let r = w.finish();
        LOCK_WAIT.with(|c| c.set(None));
        LOCK_NOTICE.with(|c| c.set(None));
        release.join().unwrap();
        r
    }

    #[test]
    fn lw_01_each_wait_for_the_land_lock_adds_a_line_to_the_land_log() {
        let mut w = World::new("true");
        let r = land_after_a_held_lock(&mut w);
        assert!(r.complete, "{r:?}");
        let log = std::fs::read_to_string(land_log(&w)).unwrap();
        assert!(waits_in(&log) >= 2, "{log}");
        let (_, note) = land_note(&r);
        assert!(log.ends_with(&format!("{note}\n")), "{log}");
    }

    #[test]
    fn lw_02_the_first_wait_for_the_land_lock_records_1_progress_note() {
        let mut w = World::new("true");
        let r = land_after_a_held_lock(&mut w);
        assert!(r.complete, "{r:?}");
        let events =
            crate::taskledger::status::events(w.store.conn(), "task_id", &w.task_id()).unwrap();
        let notes: Vec<_> = events
            .iter()
            .filter(|e| e.kind == "progress" && e.text == WAITED)
            .collect();
        assert_eq!(notes.len(), 1, "{events:?}");
        let log = std::fs::read_to_string(land_log(&w)).unwrap();
        assert!(waits_in(&log) >= 2, "later notices add no note: {log}");
    }

    #[test]
    fn trf_06_the_land_lock_is_stale_after_the_check_timeout_plus_10_min() {
        let min = |m: u64| Duration::from_secs(m * 60);
        assert_eq!(lock_stale_age(CHECK_TIMEOUT), min(30));
        assert_eq!(lock_stale_age(min(120)), min(130));
        assert_eq!(
            lock_stale_age(min(48 * 60)),
            min(24 * 60 + 10),
            "capped at 24 h"
        );
        let w = World::new("true");
        let task_id = w.task_id();
        set_check_timeout(&w.tools.evidence_root, &task_id, min(120)).unwrap();
        let task = tasks::get(w.store.conn(), &task_id).unwrap();
        let worker = workers::get(w.store.conn(), &w.worker).unwrap();
        let cx = Ctx {
            tools: &w.tools,
            run: &w.run,
            task: &task,
            worker: &worker,
            worktree: Some(w.row()),
            dir: w.wt.clone(),
            root: w.root.clone(),
            evidence_dir: w.tools.evidence_root.join("ev"),
            seq: 1,
            default_check: None,
            part: Part::Alone,
        };
        let stale_after = |g: &crate::fsx::DirLockGuard| {
            let owner: serde_json::Value =
                serde_json::from_slice(&std::fs::read(g.path().join("owner")).unwrap()).unwrap();
            owner["stale_after_s"].as_u64()
        };
        let g = land_lock(&cx).unwrap();
        assert_eq!(stale_after(&g), Some(130 * 60), "the task's own timeout");
        drop(g);
        let g = repo_land_lock(&w.tools.evidence_root, &w.root, "triage").unwrap();
        assert_eq!(
            stale_after(&g),
            Some(30 * 60),
            "no task: the default timeout"
        );
    }

    #[cfg(unix)]
    fn hard(w: &World) -> Git {
        let env = crate::runtime::MapEnv::default()
            .with("PATH", &std::env::var("PATH").unwrap())
            .with("HOME", "/nonexistent");
        let hooks = w._tmp.path().join("hooks");
        Git::hardened("git", &w.root, &hooks, &env, Default::default()).unwrap()
    }

    #[cfg(unix)]
    fn advance(w: &World, tested: &str) -> Result<String> {
        let advance = Advance {
            store: &w.store,
            git: &hard(w),
            evidence_root: &w.tools.evidence_root,
            wt: &w.row(),
            run_branch: RUN_BRANCH,
        };
        land_advance(&advance, tested, || Ok(()))
    }

    #[cfg(unix)]
    fn advance_refusal(w: &World, tested: &str) -> String {
        let before = git(&w.root, &["rev-parse", RUN_BRANCH]);
        let why = format!("{:#}", advance(w, tested).unwrap_err());
        assert_eq!(git(&w.root, &["rev-parse", RUN_BRANCH]), before);
        assert_eq!(w.row().status, "open");
        why
    }

    #[cfg(unix)]
    #[test]
    fn land_rebase_then_land_advance_move_the_run_branch_to_the_tested_head() {
        let w = World::new("true");
        let moved = w.move_run_branch();

        let rebased = land_rebase(&hard(&w), &w.row(), RUN_BRANCH).unwrap();
        let head = w.head();
        assert_eq!(rebased, Rebased::Head(head.clone()));
        assert_eq!(git(&w.wt, &["rev-parse", "HEAD~1"]), moved);
        assert_eq!(git(&w.root, &["rev-parse", RUN_BRANCH]), moved);

        assert_eq!(advance(&w, &head).unwrap(), head);
        assert_eq!(git(&w.root, &["rev-parse", RUN_BRANCH]), head);
        let row = w.row();
        assert_eq!(row.status, "landed");
        assert_eq!(row.landed_commit.as_deref(), Some(head.as_str()));
    }

    #[cfg(unix)]
    #[test]
    fn land_advance_moves_a_run_branch_that_the_main_checkout_uses() {
        let w = World::new("true");
        git(&w.root, &["switch", "--quiet", RUN_BRANCH]);
        let head = w.head();

        assert_eq!(advance(&w, &head).unwrap(), head);

        assert_eq!(git(&w.root, &["rev-parse", "HEAD"]), head);
        assert!(w.root.join("feature.txt").exists());
    }

    #[cfg(unix)]
    #[test]
    fn land_advance_refuses_a_move_that_is_not_a_fast_forward() {
        let w = World::new("true");
        w.move_run_branch();

        let why = advance_refusal(&w, &w.head());

        assert!(why.contains("not a fast-forward"), "{why}");
    }

    #[cfg(unix)]
    #[test]
    fn land_advance_refuses_a_commit_that_is_not_the_branch_head() {
        let w = World::new("true");
        let tested = w.head();
        commit(&w.wt, "later.txt");

        let why = advance_refusal(&w, &tested);

        assert!(why.contains("is not the head of"), "{why}");
    }

    #[cfg(unix)]
    #[test]
    fn land_advance_and_land_rebase_refuse_a_branch_that_is_not_the_recorded_branch() {
        let w = World::new("true");
        git(&w.wt, &["switch", "--quiet", "-c", "other"]);
        let tested = commit(&w.wt, "other.txt");

        let why = advance_refusal(&w, &tested);
        assert!(why.contains("not its recorded branch"), "{why}");
        let why = land_rebase(&hard(&w), &w.row(), RUN_BRANCH).unwrap_err();
        assert!(why.to_string().contains("not its recorded branch"));
    }

    #[cfg(unix)]
    #[test]
    fn land_rebase_refuses_uncommitted_changes() {
        let w = World::new("true");
        std::fs::write(w.wt.join("feature.txt"), "changed\n").unwrap();

        let why = land_rebase(&hard(&w), &w.row(), RUN_BRANCH).unwrap_err();

        assert!(why.to_string().contains("uncommitted changes"), "{why}");
    }

    #[cfg(unix)]
    #[test]
    fn land_rebase_stops_on_a_conflict_and_abort_gives_the_old_tip() {
        let w = World::new("true");
        let tip = w.head();
        conflicting_commit(&w);

        let stopped = land_rebase(&hard(&w), &w.row(), RUN_BRANCH).unwrap();

        assert_eq!(stopped, Rebased::Conflict(vec!["feature.txt".into()]));
        assert_eq!(rebase_abort(&hard(&w), &w.row()).unwrap(), tip);
        assert_eq!(w.head(), tip);
        assert_eq!(git(&w.wt, &["status", "--porcelain"]), "");
    }

    #[cfg(unix)]
    fn conflicting_commit(w: &World) {
        git(&w.root, &["switch", "--quiet", RUN_BRANCH]);
        std::fs::write(w.root.join("feature.txt"), "other text\n").unwrap();
        git(&w.root, &["add", "feature.txt"]);
        git(&w.root, &["commit", "--quiet", "-m", "other"]);
    }

    #[cfg(unix)]
    fn stale_world() -> (World, WorktreeRow, PathBuf) {
        let w = World::shaped(|_| {});
        w.remove_feature_commit();
        let other = w._tmp.path().canonicalize().unwrap().join("other");
        git(
            &w.root,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "other",
                &other.to_string_lossy(),
            ],
        );
        std::fs::remove_dir_all(&other).unwrap();
        std::fs::remove_dir_all(&w.wt).unwrap();
        let row = w.row();
        (w, row, other)
    }

    #[cfg(unix)]
    fn listed(w: &World, dir: &Path) -> bool {
        git(&w.root, &["worktree", "list", "--porcelain"])
            .lines()
            .any(|l| l == format!("worktree {}", dir.display()))
    }

    #[cfg(unix)]
    #[test]
    fn fu_a25_cleanup_removes_the_stale_entry_of_a_gone_folder_and_its_branch() {
        let (w, row, other) = stale_world();

        let o = remove(&w.store, &w.tools.git, &row, RUN_BRANCH, None).unwrap();

        assert_eq!(o.status, StepStatus::Passed, "{o:?}");
        assert!(!listed(&w, &w.wt));
        assert!(!w.tools.git.branch_exists(&w.root, &row.branch));
        assert!(listed(&w, &other), "another missing worktree stays");
    }

    #[cfg(unix)]
    #[test]
    fn fu_a25_a_locked_stale_entry_fails_cleanup_and_the_retry_removes_it_once_unlocked() {
        let (mut w, row, _) = stale_world();
        git(&w.root, &["worktree", "lock", &row.path]);

        let o = remove(&w.store, &w.tools.git, &row, RUN_BRANCH, None).unwrap();

        assert_eq!(o.status, StepStatus::Failed, "{o:?}");
        assert!(o.note.contains("git worktree remove:"), "{o:?}");
        assert!(listed(&w, &w.wt), "a locked worktree is never forced");
        git(&w.root, &["worktree", "unlock", &row.path]);
        let retried = retry_cleanup(&mut w.store, &w.tools.git).unwrap();
        assert_eq!(retried.len(), 1);
        assert_eq!(retried[0].1.status, StepStatus::Passed, "{retried:?}");
        assert!(!w.tools.git.branch_exists(&w.root, &row.branch));
    }

    #[cfg(unix)]
    #[test]
    fn fu_a25_finish_after_the_watchdog_cleaned_the_worktree_completes() {
        let mut w = World::new("true");
        w.set_steps(&[StepName::Land, StepName::Cleanup]);
        let row = w.row();
        git(&w.root, &["worktree", "lock", &row.path]);
        let r = w.finish();
        assert_eq!(r.stopped_at.as_deref(), Some("cleanup"), "{r:?}");
        git(&w.root, &["worktree", "unlock", &row.path]);
        let retried = retry_cleanup(&mut w.store, &w.tools.git).unwrap();
        assert_eq!(retried[0].1.status, StepStatus::Passed, "{retried:?}");

        let r = finish::finish(&mut w.store, &w.tools, &w.worker).unwrap();

        assert!(r.complete, "{r:?}");
        let cleanup = r.steps.iter().find(|s| s.name == "cleanup").unwrap();
        assert_eq!(cleanup.status, "passed", "{cleanup:?}");
    }

    #[cfg(unix)]
    #[test]
    fn a_landed_worktree_is_not_landed_again() {
        let w = World::new("true");
        let head = w.head();
        advance(&w, &head).unwrap();

        let why = advance(&w, &head).unwrap_err();

        assert!(why.to_string().contains("is landed"), "{why}");
        let why = land_rebase(&hard(&w), &w.row(), RUN_BRANCH).unwrap_err();
        assert!(why.to_string().contains("is landed"), "{why}");
    }

    #[test]
    fn a_land_that_waits_names_the_holder() {
        let dir = tempfile::tempdir().unwrap();
        let every = Duration::from_millis(50);
        let take = |holder: &str, timeout: Duration, notice: &mut dyn FnMut(&str)| {
            let stale = Duration::from_secs(3600);
            take_lock(dir.path(), "land-x", holder, stale, every, timeout, |h| {
                notice(h);
                Ok(())
            })
        };
        let mut held = Some(take("T-3 of w1 (PID 7)", every, &mut |_| {}).unwrap());
        let mut seen = Vec::new();
        let r = take("T-4 of w2 (PID 8)", Duration::ZERO, &mut |h| {
            seen.push(h.to_string())
        });
        assert!(r.is_err(), "the lock is held");
        assert!(seen.is_empty(), "{seen:?}");
        let g = take("T-4 of w2 (PID 8)", Duration::from_secs(600), &mut |h| {
            seen.push(h.to_string());
            if seen.len() == 2 {
                held = None;
            }
        })
        .unwrap();
        assert_eq!(seen, vec!["T-3 of w1 (PID 7)"; 2], "1 line per wait");
        assert!(held.is_none());
        assert_eq!(
            std::fs::read_to_string(g.path().join("holder")).unwrap(),
            "T-4 of w2 (PID 8)\n"
        );
    }
}
