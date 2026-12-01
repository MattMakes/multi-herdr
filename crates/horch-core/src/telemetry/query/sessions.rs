use serde::Serialize;

use super::{EventKey, Filter, SortDir, TimeRange, DEFAULT_LIMIT};
use crate::telemetry::context::CompactionMark;
use crate::telemetry::invocations::Invocation;
use crate::telemetry::TokenClasses;

words!(SessionSort, "sort", {
    StartedAt => "started_at",
    Cost => "cost",
    Tokens => "tokens",
    Fresh => "fresh",
    CacheRead => "cache_read",
    Output => "output",
    Minutes => "minutes",
    Teammate => "teammate",
    Role => "role",
    Project => "project",
    Model => "model",
    Phase => "phase",
    Run => "run",
    State => "state",
});

#[derive(Debug, Clone, PartialEq)]
pub struct SessionsQuery {
    pub range: TimeRange,
    pub filter: Filter<EventKey>,
    pub q: Option<String>,
    pub live_only: bool,
    pub sort: SessionSort,
    pub dir: SortDir,
    pub limit: usize,
    pub offset: usize,
}

impl Default for SessionsQuery {
    fn default() -> Self {
        SessionsQuery {
            range: TimeRange::default(),
            filter: Filter::default(),
            q: None,
            live_only: false,
            sort: SessionSort::StartedAt,
            dir: SortDir::Desc,
            limit: DEFAULT_LIMIT,
            offset: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionSummary {
    pub record_id: String,
    pub session_id: Option<String>,
    pub role: String,
    pub teammate: String,
    pub via: Option<String>,
    pub substitution_reason: Option<String>,
    pub kind: String,
    pub agent: String,
    pub model: String,
    pub effort: Option<String>,
    pub phase: Option<String>,
    pub plan: Option<String>,
    pub run: Option<String>,
    pub task_id: Option<String>,
    pub task_head: String,
    pub project: Option<String>,
    pub pool: String,
    pub pool_state: String,
    pub status: String,
    pub live: bool,
    pub idle: bool,
    pub done: bool,
    pub started_at: String,
    pub updated_at: String,
    pub finished_at: Option<String>,
    pub minutes: Option<f64>,
    pub tokens: TokenClasses,
    pub fresh: u64,
    pub cost_usd: f64,
    pub unpriced_events: u64,
    pub rate_tokens_per_min: f64,
    pub rate_usd_per_hour: f64,
    pub last_event_at: Option<String>,
    pub invocation_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionsResponse {
    pub from: String,
    pub to: String,
    pub total: usize,
    pub live_count: usize,
    pub limit: usize,
    pub offset: usize,
    pub rows: Vec<SessionSummary>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionTurn {
    pub index: usize,
    pub ts: String,
    pub event_id: String,
    pub model: String,
    pub subagent: bool,
    pub delta: bool,
    pub tokens: TokenClasses,
    pub cost_usd: Option<f64>,
    pub cumulative_cost_usd: f64,
    pub context_tokens: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionContext {
    pub current_tokens: Option<u64>,
    pub threshold: Option<u64>,
    pub window: Option<u64>,
    pub provisional: bool,
    pub pending: bool,
    pub compactions: Vec<CompactionMark>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskMeta {
    pub run: Option<String>,
    pub task_id: String,
    pub title: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionDetail {
    pub session: SessionSummary,
    pub invocation: Option<Invocation>,
    pub task: Option<TaskMeta>,
    pub turns: Vec<SessionTurn>,
    pub context: Option<SessionContext>,
}
