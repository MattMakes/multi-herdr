use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use clap::ValueEnum;
use horch_core::clock;
use horch_core::clock::civil::{DateTime, Utc};
use horch_core::fsx;
use horch_core::messaging::mailbox::Mailbox;
use horch_core::routing::quota::{self, PoolReading, POOLS};
use horch_core::runtime::{Backend, RuntimeContext};
use horch_core::telemetry::collect::{Collector, Probing};
use horch_core::telemetry::lock::{self, Holder};
use horch_core::telemetry::start;
use horch_core::usage::Locations;
use horch_core::workspace::arrange::TELEMETRY_WORKSPACE_LABEL as WORKSPACE_LABEL;
use horch_core::workspace::model::Workspace;
use horch_core::workspace::typed_line;
use horch_core::workspace::PaneHost;

use crate::output;

mod collector;
pub(crate) mod server;
mod status;

use collector::Running;
use status::{Pane, Status};

const URL_WAIT: Duration = Duration::from_millis(2000);
const URL_POLL: Duration = Duration::from_millis(50);

static SHUTDOWN: AtomicBool = AtomicBool::new(false);

#[cfg(unix)]
extern "C" fn on_signal(_: libc::c_int) {
    SHUTDOWN.store(true, Ordering::SeqCst);
}

fn install_signal_handlers() {
    #[cfg(unix)]
    // SAFETY: `on_signal` is an `extern "C"` fn that is async-signal-safe;
    // `signal` only registers it for valid signal numbers.
    unsafe {
        let handler = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
        libc::signal(libc::SIGTERM, handler);
        libc::signal(libc::SIGINT, handler);
        libc::signal(libc::SIGHUP, handler);
    }
}

pub fn human(n: u64) -> String {
    let f = n as f64;
    if n >= 10_000_000 {
        format!("{:.0}M", f / 1e6)
    } else if n >= 1_000_000 {
        format!("{:.1}M", f / 1e6)
    } else if n >= 10_000 {
        format!("{:.0}k", f / 1e3)
    } else if n >= 1_000 {
        format!("{:.1}k", f / 1e3)
    } else {
        n.to_string()
    }
}

pub fn clip(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_string();
    }
    let mut out: String = s.chars().take(n.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn pad(s: &str, n: usize) -> String {
    let s = clip(s, n);
    let len = s.chars().count();
    format!("{s}{}", " ".repeat(n.saturating_sub(len)))
}

fn pct(x: f64) -> String {
    format!("{:.0}%", (x * 100.0).round() + 0.0)
}

const MANUAL: &str = "(manual)";

struct PoolColumns {
    five_h: usize,
    seven_d: usize,
    scoped: usize,
    state: usize,
}

impl PoolColumns {
    fn fit(pools: &std::collections::BTreeMap<String, PoolReading>, now: DateTime<Utc>) -> Self {
        let mut cols = PoolColumns {
            five_h: 8,
            seven_d: 7,
            scoped: 14,
            state: 12,
        };
        for (name, r) in pools {
            widen(&mut cols.five_h, &unscoped_cell(r, 300, now));
            widen(&mut cols.seven_d, &unscoped_cell(r, 10_080, now));
            widen(&mut cols.scoped, &scoped_cell(r, now));
            widen(&mut cols.state, &state_cell(name, r));
        }
        cols
    }
}

fn widen(column: &mut usize, cell: &str) {
    if cell.ends_with(MANUAL) {
        *column = (*column).max(cell.chars().count() + 1);
    }
}

fn mark(cell: String, manual: bool) -> String {
    if manual {
        cell + MANUAL
    } else {
        cell
    }
}

pub fn pool_table(
    pools: &std::collections::BTreeMap<String, PoolReading>,
    now: DateTime<Utc>,
    width: usize,
    only_with_reading: &[&str],
) -> Vec<String> {
    let cols = PoolColumns::fit(pools, now);
    let mut out = vec![clip(
        &format!(
            "{}{}{}{}{}{}{}",
            pad("POOL", 14),
            pad("5h", cols.five_h),
            pad("7d", cols.seven_d),
            pad("scoped", cols.scoped),
            pad("state", cols.state),
            pad("resets", 15),
            "headroom/h"
        ),
        width,
    )];
    out.extend(
        shown_pools(pools, only_with_reading)
            .into_iter()
            .map(|name| {
                let line = match pools.get(name) {
                    None => format!("{}no reading", pad(name, 14)),
                    Some(r) => pool_row(name, r, now, &cols),
                };
                clip(line.trim_end(), width)
            }),
    );
    out
}

fn shown_pools<'a>(
    pools: &'a std::collections::BTreeMap<String, PoolReading>,
    only_with_reading: &[&str],
) -> Vec<&'a str> {
    let mut names: Vec<&str> = POOLS
        .into_iter()
        .filter(|p| !only_with_reading.contains(p) || pools.contains_key(*p))
        .collect();
    for extra in pools.keys() {
        if !names.contains(&extra.as_str()) {
            names.push(extra);
        }
    }
    names
}

fn pool_row(name: &str, r: &PoolReading, now: DateTime<Utc>, cols: &PoolColumns) -> String {
    match (name == quota::POOL_ZEN, r.windows.is_empty()) {
        (true, true) => zen_row(name, r, cols),
        (false, true) => no_window_row(name, r, cols),
        (_, false) => window_row(name, r, now, cols),
    }
}

fn zen_row(name: &str, r: &PoolReading, cols: &PoolColumns) -> String {
    let note = if pool_state(r).0 == "ok" {
        "* public work only"
    } else {
        ""
    };
    let resets = r
        .cooling_until
        .as_deref()
        .map(quota::short_time)
        .unwrap_or_else(|| "-".into());
    format!(
        "{}{}{}{}{}{}",
        pad(name, 14),
        pad("no signal", cols.five_h + cols.seven_d + cols.scoped),
        pad(&state_cell(name, r), cols.state),
        pad(&resets, 15),
        pad("-", 11),
        note
    )
}

fn no_window_row(name: &str, r: &PoolReading, cols: &PoolColumns) -> String {
    let why = r
        .error
        .clone()
        .or_else(|| r.reason.clone())
        .unwrap_or_else(|| "-".into());
    format!(
        "{}{}{}{}{}{}",
        pad(name, 14),
        pad("-", cols.five_h),
        pad("-", cols.seven_d),
        pad("-", cols.scoped),
        pad(&state_cell(name, r), cols.state),
        why
    )
}

fn unscoped_windows(r: &PoolReading) -> impl Iterator<Item = &quota::Window> {
    r.windows.iter().filter(|w| w.scope_model.is_none())
}

fn most_used<'a>(
    windows: impl Iterator<Item = &'a quota::Window>,
    now: DateTime<Utc>,
) -> Option<&'a quota::Window> {
    windows.max_by(|a, b| {
        a.used_at(now)
            .partial_cmp(&b.used_at(now))
            .unwrap_or(std::cmp::Ordering::Equal)
    })
}

fn state_cell(name: &str, r: &PoolReading) -> String {
    let (state, shown) = pool_state(r);
    let public_only = name == quota::POOL_ZEN && r.windows.is_empty() && state == "ok";
    let shown = if public_only { "ok*".into() } else { shown };
    mark(shown, r.manual_state.is_some_and(|s| s.as_str() == state))
}

fn scoped_cell(r: &PoolReading, now: DateTime<Utc>) -> String {
    let scoped = r.windows.iter().filter(|w| w.scope_model.is_some());
    most_used(scoped, now)
        .map(|w| {
            let scope = w.scope_model.as_deref().unwrap_or_default();
            mark(format!("{scope} {}", pct(w.used_at(now))), w.manual)
        })
        .unwrap_or_else(|| "-".into())
}

fn unscoped_cell(r: &PoolReading, mins: u64, now: DateTime<Utc>) -> String {
    let manual = unscoped_window(r, mins).is_some_and(|w| w.manual);
    mark(unscoped_pct(r, mins, now), manual)
}

fn window_row(name: &str, r: &PoolReading, now: DateTime<Utc>, cols: &PoolColumns) -> String {
    let resets = most_used(unscoped_windows(r), now)
        .and_then(|w| w.resets_at.as_deref())
        .map(quota::short_time)
        .unwrap_or_else(|| "-".into());
    let headroom = unscoped_windows(r)
        .map(|w| w.headroom_per_h(now))
        .fold(f64::INFINITY, f64::min);
    let headroom = if headroom.is_finite() {
        format!("{:.1}%", headroom * 100.0)
    } else {
        "-".into()
    };
    format!(
        "{}{}{}{}{}{}{}",
        pad(name, 14),
        pad(&unscoped_cell(r, 300, now), cols.five_h),
        pad(&unscoped_cell(r, 10_080, now), cols.seven_d),
        pad(&scoped_cell(r, now), cols.scoped),
        pad(&state_cell(name, r), cols.state),
        pad(&resets, 15),
        headroom
    )
}

fn pool_state(r: &PoolReading) -> (&str, String) {
    let state = if r.state.is_empty() {
        "unknown"
    } else {
        r.state.as_str()
    };
    let shown = if state == "ok" {
        "ok".to_string()
    } else {
        state.to_ascii_uppercase()
    };
    (state, shown)
}

fn unscoped_window(r: &PoolReading, mins: u64) -> Option<&quota::Window> {
    unscoped_windows(r).find(|w| w.minutes == mins)
}

fn unscoped_pct(r: &PoolReading, mins: u64, now: DateTime<Utc>) -> String {
    unscoped_window(r, mins)
        .map(|w| pct(w.used_at(now)))
        .unwrap_or_else(|| "-".into())
}

pub enum TelemetryCommand {
    Run,
    Ensure,
    Url,
    Open(Option<RunScreen>),
    CollectOnce,
}

pub struct RunScreen {
    pub run: String,
    pub mode: Option<RunMode>,
    pub board: Option<RunBoard>,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum RunMode {
    Checkin,
    Triage,
    Plan,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum RunBoard {
    Verdict,
    Map,
}

pub fn run(ctx: &RuntimeContext, command: TelemetryCommand) -> Result<ExitCode> {
    match command {
        TelemetryCommand::Run => space(ctx),
        TelemetryCommand::Ensure => {
            output::println(&ensure(ctx, &PaneHost::of(ctx), false)?.line());
            Ok(ExitCode::SUCCESS)
        }
        TelemetryCommand::Url => Ok(print_url(&ctx.paths.state_root)),
        TelemetryCommand::Open(screen) => open(ctx, screen.as_ref()),
        TelemetryCommand::CollectOnce => collect_once(ctx),
    }
}

fn collect_once(ctx: &RuntimeContext) -> Result<ExitCode> {
    let root = ctx.paths.state_root.clone();
    let now = clock::now();
    let held = match lock::acquire(&root, &lock::this_process(&clock::stamp(now), ctx))? {
        Ok(held) => held,
        Err(other) => {
            eprintln!(
                "horch: a live collector (pid {}) holds the telemetry lock",
                other.pid
            );
            return Ok(ExitCode::from(horch::exit::COLLECTOR_HELD));
        }
    };
    let mut c = Collector::open_in(ctx, Locations::from_context(ctx), Probing::Scheduled, now)?;
    let snap = c.tick(now);
    held.release();
    let snap = snap?;
    eprintln!(
        "telemetry: 1 tick, {} live pane(s), {} unread record(s)",
        snap.live.len(),
        snap.unread.len()
    );
    Ok(ExitCode::SUCCESS)
}

fn space(ctx: &RuntimeContext) -> Result<ExitCode> {
    install_signal_handlers();
    let root = ctx.paths.state_root.clone();
    let started_for = start::started_for();
    mark_start(&root, started_for.as_deref());
    let me = lock::this_process(&clock::now_stamp(), ctx);
    let held = match lock::acquire(&root, &me)? {
        Ok(held) => held,
        Err(other) => return Ok(locked(&root, &other, started_for.as_deref())),
    };
    finish_start(ctx, &root, started_for.as_deref());
    let running = Running::start(ctx, held)?;
    let tick = Duration::from_millis(
        super::quotacmd::load_policy(ctx, &root)
            .map(|p| p.tick_ms)
            .unwrap_or(2000),
    );
    collect_until_stopped(running, tick);
    Ok(ExitCode::SUCCESS)
}

fn finish_start(ctx: &RuntimeContext, root: &Path, started_for: Option<&str>) {
    let Some(request) = start::current(root) else {
        return;
    };
    if started_for == Some(request.id.as_str()) {
        if let Err(e) = record_last_start(root, &request) {
            eprintln!("horch: could not record the telemetry workspace: {e:#}");
        }
    }
    close_after_claim(ctx, root, &request, started_for);
    start::clear(root);
}

fn last_start_path(root: &Path) -> PathBuf {
    horch_core::telemetry::dir(root).join("last-start.json")
}

fn record_last_start(root: &Path, request: &start::Request) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(request)?;
    fsx::write_atomic(&last_start_path(root), &bytes, fsx::PRIVATE_FILE)?;
    Ok(())
}

fn last_start(root: &Path) -> Option<start::Request> {
    let bytes = std::fs::read(last_start_path(root)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn mark_start(root: &Path, started_for: Option<&str>) {
    match started_for {
        Some(id) => {
            if let Err(e) = start::mark(root, id, &clock::now_stamp()) {
                eprintln!("horch: could not mark the telemetry collector start: {e:#}");
            }
        }
        None => report_failed_start(root),
    }
}

fn locked(root: &Path, other: &lock::LockInfo, started_for: Option<&str>) -> ExitCode {
    if let Some(id) = started_for {
        eprintln!(
            "horch: collector pid {} is live; this telemetry collector start ends",
            other.pid
        );
        start::withdraw(root, id);
        return ExitCode::SUCCESS;
    }
    output::println(&live_line(other.pid, served_by(root, other)));
    ExitCode::SUCCESS
}

fn live_line(pid: u32, url: Option<String>) -> String {
    let url = url.unwrap_or_else(|| "http server unavailable".to_string());
    format!("telemetry collector is live (pid {pid}): {url}")
}

fn collect_until_stopped(running: Running, tick: Duration) {
    let pane = std::io::stdout()
        .is_terminal()
        .then(|| Pane::new(std::io::stdout()));
    collect_ticks(running, tick, &SHUTDOWN, pane);
}

fn collect_ticks(
    mut running: Running,
    tick: Duration,
    stop: &AtomicBool,
    mut pane: Option<Pane<std::io::Stdout>>,
) {
    let (tx, rx) = std::sync::mpsc::channel();
    running.live().wake.set_waker(tx);
    let mut status = Status {
        url: running.url().map(str::to_string),
        pid: std::process::id(),
        ..Status::default()
    };
    show(&mut pane, &status);
    status::run_ticks(tick, &rx, stop, || {
        let began = Instant::now();
        let outcome = running
            .tick(clock::now())
            .map(drop)
            .map_err(|e| format!("{e:#}"));
        status.record(began.elapsed(), outcome);
        status.in_flight = running.in_flight(clock::now());
        show(&mut pane, &status);
    });
}

fn show(pane: &mut Option<Pane<std::io::Stdout>>, status: &Status) {
    match pane {
        Some(pane) => {
            let _ = pane.draw(status);
        }
        None => {
            if let Some(e) = &status.last_error {
                eprintln!("horch telemetry: {e}");
            }
        }
    }
}

const PANE_CHECK_TIMEOUT: Duration = Duration::from_secs(5);

pub enum Address {
    Served(String),
    Unavailable(u32),
    Starting,
}

impl Address {
    pub fn line(&self) -> String {
        match self {
            Address::Served(url) => format!("telemetry: {url}"),
            Address::Unavailable(pid) => {
                format!("telemetry: http server unavailable (collector pid {pid})")
            }
            Address::Starting => {
                "telemetry: starting (run 'horch telemetry url' once ready)".to_string()
            }
        }
    }
}

pub fn ensure(ctx: &RuntimeContext, herdr: &PaneHost, quiet: bool) -> Result<Address> {
    let root = &ctx.paths.state_root;
    if ensure_current(ctx, herdr, quiet, &ctx.bins.exe()?, true)? {
        return Ok(wait_for_url(root).map_or(Address::Starting, Address::Served));
    }
    Ok(match lock::holder(root) {
        Holder::Live(info) => {
            served_by(root, &info).map_or(Address::Unavailable(info.pid), Address::Served)
        }
        _ => Address::Starting,
    })
}

fn served_by(root: &Path, info: &lock::LockInfo) -> Option<String> {
    let text = std::fs::read_to_string(server::server_file(root)).ok()?;
    let served: server::ServerInfo = serde_json::from_str(&text).ok()?;
    (served.pid == info.pid && served.pid_start == info.pid_start).then_some(served.url)
}

fn served_url(root: &Path) -> Option<String> {
    match lock::holder(root) {
        Holder::Live(info) => served_by(root, &info),
        _ => None,
    }
}

fn wait_for_url(root: &Path) -> Option<String> {
    let until = Instant::now() + URL_WAIT;
    loop {
        let url = served_url(root);
        if url.is_some() || Instant::now() >= until {
            return url;
        }
        std::thread::sleep(URL_POLL);
    }
}

fn print_url(root: &Path) -> ExitCode {
    match served_url(root) {
        Some(url) => {
            output::println(&url);
            ExitCode::SUCCESS
        }
        None => {
            eprintln!("horch: no live telemetry server; run 'horch telemetry ensure'");
            ExitCode::FAILURE
        }
    }
}

#[cfg(unix)]
const NO_KEY: &str = "horch: this page only reads, because horch has no key for it. \
                      Restart the telemetry collector, then run 'horch telemetry open' again";

#[cfg(not(unix))]
const NO_KEY: &str = "horch: this page only reads, because its key needs a Unix host. \
                      Set an override with 'horch quota set'";

fn open(ctx: &RuntimeContext, screen: Option<&RunScreen>) -> Result<ExitCode> {
    let address = match served_url(&ctx.paths.state_root) {
        Some(url) => Address::Served(url),
        None => ensure(ctx, &PaneHost::of(ctx), true)?,
    };
    let Address::Served(base) = address else {
        eprintln!("horch: {}", address.line());
        return Ok(ExitCode::FAILURE);
    };
    let url = match screen {
        Some(screen) => run_screen_url(&base, screen),
        None => base.clone(),
    };
    output::println(&url);
    let link = server::write_link(&ctx.paths.state_root, &base, &url);
    if link.is_none() {
        eprintln!("{NO_KEY}");
    }
    open_in_browser(ctx, link.as_deref().unwrap_or(&url))?;
    Ok(ExitCode::SUCCESS)
}

fn run_screen_url(base: &str, screen: &RunScreen) -> String {
    let mut url = format!("{base}?view=runs&run={}", percent_encoded(&screen.run));
    let choices = [
        ("mode", screen.mode.and_then(|m| m.to_possible_value())),
        ("board", screen.board.and_then(|b| b.to_possible_value())),
    ];
    for (key, value) in choices {
        if let Some(value) = value {
            url.push_str(&format!("&{key}={}", value.get_name()));
        }
    }
    url
}

fn percent_encoded(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

pub fn open_in_browser(ctx: &RuntimeContext, url: &str) -> Result<()> {
    let (program, mut args) = match &ctx.settings.browser_bin {
        Some(bin) => (bin.clone(), Vec::new()),
        None => default_browser(),
    };
    args.push(url.to_string());
    let status = std::process::Command::new(&program)
        .args(&args)
        .stdin(std::process::Stdio::null())
        .status()
        .with_context(|| format!("running {}", program.display()))?;
    if !status.success() {
        bail!("{} exited with {status}", program.display());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn default_browser() -> (PathBuf, Vec<String>) {
    ("open".into(), Vec::new())
}

#[cfg(windows)]
fn default_browser() -> (PathBuf, Vec<String>) {
    (
        "cmd".into(),
        vec!["/C".into(), "start".into(), String::new()],
    )
}

#[cfg(all(unix, not(target_os = "macos")))]
fn default_browser() -> (PathBuf, Vec<String>) {
    ("xdg-open".into(), Vec::new())
}

pub fn restart_if_stale(ctx: &RuntimeContext, herdr: &PaneHost, installed: &Path) -> Result<()> {
    ensure_current(ctx, herdr, false, installed, false).map(|_| ())
}

fn ensure_current(
    ctx: &RuntimeContext,
    herdr: &PaneHost,
    quiet: bool,
    exe: &Path,
    start_if_none: bool,
) -> Result<bool> {
    let root = &ctx.paths.state_root;
    let stopped = match lock::holder(root) {
        Holder::Live(info)
            if lock::runs_other_binary(&info, horch_core::exeid::exe_identity(exe).as_ref()) =>
        {
            if !replace_other_binary(root, &info, exe, quiet) {
                return Ok(false);
            }
            Some(info)
        }
        Holder::Live(info) => {
            report_live(&info, quiet);
            return Ok(false);
        }
        _ if start_if_none => None,
        _ => return Ok(false),
    };
    if start_pending(ctx, root, quiet) {
        return Ok(true);
    }
    let started = start(ctx, herdr, exe, stopped.as_ref())?;
    if !quiet {
        output::println(&format!(
            "telemetry collector starting: workspace {}, pane {}",
            started.workspace_id, started.pane_id
        ));
    }
    Ok(true)
}

fn candidate_hosts(ctx: &RuntimeContext, primary: &PaneHost) -> Vec<PaneHost> {
    let mut out = vec![primary.clone()];
    for h in horch_core::workspace::Hosts::reachable(ctx).hosts {
        if h.backend() != primary.backend() {
            out.push(h);
        }
    }
    out
}

fn host_holding_collector(
    ctx: &RuntimeContext,
    primary: &PaneHost,
    workspace_id: Option<&str>,
    pane_id: Option<&str>,
) -> Option<PaneHost> {
    let has_workspace = |host: &PaneHost, id: &str| {
        host.workspace_list()
            .is_ok_and(|all| all.iter().any(|w| w.workspace_id == id))
    };
    candidate_hosts(ctx, primary).into_iter().find(|host| {
        workspace_id.is_some_and(|id| has_workspace(host, id))
            || pane_id.is_some_and(|id| host.pane_get(id).is_ok())
    })
}

fn replace_other_binary(root: &Path, info: &lock::LockInfo, exe: &Path, quiet: bool) -> bool {
    match lock::stop(root, info, Duration::from_secs(5)) {
        Err(e) => {
            eprintln!(
                "horch: telemetry collector pid {} runs another binary, but horch did not stop it: {e:#}. To replace it, first check that pid {} runs `horch telemetry collect` (`ps -p {} -o command=`), then stop it, and run `horch telemetry ensure` again.",
                info.pid, info.pid, info.pid
            );
            report_live(info, quiet);
            false
        }
        Ok(_) => {
            output::println(&replaced_line(info.pid, info.exe.as_ref(), exe));
            true
        }
    }
}

fn replaced_line(pid: u32, ran: Option<&horch_core::exeid::ExeIdentity>, exe: &Path) -> String {
    let now = exe.canonicalize().unwrap_or_else(|_| exe.to_path_buf());
    let why = match ran {
        None => "it did not record its binary".to_string(),
        Some(r) if Path::new(&r.path) == now => {
            format!(
                "{} was rebuilt or reinstalled after it started",
                now.display()
            )
        }
        Some(r) => format!("it ran {}, not {}", r.path, now.display()),
    };
    format!("stopped telemetry collector pid {pid}: {why}")
}

fn start_pending(ctx: &RuntimeContext, root: &Path, quiet: bool) -> bool {
    let pane_ended = |request: &start::Request| {
        PaneHost::for_backend(ctx, request.backend)
            .with_timeout(PANE_CHECK_TIMEOUT)
            .pane_ended(&request.pane_id)
    };
    match start::pending_with(root, pane_ended) {
        start::Pending::Starting(request) => {
            report_starting(&request, quiet);
            true
        }
        start::Pending::Failed(request, why) => {
            eprintln!(
                "horch: the telemetry collector start in workspace {} failed: {why}; starting it again",
                request.workspace_id
            );
            start::clear(root);
            false
        }
        start::Pending::None => false,
    }
}

fn report_live(info: &lock::LockInfo, quiet: bool) {
    if !quiet {
        output::println(&format!(
            "telemetry collector is live: pid {}{}{}",
            info.pid,
            info.workspace_id
                .as_deref()
                .map(|w| format!(", workspace {w}"))
                .unwrap_or_default(),
            info.pane_id
                .as_deref()
                .map(|p| format!(", pane {p}"))
                .unwrap_or_default(),
        ));
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum LiveIn {
    Nothing,
    Workspace(String),
    Unknown,
}

fn live_collector_in(herdr: &PaneHost, root: &Path) -> LiveIn {
    let Holder::Live(info) = lock::holder(root) else {
        return LiveIn::Nothing;
    };
    info.pane_id
        .and_then(|pane| workspace_of(herdr, &pane, info.workspace_id))
        .map_or(LiveIn::Unknown, LiveIn::Workspace)
}

fn workspace_of(herdr: &PaneHost, pane: &str, recorded: Option<String>) -> Option<String> {
    herdr
        .pane_get(pane)
        .ok()
        .and_then(|p| p.workspace_id)
        .or(recorded)
        .or_else(|| pane.split_once(':').map(|(w, _)| w.to_string()))
}

fn is_telemetry_workspace(w: &Workspace) -> bool {
    w.label.as_deref() == Some(WORKSPACE_LABEL)
}

fn old_collector_workspaces(listed: &[Workspace], live: &LiveIn) -> Vec<String> {
    if *live == LiveIn::Unknown {
        return Vec::new();
    }
    listed
        .iter()
        .filter(|w| is_telemetry_workspace(w))
        .filter(|w| *live != LiveIn::Workspace(w.workspace_id.clone()))
        .map(|w| w.workspace_id.clone())
        .collect()
}

fn start(
    ctx: &RuntimeContext,
    herdr: &PaneHost,
    exe: &Path,
    stopped: Option<&lock::LockInfo>,
) -> Result<start::Request> {
    let stopped_pane = stopped.and_then(|info| info.pane_id.as_deref());
    let mut create_host = stopped
        .and_then(|info| {
            host_holding_collector(ctx, herdr, info.workspace_id.as_deref(), stopped_pane)
        })
        .unwrap_or_else(|| herdr.clone());
    let id = start::new_id();
    let command = collector_command(ctx, exe, &id);
    for host in candidate_hosts(ctx, &create_host) {
        let Ok(mut all) = host.workspace_list() else {
            continue;
        };
        if host.backend() != herdr.backend() {
            all.retain(|w| held_own_collector(&ctx.paths.state_root, &host, w, stopped));
        }
        if all.iter().any(is_telemetry_workspace) {
            create_host = host.clone();
        }
        let live = live_collector_in(&host, &ctx.paths.state_root);
        let old = old_collector_workspaces(&all, &live);
        if let Some(started) = start_in_old(ctx, &host, &id, &command, &old, stopped_pane)? {
            return Ok(started);
        }
    }
    start_in_new(ctx, &create_host, &id, &command)
}

fn held_own_collector(
    root: &Path,
    host: &PaneHost,
    workspace: &Workspace,
    stopped: Option<&lock::LockInfo>,
) -> bool {
    let id = Some(workspace.workspace_id.as_str());
    let started_here = last_start(root)
        .is_some_and(|r| r.backend == host.backend() && Some(r.workspace_id.as_str()) == id);
    started_here
        || stopped.is_some_and(|info| {
            info.workspace_id.as_deref() == id
                || info
                    .pane_id
                    .as_deref()
                    .and_then(|pane| host.pane_get(pane).ok())
                    .is_some_and(|pane| pane.workspace_id.as_deref() == id)
        })
}

fn start_request(
    ctx: &RuntimeContext,
    host: &PaneHost,
    id: &str,
    ws: &str,
    pane: &str,
) -> start::Request {
    start::Request {
        id: id.to_string(),
        requested_at: clock::now_stamp(),
        workspace_id: ws.to_string(),
        pane_id: pane.to_string(),
        herdr: ctx.bins.harness.herdr.clone(),
        backend: host.backend(),
    }
}

fn start_in_old(
    ctx: &RuntimeContext,
    herdr: &PaneHost,
    id: &str,
    command: &str,
    old: &[String],
    stopped_pane: Option<&str>,
) -> Result<Option<start::Request>> {
    let reusable = old
        .iter()
        .find_map(|ws| Some((ws, reusable_pane(herdr, ws, stopped_pane)?)));
    let Some((ws, pane)) = reusable else {
        return Ok(None);
    };
    let request = start_request(ctx, herdr, id, ws, &pane);
    start::record(&ctx.paths.state_root, &request)?;
    let registry = Mailbox::in_context(ctx, ws);
    if typed_line::run_in_new_pane(herdr, &pane, registry.dir(), command).is_err() {
        eprintln!(
            "horch: the telemetry collector did not start in the old workspace {ws}; starting it in a new one"
        );
        return Ok(None);
    }
    Ok(Some(request))
}

fn reusable_pane(herdr: &PaneHost, ws: &str, stopped_pane: Option<&str>) -> Option<String> {
    let panes = herdr.pane_list(ws).ok()?;
    let [only] = panes.as_slice() else {
        return None;
    };
    let ends_with_collector =
        herdr.backend() == Backend::Hc && stopped_pane == Some(only.pane_id.as_str());
    (!ends_with_collector).then(|| only.pane_id.clone())
}

fn start_in_new(
    ctx: &RuntimeContext,
    herdr: &PaneHost,
    id: &str,
    command: &str,
) -> Result<start::Request> {
    let root = &ctx.paths.state_root;
    let ws = herdr
        .workspace_create(WORKSPACE_LABEL, None, false)
        .inspect_err(|_| start::clear(root))
        .context("creating the telemetry workspace")?;
    let request = start_request(ctx, herdr, id, &ws.workspace_id, &ws.root_pane_id);
    start::record(root, &request)?;
    let registry = Mailbox::in_context(ctx, &ws.workspace_id);
    typed_line::run_in_new_pane(herdr, &ws.root_pane_id, registry.dir(), command)
        .inspect_err(|_| start::clear(root))?;
    Ok(request)
}

fn report_starting(request: &start::Request, quiet: bool) {
    if !quiet {
        output::println(&format!(
            "telemetry collector is starting: workspace {}, pane {}",
            request.workspace_id, request.pane_id
        ));
    }
}

pub(crate) fn report_failed_start(root: &Path) {
    if let start::Pending::Failed(request, why) = start::pending(root) {
        eprintln!(
            "horch: the telemetry collector start in workspace {} failed: {why}; `horch telemetry ensure` starts it again",
            request.workspace_id
        );
    }
}

fn close_after_claim(
    ctx: &RuntimeContext,
    root: &Path,
    request: &start::Request,
    started_for: Option<&str>,
) {
    let herdr = PaneHost::for_backend(ctx, request.backend);
    let Ok(mut others) = herdr.workspace_list() else {
        return;
    };
    if started_for == Some(request.id.as_str()) {
        others.retain(|w| w.workspace_id != request.workspace_id);
    }
    if !others.iter().any(is_telemetry_workspace) {
        return;
    }
    for ws in old_collector_workspaces(&others, &live_collector_in(&herdr, root)) {
        if let Err(e) = herdr.workspace_close(&ws) {
            eprintln!("horch: could not close the old telemetry workspace {ws}: {e:#}");
        }
    }
}

fn collector_command(ctx: &RuntimeContext, exe: &Path, id: &str) -> String {
    let mut args = vec!["telemetry".to_string()];
    if let Some(dir) = super::path_text(ctx.paths.state_override.as_deref()) {
        args.push("--state-dir".into());
        args.push(dir);
    }
    let data_root = ctx.paths.data_root.to_string_lossy();
    let port = ctx.settings.telemetry_port.map(|p| p.to_string());
    let mut env = vec![
        ("HORCH_DATA_DIR", data_root.as_ref()),
        (start::START_ENV, id),
    ];
    env.extend(port.as_deref().map(|p| ("HORCH_TELEMETRY_PORT", p)));
    let herdr = super::path_text(ctx.bins.overrides.herdr.as_deref());
    env.extend(herdr.as_deref().map(|bin| ("HORCH_HERDR_BIN", bin)));
    horch_core::workspace::paneshell::PaneShell::host().command_line_with_env(exe, &env, &args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_collector_command_passes_a_set_telemetry_port_only() {
        let command = |env: horch_core::runtime::MapEnv| {
            let ctx = RuntimeContext::from_env(&env).unwrap();
            collector_command(&ctx, Path::new("/bin/horch"), "id-1")
        };
        let env = horch_core::runtime::MapEnv::new("/");
        let unset = command(env.clone());
        assert!(!unset.contains("HORCH_TELEMETRY_PORT"), "{unset}");
        let set = command(env.with("HORCH_TELEMETRY_PORT", "0"));
        assert!(set.contains("HORCH_TELEMETRY_PORT"), "{set}");
        assert!(set.contains("id-1"), "{set}");
    }

    #[test]
    fn the_collector_command_passes_a_set_herdr_only() {
        let command = |env: horch_core::runtime::MapEnv| {
            let ctx = RuntimeContext::from_env(&env).unwrap();
            collector_command(&ctx, Path::new("/bin/horch"), "id-1")
        };
        let env = horch_core::runtime::MapEnv::new("/");
        let unset = command(env.clone());
        assert!(!unset.contains("HORCH_HERDR_BIN"), "{unset}");
        let set = command(env.with("HORCH_HERDR_BIN", "/opt/own-herdr"));
        assert!(set.contains("/opt/own-herdr"), "{set}");
    }

    #[test]
    fn the_replace_line_says_what_changed() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().canonicalize().unwrap().join("horch");
        std::fs::write(&bin, b"new").unwrap();
        let other = dir.path().canonicalize().unwrap().join("old-horch");
        let id = |p: &Path| horch_core::exeid::ExeIdentity {
            path: p.display().to_string(),
            len: 3,
            mtime_ns: 1,
        };
        assert_eq!(
            replaced_line(7, Some(&id(&bin)), &bin),
            format!(
                "stopped telemetry collector pid 7: {} was rebuilt or reinstalled after it started",
                bin.display()
            )
        );
        assert_eq!(
            replaced_line(7, Some(&id(&other)), &bin),
            format!(
                "stopped telemetry collector pid 7: it ran {}, not {}",
                other.display(),
                bin.display()
            )
        );
        assert_eq!(
            replaced_line(7, None, &bin),
            "stopped telemetry collector pid 7: it did not record its binary"
        );
    }

    #[test]
    fn pct_never_prints_a_negative_zero() {
        assert_eq!(pct(-0.0004), "0%");
        assert_eq!(pct(-0.0), "0%");
        assert_eq!(pct(0.0), "0%");
        assert_eq!(pct(0.256), "26%");
        assert_eq!(pct(-0.25), "-25%");
    }

    #[test]
    fn google_pool_row_only_with_a_reading_on_the_screen() {
        let mut pools = std::collections::BTreeMap::new();
        let now = Utc::now();
        let has_google = |rows: &[String]| rows.iter().any(|r| r.starts_with("google "));
        assert!(has_google(&pool_table(&pools, now, 100, &[])));
        assert!(!has_google(&pool_table(
            &pools,
            now,
            100,
            &[quota::POOL_GOOGLE]
        )));
        pools.insert(quota::POOL_GOOGLE.to_string(), PoolReading::default());
        assert!(has_google(&pool_table(
            &pools,
            now,
            100,
            &[quota::POOL_GOOGLE]
        )));
    }

    #[test]
    fn a_pool_that_horch_does_not_know_comes_after_the_known_pools() {
        let pools =
            std::collections::BTreeMap::from([("a-new-pool".to_string(), PoolReading::default())]);
        let rows = pool_table(&pools, Utc::now(), 100, &[]);
        let names: Vec<&str> = rows
            .iter()
            .filter_map(|row| row.split_whitespace().next())
            .collect();
        assert_eq!(
            names,
            [
                "POOL",
                "claude",
                "codex",
                "opencode-zen",
                "google",
                "local",
                "a-new-pool"
            ]
        );
    }

    #[test]
    fn pool_table_rows_by_kind() {
        use horch_core::routing::quota::Window;
        let now = DateTime::parse_from_rfc3339("2026-10-30T10:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let soon = Some("2026-10-30T12:00:00Z".to_string());
        let mut pools = std::collections::BTreeMap::new();
        pools.insert(
            quota::POOL_ZEN.to_string(),
            PoolReading {
                state: "ok".into(),
                ..PoolReading::default()
            },
        );
        pools.insert(
            quota::POOL_GOOGLE.to_string(),
            PoolReading {
                state: "cooling".into(),
                error: Some("boom".into()),
                reason: Some("ignored".into()),
                ..PoolReading::default()
            },
        );
        pools.insert(
            "codex".to_string(),
            PoolReading {
                state: "ok".into(),
                windows: vec![
                    Window::new(300, 0.25, soon.clone(), None),
                    Window::new(10_080, 0.5, soon.clone(), None),
                    Window::new(10_080, 0.75, soon, Some("fable".into())),
                ],
                ..PoolReading::default()
            },
        );
        let rows = pool_table(&pools, now, 120, &[]);
        let want = [
            "POOL          5h      7d     scoped        state       resets         headroom/h",
            "claude        no reading",
            "codex         25%     50%    fable 75%     ok          Fri 12:00Z     25.0%",
            "opencode-zen  no signal                    ok*         -              -          * public work only",
            "google        -       -      -             COOLING     boom",
            "local         no reading",
        ];
        assert_eq!(rows, want);
    }

    #[test]
    fn pool_table_marks_manual_values_and_stays_aligned() {
        use horch_core::routing::quota::{State, Window};
        let now = DateTime::parse_from_rfc3339("2026-10-30T10:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let forced = |state: &str, manual_state| PoolReading {
            state: state.into(),
            manual_state: Some(manual_state),
            ..PoolReading::default()
        };
        let mut codex = forced("tight", State::Tight);
        codex.windows = vec![
            Window::new(300, 1.0, None, None),
            Window::new(10_080, 0.5, None, None),
        ];
        codex.windows[0].manual = true;
        let pools = std::collections::BTreeMap::from([
            ("codex".to_string(), codex),
            (quota::POOL_ZEN.to_string(), forced("ok", State::Ok)),
            ("local".to_string(), forced("broken", State::Ok)),
        ]);
        let rows = pool_table(&pools, now, 120, &[]);
        let want = [
            "POOL          5h           7d     scoped        state         resets         headroom/h",
            "claude        no reading",
            "codex         100%(manual) 50%    -             TIGHT(manual) -              0.0%",
            "opencode-zen  no signal                         ok*(manual)   -              -          * public work only",
            "google        no reading",
            "local         -            -      -             BROKEN        -",
        ];
        assert_eq!(rows, want);
    }

    #[test]
    fn spc_02_the_locked_line_names_the_pid_and_the_url() {
        assert_eq!(
            live_line(4242, Some("http://127.0.0.1:4690/".into())),
            "telemetry collector is live (pid 4242): http://127.0.0.1:4690/"
        );
        assert_eq!(
            live_line(4242, None),
            "telemetry collector is live (pid 4242): http server unavailable"
        );
    }

    #[cfg(unix)]
    fn fake_collector(
        state: &Path,
        exe: Option<horch_core::exeid::ExeIdentity>,
    ) -> (u32, std::sync::mpsc::Receiver<()>) {
        let mut child = std::process::Command::new("/bin/sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let pid = child.id();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = child.wait();
            let _ = tx.send(());
        });
        let tel = horch_core::telemetry::dir(state);
        std::fs::create_dir_all(tel.join("collector.lock")).unwrap();
        let info = lock::LockInfo {
            pid,
            started_at: "2026-10-04T15:39:46Z".into(),
            pid_start: horch_core::procid::start_time(pid),
            exe,
            ..lock::LockInfo::default()
        };
        std::fs::write(
            tel.join("collector.json"),
            serde_json::to_string(&info).unwrap(),
        )
        .unwrap();
        (pid, rx)
    }

    #[cfg(unix)]
    #[test]
    fn spc_03_ensure_restarts_an_older_collector_that_stops_within_the_stop_wait_in_1_of_5_runs() {
        assert!(
            (0..5).any(|_| older_collector_is_restarted()),
            "in all 5 runs restart_if_stale left the older collector"
        );
    }

    #[cfg(unix)]
    fn older_collector_is_restarted() -> bool {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        let bin = tmp.path().join("horch");
        std::fs::write(&bin, b"new build").unwrap();
        let ctx = RuntimeContext::from_env(&horch_core::runtime::MapEnv {
            exe: Some(bin.clone()),
            ..horch_core::runtime::MapEnv::new("/")
                .with("HORCH_STATE_DIR", &state.to_string_lossy())
        })
        .unwrap();
        let herdr = crate::test_support::herdr_at(&tmp.path().join("no-herdr"));
        restart_if_stale(&ctx, &herdr, &bin).expect("none live: nothing to do");

        let (pid, ended) = fake_collector(&state, horch_core::exeid::exe_identity(&bin));
        if horch_core::procid::start_time(pid).is_none() {
            return true;
        }
        ensure(&ctx, &herdr, true).expect("the current binary is left alone");
        restart_if_stale(&ctx, &herdr, &bin).unwrap();
        assert!(ended.recv_timeout(Duration::from_millis(200)).is_err());
        std::fs::remove_dir_all(horch_core::telemetry::dir(&state)).unwrap();
        // SAFETY: our own child, still unreaped by its waiter.
        unsafe { libc::kill(pid as i32, libc::SIGKILL) };
        ended.recv_timeout(Duration::from_secs(60)).unwrap();

        let older = horch_core::exeid::ExeIdentity {
            len: 1,
            ..horch_core::exeid::exe_identity(&bin).unwrap()
        };
        [None, Some(older)].into_iter().all(|exe| {
            let (_, ended) = fake_collector(&state, exe);
            let Err(err) = restart_if_stale(&ctx, &herdr, &bin) else {
                return false;
            };
            assert!(
                format!("{err:#}").contains("telemetry workspace"),
                "{err:#}"
            );
            ended
                .recv_timeout(Duration::from_secs(60))
                .expect("the stale collector was stopped");
            std::fs::remove_dir_all(horch_core::telemetry::dir(&state)).unwrap();
            true
        })
    }

    #[cfg(unix)]
    #[test]
    fn spc_03_ensure_leaves_a_collector_it_cannot_stop() {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        let bin = tmp.path().join("horch");
        std::fs::write(&bin, b"new build").unwrap();
        let ctx = RuntimeContext::from_env(&horch_core::runtime::MapEnv {
            exe: Some(bin.clone()),
            ..horch_core::runtime::MapEnv::new("/")
                .with("HORCH_STATE_DIR", &state.to_string_lossy())
        })
        .unwrap();
        let herdr = crate::test_support::herdr_at(&tmp.path().join("no-herdr"));
        let (pid, ended) = fake_collector(&state, None);
        let tel = horch_core::telemetry::dir(&state);
        let path = tel.join("collector.json");
        let mut info: lock::LockInfo =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        info.pid_start = None;
        std::fs::write(&path, serde_json::to_string(&info).unwrap()).unwrap();
        ensure(&ctx, &herdr, true).expect("a collector that cannot be stopped is not an error");
        restart_if_stale(&ctx, &herdr, &bin).expect("the install check is no error either");
        assert!(ended.recv_timeout(Duration::from_millis(200)).is_err());
        // SAFETY: our own child, still unreaped by its waiter.
        unsafe { libc::kill(pid as i32, libc::SIGKILL) };
        ended.recv_timeout(Duration::from_secs(60)).unwrap();
    }

    fn ws(id: &str, label: &str) -> horch_core::workspace::model::Workspace {
        serde_json::from_value(serde_json::json!({"workspace_id": id, "label": label})).unwrap()
    }

    #[test]
    fn spc_03_old_collector_workspaces() {
        let listed = [
            ws("w1", "multi-herdr"),
            ws("w2", WORKSPACE_LABEL),
            ws("w3", WORKSPACE_LABEL),
            ws("w4", "horch telemetry 2"),
        ];
        assert_eq!(
            old_collector_workspaces(&listed, &LiveIn::Nothing),
            ["w2", "w3"]
        );
        assert_eq!(
            old_collector_workspaces(&listed, &LiveIn::Workspace("w3".into())),
            ["w2"]
        );
        assert_eq!(
            old_collector_workspaces(&listed, &LiveIn::Workspace("w1".into())),
            ["w2", "w3"]
        );
        assert!(old_collector_workspaces(&listed, &LiveIn::Unknown).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn hcb_10_telemetry_is_not_started_twice_across_hosts() {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        let bin = tmp.path().join("horch");
        std::fs::write(&bin, b"build").unwrap();
        let herdr_bin = tmp.path().join("herdr");
        let hc_bin = tmp.path().join("hc");
        let app_bin = tmp.path().join("herdr-app");
        let sock = tmp.path().join("default.sock");
        std::fs::write(&sock, b"").unwrap();

        assert!(crate::test_support::write_warmed(
            &herdr_bin,
            "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n\
             d=$(dirname \"$0\")\n\
             printf '%s\\n' \"$*\" >> \"$d/herdr_calls\"\n\
             case \"$1 $2\" in\n\
             'workspace list') printf '{\"result\":{\"workspaces\":[{\"workspace_id\":\"w1\",\"label\":\"horch telemetry\"}]}}\\n' ;;\n\
             'pane list') printf '{\"result\":{\"panes\":[{\"pane_id\":\"w1:p1\",\"workspace_id\":\"w1\"}]}}\\n' ;;\n\
             'pane run') printf '{\"result\":{\"type\":\"ok\"}}\\n' ;;\n\
             *) exit 1 ;;\n\
             esac\n",
            &["warm"],
        )
        .status
        .success());
        assert!(crate::test_support::write_warmed(
            &hc_bin,
            "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n\
             case \"$1\" in\n\
             server) printf 'running\\n' ;;\n\
             *) exit 0 ;;\n\
             esac\n",
            &["warm"],
        )
        .status
        .success());
        assert!(crate::test_support::write_warmed(
            &app_bin,
            "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n\
             d=$(dirname \"$0\")\n\
             printf '%s\\n' \"$*\" >> \"$d/app_calls\"\n\
             case \"$1\" in\n\
             ls) printf '{\"spaces\":[]}\\n' ;;\n\
             status) printf '{\"ok\":true}\\n' ;;\n\
             do) echo CREATED_ON_HC >> \"$d/hc_created\"; printf '{\"space\":\"sp1\",\"tab\":\"tb1\",\"terminal\":\"t1\"}\\n' ;;\n\
             esac\n",
            &["warm"],
        )
        .status
        .success());

        let ctx = RuntimeContext::from_env(&horch_core::runtime::MapEnv {
            exe: Some(bin.clone()),
            ..horch_core::runtime::MapEnv::new("/")
                .with("HOME", &tmp.path().to_string_lossy())
                .with("HORCH_STATE_DIR", &state.to_string_lossy())
                .with("HORCH_HERDR_BIN", &herdr_bin.to_string_lossy())
                .with("HORCH_HC_BIN", &hc_bin.to_string_lossy())
                .with("HORCH_HERDR_APP_BIN", &app_bin.to_string_lossy())
                .with("HC_TERMINAL_SOCKET", &sock.to_string_lossy())
                .with("HC_TERMINAL_ID", "t2")
        })
        .unwrap();
        assert_eq!(ctx.herdr.backend, horch_core::runtime::Backend::Hc);
        let earlier = start::Request {
            id: "a".into(),
            workspace_id: "w1".into(),
            pane_id: "w1:p1".into(),
            ..start::Request::default()
        };
        start::record(&state, &earlier).unwrap();
        finish_start(&ctx, &state, Some("a"));
        assert_eq!(start::current(&state), None);

        ensure(&ctx, &PaneHost::of(&ctx), true).unwrap();
        assert!(
            !tmp.path().join("hc_created").exists(),
            "ensure must reuse the existing horch telemetry workspace on herdr instead of creating a second one on hc"
        );
        let herdr_calls = std::fs::read_to_string(tmp.path().join("herdr_calls")).unwrap();
        assert!(herdr_calls.contains("pane run w1:p1"), "{herdr_calls}");
    }

    #[cfg(unix)]
    fn herdr_fleet_beside_a_foreign_core(tmp: &Path) -> RuntimeContext {
        let sock = tmp.join("default.sock");
        std::fs::write(&sock, b"").unwrap();
        for (name, script) in [
            (
                "herdr",
                "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n\
                 printf '%s\\n' \"$*\" >> \"$(dirname \"$0\")/herdr_calls\"\n\
                 case \"$1 $2\" in\n\
                 'workspace list') printf '{\"result\":{\"workspaces\":[]}}\\n' ;;\n\
                 'workspace create') printf '{\"result\":{\"workspace\":{\"workspace_id\":\"w2\"},\"root_pane\":{\"pane_id\":\"w2:p1\"}}}\\n' ;;\n\
                 'pane run') printf '{\"result\":{\"type\":\"ok\"}}\\n' ;;\n\
                 *) exit 1 ;;\n\
                 esac\n",
            ),
            (
                "hc",
                "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n\
                 printf '%s\\n' \"$*\" >> \"$(dirname \"$0\")/hc_calls\"\n\
                 case \"$1\" in\n\
                 server) printf 'running\\n' ;;\n\
                 ls) printf '{\"terminals\":[{\"address\":\"t9\"}]}\\n' ;;\n\
                 get) printf '{\"address\":\"t9\",\"state\":\"running\",\"labels\":{\"herdr.space\":\"sp1\"}}\\n' ;;\n\
                 esac\n",
            ),
            (
                "herdr-app",
                "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n\
                 case \"$1\" in\n\
                 ls) printf '{\"spaces\":[{\"id\":\"sp1\",\"name\":\"horch telemetry\"}]}\\n' ;;\n\
                 status) printf '{\"ok\":true}\\n' ;;\n\
                 esac\n",
            ),
        ] {
            assert!(
                crate::test_support::write_warmed(&tmp.join(name), script, &["warm"])
                    .status
                    .success()
            );
        }
        let at = |name: &str| tmp.join(name).to_string_lossy().into_owned();
        RuntimeContext::from_env(&horch_core::runtime::MapEnv {
            exe: Some(tmp.join("herdr")),
            ..horch_core::runtime::MapEnv::new("/")
                .with("HOME", &tmp.to_string_lossy())
                .with("HORCH_BACKEND", "herdr")
                .with("HORCH_STATE_DIR", &at("state"))
                .with("HORCH_HERDR_BIN", &at("herdr"))
                .with("HORCH_HC_BIN", &at("hc"))
                .with("HORCH_HERDR_APP_BIN", &at("herdr-app"))
                .with("HC_TERMINAL_SOCKET", &sock.to_string_lossy())
        })
        .unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn a_start_types_into_no_telemetry_pane_of_another_fleet_on_another_host() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = herdr_fleet_beside_a_foreign_core(tmp.path());

        ensure(&ctx, &PaneHost::of(&ctx), true).unwrap();

        let hc_calls = std::fs::read_to_string(tmp.path().join("hc_calls")).unwrap();
        assert!(
            !hc_calls.lines().any(|call| call.starts_with("send")),
            "{hc_calls}"
        );
        let request = start::current(&ctx.paths.state_root).unwrap();
        assert_eq!(
            (request.backend, request.pane_id.as_str()),
            (Backend::Herdr, "w2:p1")
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_replaced_collector_starts_on_the_host_that_held_it() {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        let herdr_bin = tmp.path().join("herdr");
        let hc_bin = tmp.path().join("hc");
        let app_bin = tmp.path().join("herdr-app");
        let sock = tmp.path().join("default.sock");
        std::fs::write(&sock, b"").unwrap();
        for (bin, script) in [
            (
                &herdr_bin,
                "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n\
                 case \"$1 $2\" in\n\
                 'workspace list') printf '{\"result\":{\"workspaces\":[{\"workspace_id\":\"w1\",\"label\":\"renamed\"}]}}\\n' ;;\n\
                 'workspace create') printf '{\"result\":{\"workspace\":{\"workspace_id\":\"w2\"},\"root_pane\":{\"pane_id\":\"w2:p1\"}}}\\n' ;;\n\
                 'pane run') printf '{\"result\":{\"type\":\"ok\"}}\\n' ;;\n\
                 *) exit 1 ;;\n\
                 esac\n",
            ),
            (
                &hc_bin,
                "#!/bin/sh\nif [ \"$1\" = server ]; then printf 'running\\n'; fi\n",
            ),
            (
                &app_bin,
                "#!/bin/sh\ncase \"$1\" in\n\
                 ls) printf '{\"spaces\":[]}\\n' ;;\n\
                 status) printf '{\"ok\":true}\\n' ;;\n\
                 do) printf '{\"space\":\"sp1\",\"tab\":\"tb1\",\"terminal\":\"t1\"}\\n' ;;\n\
                 esac\n",
            ),
        ] {
            assert!(crate::test_support::write_warmed(bin, script, &["warm"])
                .status
                .success());
        }
        let ctx = RuntimeContext::from_env(&horch_core::runtime::MapEnv {
            exe: Some(herdr_bin.clone()),
            ..horch_core::runtime::MapEnv::new("/")
                .with("HOME", &tmp.path().to_string_lossy())
                .with("HORCH_STATE_DIR", &state.to_string_lossy())
                .with("HORCH_HERDR_BIN", &herdr_bin.to_string_lossy())
                .with("HORCH_HC_BIN", &hc_bin.to_string_lossy())
                .with("HORCH_HERDR_APP_BIN", &app_bin.to_string_lossy())
                .with("HC_TERMINAL_SOCKET", &sock.to_string_lossy())
                .with("HC_TERMINAL_ID", "t2")
        })
        .unwrap();
        let (_, ended) = fake_collector(&state, None);
        let path = horch_core::telemetry::dir(&state).join("collector.json");
        let mut info: lock::LockInfo =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        info.workspace_id = Some("w1".into());
        std::fs::write(&path, serde_json::to_string(&info).unwrap()).unwrap();

        ensure(&ctx, &PaneHost::of(&ctx), true).unwrap();

        ended.recv_timeout(Duration::from_secs(60)).unwrap();
        let request = start::current(&state).unwrap();
        assert_eq!(
            (request.backend, request.workspace_id.as_str()),
            (horch_core::runtime::Backend::Herdr, "w2")
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_start_that_fails_in_the_old_workspace_moves_to_a_new_one() {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        let herdr_bin = tmp.path().join("herdr");
        assert!(crate::test_support::write_warmed(
            &herdr_bin,
            "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n\
             printf '%s\\n' \"$1 $2 $3\" >> \"$(dirname \"$0\")/calls\"\n\
             case \"$1 $2 $3\" in\n\
             'workspace list ') printf '{\"result\":{\"workspaces\":[{\"workspace_id\":\"w1\",\"label\":\"horch telemetry\"}]}}\\n' ;;\n\
             'pane list --workspace') printf '{\"result\":{\"panes\":[{\"pane_id\":\"w1:p1\"}]}}\\n' ;;\n\
             'workspace create --label') printf '{\"result\":{\"workspace\":{\"workspace_id\":\"w2\"},\"root_pane\":{\"pane_id\":\"w2:p1\"}}}\\n' ;;\n\
             'pane run w2:p1') printf '{\"result\":{\"type\":\"ok\"}}\\n' ;;\n\
             *) exit 1 ;;\n\
             esac\n",
            &["warm"],
        )
        .status
        .success());
        let ctx = RuntimeContext::from_env(&horch_core::runtime::MapEnv {
            exe: Some(herdr_bin.clone()),
            ..horch_core::runtime::MapEnv::new("/")
                .with("HOME", &tmp.path().to_string_lossy())
                .with("HORCH_STATE_DIR", &state.to_string_lossy())
                .with("HORCH_HERDR_BIN", &herdr_bin.to_string_lossy())
                .with("HORCH_HC_BIN", &tmp.path().join("no-hc").to_string_lossy())
        })
        .unwrap();

        assert!(matches!(
            ensure(&ctx, &PaneHost::of(&ctx), true).unwrap(),
            Address::Starting
        ));

        let request = start::current(&state).unwrap();
        assert_eq!(
            (request.workspace_id.as_str(), request.pane_id.as_str()),
            ("w2", "w2:p1")
        );
        let calls = std::fs::read_to_string(tmp.path().join("calls")).unwrap();
        let runs: Vec<&str> = calls.lines().filter(|c| c.contains("run")).collect();
        assert_eq!(runs, ["pane run w1:p1", "pane run w2:p1"], "{calls}");
    }

    #[cfg(unix)]
    #[test]
    fn a_claimed_start_closes_every_other_telemetry_workspace() {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        let herdr_bin = tmp.path().join("herdr");
        assert!(crate::test_support::write_warmed(
            &herdr_bin,
            "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n\
             printf '%s\\n' \"$1 $2 $3\" >> \"$(dirname \"$0\")/calls\"\n\
             case \"$1 $2\" in\n\
             'workspace list') printf '{\"result\":{\"workspaces\":[{\"workspace_id\":\"w1\",\"label\":\"horch telemetry\"},{\"workspace_id\":\"w2\",\"label\":\"horch telemetry\"},{\"workspace_id\":\"w3\",\"label\":\"other\"}]}}\\n' ;;\n\
             'workspace close') printf '{\"result\":{\"type\":\"ok\"}}\\n' ;;\n\
             *) exit 1 ;;\n\
             esac\n",
            &["warm"],
        )
        .status
        .success());
        let recorded = tmp.path().join("recorded");
        std::fs::create_dir(&recorded).unwrap();
        let recorded_bin = recorded.join("herdr");
        std::fs::copy(&herdr_bin, &recorded_bin).unwrap();
        let ctx = RuntimeContext::from_env(
            &horch_core::runtime::MapEnv::new("/")
                .with("HORCH_STATE_DIR", &state.to_string_lossy())
                .with("HORCH_HERDR_BIN", &herdr_bin.to_string_lossy()),
        )
        .unwrap();
        let request = start::Request {
            id: "a".into(),
            workspace_id: "w2".into(),
            pane_id: "w2:p1".into(),
            herdr: recorded_bin,
            ..start::Request::default()
        };
        let closed_for = |started_for: Option<&str>| {
            let calls = tmp.path().join("calls");
            let _ = std::fs::remove_file(&calls);
            close_after_claim(&ctx, &state, &request, started_for);
            assert!(!recorded.join("calls").exists(), "the recorded herdr ran");
            let calls = std::fs::read_to_string(&calls).unwrap();
            calls
                .lines()
                .filter_map(|c| c.strip_prefix("workspace close "))
                .map(str::to_string)
                .collect::<Vec<_>>()
        };

        assert_eq!(closed_for(Some("a")), ["w1"]);
        assert_eq!(closed_for(Some("b")), ["w1", "w2"]);
        assert_eq!(closed_for(None), ["w1", "w2"]);

        let (pid, ended) = fake_collector(&state, None);
        assert!(closed_for(Some("a")).is_empty(), "the live one is unknown");
        // SAFETY: our own child, still unreaped by its waiter.
        unsafe { libc::kill(pid as i32, libc::SIGKILL) };
        ended.recv_timeout(Duration::from_secs(60)).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn the_host_of_a_collector_is_found_by_its_workspace_or_its_pane() {
        let tmp = tempfile::tempdir().unwrap();
        let herdr_bin = tmp.path().join("herdr");
        assert!(crate::test_support::write_warmed(
            &herdr_bin,
            "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n\
             case \"$1 $2 $3\" in\n\
             'workspace list ') printf '{\"result\":{\"workspaces\":[{\"workspace_id\":\"w1\"}]}}\\n' ;;\n\
             'pane get w1:p1') printf '{\"result\":{\"pane\":{\"pane_id\":\"w1:p1\"}}}\\n' ;;\n\
             *) exit 1 ;;\n\
             esac\n",
            &["warm"],
        )
        .status
        .success());
        let ctx = RuntimeContext::from_env(
            &horch_core::runtime::MapEnv::new("/")
                .with("HOME", &tmp.path().to_string_lossy())
                .with("HORCH_HERDR_BIN", &herdr_bin.to_string_lossy())
                .with("HORCH_HC_BIN", &tmp.path().join("no-hc").to_string_lossy()),
        )
        .unwrap();
        let herdr = crate::test_support::herdr_at(&herdr_bin);
        let found = |ws, pane| host_holding_collector(&ctx, &herdr, ws, pane).is_some();

        assert!(found(Some("w1"), Some("w1:p9")));
        assert!(found(Some("w9"), Some("w1:p1")));
        assert!(found(None, Some("w1:p1")));
        assert!(!found(Some("w9"), Some("w9:p1")));
        assert!(!found(None, None));
    }

    #[cfg(unix)]
    #[test]
    fn spc_04_sighup_ends_the_collector_like_sigterm() {
        install_signal_handlers();
        let handler = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
        for sig in [libc::SIGHUP, libc::SIGTERM, libc::SIGINT] {
            // SAFETY: reads the action; a null new action changes nothing.
            let mut old: libc::sigaction = unsafe { std::mem::zeroed() };
            // SAFETY: `old` is a zeroed `sigaction` the call may fill; `sig` is a valid signal number.
            unsafe { libc::sigaction(sig, std::ptr::null(), &mut old) };
            assert_eq!(old.sa_sigaction, handler, "signal {sig}");
        }
    }

    #[test]
    fn numbers_read_short() {
        assert_eq!(human(412_000), "412k");
        assert_eq!(human(9_800_000), "9.8M");
        assert_eq!(human(88_000_000), "88M");
        assert_eq!(human(950), "950");
        assert_eq!(
            clip("golden-prompts-whitespace", 20),
            "golden-prompts-whit…"
        );
    }
}
