use std::io::IsTerminal;
use std::path::Path;
use std::time::Duration;

use anyhow::Result;
use horch_core::clock;
use horch_core::clock::civil::NaiveDate;
use horch_core::routing::policy::Policy;
use horch_core::runtime::RuntimeContext;
use horch_core::telemetry::journal::{DayRequest, IdleClose, JournalInputs};

use crate::output;

const DATE: &str = "%Y-%m-%d";
const WATCH_EVERY: Duration = Duration::from_secs(5);
const CLEAR_SCREEN: &str = "\x1b[2J\x1b[H";

pub struct JournalArgs {
    pub date: Option<NaiveDate>,
    pub project: Option<String>,
    pub json: bool,
    pub watch: bool,
}

pub fn parse_date(raw: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(raw, DATE)
        .ok()
        .filter(|d| d.format(DATE) == raw)
        .ok_or_else(|| "expected a calendar date as YYYY-MM-DD, for example 2026-12-31".into())
}

fn project_filter(raw: &str) -> String {
    let path = Path::new(raw);
    if path.components().count() < 2 {
        return raw.to_string();
    }
    std::fs::canonicalize(path)
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| raw.to_string())
}

pub fn run(ctx: &RuntimeContext, args: &JournalArgs) -> Result<()> {
    let policy = Policy::load(
        &ctx.paths.state_root,
        ctx.settings.balance_override.as_deref(),
    )?;
    let idle = IdleClose::from(&policy);
    let clear = args.watch && std::io::stdout().is_terminal();
    loop {
        let text = render(ctx, args, idle)?;
        if clear {
            output::print(CLEAR_SCREEN);
        }
        output::print(&text);
        if !args.watch {
            return Ok(());
        }
        std::thread::sleep(WATCH_EVERY);
    }
}

fn render(ctx: &RuntimeContext, args: &JournalArgs, idle: IdleClose) -> Result<String> {
    let now = clock::now();
    let offset = ctx.settings.tz_offset;
    let req = DayRequest {
        date: args
            .date
            .unwrap_or_else(|| now.with_timezone(&offset).date_naive()),
        offset,
        project: args.project.as_deref().map(project_filter),
        now,
        idle,
    };
    let day = JournalInputs::load(ctx, &req)?.day(&req);
    if args.json {
        return Ok(serde_json::to_string_pretty(&day)? + "\n");
    }
    Ok(day.markdown())
}
