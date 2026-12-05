use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};

use super::cooldown::{self, Packument, Verdict};
use super::HarnessKind;
use crate::fsx::{DirLock, FsxError, PRIVATE_FILE};
use crate::routing::quota_probe::probe_version;
use crate::runtime::{process, RuntimeContext};

pub const ORDER: [HarnessKind; 6] = [
    HarnessKind::Claude,
    HarnessKind::Codex,
    HarnessKind::OpenCode,
    HarnessKind::Antigravity,
    HarnessKind::Pi,
    HarnessKind::Prime,
];

const REASON_MAX: usize = 200;

pub const FRESH_FOR: chrono::TimeDelta = chrono::TimeDelta::hours(24);

const LOCK_STALE: Duration = Duration::from_secs(3600);

const MAX_TIMEOUT: Duration = Duration::from_secs(1800);

const _: () = assert!(MAX_TIMEOUT.as_secs() < LOCK_STALE.as_secs());

const LOG_TAIL: u64 = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    NotInstalled,
    Updated {
        before: Option<String>,
        after: Option<String>,
    },
    Cooldown {
        version: String,
        age: chrono::TimeDelta,
        days: u32,
    },
    NoReleaseDates {
        days: u32,
    },
    Failed {
        reason: String,
    },
    Busy,
    Fresh {
        checked_at: chrono::DateTime<chrono::Utc>,
    },
    Detached {
        after: Duration,
    },
}

pub type ReleaseLookup<'a> = dyn Fn(&str) -> Result<Packument, String> + Sync + 'a;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateResult {
    pub harness: HarnessKind,
    pub bin: Option<PathBuf>,
    pub outcome: Outcome,
}

impl UpdateResult {
    pub fn failed(&self) -> bool {
        matches!(self.outcome, Outcome::Failed { .. })
    }

    pub fn is_note(&self) -> bool {
        matches!(
            self.outcome,
            Outcome::Failed { .. } | Outcome::Detached { .. }
        )
    }

    pub fn unfinished(&self) -> bool {
        self.is_note() || self.outcome == Outcome::Busy
    }
}

pub fn update_args(kind: HarnessKind) -> Option<&'static [&'static str]> {
    match kind {
        HarnessKind::Claude => Some(&["update"]),
        HarnessKind::Codex => Some(&["update"]),
        HarnessKind::OpenCode => Some(&["upgrade"]),
        HarnessKind::Antigravity => Some(&["update"]),
        HarnessKind::Pi => Some(&["update", "--self"]),
        HarnessKind::Prime => Some(&["update"]),
        HarnessKind::None => None,
    }
}

pub fn update_all(
    ctx: &RuntimeContext,
    harnesses: &[HarnessKind],
    releases: &ReleaseLookup<'_>,
    skip_fresh: bool,
) -> Vec<UpdateResult> {
    let timeout = ctx.settings.update_timeout.min(MAX_TIMEOUT);
    let wanted: Vec<HarnessKind> = ORDER
        .iter()
        .copied()
        .filter(|k| harnesses.contains(k))
        .collect();
    std::thread::scope(|s| {
        let handles: Vec<_> = wanted
            .iter()
            .map(|&kind| {
                (
                    kind,
                    s.spawn(move || update_one(ctx, kind, timeout, releases, skip_fresh)),
                )
            })
            .collect();
        handles
            .into_iter()
            .map(|(kind, handle)| {
                handle.join().unwrap_or_else(|_| UpdateResult {
                    harness: kind,
                    bin: None,
                    outcome: Outcome::Failed {
                        reason: "the updater thread panicked".into(),
                    },
                })
            })
            .collect()
    })
}

fn update_one(
    ctx: &RuntimeContext,
    kind: HarnessKind,
    timeout: Duration,
    releases: &ReleaseLookup<'_>,
    skip_fresh: bool,
) -> UpdateResult {
    let Some((args, bin)) = updater(ctx, kind) else {
        return UpdateResult {
            harness: kind,
            bin: None,
            outcome: Outcome::NotInstalled,
        };
    };
    let job = Job {
        kind,
        bin: &bin,
        args,
        timeout,
    };
    let outcome = locked_update(ctx, &job, releases, skip_fresh);
    UpdateResult {
        harness: kind,
        bin: Some(bin),
        outcome,
    }
}

fn updater(ctx: &RuntimeContext, kind: HarnessKind) -> Option<(&'static [&'static str], PathBuf)> {
    let args = update_args(kind)?;
    let launched = kind.binary(&ctx.bins.harness)?;
    Some((args, process::resolve(ctx, &update_bin(kind, &launched))?))
}

struct Job<'a> {
    kind: HarnessKind,
    bin: &'a Path,
    args: &'a [&'a str],
    timeout: Duration,
}

fn locked_update(
    ctx: &RuntimeContext,
    job: &Job<'_>,
    releases: &ReleaseLookup<'_>,
    skip_fresh: bool,
) -> Outcome {
    let files = UpdateFiles {
        dir: ctx.paths.default_state_root.join("update"),
        name: job.kind.as_str(),
    };
    let _lock = match DirLock::acquire(&files.dir, files.name, LOCK_STALE, Duration::ZERO) {
        Ok(guard) => guard,
        Err(FsxError::LockTimeout { .. }) => return Outcome::Busy,
        Err(e) => {
            return Outcome::Failed {
                reason: cut(&format!("update lock: {e}")),
            }
        }
    };
    let now = crate::clock::now();
    if files.settle_running(now) {
        return Outcome::Busy;
    }
    if let Some(checked_at) = skip_fresh.then(|| files.checked_within(now)).flatten() {
        return Outcome::Fresh { checked_at };
    }
    let days = ctx.settings.update_cooldown_days;
    if days > 0 {
        if let Some(held) = hold(job.kind, now, days, releases) {
            return held;
        }
    }
    let before = probe_version(job.bin).version();
    let mut cmd = Command::new(job.bin);
    cmd.args(job.args);
    if days > 0 {
        cmd.envs(cooldown::child_env(now, days));
    }
    match run_updater(cmd, job.timeout, &files, now) {
        Ran::Done => {
            files.clear_running();
            files.set_checked(now);
            Outcome::Updated {
                before,
                after: probe_version(job.bin).version(),
            }
        }
        Ran::Detached => Outcome::Detached { after: job.timeout },
        Ran::Failed(reason) => {
            files.clear_running();
            Outcome::Failed { reason }
        }
    }
}

struct UpdateFiles {
    dir: PathBuf,
    name: &'static str,
}

struct RunningMark {
    pid: u32,
    started: Option<u64>,
    at: chrono::DateTime<chrono::Utc>,
}

impl RunningMark {
    fn alive(&self) -> bool {
        #[cfg(unix)]
        if let Some(started) = self.started {
            return crate::procid::is_same_group(self.pid, started);
        }
        crate::procid::alive(self.pid, self.started)
    }
}

impl UpdateFiles {
    fn file(&self, suffix: &str) -> PathBuf {
        self.dir.join(format!("{}.{suffix}", self.name))
    }

    fn checked_within(
        &self,
        now: chrono::DateTime<chrono::Utc>,
    ) -> Option<chrono::DateTime<chrono::Utc>> {
        let at = crate::clock::parse(&self.read_mark("checked")?)?;
        (at <= now && now - at < FRESH_FOR).then_some(at)
    }

    fn set_checked(&self, at: chrono::DateTime<chrono::Utc>) {
        let stamp = crate::clock::stamp(at);
        if let Err(e) =
            crate::fsx::write_atomic(&self.file("checked"), stamp.as_bytes(), PRIVATE_FILE)
        {
            eprintln!("horch: NOTE: update: {}: {e}", self.name);
        }
    }

    fn read_mark(&self, suffix: &str) -> Option<String> {
        crate::fsx::read_regular_bounded(&self.file(suffix))
            .ok()
            .flatten()
    }

    fn running(&self) -> Option<RunningMark> {
        let text = self.read_mark("running")?;
        let mut words = text.split_whitespace();
        let pid = words.next()?.parse().ok()?;
        let started = words.next()?.parse().ok();
        let at = crate::clock::parse(words.next()?)?;
        Some(RunningMark { pid, started, at })
    }

    fn settle_running(&self, now: chrono::DateTime<chrono::Utc>) -> bool {
        let Some(mark) = self.running() else {
            self.clear_running();
            return false;
        };
        let age = (now - mark.at).to_std().ok();
        let recent = age.is_some_and(|a| a < LOCK_STALE);
        if mark.alive() && recent {
            return true;
        }
        if mark.alive() {
            eprintln!(
                "horch: NOTE: update: {}: updater {} runs since {}; it no longer blocks updates. Its output is in {}",
                self.name,
                mark.pid,
                crate::clock::stamp(mark.at),
                self.file("stderr.log").display()
            );
        }
        self.clear_running();
        if mark.at <= now {
            self.set_checked(mark.at);
        }
        false
    }

    fn set_running(&self, pid: u32, now: chrono::DateTime<chrono::Utc>) -> crate::fsx::Result<()> {
        let started =
            crate::procid::start_time(pid).map_or_else(|| "-".to_string(), |t| t.to_string());
        let text = format!("{pid} {started} {}\n", crate::clock::stamp(now));
        crate::fsx::write_atomic(&self.file("running"), text.as_bytes(), PRIVATE_FILE)
    }

    fn clear_running(&self) {
        let _ = std::fs::remove_file(self.file("running"));
    }

    fn new_log(&self, suffix: &str) -> std::io::Result<std::fs::File> {
        let path = self.file(suffix);
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let mut options = std::fs::OpenOptions::new();
        options.read(true).write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, PRIVATE_FILE);
        options.open(path)
    }
}

fn log_tail(file: &mut std::fs::File) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let _ = file.seek(SeekFrom::Start(len.saturating_sub(LOG_TAIL)));
    let mut bytes = Vec::new();
    let _ = file.take(LOG_TAIL).read_to_end(&mut bytes);
    String::from_utf8_lossy(&bytes).into_owned()
}

pub fn hold(
    kind: HarnessKind,
    now: chrono::DateTime<chrono::Utc>,
    days: u32,
    releases: &ReleaseLookup<'_>,
) -> Option<Outcome> {
    let Some(package) = cooldown::npm_package(kind) else {
        return Some(Outcome::NoReleaseDates { days });
    };
    match releases(package) {
        Err(e) => Some(Outcome::Failed {
            reason: cut(&format!("release date check: {e}")),
        }),
        Ok(doc) => judged(&doc, now, days),
    }
}

fn judged(doc: &Packument, now: chrono::DateTime<chrono::Utc>, days: u32) -> Option<Outcome> {
    match cooldown::judge(doc, now, days) {
        Verdict::Clear => None,
        Verdict::TooNew { version, age } => Some(Outcome::Cooldown { version, age, days }),
        Verdict::Unknown { reason } => Some(Outcome::Failed {
            reason: cut(&format!("release date check: {reason}")),
        }),
    }
}

pub fn update_bin(kind: HarnessKind, launched: &Path) -> PathBuf {
    let is_cpx = launched.file_stem().is_some_and(|s| s == "cpx");
    if kind == HarnessKind::Claude && is_cpx {
        PathBuf::from("claude")
    } else {
        launched.to_path_buf()
    }
}

enum Ran {
    Done,
    Detached,
    Failed(String),
}

fn run_updater(
    mut cmd: Command,
    timeout: Duration,
    files: &UpdateFiles,
    now: chrono::DateTime<chrono::Utc>,
) -> Ran {
    process::scrub_child_env(&mut cmd);
    let name = cmd.get_program().to_string_lossy().into_owned();
    match start_updater(cmd, files, now, &name) {
        Ok((mut child, mut tails)) => wait_or_kill(&mut child, &name, timeout, &mut tails),
        Err(reason) => Ran::Failed(reason),
    }
}

fn start_updater(
    mut cmd: Command,
    files: &UpdateFiles,
    now: chrono::DateTime<chrono::Utc>,
    name: &str,
) -> Result<(Child, LogPair), String> {
    let (logs, tails) = open_logs(files).map_err(|e| cut(&format!("{name} log: {e}")))?;
    cmd.stdin(Stdio::null()).stdout(logs.0).stderr(logs.1);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let mut child = cmd
        .spawn()
        .map_err(|e| cut(&format!("{name} did not start: {e}")))?;
    if let Err(e) = files.set_running(child.id(), now) {
        stop_group(&mut child);
        return Err(cut(&format!("{name} could not be marked as running: {e}")));
    }
    Ok((child, tails))
}

fn open_logs(files: &UpdateFiles) -> std::io::Result<(LogPair, LogPair)> {
    let (out, err) = (files.new_log("stdout.log"), files.new_log("stderr.log"));
    let (out, err) = (out?, err?);
    let tails = (out.try_clone()?, err.try_clone()?);
    Ok(((out, err), tails))
}

type LogPair = (std::fs::File, std::fs::File);

fn wait_or_kill(child: &mut Child, name: &str, timeout: Duration, tails: &mut LogPair) -> Ran {
    let deadline = Instant::now() + timeout;
    match process::wait_until(child, deadline, Duration::from_millis(50)) {
        Ok(Some(status)) => finished(status, name, tails),
        Ok(None) => Ran::Detached,
        Err(e) => {
            stop_group(child);
            Ran::Failed(cut(&format!("waiting for {name}: {e}")))
        }
    }
}

fn finished(status: ExitStatus, name: &str, tails: &mut LogPair) -> Ran {
    if status.success() {
        return Ran::Done;
    }
    Ran::Failed(
        reason_line(&log_tail(&mut tails.1))
            .or_else(|| reason_line(&log_tail(&mut tails.0)))
            .unwrap_or_else(|| exited(name, status)),
    )
}

fn stop_group(child: &mut Child) {
    crate::runtime::process::kill_group(child);
    let _ = child.wait();
}

fn exited(name: &str, status: ExitStatus) -> String {
    match status.code() {
        Some(code) => format!("{name} exited {code}"),
        None => format!("{name} exited on a signal"),
    }
}

pub fn reason_line(text: &str) -> Option<String> {
    let plain = strip_ansi(text);
    plain
        .split(['\n', '\r'])
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .map(cut)
}

fn cut(line: &str) -> String {
    match line.char_indices().nth(REASON_MAX) {
        Some((at, _)) => line[..at].to_string(),
        None => line.to_string(),
    }
}

pub fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            match chars.next() {
                Some('[') => skip_csi(&mut chars),
                Some(']') => skip_osc(&mut chars),
                _ => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn skip_csi(chars: &mut impl Iterator<Item = char>) {
    for c in chars {
        if ('@'..='~').contains(&c) {
            break;
        }
    }
}

fn skip_osc(chars: &mut std::iter::Peekable<impl Iterator<Item = char>>) {
    while let Some(c) = chars.next() {
        if c == '\u{7}' || (c == '\u{1b}' && chars.next_if_eq(&'\\').is_some()) {
            break;
        }
    }
}

pub fn run_herdr_update(ctx: &RuntimeContext) -> Result<ExitStatus> {
    let bin = &ctx.bins.harness.herdr;
    let mut cmd = Command::new(bin);
    cmd.arg("update");
    process::scrub_child_env(&mut cmd);
    cmd.stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .with_context(|| format!("running {} update", bin.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arc_33_strip_ansi_removes_csi_osc_and_short_escapes() {
        assert_eq!(strip_ansi("\u{1b}[31mred\u{1b}[0m"), "red");
        assert_eq!(strip_ansi("\u{1b}[2K\u{1b}[1Gdone"), "done");
        assert_eq!(strip_ansi("\u{1b}[?25lhidden\u{1b}[?25h"), "hidden");
        assert_eq!(strip_ansi("\u{1b}]0;title\u{7}text"), "text");
        assert_eq!(strip_ansi("\u{1b}]8;;url\u{1b}\\link"), "link");
        assert_eq!(strip_ansi("\u{1b}7saved\u{1b}8"), "saved");
        assert_eq!(strip_ansi("plain ü text"), "plain ü text");
    }

    #[test]
    fn strip_ansi_drops_an_unterminated_escape_to_the_end() {
        assert_eq!(strip_ansi("a\u{1b}"), "a");
        assert_eq!(strip_ansi("a\u{1b}[31"), "a");
        assert_eq!(strip_ansi("a\u{1b}]0;title"), "a");
        assert_eq!(strip_ansi("\u{1b}]0;ti\u{1b}tle\u{7}b"), "b");
        assert_eq!(strip_ansi("\u{1b}]0;t\u{1b}\\b\u{1b}[1;2Hc"), "bc");
    }

    #[test]
    fn arc_33_the_reason_is_the_last_plain_line_cut_to_200_characters() {
        let spinner = "\u{1b}[?25l⠋ Upgrading\r\u{1b}[2K⠙ Upgrading\r\u{1b}[2K\
                       \u{1b}[31mError: network down\u{1b}[0m\n\n  \n";
        assert_eq!(reason_line(spinner).as_deref(), Some("Error: network down"));
        assert_eq!(reason_line("first\nlast\n").as_deref(), Some("last"));
        assert_eq!(reason_line(" \n\u{1b}[0m\n"), None);
        assert_eq!(reason_line(""), None);

        let long = "é".repeat(250);
        let reason = reason_line(&long).unwrap();
        assert_eq!(reason.chars().count(), 200);
    }

    fn packument(latest: &str, published: &str) -> Packument {
        serde_json::from_value(serde_json::json!({
            "dist-tags": {"latest": latest},
            "time": {latest: published},
        }))
        .unwrap()
    }

    #[test]
    fn arc_36_hold_keeps_back_a_young_or_undated_release() {
        let now = chrono::DateTime::parse_from_rfc3339("2026-10-27T00:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        let old = |_: &str| -> Result<Packument, String> {
            Ok(packument("2.0.0", "2026-10-01T00:00:00Z"))
        };
        let young = |_: &str| -> Result<Packument, String> {
            Ok(packument("2.1.0", "2026-10-25T00:00:00Z"))
        };
        let down = |_: &str| -> Result<Packument, String> { Err("network down".into()) };
        let asked = std::sync::Mutex::new(Vec::new());
        let record = |p: &str| -> Result<Packument, String> {
            asked.lock().unwrap().push(p.to_string());
            Ok(packument("2.0.0", "2026-10-01T00:00:00Z"))
        };

        assert_eq!(hold(HarnessKind::Claude, now, 7, &old), None);
        assert_eq!(
            hold(HarnessKind::Codex, now, 7, &young),
            Some(Outcome::Cooldown {
                version: "2.1.0".into(),
                age: chrono::TimeDelta::days(2),
                days: 7,
            })
        );
        assert_eq!(
            hold(HarnessKind::Pi, now, 7, &down),
            Some(Outcome::Failed {
                reason: "release date check: network down".into()
            })
        );
        assert_eq!(
            hold(HarnessKind::Antigravity, now, 7, &record),
            Some(Outcome::NoReleaseDates { days: 7 })
        );
        assert_eq!(
            hold(HarnessKind::Prime, now, 7, &record),
            Some(Outcome::NoReleaseDates { days: 7 })
        );
        assert!(asked.lock().unwrap().is_empty());
        assert_eq!(hold(HarnessKind::OpenCode, now, 7, &record), None);
        assert_eq!(*asked.lock().unwrap(), ["opencode-ai"]);
    }

    #[cfg(unix)]
    struct FakeUpdater {
        dir: tempfile::TempDir,
        ctx: RuntimeContext,
    }

    #[cfg(unix)]
    impl FakeUpdater {
        fn new(sleep: u32, exit: u8, timeout_ms: u64) -> Self {
            Self::with_wait(&format!("sleep {sleep}"), exit, timeout_ms)
        }

        fn gated(timeout_ms: u64) -> Self {
            Self::with_wait(
                "while [ ! -e \"$(dirname \"$0\")/release\" ]; do sleep 0.05; done",
                0,
                timeout_ms,
            )
        }

        fn with_wait(wait: &str, exit: u8, timeout_ms: u64) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let bin = dir.path().join("codex");
            let runs = dir.path().join("runs");
            let finished = dir.path().join("finished");
            let script = format!(
                "#!/bin/sh\ncase \"$1\" in --version) echo 'codex 1.0';; \
                 *) echo $$ >> '{}'; {wait}; echo $$ >> '{}'; exit {exit};; esac\n",
                runs.display(),
                finished.display()
            );
            let warm = crate::test_support::write_warmed(&bin, &script, &["--version"]);
            assert!(warm.status.success());
            let env = crate::runtime::context::MapEnv::new(dir.path())
                .with(
                    "HORCH_STATE_DIR",
                    &dir.path().join("state").to_string_lossy(),
                )
                .with("HOME", &dir.path().join("home").to_string_lossy())
                .with("HORCH_CODEX_BIN", &bin.to_string_lossy())
                .with("HORCH_UPDATE_COOLDOWN_DAYS", "0")
                .with("HORCH_UPDATE_TIMEOUT_MS", &timeout_ms.to_string());
            let ctx = RuntimeContext::from_env(&env).unwrap();
            FakeUpdater { dir, ctx }
        }

        fn runs(&self) -> Vec<u32> {
            std::fs::read_to_string(self.dir.path().join("runs"))
                .unwrap_or_default()
                .lines()
                .map(|l| l.trim().parse().unwrap())
                .collect()
        }

        fn update(&self, skip_fresh: bool) -> Outcome {
            let none = |_: &str| -> Result<Packument, String> { Err("unused".into()) };
            let mut results = update_all(&self.ctx, &[HarnessKind::Codex], &none, skip_fresh);
            assert_eq!(results.len(), 1);
            results.remove(0).outcome
        }

        fn live_updaters(&self) -> Vec<u32> {
            let out = Command::new("pgrep")
                .arg("-f")
                .arg(self.dir.path().join("codex"))
                .output()
                .unwrap();
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter_map(|l| l.trim().parse().ok())
                .collect()
        }

        fn file(&self, suffix: &str) -> PathBuf {
            self.dir
                .path()
                .join("home/.local/state/horch/update")
                .join(format!("codex.{suffix}"))
        }

        fn mark_running(&self, pid: u32, started: Option<u64>, at: chrono::DateTime<chrono::Utc>) {
            std::fs::create_dir_all(self.dir.path().join("home/.local/state/horch/update"))
                .unwrap();
            let started = started.map_or_else(|| "-".to_string(), |t| t.to_string());
            let text = format!("{pid} {started} {}\n", crate::clock::stamp(at));
            std::fs::write(self.file("running"), text).unwrap();
        }
    }

    #[cfg(unix)]
    struct StopGroupOnDrop(u32);

    #[cfg(unix)]
    impl Drop for StopGroupOnDrop {
        fn drop(&mut self) {
            // SAFETY: plain syscall on a group this test started; a group
            // that has ended answers ESRCH, which is fine here.
            unsafe {
                libc::killpg(self.0 as libc::pid_t, libc::SIGKILL);
            }
        }
    }

    #[cfg(unix)]
    fn sleeper() -> (std::process::Child, StopGroupOnDrop) {
        let mut cmd = Command::new("sleep");
        cmd.arg("60");
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
        let child = cmd.spawn().unwrap();
        let guard = StopGroupOnDrop(child.id());
        (child, guard)
    }

    #[cfg(unix)]
    #[test]
    fn mut_09_a_harness_updater_never_sees_the_anthropic_key() {
        let dir = tempfile::tempdir().unwrap();
        let files = UpdateFiles {
            dir: dir.path().to_path_buf(),
            name: "codex",
        };
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "printf %s \"${ANTHROPIC_API_KEY-unset}\""])
            .env("ANTHROPIC_API_KEY", "fake-key");
        let ran = run_updater(cmd, Duration::from_secs(600), &files, crate::clock::now());
        assert!(matches!(ran, Ran::Done));
        assert_eq!(
            std::fs::read_to_string(files.file("stdout.log")).unwrap(),
            "unset"
        );
    }

    #[cfg(unix)]
    #[test]
    fn arc_33_concurrent_updates_run_the_updater_once_and_the_second_skips() {
        let fake = FakeUpdater::gated(20_000);
        let (tx, rx) = std::sync::mpsc::channel();
        let outcomes: Vec<Outcome> = std::thread::scope(|s| {
            for _ in 0..2 {
                let tx = tx.clone();
                let fake = &fake;
                s.spawn(move || tx.send(fake.update(false)).unwrap());
            }
            let first = rx.recv().unwrap();
            std::fs::write(fake.dir.path().join("release"), "").unwrap();
            vec![first, rx.recv().unwrap()]
        });
        assert_eq!(fake.runs().len(), 1, "{outcomes:?}");
        assert_eq!(outcomes[0], Outcome::Busy, "{outcomes:?}");
        assert!(
            matches!(outcomes[1], Outcome::Updated { .. }),
            "{outcomes:?}"
        );
        assert!(
            !fake.file("running").exists(),
            "a finished run left its mark"
        );
    }

    #[cfg(unix)]
    #[test]
    fn arc_33_a_cli_updated_less_than_24_h_ago_is_not_run_again() {
        let fake = FakeUpdater::new(0, 0, 20_000);
        assert!(matches!(fake.update(true), Outcome::Updated { .. }));
        assert_eq!(fake.runs().len(), 1);
        assert!(fake.file("checked").is_file());

        let skipped = fake.update(true);
        assert!(matches!(skipped, Outcome::Fresh { .. }), "{skipped:?}");
        assert_eq!(fake.runs().len(), 1, "a fresh CLI ran again");

        assert!(matches!(fake.update(false), Outcome::Updated { .. }));
        assert_eq!(fake.runs().len(), 2);

        let now = chrono::Utc::now();
        for (stamp, why) in [
            (
                crate::clock::stamp(now - chrono::TimeDelta::hours(25)),
                "25 h ago",
            ),
            (
                crate::clock::stamp(now + chrono::TimeDelta::hours(1)),
                "in the future",
            ),
            ("garbage".to_string(), "unreadable"),
        ] {
            let runs = fake.runs().len();
            std::fs::write(fake.file("checked"), stamp).unwrap();
            assert!(
                matches!(fake.update(true), Outcome::Updated { .. }),
                "a stamp {why} skipped the CLI"
            );
            assert_eq!(fake.runs().len(), runs + 1, "{why}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn arc_33_a_failed_updater_writes_no_check_and_runs_again() {
        let fake = FakeUpdater::new(0, 1, 20_000);
        assert_eq!(
            fake.update(true),
            Outcome::Failed {
                reason: format!("{} exited 1", fake.dir.path().join("codex").display())
            }
        );
        assert!(matches!(fake.update(true), Outcome::Failed { .. }));
        assert_eq!(fake.runs().len(), 2);
        assert!(!fake.file("checked").exists());
        assert!(!fake.file("running").exists());
    }

    #[cfg(unix)]
    #[test]
    fn arc_33_an_updater_past_the_timeout_is_not_killed_and_not_waited_for() {
        let fake = FakeUpdater::new(30, 0, 500);
        let outcome = fake.update(false);
        let deadline = Instant::now() + Duration::from_secs(10);
        while fake.runs().is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        let runs = fake.runs();
        assert_eq!(runs.len(), 1);
        let _kill = StopGroupOnDrop(runs[0]);
        assert_eq!(
            outcome,
            Outcome::Detached {
                after: Duration::from_millis(500)
            }
        );
        assert!(
            crate::procid::alive(runs[0], None),
            "the updater was killed"
        );

        assert_eq!(fake.update(false), Outcome::Busy);
        assert_eq!(
            fake.runs().len(),
            1,
            "a second updater ran beside the first"
        );
    }

    #[cfg(unix)]
    #[test]
    fn arc_33_a_running_mark_blocks_only_a_live_recent_updater() {
        let fake = FakeUpdater::new(0, 0, 20_000);
        let now = chrono::Utc::now();
        let (live, _kill) = sleeper();
        let started = crate::procid::start_time(live.id());
        assert!(started.is_some(), "this host reads start times");

        fake.mark_running(live.id(), started, now);
        assert_eq!(fake.update(false), Outcome::Busy);
        assert!(fake.runs().is_empty());

        fake.mark_running(live.id(), started.map(|t| t + 1), now);
        assert!(matches!(fake.update(false), Outcome::Updated { .. }));
        assert_eq!(fake.runs().len(), 1);

        fake.mark_running(live.id(), started, now - chrono::TimeDelta::hours(2));
        assert!(matches!(fake.update(false), Outcome::Updated { .. }));
        assert_eq!(fake.runs().len(), 2);

        let mut ended = Command::new("true").spawn().unwrap();
        ended.wait().unwrap();
        let at = now - chrono::TimeDelta::hours(1);
        fake.mark_running(ended.id(), None, at);
        let outcome = fake.update(true);
        assert_eq!(
            outcome,
            Outcome::Fresh {
                checked_at: crate::clock::parse(&crate::clock::stamp(at)).unwrap()
            }
        );
        assert!(!fake.file("running").exists());
        assert_eq!(fake.runs().len(), 2);
    }

    #[test]
    fn arc_35_notes_and_unfinished_outcomes() {
        let cases = [
            (Outcome::NotInstalled, false, false),
            (
                Outcome::Updated {
                    before: None,
                    after: None,
                },
                false,
                false,
            ),
            (
                Outcome::Cooldown {
                    version: "1".into(),
                    age: chrono::TimeDelta::hours(1),
                    days: 7,
                },
                false,
                false,
            ),
            (Outcome::NoReleaseDates { days: 7 }, false, false),
            (
                Outcome::Fresh {
                    checked_at: chrono::Utc::now(),
                },
                false,
                false,
            ),
            (Outcome::Busy, false, true),
            (
                Outcome::Detached {
                    after: Duration::from_secs(1),
                },
                true,
                true,
            ),
            (Outcome::Failed { reason: "x".into() }, true, true),
        ];
        for (outcome, note, unfinished) in cases {
            let result = UpdateResult {
                harness: HarnessKind::Codex,
                bin: None,
                outcome: outcome.clone(),
            };
            assert_eq!(result.is_note(), note, "{outcome:?}");
            assert_eq!(result.unfinished(), unfinished, "{outcome:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn arc_33_an_updater_that_cannot_be_marked_is_stopped() {
        let fake = FakeUpdater::new(30, 0, 20_000);
        std::fs::create_dir_all(fake.file("running")).unwrap();
        let outcome = fake.update(false);
        let Outcome::Failed { reason } = &outcome else {
            panic!("{outcome:?}");
        };
        assert!(
            reason.contains("could not be marked as running"),
            "{reason}"
        );
        let deadline = Instant::now() + Duration::from_secs(1);
        let mut left = fake.live_updaters();
        while !left.is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
            left = fake.live_updaters();
        }
        let _stop: Vec<_> = left.iter().map(|&pid| StopGroupOnDrop(pid)).collect();
        assert!(left.is_empty(), "updater still runs: {left:?}");
        assert!(
            !fake.dir.path().join("finished").exists(),
            "horch waited for the updater to end"
        );
    }

    #[cfg(unix)]
    #[test]
    fn arc_33_a_scratch_state_root_shares_the_update_files() {
        let fake = FakeUpdater::new(0, 0, 20_000);
        assert!(matches!(fake.update(true), Outcome::Updated { .. }));
        let env = crate::runtime::context::MapEnv::new(fake.dir.path())
            .with(
                "HORCH_STATE_DIR",
                &fake.dir.path().join("scratch").to_string_lossy(),
            )
            .with("HOME", &fake.dir.path().join("home").to_string_lossy())
            .with(
                "HORCH_CODEX_BIN",
                &fake.dir.path().join("codex").to_string_lossy(),
            )
            .with("HORCH_UPDATE_COOLDOWN_DAYS", "0");
        let scratch = RuntimeContext::from_env(&env).unwrap();
        let none = |_: &str| -> Result<Packument, String> { Err("unused".into()) };
        let results = update_all(&scratch, &[HarnessKind::Codex], &none, true);
        assert!(
            matches!(results[0].outcome, Outcome::Fresh { .. }),
            "{:?}",
            results[0].outcome
        );
        assert_eq!(fake.runs().len(), 1, "the scratch fleet ran the updater");
        assert!(!fake.dir.path().join("scratch/update").exists());
    }

    #[cfg(unix)]
    #[test]
    fn arc_33_a_fifo_mark_is_ignored() {
        let fake = FakeUpdater::new(0, 0, 20_000);
        std::fs::create_dir_all(fake.dir.path().join("home/.local/state/horch/update")).unwrap();
        for suffix in ["running", "checked"] {
            let made = Command::new("mkfifo")
                .arg(fake.file(suffix))
                .status()
                .unwrap();
            assert!(made.success());
        }
        assert!(matches!(fake.update(true), Outcome::Updated { .. }));
        assert_eq!(fake.runs().len(), 1);
    }

    #[test]
    fn arc_32_update_bin_maps_cpx_to_claude() {
        let claude = HarnessKind::Claude;
        assert_eq!(
            update_bin(claude, Path::new("cpx")),
            PathBuf::from("claude")
        );
        assert_eq!(
            update_bin(claude, Path::new("/opt/proxy/bin/cpx")),
            PathBuf::from("claude")
        );
        assert_eq!(
            update_bin(claude, Path::new("/opt/bin/claude")),
            PathBuf::from("/opt/bin/claude")
        );
        assert_eq!(
            update_bin(HarnessKind::Codex, Path::new("cpx")),
            PathBuf::from("cpx")
        );
    }

    #[test]
    fn arc_32_every_agent_cli_has_its_update_command() {
        let args: Vec<_> = ORDER.iter().map(|k| update_args(*k).unwrap()).collect();
        assert_eq!(
            args,
            [
                &["update"][..],
                &["update"],
                &["upgrade"],
                &["update"],
                &["update", "--self"],
                &["update"],
            ]
        );
        assert_eq!(update_args(HarnessKind::None), None);
    }
}
