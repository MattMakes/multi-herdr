use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use crate::clock::civil::{DateTime, TimeDelta, Utc};
use anyhow::Result;
use rusqlite::Connection;

use self::replay::{Column, StateAt};
use self::types::{
    BoardParams, BoardTask, ChainDive, EventRow, OrchestratorRef, ProjectHistory, QueryWork,
    QueueBatch, ResourceDive, RunBoard, RunHeader, RunList, RunListItem, RunRow, RunSnapshot,
    TaskDive, TaskRow, Verdicts, WorkspaceGroup, SCHEMA_VERSION,
};

use crate::taskledger::contention::ledger_history::load_project_window;
use crate::taskledger::facts::{TaskFacts, WaitSpan};
use crate::workflows::plan::RunGraph;

pub mod checkin;
pub mod dives;
mod facts;
mod git;
pub mod headline;
mod loader;
pub mod plan;
mod plan_folder;
pub mod records;
mod replay;
pub mod triage;
pub mod types;
pub mod waits;

const SUMMARY_PREVIEW_CHARS: usize = 120;
const NO_WORKSPACE: &str = "(no workspace)";
const FRESH_HOURS: i64 = 24;
const PAGE_CACHE_KIB: i64 = 128 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunBoardMiss {
    NoRun { run: String },
    NoTask { run: String, task: String },
    NoChain { run: String, chain: String },
}

impl fmt::Display for RunBoardMiss {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RunBoardMiss::NoRun { run } => write!(f, "no run `{run}`"),
            RunBoardMiss::NoTask { run, task } => write!(f, "no task `{task}` in run `{run}`"),
            RunBoardMiss::NoChain { run, chain } => write!(f, "no chain `{chain}` in run `{run}`"),
        }
    }
}

impl std::error::Error for RunBoardMiss {}

pub fn query_run_list(
    conn: &Connection,
    project: Option<&str>,
    now: DateTime<Utc>,
) -> Result<RunList> {
    let runs: Vec<RunRow> = loader::list_runs(conn)?
        .into_iter()
        .filter(|r| project.is_none_or(|p| r.project_root == p))
        .collect();
    let mut active: Vec<RunSnapshot> = loader::load_runs(
        conn,
        runs.iter().filter(|r| r.is_active()).cloned().collect(),
        loader::EventText::Skip,
    )?;
    for snapshot in active.iter_mut().filter(|s| is_fresh(s, now)) {
        loader::load_records(conn, snapshot, now)?;
    }
    let params = BoardParams::live(now);
    let fresh: Vec<&RunSnapshot> = active.iter().filter(|s| is_fresh(s, now)).collect();
    let fresh_runs: Vec<RunRow> = fresh.iter().map(|s| s.run.clone()).collect();
    let histories = loader::load_histories(conn, &fresh_runs, params.project_runs)?;
    let mut groups: BTreeMap<String, WorkspaceGroup> = BTreeMap::new();
    for run in &runs {
        let snapshot = active.iter().find(|s| s.run.run_id == run.run_id);
        let found = fresh
            .iter()
            .zip(&histories)
            .find(|(s, _)| s.run.run_id == run.run_id)
            .map(|(s, h)| (*s, h));
        let label = run
            .workspace_id
            .clone()
            .unwrap_or_else(|| NO_WORKSPACE.to_string());
        let group = groups
            .entry(label.clone())
            .or_insert_with(|| WorkspaceGroup {
                workspace_id: run.workspace_id.clone(),
                label,
                orchestrator: None,
                workspace_total_headline: None,
                runs: Vec::new(),
            });
        if group.orchestrator.is_none() {
            group.orchestrator = found.and_then(|(s, _)| orchestrator(s));
        }
        let stale = snapshot
            .filter(|_| found.is_none())
            .map(|s| stale_days(s, now));
        group.runs.push(list_item(run, found, stale, &params));
    }
    let mut workspaces: Vec<WorkspaceGroup> = groups.into_values().map(finish_group).collect();
    workspaces.sort_by_key(|g| {
        let newest = g.runs.first().map(|r| r.started_at);
        (
            !g.runs.iter().any(RunListItem::is_live),
            std::cmp::Reverse(newest),
            g.label.clone(),
        )
    });
    let default_run = default_run(&runs);
    let has_active = runs.iter().any(RunRow::is_active);
    Ok(RunList {
        schema_version: SCHEMA_VERSION,
        generated_at: now,
        default_run,
        default_mode: if has_active { "checkin" } else { "plan" },
        workspaces,
        pre_run_ideas: plan_folder::pre_run_ideas(&runs, &active),
    })
}

fn is_fresh(snapshot: &RunSnapshot, now: DateTime<Utc>) -> bool {
    let live = snapshot
        .workers
        .iter()
        .any(|w| w.status == "working" && w.kind != "orchestrator");
    live || now - last_activity(snapshot) <= TimeDelta::hours(FRESH_HOURS)
}

fn last_activity(snapshot: &RunSnapshot) -> DateTime<Utc> {
    let last_event = snapshot.events.iter().map(|e| e.at).max();
    last_event.map_or(snapshot.run.started_at, |at| {
        at.max(snapshot.run.started_at)
    })
}

fn stale_days(snapshot: &RunSnapshot, now: DateTime<Utc>) -> u64 {
    u64::try_from((now - last_activity(snapshot)).num_days()).unwrap_or(0)
}

pub fn query_run_graph(conn: &Connection, run: &str) -> Result<RunGraph> {
    let row = loader::find_run(conn, run)?.ok_or_else(|| RunBoardMiss::NoRun {
        run: run.to_string(),
    })?;
    RunGraph::of_run(conn, &row.run_id)
}

pub fn query_run_board(conn: &Connection, run: &str, params: &BoardParams) -> Result<RunBoard> {
    let (snapshot, history) = load_with_git(conn, run, params)?;
    Ok(board(&snapshot, &history, params))
}

pub fn query_run_board_work(
    conn: &Connection,
    run: &str,
    params: &BoardParams,
) -> Result<(RunBoard, QueryWork)> {
    let before = work_so_far();
    let board = query_run_board(conn, run, params)?;
    Ok((board, work_so_far().since(before)))
}

fn work_so_far() -> QueryWork {
    QueryWork {
        rows_read: loader::rows_read(),
        sweep_steps: replay::sweep_steps(),
    }
}

pub fn query_run_map(
    conn: &Connection,
    run: &str,
    params: &BoardParams,
) -> Result<plan::ResourceMap> {
    let (snapshot, history) = load_with_git(conn, run, params)?;
    Ok(plan::full_map(&snapshot, &history, params))
}

pub fn query_task_dive(
    conn: &Connection,
    run: &str,
    task: &str,
    params: &BoardParams,
) -> Result<TaskDive> {
    let (snapshot, _) = load_with_git(
        conn,
        run,
        &BoardParams {
            project_runs: 0,
            ..params.clone()
        },
    )?;
    let index = Index::new(&snapshot, params);
    let row = find_task(&snapshot, task).ok_or_else(|| RunBoardMiss::NoTask {
        run: run.to_string(),
        task: task.to_string(),
    })?;
    Ok(dives::task_dive(&index, row, params))
}

pub fn query_resource_dive(
    conn: &Connection,
    run: &str,
    path: &str,
    params: &BoardParams,
) -> Result<ResourceDive> {
    let (snapshot, history) = load_with_git(conn, run, params)?;
    Ok(dives::resource_dive(
        &Index::new(&snapshot, params),
        path,
        &history,
        params,
    ))
}

pub fn query_chain_dive(
    conn: &Connection,
    run: &str,
    chain: &str,
    params: &BoardParams,
) -> Result<ChainDive> {
    let (snapshot, _) = load(
        conn,
        run,
        &BoardParams {
            project_runs: 0,
            ..params.clone()
        },
    )?;
    let dive = dives::chain_dive(&Index::new(&snapshot, params), chain, params);
    Ok(dive.ok_or_else(|| RunBoardMiss::NoChain {
        run: run.to_string(),
        chain: chain.to_string(),
    })?)
}

fn load_with_git(
    conn: &Connection,
    run: &str,
    params: &BoardParams,
) -> Result<(RunSnapshot, ProjectHistory)> {
    let (mut snapshot, mut history) = load(conn, run, params)?;
    if params.project_runs > 0 {
        history.god_files.ledger =
            load_project_window(conn, &snapshot.run.project_id, params.project_runs)?;
    }
    git::read_into(&mut snapshot, &mut history, params);
    Ok((snapshot, history))
}

fn load(
    conn: &Connection,
    run: &str,
    params: &BoardParams,
) -> Result<(RunSnapshot, ProjectHistory)> {
    conn.pragma_update(None, "cache_size", -PAGE_CACHE_KIB)?;
    let row = loader::find_run(conn, run)?.ok_or_else(|| RunBoardMiss::NoRun {
        run: run.to_string(),
    })?;
    let history = match params.project_runs {
        0 => ProjectHistory::default(),
        limit => loader::load_history(conn, &row, limit)?,
    };
    let at = params.as_of.unwrap_or(params.now);
    Ok((loader::load_run(conn, row, at)?, history))
}

fn board(snapshot: &RunSnapshot, history: &ProjectHistory, params: &BoardParams) -> RunBoard {
    let index = Index::new(snapshot, params);
    let survey = plan::Survey::new(&index, history, params);
    let tasks = board_tasks(&index);
    let plan_folder = facts::fact_plan_folder(snapshot, Path::new(&snapshot.run.project_root));
    let milestones = facts::fact_milestones_lifecycle(&index);
    let (milestones, milestones_not_recorded) = match milestones {
        types::Fact::Recorded { value } => (value.recorded, value.not_recorded),
        types::Fact::NotRecorded { reason } => (Vec::new(), vec![reason]),
    };
    let stage_line = plan_folder::stage_line(&index, &plan_folder);
    let (headline, time_to_land) = headline::check_in_line(&index, history, &stage_line, params);
    RunBoard {
        schema_version: SCHEMA_VERSION,
        generated_at: params.now,
        as_of: params.as_of,
        scope: params.scope,
        run: header(&snapshot.run),
        headline,
        time_to_land,
        stage_line,
        time_in_state: facts::fact_time_in_state(&index),
        plan_folder,
        milestones,
        milestones_not_recorded,
        batches: index.batches.clone(),
        groups: dives::fan_out_groups(&index),
        run_files: facts::fact_run_allowed_files(snapshot),
        auto_spawns: facts::fact_auto_spawns(&index),
        auto_merge: facts::fact_auto_merge(&index),
        pr_merge_state: facts::fact_pr_merge_state(&index),
        verdicts: Verdicts {
            checkin: checkin::verdict(&index, history),
            triage: triage::verdict(&index, survey.false_waits()),
            plan: plan::on_the_board(survey.verdict(&index, params)),
        },
        tasks,
    }
}

fn list_item(
    run: &RunRow,
    found: Option<(&RunSnapshot, &ProjectHistory)>,
    stale_days: Option<u64>,
    params: &BoardParams,
) -> RunListItem {
    let lines = found.map(|(s, history)| {
        let index = Index::new(s, params);
        let folder = facts::fact_plan_folder(s, Path::new(&s.run.project_root));
        let stage_line = plan_folder::stage_line(&index, &folder);
        let (headline, _) = headline::check_in_line(&index, history, &stage_line, params);
        (headline, stage_line)
    });
    let (headline, stage_line) = lines.unzip();
    RunListItem {
        run_id: run.run_id.clone(),
        slug: run.slug.clone(),
        title: run.title.clone(),
        status: run.status.clone(),
        branch: run.run_branch.clone(),
        started_at: run.started_at,
        ended_at: run.ended_at,
        stage_line,
        headline,
        stale_days,
    }
}

fn finish_group(mut group: WorkspaceGroup) -> WorkspaceGroup {
    group.runs.sort_by_key(|r| {
        (
            r.status != "active",
            std::cmp::Reverse(r.started_at),
            r.run_id.clone(),
        )
    });
    let active: Vec<_> = group
        .runs
        .iter()
        .filter_map(|r| r.headline.as_ref())
        .collect();
    group.workspace_total_headline = (active.len() > 1).then(|| headline::total(&active));
    group
}

fn orchestrator(snapshot: &RunSnapshot) -> Option<OrchestratorRef> {
    let id = snapshot.run.orchestrator_worker_id.as_deref()?;
    let worker = snapshot.workers.iter().find(|w| w.worker_id == id)?;
    Some(OrchestratorRef {
        role: worker.role.clone(),
        record_id: worker.legacy_record_id.clone(),
    })
}

fn default_run(runs: &[RunRow]) -> Option<String> {
    let newest = |active: bool| {
        runs.iter()
            .filter(|r| r.is_active() == active)
            .max_by_key(|r| (r.started_at, r.run_id.clone()))
    };
    newest(true)
        .or_else(|| newest(false))
        .map(|r| r.slug.clone())
}

fn header(run: &RunRow) -> RunHeader {
    RunHeader {
        run_id: run.run_id.clone(),
        slug: run.slug.clone(),
        title: run.title.clone(),
        status: run.status.clone(),
        branch: run.run_branch.clone(),
        workspace_id: run.workspace_id.clone(),
        started_at: run.started_at,
        ended_at: run.ended_at,
    }
}

fn find_task<'a>(snapshot: &'a RunSnapshot, key: &str) -> Option<&'a TaskRow> {
    let seq = key.strip_prefix("T-").and_then(|n| n.parse::<i64>().ok());
    snapshot
        .tasks
        .iter()
        .find(|t| t.task_id == key || Some(t.seq) == seq)
}

fn board_tasks(index: &Index<'_>) -> Vec<BoardTask> {
    index
        .visible
        .iter()
        .map(|task| board_task(index, task))
        .collect()
}

fn board_task(index: &Index<'_>, task: &TaskRow) -> BoardTask {
    let id = task.task_id.as_str();
    let place = task
        .parent_task_id
        .as_deref()
        .filter(|_| !index.columns.contains_key(id));
    let place = place.unwrap_or(id);
    let state = index.states.get(id).copied();
    BoardTask {
        id: task.task_id.clone(),
        label: task.label(),
        seq: task.seq,
        title: task.title.clone(),
        kind: task.kind.clone(),
        state: state.map_or(types::TaskState::Queued, |s| s.state),
        held_kind: state.and_then(|s| s.held_kind),
        persona: task.primary_persona.clone(),
        wave: task.wave,
        batch: index.batch_of.get(place).copied().unwrap_or(0),
        column: index
            .columns
            .get(place)
            .map_or_else(|| "d0".to_string(), |c| c.label.clone()),
        group: index.group_of.get(id).cloned(),
        reviews: index.folded.get(id).cloned().unwrap_or_default(),
        review_labels: index
            .folded
            .get(id)
            .into_iter()
            .flatten()
            .filter_map(|review| index.tasks.get(review.as_str()))
            .map(|review| review.label())
            .collect(),
        blocked_by: index
            .blockers_of(id)
            .into_iter()
            .map(String::from)
            .collect(),
        own: index
            .own
            .get(id)
            .map(|o| o.iter().map(|p| p.to_string()).collect())
            .unwrap_or_default(),
        attempts: task.attempts,
        record_id: index
            .snapshot
            .workers
            .iter()
            .find(|w| w.task_id.as_deref() == Some(id) && w.status == "working")
            .and_then(|w| w.legacy_record_id.clone()),
    }
}

fn preview(text: &str) -> String {
    text.chars().take(SUMMARY_PREVIEW_CHARS).collect()
}

struct Index<'a> {
    snapshot: &'a RunSnapshot,
    tasks: BTreeMap<&'a str, &'a TaskRow>,
    blockers: BTreeMap<&'a str, Vec<&'a str>>,
    own: BTreeMap<&'a str, Vec<&'a str>>,
    events: BTreeMap<&'a str, Vec<&'a EventRow>>,
    folded: BTreeMap<String, Vec<String>>,
    visible: Vec<&'a TaskRow>,
    batches: Vec<QueueBatch>,
    batch_of: BTreeMap<String, usize>,
    columns: BTreeMap<String, Column>,
    groups: Vec<types::FanOutGroup>,
    group_of: BTreeMap<String, String>,
    states: BTreeMap<&'a str, StateAt>,
    waits: BTreeMap<&'a str, Vec<&'a WaitSpan>>,
    facts: BTreeMap<&'a str, &'a TaskFacts>,
    at: DateTime<Utc>,
    end: DateTime<Utc>,
}

impl<'a> Index<'a> {
    fn new(snapshot: &'a RunSnapshot, params: &BoardParams) -> Index<'a> {
        let at = params.as_of.unwrap_or(params.now);
        let live = replay::is_live(&snapshot.run, params.as_of, params.now);
        let tasks: BTreeMap<&str, &TaskRow> = snapshot
            .tasks
            .iter()
            .map(|t| (t.task_id.as_str(), t))
            .collect();
        let mut blockers: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for dep in &snapshot.deps {
            blockers
                .entry(dep.task_id.as_str())
                .or_default()
                .push(dep.blocked_by.as_str());
        }
        let mut own: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for file in snapshot.files.iter().filter(|f| f.mode == "own") {
            own.entry(file.task_id.as_str())
                .or_default()
                .push(file.path.as_str());
        }
        let events = replay::events_by_task(snapshot);
        let states = snapshot
            .tasks
            .iter()
            .map(|t| {
                let trail = events
                    .get(t.task_id.as_str())
                    .map_or(&[][..], Vec::as_slice);
                (t.task_id.as_str(), replay::task_state(t, trail, at, live))
            })
            .collect();
        let folded = replay::fold_reviews(&snapshot.tasks);
        let visible = replay::visible_tasks(&snapshot.tasks, &folded);
        let batches = replay::queue_batches(&visible);
        let mut index = Index {
            snapshot,
            tasks,
            blockers,
            own,
            events,
            folded,
            visible,
            batches,
            batch_of: BTreeMap::new(),
            columns: BTreeMap::new(),
            groups: Vec::new(),
            group_of: BTreeMap::new(),
            states,
            waits: waits::spans_by_task(&snapshot.waits),
            facts: waits::facts_by_task(snapshot.facts.as_ref().map_or(&[], |f| &f.tasks)),
            at,
            end: snapshot
                .run
                .ended_at
                .map_or(at, |ended| ended.min(at))
                .max(snapshot.run.started_at),
        };
        index.place();
        index
    }

    fn place(&mut self) {
        for batch in &self.batches {
            for id in &batch.tasks {
                self.batch_of.insert(id.clone(), batch.index);
            }
            let columns = replay::columns(batch, &self.tasks, &self.blockers);
            self.columns.extend(columns);
        }
        let inputs: Vec<replay::GroupInput<'_>> = self
            .visible
            .iter()
            .filter_map(|task| {
                Some(replay::GroupInput {
                    task,
                    blockers: self
                        .blockers_of(&task.task_id)
                        .into_iter()
                        .map(String::from)
                        .collect(),
                    batch: *self.batch_of.get(&task.task_id)?,
                    column: self.columns.get(&task.task_id)?.clone(),
                })
            })
            .collect();
        self.groups = replay::fan_out_groups(&inputs);
        for group in &self.groups {
            for id in &group.tasks {
                self.group_of.insert(id.clone(), group.id.clone());
            }
        }
    }

    fn blockers_of(&self, task: &str) -> Vec<&'a str> {
        self.blockers.get(task).cloned().unwrap_or_default()
    }

    fn open_work(&self) -> usize {
        self.snapshot
            .tasks
            .iter()
            .filter(|t| t.is_work())
            .filter(|t| {
                self.states
                    .get(t.task_id.as_str())
                    .is_some_and(|s| s.state.is_open())
            })
            .count()
    }
}
