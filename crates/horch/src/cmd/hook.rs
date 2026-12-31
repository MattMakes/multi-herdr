use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use clap::error::ErrorKind;
use clap::Parser;
use horch_core::runtime::RuntimeContext;
use horch_core::telemetry::hooks::{self, Hints, HookHarness, HookKind};
use serde_json::Value;

const MAX_STDIN: u64 = 256 * 1024;
const BUDGET: Duration = Duration::from_millis(450);

#[derive(Parser)]
#[command(name = "horch hook record")]
pub struct HookArgs {
    #[arg(long, value_name = "claude|codex|antigravity|pi")]
    harness: String,
    #[arg(long, value_name = "KIND")]
    event: Option<String>,
    #[arg(long, value_name = "ID")]
    record_id: Option<String>,
    #[arg(long, value_name = "ID")]
    worker_id: Option<String>,
    #[arg(long, value_name = "ROLE")]
    role: Option<String>,
    #[arg(long, value_name = "DIR")]
    state_dir: Option<PathBuf>,
}

pub fn main(args: &[OsString]) -> ExitCode {
    let argv: Vec<OsString> = std::iter::once("horch hook record".into())
        .chain(args.iter().cloned())
        .collect();
    let start = Instant::now();
    let noop = match HookArgs::try_parse_from(&argv) {
        Ok(args) => run(args, start),
        Err(e) if matches!(e.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion) => {
            e.exit()
        }
        Err(_) => noop(harness_in(&argv), false),
    };
    let mut out = std::io::stdout();
    let _ = out.write_all(noop.as_bytes());
    let _ = out.flush();
    ExitCode::SUCCESS
}

fn harness(word: &str) -> Option<HookHarness> {
    serde_json::from_value(Value::from(word)).ok()
}

fn kind(word: &str) -> Option<HookKind> {
    serde_json::from_value(Value::from(word)).ok()
}

fn harness_in(argv: &[OsString]) -> Option<HookHarness> {
    let words: Vec<&str> = argv.iter().filter_map(|a| a.to_str()).collect();
    words
        .iter()
        .enumerate()
        .find_map(|(i, w)| match w.strip_prefix("--harness") {
            Some("") => words.get(i + 1).and_then(|v| harness(v)),
            Some(rest) => rest.strip_prefix('=').and_then(harness),
            None => None,
        })
}

fn noop(harness: Option<HookHarness>, stop: bool) -> &'static str {
    match (harness, stop) {
        (Some(HookHarness::Antigravity), true) => r#"{"decision":"allow"}"#,
        (Some(HookHarness::Antigravity), false) => "{}",
        _ => "",
    }
}

fn run(args: HookArgs, start: Instant) -> &'static str {
    let harness = harness(&args.harness);
    let event = args.event.as_deref().map(kind);
    let flag_stop = event == Some(Some(HookKind::TurnEnd));
    let (Some(harness), Ok(ctx)) = (harness, horch::bootstrap::context()) else {
        return noop(harness, flag_stop);
    };
    if ctx.settings.hook_skip || event == Some(None) {
        return noop(Some(harness), flag_stop);
    }
    let job = Job {
        harness,
        kind: event.flatten(),
        state_root: args
            .state_dir
            .clone()
            .unwrap_or(ctx.paths.state_root.clone()),
        hints: hints(&args, &ctx),
        flag_stop,
    };
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(job.ingest());
    });
    let stop = rx
        .recv_timeout(BUDGET.saturating_sub(start.elapsed()))
        .unwrap_or(flag_stop);
    noop(Some(harness), stop)
}

fn hints(args: &HookArgs, ctx: &RuntimeContext) -> Hints {
    let worker = ctx.worker.clone().unwrap_or_default();
    Hints {
        record_id: args.record_id.clone().or(worker.record_id),
        worker_id: args.worker_id.clone().or(worker.worker_id),
        role: args.role.clone().or(worker.role),
    }
}

struct Job {
    harness: HookHarness,
    kind: Option<HookKind>,
    state_root: PathBuf,
    hints: Hints,
    flag_stop: bool,
}

impl Job {
    fn ingest(self) -> bool {
        let mut payload = Vec::new();
        if std::io::stdin()
            .take(MAX_STDIN)
            .read_to_end(&mut payload)
            .is_err()
        {
            return self.flag_stop;
        }
        let stop = self.flag_stop || self.names_stop(&payload);
        let _ = hooks::record(
            &self.state_root,
            self.harness,
            self.kind,
            &payload,
            &self.hints,
            horch_core::clock::now(),
        );
        stop
    }

    fn names_stop(&self, payload: &[u8]) -> bool {
        self.harness == HookHarness::Antigravity
            && serde_json::from_slice::<Value>(payload)
                .ok()
                .and_then(|v| v.get("hookEventName")?.as_str().map(|n| n == "Stop"))
                .unwrap_or(false)
    }
}
