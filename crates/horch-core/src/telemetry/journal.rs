mod correlate;
mod fleet;
mod load;
mod markdown;
mod operator;
pub mod summaries;

use std::path::Path;

use crate::clock::civil::{DateTime, Duration, FixedOffset, NaiveDate, TimeZone, Utc};
use serde::Serialize;

use super::hooks::{HookEvent, HookHarness};
use crate::clock;
use crate::execution::legacy::Record;
use crate::routing::policy::Policy;
use crate::taskledger::runs::Run;
use crate::taskledger::tasks::Task;
use crate::taskledger::workers::Worker;
use correlate::Owners;
use fleet::Fleet;
use summaries::SummaryRecord;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgressNote {
    pub task_id: String,
    pub at: String,
    pub text: String,
}

#[derive(Debug, Clone, Default)]
pub struct JournalInputs {
    pub runs: Vec<Run>,
    pub tasks: Vec<Task>,
    pub workers: Vec<Worker>,
    pub progress: Vec<ProgressNote>,
    pub records: Vec<Record>,
    pub hooks: Vec<HookEvent>,
    pub summaries: Vec<SummaryRecord>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdleClose {
    pub after_turn: Duration,
    pub without_turn: Duration,
}

impl From<&Policy> for IdleClose {
    fn from(policy: &Policy) -> Self {
        IdleClose {
            after_turn: Duration::minutes(policy.journal_idle_after_turn_min),
            without_turn: Duration::minutes(policy.journal_idle_without_turn_min),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayRequest {
    pub date: NaiveDate,
    pub offset: FixedOffset,
    pub project: Option<String>,
    pub now: DateTime<Utc>,
    pub idle: IdleClose,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SummarySource {
    Model,
    PromptFallback,
    Pending,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FleetLive {
    pub last_hook_at: Option<String>,
    pub last_tool_name: Option<String>,
    pub progress_line: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FleetEntry {
    pub task_id: Option<String>,
    pub title: String,
    pub status: String,
    pub in_flight: bool,
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
    pub session_ids: Vec<String>,
    pub role: Option<String>,
    pub persona: Option<String>,
    pub harness: Option<String>,
    pub summary: Option<String>,
    pub live: Option<FleetLive>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RunGroup {
    pub run_id: String,
    pub slug: String,
    pub title: Option<String>,
    pub project: String,
    pub status: String,
    pub branch: Option<String>,
    pub pr_url: Option<String>,
    pub orchestrator_session_ids: Vec<String>,
    pub tasks: Vec<FleetEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OperatorLive {
    pub last_hook_at: Option<String>,
    pub last_tool_name: Option<String>,
    pub prompt_line: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OperatorEntry {
    pub session_id: String,
    pub harness: HookHarness,
    pub project: Option<String>,
    pub model: Option<String>,
    pub in_flight: bool,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub summary: String,
    pub summary_source: SummarySource,
    pub live: Option<OperatorLive>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JournalDay {
    pub date: String,
    pub offset: String,
    pub project: Option<String>,
    pub from: String,
    pub to: String,
    pub runs: Vec<RunGroup>,
    pub standalone: Vec<FleetEntry>,
    pub operator: Vec<OperatorEntry>,
    #[serde(skip)]
    zone: FixedOffset,
    #[serde(skip)]
    day: NaiveDate,
}

impl DayRequest {
    pub fn starts_at(&self) -> DateTime<Utc> {
        let midnight = (self.date.and_hms_opt(0, 0, 0)).expect("each day has a midnight");
        midnight.and_utc() - Duration::seconds(self.offset.local_minus_utc().into())
    }
}

struct Window {
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    now: DateTime<Utc>,
}

impl Window {
    fn of(req: &DayRequest) -> Window {
        let from = req.starts_at();
        Window {
            from,
            to: from + Duration::days(1),
            now: req.now,
        }
    }

    fn holds(&self, t: DateTime<Utc>) -> bool {
        self.from <= t && t < self.to
    }

    fn covers(&self, start: DateTime<Utc>, end: DateTime<Utc>) -> bool {
        self.holds(start) || (start < self.to && end > self.from)
    }
}

fn time(raw: &str) -> Option<DateTime<Utc>> {
    clock::parse(raw)
}

fn one_line(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    words
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .collect()
}

fn in_time_order(hooks: &mut [&HookEvent]) {
    hooks.sort_by_key(|e| time(&e.ts));
}

fn last_tool(hooks: &[&HookEvent]) -> Option<String> {
    hooks.iter().rev().find_map(|e| e.tool_name.clone())
}

fn last_prompt(hooks: &[&HookEvent]) -> Option<String> {
    hooks
        .iter()
        .rev()
        .find_map(|e| e.prompt_preview.as_deref())
        .map(one_line)
}

fn project_matches(filter: Option<&str>, project: Option<&str>) -> bool {
    let Some(filter) = filter else {
        return true;
    };
    let Some(project) = project else {
        return false;
    };
    let base = Path::new(project).file_name().and_then(|n| n.to_str());
    project == filter || base.is_some_and(|b| b.eq_ignore_ascii_case(filter))
}

impl JournalInputs {
    pub fn day(&self, req: &DayRequest) -> JournalDay {
        let window = Window::of(req);
        let mut day = JournalDay {
            date: req.date.format("%Y-%m-%d"),
            offset: req.offset.to_string(),
            project: req.project.clone(),
            from: clock::stamp(window.from),
            to: clock::stamp(window.to),
            runs: Vec::new(),
            standalone: Vec::new(),
            operator: Vec::new(),
            zone: req.offset,
            day: req.date,
        };
        if window.from > window.now {
            return day;
        }
        let owners = Owners::resolve(self);
        let filter = req.project.as_deref();
        let fleet = Fleet {
            inputs: self,
            owners: &owners,
            window: &window,
            filter,
        };
        day.runs = fleet.runs();
        day.standalone = fleet.standalone();
        day.operator = owners
            .operator
            .iter()
            .filter_map(|(session, events)| {
                operator::entry(session, events, &self.summaries, &window, req.idle, filter)
            })
            .collect();
        day.operator.sort_by(|a, b| a.started_at.cmp(&b.started_at));
        day
    }
}
