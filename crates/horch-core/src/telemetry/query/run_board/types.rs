use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};

use super::checkin;
use crate::clock;
use crate::taskledger::contention::git_history::{GodFileHistory, RunGitStats};
use crate::taskledger::facts::{RunFacts, WaitSpan};
use crate::taskledger::model::{RunStatus, StepName, TaskKind, TaskStatus};
use crate::taskledger::run_state::RunStateSpan;

pub const SCHEMA_VERSION: u32 = 1;

fn time<S: Serializer>(t: &DateTime<Utc>, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&clock::stamp(*t))
}

fn maybe_time<S: Serializer>(t: &Option<DateTime<Utc>>, serializer: S) -> Result<S::Ok, S::Error> {
    match t {
        Some(t) => time(t, serializer),
        None => serializer.serialize_none(),
    }
}

fn run_level_files<S: Serializer>(
    files: &Fact<Vec<AllowedFile>>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match files {
        Fact::Recorded { value } => Fact::recorded(
            value
                .iter()
                .filter(|f| f.task.is_none())
                .collect::<Vec<_>>(),
        )
        .serialize(serializer),
        Fact::NotRecorded { reason } => {
            Fact::<()>::not_recorded(reason.clone()).serialize(serializer)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fact<T> {
    Recorded { value: T },
    NotRecorded { reason: String },
}

impl<T> Fact<T> {
    pub fn recorded(value: T) -> Fact<T> {
        Fact::Recorded { value }
    }

    pub fn not_recorded(reason: impl Into<String>) -> Fact<T> {
        Fact::NotRecorded {
            reason: reason.into(),
        }
    }
}

impl<T: Serialize> Serialize for Fact<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(2))?;
        match self {
            Fact::Recorded { value } => {
                map.serialize_entry("recorded", &true)?;
                map.serialize_entry("value", value)?;
            }
            Fact::NotRecorded { reason } => {
                map.serialize_entry("recorded", &false)?;
                map.serialize_entry("reason", reason)?;
            }
        }
        map.end()
    }
}

#[derive(Debug, Clone)]
pub struct RunRow {
    pub run_id: String,
    pub project_id: String,
    pub project_root: String,
    pub slug: String,
    pub title: Option<String>,
    pub workspace_id: Option<String>,
    pub run_branch: Option<String>,
    pub remote: Option<String>,
    pub pr_number: Option<i64>,
    pub pr_declined_reason: Option<String>,
    pub orchestrator_worker_id: Option<String>,
    pub status: String,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub pr_merged_at: Option<DateTime<Utc>>,
}

impl RunRow {
    pub fn is_active(&self) -> bool {
        self.status == RunStatus::Active.as_str()
    }

    pub fn is_abandoned(&self) -> bool {
        self.status == RunStatus::Abandoned.as_str()
    }

    pub fn merged_by(&self, at: DateTime<Utc>) -> bool {
        self.pr_merged_at.is_some_and(|merged| merged <= at)
    }

    pub fn is_local_only(&self) -> bool {
        self.remote.is_none() || self.pr_declined_reason.is_some()
    }
}

#[derive(Debug, Clone)]
pub struct TaskRow {
    pub task_id: String,
    pub seq: i64,
    pub title: String,
    pub task_file: Option<String>,
    pub spec_ref: Option<String>,
    pub primary_persona: Option<String>,
    pub work_kind: Option<String>,
    pub parallel: bool,
    pub wave: Option<i64>,
    pub worktree_mode: String,
    pub worktree_group: Option<String>,
    pub kind: String,
    pub parent_task_id: Option<String>,
    pub status: String,
    pub held_reason: Option<String>,
    pub attempts: i64,
    pub summary: Option<String>,
    pub has_ticket_snapshot: bool,
    pub created_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
}

impl TaskRow {
    pub fn is_work(&self) -> bool {
        self.kind == TaskKind::Work.as_str()
    }

    pub fn is_counted_work(&self) -> bool {
        self.is_work() && self.status != TaskStatus::Cancelled.as_str()
    }

    pub fn label(&self) -> String {
        format!("T-{}", self.seq)
    }
}

#[derive(Debug, Clone)]
pub struct DepRow {
    pub task_id: String,
    pub blocked_by: String,
}

#[derive(Debug, Clone)]
pub struct FileRow {
    pub task_id: String,
    pub path: String,
    pub mode: String,
}

#[derive(Debug, Clone)]
pub struct WorkerRow {
    pub worker_id: String,
    pub kind: String,
    pub persona: Option<String>,
    pub role: Option<String>,
    pub task_id: Option<String>,
    pub attempt: Option<i64>,
    pub status: String,
    pub end_reason: Option<String>,
    pub handoff_path: Option<String>,
    pub legacy_record_id: Option<String>,
    pub claimed_at: Option<DateTime<Utc>>,
    pub ended_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct WorktreeRow {
    pub worktree_id: String,
    pub task_id: Option<String>,
    pub path: String,
    pub branch: String,
    pub status: String,
    pub base_commit: Option<String>,
    pub landed_commit: Option<String>,
    pub landed_at: Option<DateTime<Utc>>,
    pub group_name: Option<String>,
}

#[derive(Debug, Clone)]
pub struct GroupMemberRow {
    pub worktree_id: String,
    pub task_id: String,
    pub member_status: String,
    pub ready_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct StepRow {
    pub task_id: String,
    pub worker_id: String,
    pub seq: i64,
    pub name: String,
    pub status: String,
    pub rounds: i64,
    pub evidence_path: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub ended_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct EventRow {
    pub event_id: i64,
    pub at: DateTime<Utc>,
    pub task_id: Option<String>,
    pub worker_id: Option<String>,
    pub kind: String,
    pub text: String,
    pub mail_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct GateRow {
    pub gate_id: i64,
    pub tip_sha: String,
    pub exit_code: Option<i64>,
    pub log_path: Option<String>,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
}

impl GateRow {
    pub fn passed(&self) -> bool {
        self.exit_code == Some(0) && self.ended_at.is_some()
    }
}

#[derive(Debug, Clone)]
pub struct OutboxRow {
    pub id: String,
    pub event: String,
    pub created_at: DateTime<Utc>,
    pub delivered_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct RunSnapshot {
    pub run: RunRow,
    pub tasks: Vec<TaskRow>,
    pub deps: Vec<DepRow>,
    pub files: Vec<FileRow>,
    pub workers: Vec<WorkerRow>,
    pub worktrees: Vec<WorktreeRow>,
    pub group_members: Vec<GroupMemberRow>,
    pub steps: Vec<StepRow>,
    pub events: Vec<EventRow>,
    pub gates: Vec<GateRow>,
    pub outbox: Vec<OutboxRow>,
    pub states: Vec<RunStateSpan>,
    pub waits: Vec<WaitSpan>,
    pub facts: Option<RunFacts>,
    pub git: Fact<RunGitStats>,
}

impl RunSnapshot {
    pub fn is_member(&self, worktree: &WorktreeRow, task: &str) -> bool {
        self.group_members
            .iter()
            .any(|m| m.worktree_id == worktree.worktree_id && m.task_id == task)
    }

    pub fn worktrees_of<'a>(&'a self, task: &'a str) -> impl Iterator<Item = &'a WorktreeRow> {
        self.worktrees.iter().filter(move |w| match w.group_name {
            Some(_) => self.is_member(w, task),
            None => w.task_id.as_deref() == Some(task),
        })
    }

    pub fn worktree_group_of<'a>(&'a self, task: &'a TaskRow) -> Option<&'a str> {
        self.worktrees_of(&task.task_id)
            .filter_map(|w| w.group_name.as_deref())
            .last()
            .or(task.worktree_group.as_deref())
    }

    pub(super) fn check_first_pass(&self, task: &str) -> Option<bool> {
        let checks: Vec<(&str, i64)> = self
            .steps
            .iter()
            .filter(|s| s.task_id == task && s.name == StepName::Check.as_str())
            .map(|s| (s.status.as_str(), s.rounds))
            .filter(|(status, rounds)| match *status {
                "not_applicable" => false,
                "pending" | "running" => *rounds > 1,
                _ => true,
            })
            .collect();
        (!checks.is_empty()).then(|| checks == [("passed", 1)])
    }
}

#[derive(Debug, Clone, Default)]
pub struct ProjectHistory {
    pub runs: Vec<RunSnapshot>,
    pub god_files: GodFileHistory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BoardScope {
    Run,
    Project,
}

#[derive(Debug, Clone)]
pub struct BoardParams {
    pub scope: BoardScope,
    pub as_of: Option<DateTime<Utc>>,
    pub project_runs: usize,
    pub now: DateTime<Utc>,
    pub state_root: Option<PathBuf>,
}

impl BoardParams {
    pub const DEFAULT_PROJECT_RUNS: usize = 20;
    pub const MAX_PROJECT_RUNS: usize = 50;

    pub fn live(now: DateTime<Utc>) -> BoardParams {
        BoardParams {
            scope: BoardScope::Run,
            as_of: None,
            project_runs: BoardParams::DEFAULT_PROJECT_RUNS,
            now,
            state_root: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RunList {
    pub schema_version: u32,
    #[serde(serialize_with = "time")]
    pub generated_at: DateTime<Utc>,
    pub default_run: Option<String>,
    pub default_mode: &'static str,
    pub workspaces: Vec<WorkspaceGroup>,
    pub pre_run_ideas: Vec<PreRunIdea>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceGroup {
    pub workspace_id: Option<String>,
    pub label: String,
    pub orchestrator: Option<OrchestratorRef>,
    pub workspace_total_headline: Option<super::headline::Headline>,
    pub runs: Vec<RunListItem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OrchestratorRef {
    pub role: Option<String>,
    pub record_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunListItem {
    pub run_id: String,
    pub slug: String,
    pub title: Option<String>,
    pub status: String,
    pub branch: Option<String>,
    #[serde(serialize_with = "time")]
    pub started_at: DateTime<Utc>,
    #[serde(serialize_with = "maybe_time")]
    pub ended_at: Option<DateTime<Utc>>,
    pub headline: Option<super::headline::Headline>,
    pub stage_line: Option<StageLine>,
    pub stale_days: Option<u64>,
}

impl RunListItem {
    pub fn is_live(&self) -> bool {
        self.status == "active" && self.stale_days.is_none()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PreRunIdea {
    pub slug: String,
    pub plan_dir: String,
    pub stage_line: StageLine,
    pub estimate: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunHeader {
    pub run_id: String,
    pub slug: String,
    pub title: Option<String>,
    pub status: String,
    pub branch: Option<String>,
    pub workspace_id: Option<String>,
    #[serde(serialize_with = "time")]
    pub started_at: DateTime<Utc>,
    #[serde(serialize_with = "maybe_time")]
    pub ended_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct QueryWork {
    pub rows_read: u64,
    pub sweep_steps: u64,
}

impl QueryWork {
    pub(super) fn since(self, before: QueryWork) -> QueryWork {
        QueryWork {
            rows_read: self.rows_read - before.rows_read,
            sweep_steps: self.sweep_steps - before.sweep_steps,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RunBoard {
    pub schema_version: u32,
    #[serde(serialize_with = "time")]
    pub generated_at: DateTime<Utc>,
    #[serde(serialize_with = "maybe_time")]
    pub as_of: Option<DateTime<Utc>>,
    pub scope: BoardScope,
    pub run: RunHeader,
    pub headline: super::headline::Headline,
    pub time_to_land: super::headline::TimeToLand,
    pub stage_line: StageLine,
    pub time_in_state: Fact<Vec<StateTime>>,
    pub plan_folder: Fact<PlanFolder>,
    pub milestones: Vec<Milestone>,
    pub milestones_not_recorded: Vec<String>,
    pub batches: Vec<QueueBatch>,
    pub groups: Vec<FanOutGroup>,
    pub tasks: Vec<BoardTask>,
    #[serde(serialize_with = "run_level_files")]
    pub run_files: Fact<Vec<AllowedFile>>,
    pub auto_spawns: Fact<Vec<String>>,
    pub auto_merge: Fact<String>,
    pub pr_merge_state: Fact<PrMergeState>,
    pub verdicts: Verdicts,
}

#[derive(Debug, Clone, Serialize)]
pub struct Verdicts {
    pub checkin: CheckinVerdict,
    pub triage: TriageVerdict,
    pub plan: PlanVerdict,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    Future,
    Queued,
    Running,
    Landing,
    Held,
    Done,
    Cancelled,
}

impl TaskState {
    pub fn is_open(self) -> bool {
        matches!(
            self,
            TaskState::Queued | TaskState::Running | TaskState::Landing | TaskState::Held
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HeldKind {
    Unlanded,
    OperatorHold,
    WorkflowGate,
}

#[derive(Debug, Clone, Serialize)]
pub struct BoardTask {
    pub id: String,
    pub label: String,
    pub seq: i64,
    pub title: String,
    pub kind: String,
    pub state: TaskState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held_kind: Option<HeldKind>,
    pub persona: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wave: Option<i64>,
    pub batch: usize,
    pub column: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    pub reviews: Vec<String>,
    pub review_labels: Vec<String>,
    pub blocked_by: Vec<String>,
    pub own: Vec<String>,
    pub attempts: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QueueBatch {
    pub index: usize,
    pub label: String,
    pub burst: bool,
    pub tasks: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FanOutGroup {
    pub id: String,
    pub title_pattern: String,
    pub persona: Option<String>,
    pub blocked_by: Vec<String>,
    pub column: String,
    pub tasks: Vec<String>,
    pub members: Vec<super::dives::GroupMember>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum TailEstimate {
    NotApplicable,
    InMergeWait,
    NoEstimate {
        samples: usize,
    },
    Range {
        p25: u64,
        p50: u64,
        p75: u64,
        samples: usize,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct StageLine {
    pub current: String,
    pub stages: Vec<Stage>,
    pub is_pre_build: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StateTime {
    pub state: &'static str,
    pub label: &'static str,
    pub duration_s: u64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Stage {
    pub name: &'static str,
    pub state: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanFolder {
    pub plan_dir: String,
    pub has_brief: bool,
    pub has_spec: bool,
    pub has_map: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Milestone {
    #[serde(serialize_with = "time")]
    pub at: DateTime<Utc>,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MilestonesLifecycle {
    pub recorded: Vec<Milestone>,
    pub not_recorded: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PrMergeState {
    pub state: &'static str,
    pub merged_at: Fact<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CheckinVerdict {
    pub needs_you: checkin::NeedsYou,
    pub stuck: checkin::StuckCard,
    pub counts: checkin::TaskCounts,
    pub time_left: checkin::TimeLeft,
    pub next_milestone: String,
    pub actual_against_estimate: Fact<checkin::ActualAgainstEstimate>,
    pub who_works: Vec<checkin::WhoRow>,
    pub flow_strip: checkin::FlowStrip,
}

#[derive(Debug, Clone, Serialize)]
pub struct OperatorGates {
    pub held: Vec<HeldTask>,
    pub other_gates: Fact<Vec<OperatorItem>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OperatorItem {
    pub text: String,
    pub age_s: u64,
    pub age_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HeldTask {
    pub id: String,
    pub held_kind: HeldKind,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TriageVerdict {
    pub hours_by_state: super::triage::HoursByState,
    pub waits_by_reason: Fact<super::waits::WaitsByReason>,
    pub problems: Vec<super::triage::Problem>,
    pub went_well: super::triage::WentWell,
    pub how_tasks_ended: super::triage::TaskEndings,
    pub lanes: super::triage::TimelineLanes,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlanVerdict {
    pub verdict: super::plan::VerdictLine,
    pub project_runs: usize,
    pub false_wait_s: u64,
    pub resources_total: usize,
    pub resources: Vec<super::plan::ContendedResource>,
    pub chains: Vec<super::plan::SerialChain>,
    pub plain_chains: usize,
    pub longest_chain: Vec<String>,
    pub treemap: Vec<super::plan::TreemapGroup>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WaitKind {
    BlockedBy,
    OwnOverlap,
    Exclusive,
    SharedCheckout,
    NoWorker,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WaitSegment {
    pub kind: WaitKind,
    #[serde(serialize_with = "time")]
    pub start: DateTime<Utc>,
    #[serde(serialize_with = "time")]
    pub end: DateTime<Utc>,
    pub duration_s: u64,
    pub holders: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskWaits {
    pub segments: Vec<WaitSegment>,
    pub ready_cause: Fact<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskDive {
    pub schema_version: u32,
    #[serde(serialize_with = "time")]
    pub generated_at: DateTime<Utc>,
    pub run: RunHeader,
    pub task: BoardTask,
    pub trail: Vec<TrailItem>,
    pub workers: Vec<DiveWorker>,
    pub steps: Vec<DiveStep>,
    pub check_first_pass: Option<bool>,
    pub summary: Option<String>,
    pub timing: super::dives::TimingSplit,
    pub worktree: Option<super::dives::DiveWorktree>,
    pub waits: Fact<TaskWaits>,
    pub changed_files: Fact<Vec<String>>,
    pub changed_total: Option<usize>,
    pub own_use: Fact<super::dives::OwnUse>,
    pub recorded_waits: Fact<Vec<super::records::RecordedWait>>,
    pub holds: Fact<Vec<super::records::RecordedWait>>,
    pub questions: Fact<Vec<super::records::DiveQuestion>>,
    pub conflicts: Fact<Vec<super::records::DiveConflict>>,
    pub compactions: Fact<Vec<super::records::DiveCompaction>>,
    pub estimate: Fact<u64>,
    pub files: Vec<AllowedFile>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TrailItem {
    #[serde(serialize_with = "time")]
    pub at: DateTime<Utc>,
    pub kind: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiveWorker {
    pub worker_id: String,
    pub role: Option<String>,
    pub attempt: Option<i64>,
    pub status: String,
    pub record_id: Option<String>,
    #[serde(serialize_with = "maybe_time")]
    pub claimed_at: Option<DateTime<Utc>>,
    #[serde(serialize_with = "maybe_time")]
    pub ended_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiveStep {
    pub name: String,
    pub status: String,
    #[serde(serialize_with = "maybe_time")]
    pub started_at: Option<DateTime<Utc>>,
    #[serde(serialize_with = "maybe_time")]
    pub ended_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResourceDive {
    pub schema_version: u32,
    #[serde(serialize_with = "time")]
    pub generated_at: DateTime<Utc>,
    pub run: RunHeader,
    pub path: String,
    pub scope: BoardScope,
    pub tasks: Vec<super::dives::ResourceTask>,
    pub causes: Vec<super::dives::DiveCause>,
    pub remedy: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub god_file: Option<super::plan::GodFileNumbers>,
    pub waited_on: Vec<super::dives::WaitPair>,
    pub hotspot: Fact<super::dives::Hotspot>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChainDive {
    pub schema_version: u32,
    #[serde(serialize_with = "time")]
    pub generated_at: DateTime<Utc>,
    pub run: RunHeader,
    pub id: String,
    pub tasks: Vec<String>,
    pub items: Vec<super::dives::ChainItem>,
    pub links: Vec<super::dives::DiveLink>,
    pub total_wait_s: u64,
    pub shared: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct AllowedFile {
    pub path: String,
    pub kind: AllowedFileKind,
    pub task: Option<String>,
    pub label: String,
    pub has_snapshot: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AllowedFileKind {
    Ticket,
    Spec,
    Handoff,
    Report,
}
