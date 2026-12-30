use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use anyhow::{bail, Context, Result};

use super::group::Part;
use super::land::require_no_rebase;
use super::reuse::{EarlierRun, Judged};
use super::{Ctx, Outcome};
use crate::harness::pane_check::CheckCommand;
use crate::messaging::broker;
use crate::taskledger::evidence;
use crate::taskledger::git::Git;
use crate::taskledger::model::StepName;
use crate::taskledger::tasks::Task;

pub const CHECK_TIMEOUT: Duration = Duration::from_secs(20 * 60);

pub const MAX_CHECK_TIMEOUT: Duration = Duration::from_secs(24 * 60 * 60);

const REAP_WAIT: Duration = Duration::from_secs(5);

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
    evidence::write_log(&path, &format!("{}\n", timeout.as_secs()))?;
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

#[derive(Debug)]
pub(super) enum CheckResult {
    Green(Option<EarlierRun>),
    Red(Checked, String),
}

impl CheckResult {
    pub(super) fn is_green(&self) -> bool {
        matches!(self, CheckResult::Green(_))
    }
}

fn run_check(
    mut cmd: CheckCommand,
    dir: &Path,
    command: &str,
    log: &Path,
    timeout: Duration,
) -> Result<Checked> {
    use std::io::Write;
    let mut file = evidence::create_log(log)?;
    writeln!(file, "$ {command}\n# in {}", dir.display())?;
    cmd.current_dir(dir)
        .stdin(std::process::Stdio::null())
        .stdout(file.try_clone()?)
        .stderr(file.try_clone()?);
    crate::runtime::process::scrub_child_env(&mut cmd);
    for key in broker::PANE_ENV {
        cmd.env_remove(key);
    }
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut *cmd, 0);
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

pub(super) fn check_command<'a>(cx: &'a Ctx<'_>) -> Result<Option<&'a str>> {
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

pub(super) fn step_timeout(cx: &Ctx<'_>) -> Duration {
    let of = |task: &Task| check_timeout(&cx.tools.evidence_root, &task.task_id);
    match &cx.part {
        Part::Close(members) => members.iter().map(|m| of(&m.task)).sum(),
        Part::Alone | Part::Member(_) => of(cx.task),
    }
}

fn check_process(cx: &Ctx<'_>, dir: &Path, command: &str, sandboxed: bool) -> Result<CheckCommand> {
    let mut cmd = Command::new(&cx.tools.shell);
    cmd.arg("-c").arg(command);
    if sandboxed {
        return cx.tools.codex.command(cx.worker, dir, &cmd);
    }
    Ok(cmd.into())
}

pub(super) fn check_in(cx: &Ctx<'_>, dir: &Path, log: &Path) -> Result<CheckResult> {
    let Some(cmd) = check_command(cx)? else {
        return Ok(CheckResult::Green(None));
    };
    let timeout = step_timeout(cx);
    let sandboxed = cx.tools.codex.runs(cx.worker);
    let process = check_process(cx, dir, cmd, sandboxed)?;
    let judged = judged_code(cx, dir, &process);
    if let Some(earlier) = judged.as_ref().and_then(|code| cx.passed_check.on(code)) {
        return Ok(CheckResult::Green(Some(earlier)));
    }
    cx.passed_check.forget(&cx.evidence_dir)?;
    let checked = run_check(process, dir, cmd, log, timeout)?;
    let why = match checked {
        Checked::Passed => {
            if let Some(code) = judged {
                cx.passed_check.remember(&code, log, &cx.evidence_dir)?;
            }
            return Ok(CheckResult::Green(None));
        }
        Checked::Failed if sandboxed => format!(
            "`{cmd}` failed in the codex sandbox, which lets it write only {} and {}; read {}{}",
            dir.display(),
            cx.tools.codex.open_folders(),
            log.display(),
            refused_socket_note(cfg!(target_os = "linux"), &std::fs::read(log)?)
        ),
        Checked::Failed => format!("`{cmd}` failed; read {}", log.display()),
        Checked::TimedOut(t) => format!(
            "`{cmd}` timed out after {} s and was killed; read {}",
            t.as_secs(),
            log.display()
        ),
    };
    Ok(CheckResult::Red(checked, why))
}

fn judged_code(cx: &Ctx<'_>, dir: &Path, check: &Command) -> Option<Judged> {
    cx.worktree.as_ref()?;
    Judged::of(&cx.tools.git, dir, check, cx.tools.codex.pane.as_ref()).ok()
}

fn refused_socket_note(on_linux: bool, log: &[u8]) -> &'static str {
    let log = String::from_utf8_lossy(log);
    let refused = ["Operation not permitted", "EPERM"]
        .iter()
        .any(|error| log.contains(error));
    if on_linux && refused {
        ". The log has `Operation not permitted`: on Linux the codex sandbox refuses every \
         Unix socket, also one below TMPDIR"
    } else {
        ""
    }
}

pub(super) fn require_clean(git: &Git, dir: &Path, shared: bool) -> Result<()> {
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
    let runs_in_the_main_checkout =
        cx.worktree.is_none() && cx.task.declares_no_worktree() && name == StepName::Check;
    if let Some(o) = cx.without_worktree().filter(|_| !runs_in_the_main_checkout) {
        return Ok(o);
    }
    let cmd = match checked_command(cx) {
        Ok(cmd) => cmd,
        Err(outcome) => return Ok(*outcome),
    };
    if cx.tools.broker.is_some() {
        require_no_rebase(&cx.tools.git, &cx.dir)?;
    }
    if !runs_in_the_main_checkout {
        require_clean(&cx.tools.git, &cx.dir, !cx.task.uses_worktree())?;
    }
    let log = cx
        .evidence_dir
        .join(format!("{}-{}.log", cx.seq, name.as_str()));
    let tree = cx.tools.git.tree(&cx.dir).ok();
    if name == StepName::Recheck {
        cx.passed_check
            .take_from_an_earlier_finish(&cx.evidence_dir);
    }
    let result = check_in(cx, &cx.dir, &log)?;
    Ok(check_outcome(cmd, log, result).judged(tree))
}

pub(super) fn checked_command<'a>(cx: &'a Ctx<'_>) -> std::result::Result<&'a str, Box<Outcome>> {
    let outcome = match check_command(cx) {
        Ok(Some(cmd)) => return Ok(cmd),
        Ok(None) => Outcome::not_applicable("the ticket says `**Check:** none`"),
        Err(e) => Outcome::fail("no check", None, &format!("{e:#}")),
    };
    Err(Box::new(outcome))
}

pub(super) fn check_outcome(cmd: &str, log: PathBuf, result: CheckResult) -> Outcome {
    let (checked, why) = match result {
        CheckResult::Red(checked, why) => (checked, why),
        CheckResult::Green(None) => {
            return Outcome::pass("exit 0", Some(log), &format!("`{cmd}` passed"));
        }
        CheckResult::Green(Some(earlier)) => {
            let note = format!("`{cmd}` {earlier}, so it did not run again");
            return Outcome::pass(&earlier.to_string(), Some(earlier.log), &note);
        }
    };
    let verdict = match checked {
        Checked::TimedOut(_) => "timed out",
        _ => "red",
    };
    Outcome::fail(verdict, Some(log), &format!("{why}; fix it"))
}

#[cfg(test)]
mod tests;
