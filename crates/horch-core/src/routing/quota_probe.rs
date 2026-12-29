use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration as StdDuration, Instant};

use crate::clock::civil::{DateTime, Utc};
use serde_json::Value;

use crate::clock;
use crate::routing::quota::{
    parse_agy_models, parse_agy_usage, parse_claude_usage, parse_codex_limits, HarnessHealth,
    PoolReading, Probed, QuotaFile, Window, POOL_CLAUDE, POOL_CODEX, POOL_GOOGLE, POOL_LOCAL,
    POOL_ZEN,
};

struct Child {
    child: std::process::Child,
    lines: mpsc::Receiver<String>,
}

impl Child {
    fn spawn(mut cmd: Command) -> std::io::Result<Child> {
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = cmd.spawn()?;
        let stdout = child.stdout.take().expect("piped stdout");
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        Ok(Child { child, lines: rx })
    }

    fn send(&mut self, line: &str) -> std::io::Result<()> {
        let stdin = self.child.stdin.as_mut().expect("piped stdin");
        stdin.write_all(line.as_bytes())?;
        stdin.write_all(b"\n")?;
        stdin.flush()
    }

    fn wait_for(&self, deadline: Instant, mut pick: impl FnMut(&Value) -> bool) -> Option<Value> {
        loop {
            let left = deadline.checked_duration_since(Instant::now())?;
            let line = self.lines.recv_timeout(left).ok()?;
            if let Ok(v) = serde_json::from_str::<Value>(&line) {
                if pick(&v) {
                    return Some(v);
                }
            }
        }
    }
}

impl Drop for Child {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start(cmd: Command, bin: &Path) -> Result<Child, String> {
    Child::spawn(cmd).map_err(|e| format!("starting {}: {e}", bin.display()))
}

pub(crate) fn probe_claude(
    bin: &Path,
    timeout: StdDuration,
    temp_root: &Path,
) -> Result<Probed, String> {
    let dir = temp_root.join(format!("horch-quota-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let result = ask_claude(claude_command(bin, &dir), bin, timeout);
    let _ = std::fs::remove_dir_all(&dir);
    result
}

fn claude_command(bin: &Path, dir: &Path) -> Command {
    let mut cmd = Command::new(bin);
    cmd.args([
        "-p",
        "--model",
        "haiku",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
    ])
    .current_dir(dir);
    for key in crate::harness::launch::FORBIDDEN_ENV {
        cmd.env_remove(key);
    }
    cmd
}

fn ask_claude(cmd: Command, bin: &Path, timeout: StdDuration) -> Result<Probed, String> {
    let mut child = start(cmd, bin)?;
    let id = "horch-quota-1";
    let request = serde_json::json!({
        "type": "control_request",
        "request_id": id,
        "request": {"subtype": "get_usage", "skip_behaviors": true}
    });
    child
        .send(&request.to_string())
        .map_err(|e| format!("writing to {}: {e}", bin.display()))?;
    let reply = child
        .wait_for(Instant::now() + timeout, |v| {
            v.get("type").and_then(Value::as_str) == Some("control_response")
                && v.pointer("/response/request_id").and_then(Value::as_str) == Some(id)
        })
        .ok_or_else(|| format!("no get_usage reply within {} ms", timeout.as_millis()))?;
    parse_claude_usage(&reply)
}

pub(crate) fn probe_codex(bin: &Path, timeout: StdDuration) -> Result<Probed, String> {
    let mut child = start(codex_command(bin), bin)?;
    let deadline = Instant::now() + timeout;
    send_codex(
        &mut child,
        bin,
        serde_json::json!({"id": 1, "method": "initialize", "params": {
            "clientInfo": {"name": "horch", "version": env!("CARGO_PKG_VERSION")}}}),
    )?;
    reply_to(&child, deadline, 1).ok_or("no initialize reply")?;
    send_codex(
        &mut child,
        bin,
        serde_json::json!({"method": "initialized"}),
    )?;
    send_codex(
        &mut child,
        bin,
        serde_json::json!({"id": 2, "method": "account/rateLimits/read", "params": null}),
    )?;
    let reply = reply_to(&child, deadline, 2).ok_or_else(|| {
        format!(
            "no account/rateLimits/read reply within {} ms",
            timeout.as_millis()
        )
    })?;
    parse_codex_limits(&reply)
}

fn codex_command(bin: &Path) -> Command {
    let mut cmd = Command::new(bin);
    cmd.arg("app-server");
    for key in crate::harness::launch::FORBIDDEN_ENV {
        cmd.env_remove(key);
    }
    cmd
}

fn send_codex(child: &mut Child, bin: &Path, v: Value) -> Result<(), String> {
    child
        .send(&v.to_string())
        .map_err(|e| format!("writing to {} app-server: {e}", bin.display()))
}

fn reply_to(child: &Child, deadline: Instant, id: u64) -> Option<Value> {
    child.wait_for(deadline, |v| v.get("id") == Some(&Value::from(id)))
}

pub(crate) fn probe_google(
    bin: &Path,
    timeout: StdDuration,
    temp_root: &Path,
) -> Result<Probed, String> {
    let mut cmd = Command::new(bin);
    cmd.args(["-p", "/usage", "--output-format", "json", "--print-timeout"])
        .arg(format!("{}s", timeout.as_secs().max(1)))
        .current_dir(temp_root);
    for key in crate::harness::antigravity::ANTIGRAVITY_FORBIDDEN_ENV {
        cmd.env_remove(key);
    }
    let name = format!("{} -p /usage", bin.display());
    let out = run_output(&name, cmd, timeout)?;
    let reply: Value =
        serde_json::from_str(out.trim()).map_err(|e| format!("{name}: not JSON: {e}"))?;
    parse_agy_usage(&reply)
}

#[derive(Debug, PartialEq)]
pub(crate) enum AgyModels {
    Listed(Vec<String>),
    NoList,
    NoProofOfLogin(String),
}

pub(crate) fn probe_agy_models(bin: &Path, timeout: StdDuration) -> AgyModels {
    let mut cmd = Command::new(bin);
    cmd.arg("models");
    for key in crate::harness::antigravity::ANTIGRAVITY_FORBIDDEN_ENV {
        cmd.env_remove(key);
    }
    match run_with_deadline(cmd, timeout) {
        Ok(Some((status, out, err))) => match parse_agy_models(&out) {
            Ok(models) if status.success() => AgyModels::Listed(models),
            _ if names_a_login(&out) || names_a_login(&err) => {
                AgyModels::NoProofOfLogin("agy has no login: sign in with `agy`".into())
            }
            _ => AgyModels::NoList,
        },
        Ok(None) => AgyModels::NoProofOfLogin(format!(
            "{} models timed out after {}s, so horch does not know if agy has a login",
            bin.display(),
            timeout.as_secs()
        )),
        Err(_) => AgyModels::NoList,
    }
}

fn names_a_login(said: &str) -> bool {
    let said = said.to_lowercase();
    let words: Vec<&str> = said
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let in_1_word = |word: &&str| {
        [
            "login",
            "signin",
            "oauth",
            "credential",
            "authenticat",
            "unauth",
        ]
        .iter()
        .any(|start| word.starts_with(start))
    };
    let in_2_words =
        |pair: &[&str]| matches!(pair, ["sign" | "signed" | "log" | "logged", "in" | "out"]);
    words.iter().any(in_1_word) || words.windows(2).any(in_2_words)
}

fn record_google(
    google: &mut PoolReading,
    stamp: &str,
    version: Option<String>,
    models: AgyModels,
    read_usage: impl FnOnce() -> Result<Probed, String>,
) {
    let (models, found) = match models {
        AgyModels::Listed(models) => (Some(models), read_usage()),
        AgyModels::NoList => (None, read_usage()),
        AgyModels::NoProofOfLogin(why) => (None, Err(why)),
    };
    google.models = models;
    record(google, stamp, version, "usage", found);
}

fn run_short(bin: &Path, args: &[&str], timeout: StdDuration) -> Result<String, String> {
    let name = format!(
        "{} {}",
        bin.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        args.join(" ")
    );
    let mut cmd = Command::new(bin);
    cmd.args(args);
    run_output(&name, cmd, timeout)
}

fn run_output(name: &str, cmd: Command, timeout: StdDuration) -> Result<String, String> {
    match run_with_deadline(cmd, timeout) {
        Err(e) => Err(format!("{name} could not start: {e}")),
        Ok(None) => Err(format!("{name} timed out after {}s", timeout.as_secs())),
        Ok(Some((status, out, _))) if status.success() => Ok(out),
        Ok(Some((status, out, err))) => Err(failure(name, status, &err, &out)),
    }
}

fn run_with_deadline(
    mut cmd: Command,
    timeout: StdDuration,
) -> std::io::Result<Option<(std::process::ExitStatus, String, String)>> {
    crate::runtime::process::scrub_child_env(&mut cmd);
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let out = read_on_thread(child.stdout.take());
    let err = read_on_thread(child.stderr.take());
    let deadline = Instant::now() + timeout;
    let status = match crate::runtime::process::wait_until(
        &mut child,
        deadline,
        StdDuration::from_millis(20),
    ) {
        Ok(Some(status)) => Some(status),
        _ => {
            let _ = child.kill();
            let _ = child.wait();
            None
        }
    };
    let text = |r: std::thread::JoinHandle<String>| r.join().unwrap_or_default();
    Ok(status.map(|status| (status, text(out), text(err))))
}

pub(crate) const LOCAL_TIMEOUT: StdDuration = StdDuration::from_secs(5);

pub(crate) fn probe_local(pi: &Path, ollama: &Path, t: StdDuration) -> Result<Vec<String>, String> {
    run_short(pi, &["--version"], t)?;
    let list = run_short(ollama, &["list"], t)?;
    Ok(list
        .lines()
        .skip(1)
        .filter_map(|l| l.split_whitespace().next())
        .map(str::to_owned)
        .collect())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionProbe {
    Version(String),
    Broken(String),
    NoAnswer,
}

impl VersionProbe {
    pub fn version(self) -> Option<String> {
        match self {
            VersionProbe::Version(v) => Some(v),
            _ => None,
        }
    }

    pub fn broken(&self) -> Option<&str> {
        match self {
            VersionProbe::Broken(e) => Some(e),
            _ => None,
        }
    }
}

pub fn probe_version(bin: &Path) -> VersionProbe {
    probe_version_within(bin, VERSION_TIMEOUT)
}

fn probe_version_within(bin: &Path, timeout: StdDuration) -> VersionProbe {
    let mut cmd = Command::new(bin);
    cmd.arg("--version");
    let Ok(Some((status, out, err))) = run_with_deadline(cmd, timeout) else {
        return VersionProbe::NoAnswer;
    };
    if status.success() {
        [out, err]
            .iter()
            .find_map(|t| {
                t.lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .map(str::to_string)
            })
            .map_or(VersionProbe::NoAnswer, VersionProbe::Version)
    } else {
        let name = bin
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        VersionProbe::Broken(failure(&format!("{name} --version"), status, &err, &out))
    }
}

fn read_on_thread(
    pipe: Option<impl std::io::Read + Send + 'static>,
) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(mut p) = pipe {
            let _ = p.read_to_string(&mut text);
        }
        text
    })
}

fn failure(name: &str, status: std::process::ExitStatus, err: &str, out: &str) -> String {
    let code = status
        .code()
        .map(|c| c.to_string())
        .unwrap_or_else(|| "on a signal".into());
    match first_error_line(err).or_else(|| first_error_line(out)) {
        Some(line) => format!("{name} exited {code}: {line}"),
        None => format!("{name} exited {code}"),
    }
}

pub(crate) fn first_error_line(text: &str) -> Option<String> {
    let lines = || text.lines().map(str::trim).filter(|l| !l.is_empty());
    let line = lines()
        .find(|l| {
            let word = l.split([' ', ':', '[']).next().unwrap_or_default();
            word.to_ascii_lowercase().ends_with("error")
        })
        .or_else(|| lines().next())?;
    const MAX: usize = 200;
    Some(match line.char_indices().nth(MAX) {
        Some((at, _)) => format!("{}...", &line[..at]),
        None => line.to_string(),
    })
}

const VERSION_TIMEOUT: StdDuration = StdDuration::from_secs(15);

pub(crate) fn newest_rollout_snapshot(sessions: &Path) -> Option<(String, Vec<Window>)> {
    let mut files = Vec::new();
    collect_rollouts(sessions, &mut files);
    files.sort_by_key(|(t, _)| std::cmp::Reverse(*t));
    files
        .into_iter()
        .take(20)
        .find_map(|(_, path)| snapshot_in(&std::fs::read(&path).ok()?))
}

fn snapshot_in(bytes: &[u8]) -> Option<(String, Vec<Window>)> {
    String::from_utf8_lossy(bytes)
        .lines()
        .rev()
        .find_map(|line| {
            let v: Value = serde_json::from_str(line).ok()?;
            let rl = v
                .pointer("/payload/rate_limits")
                .filter(|r| r.is_object())?;
            let windows = crate::telemetry::readers::codex_rollout_windows(rl);
            let at = v
                .get("timestamp")
                .and_then(Value::as_str)
                .and_then(clock::parse)?;
            (!windows.is_empty()).then(|| (clock::stamp(at), windows))
        })
}

fn collect_rollouts(dir: &Path, out: &mut Vec<(std::time::SystemTime, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_rollouts(&p, out);
        } else if p
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("rollout-"))
        {
            if let Ok(t) = e.metadata().and_then(|m| m.modified()) {
                out.push((t, p));
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProbeBins {
    pub claude: PathBuf,
    pub codex: PathBuf,
    pub antigravity: PathBuf,
    pub pi: PathBuf,
    pub ollama: PathBuf,
    pub codex_sessions: PathBuf,
    pub harnesses: Vec<(&'static str, PathBuf)>,
    pub local_timeout: StdDuration,
}

impl ProbeBins {
    pub fn new(bins: &crate::runtime::HarnessBins, codex_sessions: PathBuf) -> Self {
        ProbeBins {
            claude: bins.claude.clone(),
            codex: bins.codex.clone(),
            antigravity: bins.antigravity.clone(),
            pi: bins.pi.clone(),
            ollama: bins.ollama.clone(),
            codex_sessions,
            harnesses: crate::harness::HarnessKind::ALL
                .iter()
                .filter_map(|k| Some((k.as_str(), k.binary(bins)?)))
                .collect(),
            local_timeout: LOCAL_TIMEOUT,
        }
    }

    pub fn from_context(ctx: &crate::runtime::RuntimeContext) -> Self {
        ProbeBins {
            local_timeout: ctx.settings.local_probe_timeout.unwrap_or(LOCAL_TIMEOUT),
            ..Self::new(
                &ctx.bins.harness,
                crate::usage::Locations::from_context(ctx).codex_sessions,
            )
        }
    }
}

pub(crate) const PROBE_TIMEOUT: StdDuration = StdDuration::from_secs(10);

pub(crate) fn probe_budget(bins: &ProbeBins, timeout: Option<StdDuration>) -> StdDuration {
    VERSION_TIMEOUT + timeout.unwrap_or(PROBE_TIMEOUT) * 4 + bins.local_timeout * 2
}

pub(crate) fn probe_all(
    file: &mut QuotaFile,
    bins: &ProbeBins,
    now: DateTime<Utc>,
    timeout: Option<StdDuration>,
    temp_root: &Path,
) {
    let stamp = clock::stamp(now);
    let timeout = timeout.unwrap_or(PROBE_TIMEOUT);

    probe_harnesses(file, &bins.harnesses, &stamp, VERSION_TIMEOUT);
    let version_of = |name: &str| file.harnesses.get(name).and_then(|h| h.version.clone());
    let (claude_version, codex_version) = (version_of("claude"), version_of("codex"));
    let antigravity_version = version_of("antigravity");

    let claude = file.pools.entry(POOL_CLAUDE.into()).or_default();
    let found = probe_claude(&bins.claude, timeout, temp_root);
    record(claude, &stamp, claude_version, "get_usage", found);

    let codex = file.pools.entry(POOL_CODEX.into()).or_default();
    stamp_probe(codex, &stamp, codex_version);
    match probe_codex(&bins.codex, timeout) {
        Ok(p) => {
            codex.ordinary_usage_allowed = p.ordinary_usage_allowed;
            record_windows(codex, &stamp, "app-server", p.windows);
        }
        Err(e) => codex_rollout_fallback(codex, e, &bins.codex_sessions),
    }

    let zen = file.pools.entry(POOL_ZEN.into()).or_default();
    zen.observed_at = Some(stamp.clone());
    if zen.cooling_until.is_none() {
        zen.no_signal = true;
        zen.source = Some("none".into());
    }

    let google = file.pools.entry(POOL_GOOGLE.into()).or_default();
    let models = probe_agy_models(&bins.antigravity, timeout);
    record_google(google, &stamp, antigravity_version, models, || {
        probe_google(&bins.antigravity, timeout, temp_root)
    });

    let local = file.pools.entry(POOL_LOCAL.into()).or_default();
    record_local(
        local,
        &stamp,
        probe_local(&bins.pi, &bins.ollama, bins.local_timeout),
    );
}

fn stamp_probe(reading: &mut PoolReading, stamp: &str, version: Option<String>) {
    reading.probed_at = Some(stamp.to_string());
    reading.harness_version = version.or(reading.harness_version.take());
}

fn record_windows(reading: &mut PoolReading, stamp: &str, source: &str, windows: Vec<Window>) {
    reading.windows = windows;
    reading.observed_at = Some(stamp.to_string());
    reading.source = Some(source.into());
    reading.error = None;
}

fn record(
    reading: &mut PoolReading,
    stamp: &str,
    version: Option<String>,
    source: &str,
    found: Result<Probed, String>,
) {
    stamp_probe(reading, stamp, version);
    match found {
        Ok(p) => record_windows(reading, stamp, source, p.windows),
        Err(e) => reading.error = Some(e),
    }
}

fn codex_rollout_fallback(codex: &mut PoolReading, error: String, sessions: &Path) {
    codex.error = Some(error);
    let newer = newest_rollout_snapshot(sessions).filter(|(at, _)| {
        codex
            .observed_at
            .as_deref()
            .is_none_or(|prev| at.as_str() > prev)
    });
    if let Some((at, windows)) = newer {
        codex.windows = windows;
        codex.observed_at = Some(at);
        codex.source = Some("rollout".into());
    }
}

fn record_local(local: &mut PoolReading, stamp: &str, found: Result<Vec<String>, String>) {
    local.probed_at = Some(stamp.to_string());
    local.observed_at = Some(stamp.to_string());
    local.source = Some("health".into());
    match found {
        Ok(models) => {
            local.models = Some(models);
            local.error = None;
            local.state = "ok".into();
        }
        Err(e) => {
            local.error = Some(e);
            local.state = "broken".into();
        }
    }
}

fn probe_harnesses(
    file: &mut QuotaFile,
    bins: &[(&'static str, PathBuf)],
    stamp: &str,
    timeout: StdDuration,
) {
    let probes: Vec<(&'static str, VersionProbe)> = std::thread::scope(|s| {
        let handles: Vec<_> = bins
            .iter()
            .map(|(name, bin)| (*name, s.spawn(move || probe_version_within(bin, timeout))))
            .collect();
        handles
            .into_iter()
            .map(|(name, h)| (name, h.join().unwrap_or(VersionProbe::NoAnswer)))
            .collect()
    });
    for (name, probe) in probes {
        if probe == VersionProbe::NoAnswer && !file.harnesses.contains_key(name) {
            continue;
        }
        let h: &mut HarnessHealth = file.harnesses.entry(name.to_string()).or_default();
        h.probed_at = Some(stamp.to_string());
        h.error = probe.broken().map(str::to_owned);
        if let VersionProbe::Version(v) = probe {
            h.version = Some(v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(rel: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/telemetry")
            .join(rel)
    }

    #[test]
    fn quo_03_rollout_snapshot_is_the_codex_fallback() {
        let tmp = tempfile::tempdir().unwrap();
        let from = fixture("codex/sessions");
        copy(&from, &tmp.path().join("sessions"));
        let (at, windows) = newest_rollout_snapshot(&tmp.path().join("sessions")).unwrap();
        assert!(!at.is_empty());
        assert!(windows.iter().any(|w| w.name == "7d"));
    }

    fn rollout(dir: &Path, name: &str, body: &[u8], age_secs: u64) {
        std::fs::create_dir_all(dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, body).unwrap();
        let at = std::time::SystemTime::now() - StdDuration::from_secs(age_secs);
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(at)
            .unwrap();
    }

    #[test]
    fn quo_03_rollout_snapshot_skips_null_rate_limits_on_codex_0_160() {
        let tmp = tempfile::tempdir().unwrap();
        let day = tmp.path().join("sessions/2026/10/06");
        let weekly = concat!(
            r#"{"timestamp":"2026-10-07T03:51:41.160Z","type":"event_msg","payload":{"type":"token_count","info":null,"#,
            r#""rate_limits":{"limit_id":"codex","limit_name":null,"primary":{"used_percent":43.0,"window_minutes":10080,"resets_at":1791595230},"#,
            r#""secondary":null,"credits":{"has_credits":false,"unlimited":false,"balance":"0"}}}}"#,
            "\n",
            r#"{"timestamp":"2026-10-07T03:51:42.000Z","type":"event_msg","payload":{"type":"token_count","info":null,"rate_limits":null}}"#,
            "\n"
        );
        let null_only = r#"{"timestamp":"2026-10-07T03:52:00.000Z","type":"event_msg","payload":{"type":"token_count","info":null,"rate_limits":null}}"#;
        rollout(&day, "rollout-a-weekly.jsonl", weekly.as_bytes(), 300);
        rollout(&day, "rollout-b-probe.jsonl", null_only.as_bytes(), 200);
        let mut cut = null_only.as_bytes().to_vec();
        cut.extend_from_slice(&[b'\n', 0xE2, 0x82]);
        rollout(&day, "rollout-c-cut.jsonl", &cut, 100);
        let (at, windows) = newest_rollout_snapshot(&tmp.path().join("sessions")).unwrap();
        assert_eq!(at, "2026-10-07T03:51:41Z");
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].name, "7d");
        assert!((windows[0].used - 0.43).abs() < 1e-9);
    }

    #[test]
    fn quo_03_rollout_snapshot_is_none_when_every_rollout_is_null() {
        let tmp = tempfile::tempdir().unwrap();
        let null_only = r#"{"timestamp":"2026-10-07T03:52:00.000Z","type":"event_msg","payload":{"type":"token_count","rate_limits":null}}"#;
        rollout(
            &tmp.path().join("sessions"),
            "rollout-x.jsonl",
            null_only.as_bytes(),
            10,
        );
        assert!(newest_rollout_snapshot(&tmp.path().join("sessions")).is_none());
    }

    fn copy(from: &Path, to: &Path) {
        if from.is_dir() {
            std::fs::create_dir_all(to).unwrap();
            for e in std::fs::read_dir(from).unwrap().flatten() {
                copy(&e.path(), &to.join(e.file_name()));
            }
        } else {
            std::fs::copy(from, to).unwrap();
        }
    }

    #[test]
    fn first_error_line_skips_the_node_source_location() {
        let crash = "node:internal/modules/cjs/loader:1669\n      const err = new ERR_REQUIRE_ESM(filename,\n\nError [ERR_REQUIRE_ESM]: require() of ES Module x.js not supported.\n";
        assert_eq!(
            first_error_line(crash).as_deref(),
            Some("Error [ERR_REQUIRE_ESM]: require() of ES Module x.js not supported.")
        );
        assert_eq!(
            first_error_line("\n  plain failure\n").as_deref(),
            Some("plain failure")
        );
        assert_eq!(first_error_line(" \n"), None);
        assert_eq!(
            first_error_line("at errorHandler (x.js:1)\nTypeError: x is undefined").as_deref(),
            Some("TypeError: x is undefined")
        );
        let long = format!("Error: {}", "x".repeat(300));
        assert_eq!(first_error_line(&long).unwrap().chars().count(), 203);
    }

    #[cfg(unix)]
    #[test]
    fn a_crashing_harness_is_broken_until_it_recovers() {
        const UNTIL_IT_EXITS: StdDuration = StdDuration::from_secs(600);
        let tmp = tempfile::tempdir().unwrap();
        let fixed = tmp.path().join("fixed");
        let bin = fake(
            tmp.path(),
            "pi",
            &format!(
                "#!/bin/sh\nif [ -e {} ]; then echo 0.70.0; exit 0; fi\n\
                 echo 'node:internal/modules/cjs/loader:1669' >&2\n\
                 echo 'Error [ERR_REQUIRE_ESM]: require() of ES Module' >&2\nexit 1\n",
                fixed.display()
            ),
        );

        let broken = "pi --version exited 1: Error [ERR_REQUIRE_ESM]: require() of ES Module";
        assert_eq!(
            probe_version_within(&bin, UNTIL_IT_EXITS),
            VersionProbe::Broken(broken.into())
        );
        assert_eq!(probe_version(&bin).version(), None);
        let missing = tmp.path().join("absent");
        assert_eq!(probe_version(&missing), VersionProbe::NoAnswer);

        let bins = vec![("pi", bin.clone()), ("antigravity", missing)];
        let mut file = QuotaFile::default();
        probe_harnesses(&mut file, &bins, "2026-10-04T10:00:00Z", UNTIL_IT_EXITS);
        assert_eq!(file.harnesses["pi"].error.as_deref(), Some(broken));
        assert!(
            !file.harnesses.contains_key("antigravity"),
            "missing is not broken"
        );

        std::fs::write(&fixed, "").unwrap();
        probe_harnesses(&mut file, &bins, "2026-10-04T10:05:00Z", UNTIL_IT_EXITS);
        let pi = &file.harnesses["pi"];
        assert_eq!(pi.error, None);
        assert_eq!(pi.version.as_deref(), Some("0.70.0"));
        assert_eq!(pi.probed_at.as_deref(), Some("2026-10-04T10:05:00Z"));
    }

    #[cfg(unix)]
    #[test]
    fn a_harness_that_prints_200_kib_is_read_before_the_timeout() {
        const SIZE: usize = 200 * 1024;
        let timeout = StdDuration::from_secs(20);
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("chatty");
        let warm = crate::test_support::write_warmed(
            &bin,
            &format!(
                "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\necho 1.2.3\nhead -c {SIZE} /dev/zero | tr '\\0' x\n\
                 head -c {SIZE} /dev/zero | tr '\\0' y >&2\nexit 0\n"
            ),
            &["warm"],
        );
        assert!(warm.status.success());
        let out = run_short(&bin, &[], timeout).unwrap();
        assert_eq!(out.len(), "1.2.3\n".len() + SIZE);
        assert_eq!(
            probe_version_within(&bin, timeout),
            VersionProbe::Version("1.2.3".into())
        );
    }

    #[cfg(unix)]
    const UNTIL_THE_FAKE_ANSWERS: StdDuration = StdDuration::from_secs(600);

    #[cfg(unix)]
    fn fake(dir: &Path, name: &str, script: &str) -> PathBuf {
        let bin = dir.join(name);
        let body = script
            .strip_prefix("#!/bin/sh\n")
            .expect("a fake is a /bin/sh script");
        let script = format!("#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n{body}");
        let warm = crate::test_support::write_warmed(&bin, &script, &["warm"]);
        assert!(warm.status.success(), "warming {} failed", bin.display());
        bin
    }

    #[cfg(unix)]
    #[test]
    fn a_slow_ollama_times_out_at_the_local_deadline_of_5_s_in_production() {
        let tmp = tempfile::tempdir().unwrap();
        let bins = crate::runtime::HarnessBins::resolve(
            &crate::runtime::BinOverrides::default(),
            None,
            None,
        );
        let production = ProbeBins::new(&bins, tmp.path().join("sessions")).local_timeout;
        assert_eq!(production, StdDuration::from_secs(5));

        let pi = fake(tmp.path(), "pi", "#!/bin/sh\necho 0.70.0\n");
        let pid = tmp.path().join("ollama.pid");
        let ollama = fake(
            tmp.path(),
            "ollama",
            &format!("#!/bin/sh\necho $$ > '{}'\nexec sleep 600\n", pid.display()),
        );
        let deadline = StdDuration::from_secs(30);
        let started = Instant::now();
        let got = probe_local(&pi, &ollama, deadline);
        let took = started.elapsed();
        assert_eq!(
            got,
            Err("ollama list timed out after 30s".to_string()),
            "after {took:?}"
        );
        assert!(took >= deadline, "{took:?}");
        let Ok(pid) = std::fs::read_to_string(&pid) else {
            return;
        };
        let alive = std::process::Command::new("kill")
            .args(["-0", pid.trim()])
            .status()
            .unwrap();
        assert!(!alive.success(), "ollama {pid} still runs");
    }

    #[cfg(unix)]
    #[test]
    fn horch_local_probe_timeout_ms_sets_the_local_deadline() {
        let env = crate::runtime::MapEnv::new("/").with("HORCH_LOCAL_PROBE_TIMEOUT_MS", "60000");
        let ctx = crate::runtime::RuntimeContext::from_env(&env).unwrap();
        let deadline = ProbeBins::from_context(&ctx).local_timeout;
        assert_eq!(deadline, StdDuration::from_secs(60));
        let unset = crate::runtime::RuntimeContext::from_env(&crate::runtime::MapEnv::new("/"));
        assert_eq!(
            ProbeBins::from_context(&unset.unwrap()).local_timeout,
            LOCAL_TIMEOUT
        );

        let tmp = tempfile::tempdir().unwrap();
        let pi = fake(tmp.path(), "pi", "#!/bin/sh\necho 0.70.0\n");
        let ollama = fake(
            tmp.path(),
            "ollama",
            "#!/bin/sh\nsleep 0.5\necho 'NAME ID'\necho 'qwen3.8:latest 0123'\n",
        );
        assert_eq!(
            probe_local(&pi, &ollama, StdDuration::from_secs(60)),
            Ok(vec!["qwen3.8:latest".to_string()])
        );
    }

    #[cfg(unix)]
    fn logging_fake(dir: &Path, name: &str, script: &str, log: &Path) -> PathBuf {
        fake(
            dir,
            name,
            &script.replace("@LOG@", &log.display().to_string()),
        )
    }

    #[cfg(unix)]
    #[test]
    fn probe_claude_asks_for_usage_from_a_scratch_dir_and_skips_other_lines() {
        let tmp = tempfile::tempdir().unwrap();
        let log = tmp.path().join("log");
        std::fs::create_dir(&log).unwrap();
        let bin = logging_fake(
            tmp.path(),
            "claude",
            r#"#!/bin/sh
printf '%s\n' "$*" > '@LOG@/argv'
pwd -P > '@LOG@/cwd'
read line
printf '%s\n' "$line" > '@LOG@/stdin'
echo 'not json'
echo '{"type":"system","subtype":"init"}'
echo '{"type":"control_response","response":{"request_id":"other"}}'
echo '{"type":"other","response":{"request_id":"horch-quota-1"}}'
echo '{"type":"control_response","response":{"subtype":"success","request_id":"horch-quota-1","response":{"rate_limits_available":true,"rate_limits":{"five_hour":{"utilization":12,"resets_at":"2026-09-28T19:19:59Z"},"seven_day":{"utilization":40,"resets_at":"2026-10-02T13:59:59Z"}}}}}'
"#,
            &log,
        );
        let root = tmp.path().join("scratch");
        std::fs::create_dir(&root).unwrap();

        let got = probe_claude(&bin, UNTIL_THE_FAKE_ANSWERS, &root).unwrap();
        let windows: Vec<_> = got
            .windows
            .iter()
            .map(|w| (w.name.as_str(), w.used))
            .collect();
        assert_eq!(windows, [("5h", 0.12), ("7d", 0.4)]);
        assert_eq!(got.ordinary_usage_allowed, None);

        let read = |name: &str| std::fs::read_to_string(log.join(name)).unwrap();
        assert_eq!(
            read("argv"),
            "-p --model haiku --input-format stream-json --output-format stream-json --verbose\n"
        );
        let request: Value = serde_json::from_str(&read("stdin")).unwrap();
        assert_eq!(
            request,
            serde_json::json!({
                "type": "control_request",
                "request_id": "horch-quota-1",
                "request": {"subtype": "get_usage", "skip_behaviors": true}
            })
        );
        let scratch = format!("horch-quota-{}", std::process::id());
        let cwd = read("cwd");
        assert_eq!(
            Path::new(cwd.trim_end()),
            std::fs::canonicalize(&root).unwrap().join(&scratch)
        );
        assert!(!root.join(&scratch).exists(), "the scratch dir is removed");
    }

    #[cfg(unix)]
    #[test]
    fn probe_claude_says_why_it_got_no_usage_and_removes_its_scratch_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("scratch");
        std::fs::create_dir(&root).unwrap();
        let scratch = root.join(format!("horch-quota-{}", std::process::id()));

        let absent = tmp.path().join("absent");
        let err = probe_claude(&absent, UNTIL_THE_FAKE_ANSWERS, &root).unwrap_err();
        assert!(
            err.starts_with(&format!("starting {}: ", absent.display())),
            "{err}"
        );
        assert!(!scratch.exists());

        let bin = fake(tmp.path(), "claude", "#!/bin/sh\nread line\nexit 0\n");
        assert_eq!(
            probe_claude(&bin, UNTIL_THE_FAKE_ANSWERS, &root),
            Err("no get_usage reply within 600000 ms".to_string())
        );
        assert!(!scratch.exists());
    }

    #[cfg(unix)]
    #[test]
    fn probe_codex_sends_the_three_requests_and_skips_other_lines() {
        let tmp = tempfile::tempdir().unwrap();
        let log = tmp.path().join("log");
        std::fs::create_dir(&log).unwrap();
        let bin = logging_fake(
            tmp.path(),
            "codex",
            r#"#!/bin/sh
printf '%s\n' "$*" > '@LOG@/argv'
read line
printf '%s\n' "$line" >> '@LOG@/stdin'
echo 'not json'
echo '{"id":"1","result":{}}'
echo '{"id":2,"result":{}}'
echo '{"id":1,"result":{}}'
read line
printf '%s\n' "$line" >> '@LOG@/stdin'
read line
printf '%s\n' "$line" >> '@LOG@/stdin'
echo '{"method":"account/rateLimits/updated","params":{}}'
echo '{"id":3,"result":{}}'
echo '{"id":2,"result":{"rateLimits":{"primary":{"windowDurationMins":300,"usedPercent":12.0,"resetsAt":"2026-09-28T19:19:59Z"},"secondary":{"windowDurationMins":10080,"usedPercent":40.0,"resetsAt":"2026-10-02T13:59:59Z"}}}}'
"#,
            &log,
        );

        let got = probe_codex(&bin, UNTIL_THE_FAKE_ANSWERS).unwrap();
        let windows: Vec<_> = got
            .windows
            .iter()
            .map(|w| (w.name.as_str(), w.used))
            .collect();
        assert_eq!(windows, [("5h", 0.12), ("7d", 0.4)]);

        assert_eq!(
            std::fs::read_to_string(log.join("argv")).unwrap(),
            "app-server\n"
        );
        let stdin = std::fs::read_to_string(log.join("stdin")).unwrap();
        let sent: Vec<Value> = stdin
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(
            sent,
            [
                serde_json::json!({"id": 1, "method": "initialize", "params": {
                    "clientInfo": {"name": "horch", "version": env!("CARGO_PKG_VERSION")}}}),
                serde_json::json!({"method": "initialized"}),
                serde_json::json!({"id": 2, "method": "account/rateLimits/read", "params": null}),
            ]
        );
    }

    #[test]
    fn the_probe_commands_remove_the_forbidden_env() {
        let commands = [
            claude_command(Path::new("claude"), Path::new("scratch")),
            codex_command(Path::new("codex")),
        ];
        for cmd in &commands {
            for key in crate::harness::launch::FORBIDDEN_ENV {
                let removed = cmd.get_envs().any(|(k, v)| k == key && v.is_none());
                assert!(removed, "{:?} does not remove {key}", cmd.get_program());
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn mut_09_a_probe_child_never_sees_the_anthropic_key() {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "printf %s \"${ANTHROPIC_API_KEY-unset}\""])
            .env("ANTHROPIC_API_KEY", "fake-key");
        let (status, out, _) = run_with_deadline(cmd, UNTIL_THE_FAKE_ANSWERS)
            .unwrap()
            .unwrap();
        assert!(status.success());
        assert_eq!(out, "unset");
    }

    #[cfg(unix)]
    #[test]
    fn the_google_reading_keeps_the_list_of_agy_models_or_drops_it() {
        let tmp = tempfile::tempdir().unwrap();
        let agy = fake(
            tmp.path(),
            "agy",
            "#!/bin/sh\n[ \"$1\" = models ] || exit 3\nprintf 'Fetching...\\ngemini-4-neon-high\\tGemini Neon (High)\\n'\n",
        );
        let google = google_after_probe(agy, tmp.path(), UNTIL_THE_FAKE_ANSWERS);
        assert_eq!(google.models, Some(vec!["gemini-4-neon-high".to_string()]));
        let broken = fake(tmp.path(), "broken", "#!/bin/sh\nexit 1\n");
        let google = google_after_probe(broken, tmp.path(), UNTIL_THE_FAKE_ANSWERS);
        assert_eq!(google.models, None);
    }

    #[cfg(unix)]
    fn google_after_probe(agy: PathBuf, dir: &Path, timeout: StdDuration) -> PoolReading {
        let absent = dir.join("absent");
        let bins = ProbeBins {
            claude: absent.clone(),
            codex: absent.clone(),
            antigravity: agy,
            pi: absent.clone(),
            ollama: absent.clone(),
            codex_sessions: absent,
            harnesses: Vec::new(),
            local_timeout: timeout,
        };
        let mut file = QuotaFile::default();
        probe_all(&mut file, &bins, Utc::now(), Some(timeout), dir);
        file.pools.remove(POOL_GOOGLE).unwrap()
    }

    #[cfg(unix)]
    fn agy_that_opens_a_page(dir: &Path, models: &str) -> (PathBuf, PathBuf) {
        let page = dir.join("sign-in-page");
        let agy = fake(
            dir,
            "agy",
            &format!(
                "#!/bin/sh\nif [ \"$*\" = models ]; then\n{models}\nfi\necho opened > '{}'\nexit 1\n",
                page.display()
            ),
        );
        (agy, page)
    }

    #[cfg(unix)]
    #[test]
    fn a_signed_out_agy_is_recorded_and_opens_no_sign_in_page() {
        let tmp = tempfile::tempdir().unwrap();
        let (agy, page) = agy_that_opens_a_page(
            tmp.path(),
            "echo 'Error: Please sign in to view available models.' >&2; exit 1",
        );
        let google = google_after_probe(agy, tmp.path(), UNTIL_THE_FAKE_ANSWERS);
        assert!(!page.exists(), "horch opened a sign-in page");
        let error = google.error.unwrap();
        assert!(error.contains("sign in with `agy`"), "{error}");
        assert_eq!(google.models, None);
    }

    #[cfg(unix)]
    #[test]
    fn a_signed_out_agy_is_found_in_other_words_and_on_each_stream() {
        let tmp = tempfile::tempdir().unwrap();
        for said in [
            "echo 'Error: Sign-in required.' >&2; exit 1",
            "echo 'You are not signed in' >&2; exit 1",
            "echo 'Please log in first' >&2; exit 1",
            "echo 'error: not logged in' >&2; exit 1",
            "echo 'Run agy login' >&2; exit 1",
            "echo 'request is UNAUTHENTICATED' >&2; exit 1",
            "echo 'Authentication required' >&2; exit 1",
            "echo 'no credentials found' >&2; exit 1",
            "echo 'Error: Please sign in to view available models.'; exit 1",
            "echo 'Please sign in to view available models.'; exit 0",
        ] {
            let (agy, _) = agy_that_opens_a_page(tmp.path(), said);
            let found = probe_agy_models(&agy, UNTIL_THE_FAKE_ANSWERS);
            assert!(matches!(found, AgyModels::NoProofOfLogin(_)), "{said}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_failure_that_names_no_login_is_only_a_missing_list() {
        let tmp = tempfile::tempdir().unwrap();
        for said in [
            "echo 'error: could not fetch models' >&2; exit 1",
            "echo 'error: bad catalog index, blog in use' >&2; exit 1",
            "echo 'Fetching available models...'; exit 0",
        ] {
            let (agy, _) = agy_that_opens_a_page(tmp.path(), said);
            let found = probe_agy_models(&agy, UNTIL_THE_FAKE_ANSWERS);
            assert_eq!(found, AgyModels::NoList, "{said}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_agy_that_does_not_say_if_it_has_a_login_opens_no_sign_in_page() {
        let tmp = tempfile::tempdir().unwrap();
        let (agy, page) = agy_that_opens_a_page(tmp.path(), "exec sleep 600");
        let google = google_after_probe(agy, tmp.path(), StdDuration::from_secs(1));
        assert!(!page.exists(), "horch opened a sign-in page");
        let error = google.error.unwrap();
        assert!(error.contains("models timed out after 1s"), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn the_usage_is_read_when_agy_models_fails_for_another_reason() {
        let tmp = tempfile::tempdir().unwrap();
        let (agy, page) = agy_that_opens_a_page(tmp.path(), "echo 'error: no network' >&2; exit 1");
        google_after_probe(agy, tmp.path(), UNTIL_THE_FAKE_ANSWERS);
        assert!(page.exists(), "agy -p /usage did not run");
    }

    #[cfg(unix)]
    #[test]
    fn probe_codex_says_where_the_app_server_gave_no_reply() {
        let tmp = tempfile::tempdir().unwrap();
        let absent = tmp.path().join("absent");
        let err = probe_codex(&absent, UNTIL_THE_FAKE_ANSWERS).unwrap_err();
        assert!(
            err.starts_with(&format!("starting {}: ", absent.display())),
            "{err}"
        );

        let silent = fake(tmp.path(), "silent", "#!/bin/sh\nread line\nexit 0\n");
        assert_eq!(
            probe_codex(&silent, UNTIL_THE_FAKE_ANSWERS),
            Err("no initialize reply".to_string())
        );

        let half = fake(
            tmp.path(),
            "half",
            "#!/bin/sh\nread line\necho '{\"id\":1,\"result\":{}}'\nread line\nread line\nexit 0\n",
        );
        assert_eq!(
            probe_codex(&half, UNTIL_THE_FAKE_ANSWERS),
            Err("no account/rateLimits/read reply within 600000 ms".to_string())
        );
    }
}
