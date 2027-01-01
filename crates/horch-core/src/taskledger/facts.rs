use std::collections::{BTreeMap, BTreeSet};

use crate::clock::civil::{DateTime, Utc};
use anyhow::{Context, Result};
use rusqlite::types::Type;
use rusqlite::{Connection, Row};
use serde::de::DeserializeOwned;
use serde::Serialize;

use super::model::{EventKind, FileMode, RunActivityState, TaskStatus, TaskWaitReason};
use super::runs::{self, Run};
use super::tasks::{self, Task};
use super::util;
use super::workers::{self, Worker};
use crate::clock;

pub const SCHEMA_VERSION: u32 = 1;

pub fn load_run_facts(conn: &Connection, run_id: &str, now: DateTime<Utc>) -> Result<RunFacts> {
    Ok(build_run_facts(&load_records(conn, run_id)?, now))
}

pub fn build_run_facts(records: &RunRecords, now: DateTime<Utc>) -> RunFacts {
    let searches = searches(records);
    let mut tasks: Vec<&Task> = records.tasks.iter().collect();
    tasks.sort_by_key(|t| t.seq);
    let mut events: BTreeMap<&str, Vec<&Event>> = BTreeMap::new();
    for event in &records.events {
        if let Some(id) = &event.task_id {
            events.entry(id).or_default().push(event);
        }
    }
    RunFacts {
        schema_version: SCHEMA_VERSION,
        generated_at: clock::stamp(now),
        run: run_info(&records.run, now),
        run_states: run_states(&records.states, now),
        tasks: tasks
            .into_iter()
            .map(|task| {
                let events = events.remove(task.task_id.as_str()).unwrap_or_default();
                task_facts(records, task, events, &searches, now)
            })
            .collect(),
        searches: Rows::of(searches),
        run_files: Rows::of(files_of(records, None)),
        auto_spawns: Rows::of(auto_spawns(records)),
        auto_merge: Rows::of(sorted(&records.merges, |m| (m.at.clone(), m.merge_id))),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RunFacts {
    pub schema_version: u32,
    pub generated_at: String,
    pub run: RunInfo,
    pub run_states: RunStates,
    pub tasks: Vec<TaskFacts>,
    pub searches: Rows<Search>,
    pub run_files: Rows<RunFile>,
    pub auto_spawns: Rows<Event>,
    pub auto_merge: Rows<MergeCheck>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Rows<T> {
    pub recorded: bool,
    pub rows: Vec<T>,
}

impl<T> Rows<T> {
    fn of(rows: Vec<T>) -> Rows<T> {
        Rows {
            recorded: !rows.is_empty(),
            rows,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RunInfo {
    pub run_id: String,
    pub slug: String,
    pub status: String,
    pub remote: Option<String>,
    pub local_only: bool,
    pub auto_spawn_paused: bool,
    pub auto_spawn_paused_reason: Option<String>,
    pub auto_merge: bool,
    pub merge_method: Option<String>,
    pub pr_number: Option<i64>,
    pub pr_merged_at: Option<String>,
    pub pr_merge_commit: Option<String>,
    pub elapsed_s: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunStates {
    pub recorded: bool,
    pub current_state: Option<String>,
    pub current_item: Option<StateItem>,
    pub totals_s: Option<BTreeMap<String, i64>>,
    pub spans: Vec<StateSpan>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StateItem {
    pub kind: String,
    #[serde(rename = "ref")]
    pub reference: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StateSpan {
    pub state_id: i64,
    pub state: String,
    pub item_kind: Option<String>,
    pub item_ref: Option<String>,
    pub started_at: String,
    pub ended_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskFacts {
    pub task_id: String,
    pub short: String,
    pub title: String,
    pub status: String,
    pub category: Option<String>,
    pub supersedes_task_id: Option<String>,
    #[serde(flatten)]
    pub time: TimeSplit,
    pub open_question_s: Option<i64>,
    pub wait_spans: WaitSpans,
    pub messages: Rows<Event>,
    pub questions: Rows<Question>,
    pub compactions: Rows<Compaction>,
    pub replacements: Rows<Replacement>,
    pub substitutions: Rows<Substitution>,
    pub steps: Vec<Step>,
    pub conflicts: Rows<Conflict>,
    pub own_paths: Vec<String>,
    pub changed_files: ChangedFiles,
    pub searches: Rows<Search>,
    pub files: Rows<RunFile>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct TimeSplit {
    pub dep_wait_s: Option<i64>,
    pub ready_wait_s: Option<i64>,
    pub work_s: Option<i64>,
    pub landing_s: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WaitSpans {
    pub recorded: bool,
    pub spans: Vec<WaitSpan>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WaitSpan {
    pub wait_id: i64,
    pub task_id: String,
    pub reason: String,
    pub sub_reason: Option<String>,
    pub cause_ref: Option<String>,
    pub started_at: String,
    pub ended_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Event {
    pub event_id: i64,
    pub at: String,
    pub kind: String,
    pub actor: String,
    pub task_id: Option<String>,
    pub worker_id: Option<String>,
    pub mail_id: Option<String>,
    pub from_role: Option<String>,
    pub to_role: Option<String>,
    pub text: String,
    pub ref_path: Option<String>,
}

impl Event {
    fn is(&self, kind: EventKind) -> bool {
        self.kind == kind.as_str()
    }

    fn is_message(&self) -> bool {
        self.mail_id.is_some()
    }

    fn is_question(&self) -> bool {
        self.is_message() && (self.is(EventKind::Question) || self.is(EventKind::Blocked))
    }

    fn is_hold(&self) -> bool {
        self.is(EventKind::Blocked) && !self.is_message()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Question {
    pub mail_id: Option<String>,
    pub kind: String,
    pub from_role: Option<String>,
    pub asked_at: String,
    pub answered_at: Option<String>,
    pub wait_s: Option<i64>,
    pub open: bool,
    pub question_event_id: i64,
    pub answer_event_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Compaction {
    pub compaction_id: i64,
    pub task_id: Option<String>,
    pub worker_id: String,
    pub role: Option<String>,
    pub requested_at: Option<String>,
    pub ready_at: Option<String>,
    pub completed_at: Option<String>,
    pub tokens_before: Option<i64>,
    pub tokens_after: Option<i64>,
    pub threshold: Option<i64>,
    pub handoff_evidence_path: Option<String>,
    pub outcome: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Replacement {
    pub task_id: String,
    pub short: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Substitution {
    pub worker_id: String,
    pub role: Option<String>,
    pub persona: Option<String>,
    pub requested_persona: Option<String>,
    pub substituted_from: String,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Step {
    pub task_id: String,
    pub worker_id: String,
    pub attempt: Option<i64>,
    pub seq: i64,
    pub name: String,
    pub status: String,
    pub rounds: i64,
    pub verdict: Option<String>,
    pub evidence_path: Option<String>,
    pub answers_path: Option<String>,
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Conflict {
    pub conflict_id: i64,
    pub at: String,
    pub task_id: Option<String>,
    pub worker_id: Option<String>,
    pub target_branch: Option<String>,
    pub target_sha: Option<String>,
    pub files: BTreeSet<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChangedFiles {
    pub recorded: bool,
    pub files: BTreeSet<String>,
    pub outside_own: Vec<String>,
    pub own_unused: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunFile {
    pub file_id: String,
    pub task_id: Option<String>,
    pub worker_id: Option<String>,
    pub kind: String,
    pub original_path: String,
    pub evidence_path: Option<String>,
    pub sha256: String,
    pub recorded_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Search {
    pub search_id: i64,
    pub at: String,
    pub kind: String,
    pub source: String,
    pub worker_id: Option<String>,
    pub role: Option<String>,
    pub persona: Option<String>,
    pub task_id: Option<String>,
    pub query_terms: i64,
    pub query_sha256: String,
    pub hits: Vec<SearchHit>,
    pub chosen_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchHit {
    #[serde(skip)]
    pub search_id: i64,
    pub rank: i64,
    pub result_id: String,
    pub score: f64,
    pub hit_class: Option<String>,
    pub in_start_together: bool,
    pub followed_at: Option<String>,
    pub followed_via: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MergeCheck {
    pub merge_id: i64,
    pub at: String,
    pub actor: String,
    pub outcome: String,
    pub pr_number: Option<i64>,
    pub pr_tip_sha: Option<String>,
    pub conditions: serde_json::Value,
    pub merge_commit: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RunRecords {
    pub run: Run,
    pub tasks: Vec<Task>,
    pub workers: Vec<Worker>,
    pub blockers: Vec<OfTask>,
    pub own_paths: Vec<OfTask>,
    pub changed_files: Vec<OfTask>,
    pub events: Vec<Event>,
    pub waits: Vec<WaitSpan>,
    pub states: Vec<StateSpan>,
    pub conflicts: Vec<Conflict>,
    pub compactions: Vec<Compaction>,
    pub steps: Vec<Step>,
    pub files: Vec<RunFile>,
    pub searches: Vec<Search>,
    pub hits: Vec<SearchHit>,
    pub merges: Vec<MergeCheck>,
}

#[derive(Debug, Clone)]
pub struct OfTask {
    pub task_id: String,
    pub value: String,
}

fn values_of(rows: &[OfTask], task: &Task) -> BTreeSet<String> {
    rows.iter()
        .filter(|row| row.task_id == task.task_id)
        .map(|row| row.value.clone())
        .collect()
}

fn sorted<'a, T: Clone + 'a, K: Ord>(
    rows: impl IntoIterator<Item = &'a T>,
    key: impl Fn(&T) -> K,
) -> Vec<T> {
    let mut rows: Vec<T> = rows.into_iter().cloned().collect();
    rows.sort_by_key(key);
    rows
}

fn run_info(run: &Run, now: DateTime<Utc>) -> RunInfo {
    RunInfo {
        run_id: run.run_id.clone(),
        slug: run.slug.clone(),
        status: run.status.clone(),
        remote: run.remote.clone(),
        local_only: run.remote.is_none(),
        auto_spawn_paused: run.auto_spawn_paused,
        auto_spawn_paused_reason: run.auto_spawn_paused_reason.clone(),
        auto_merge: run.auto_merge,
        merge_method: run.merge_method.clone(),
        pr_number: run.pr_number,
        pr_merged_at: run.pr_merged_at.clone(),
        pr_merge_commit: run.pr_merge_commit.clone(),
        elapsed_s: Period::new(&run.started_at, run.ended_at.as_deref(), now).map(Period::seconds),
    }
}

fn run_states(spans: &[StateSpan], now: DateTime<Utc>) -> RunStates {
    let spans = sorted(spans, |s| (s.started_at.clone(), s.state_id));
    let current = spans.iter().rev().find(|s| s.ended_at.is_none());
    RunStates {
        recorded: !spans.is_empty(),
        current_state: current.map(|s| s.state.clone()),
        current_item: current.and_then(|s| {
            Some(StateItem {
                kind: s.item_kind.clone()?,
                reference: s.item_ref.clone(),
            })
        }),
        totals_s: (!spans.is_empty()).then(|| state_totals(&spans, now)),
        spans,
    }
}

fn state_totals(spans: &[StateSpan], now: DateTime<Utc>) -> BTreeMap<String, i64> {
    let mut totals: BTreeMap<String, i64> = RunActivityState::ALL
        .iter()
        .map(|state| (state.to_string(), 0))
        .collect();
    for span in spans {
        let period = Period::new(&span.started_at, span.ended_at.as_deref(), now);
        *totals.entry(span.state.clone()).or_default() += period.map_or(0, Period::seconds);
    }
    totals
}

fn task_facts(
    records: &RunRecords,
    task: &Task,
    events: Vec<&Event>,
    searches: &[Search],
    now: DateTime<Utc>,
) -> TaskFacts {
    let id = Some(task.task_id.as_str());
    let life = life_of(&records.run, task, now);
    let waits = sorted(
        records.waits.iter().filter(|w| w.task_id == task.task_id),
        |w| (w.started_at.clone(), w.wait_id),
    );
    let events = sorted(events, |e| (e.at.clone(), e.event_id));
    let questions = questions(records, &events);
    let messages = Rows::of(events.iter().filter(|e| e.is_message()).cloned().collect());
    let own: Vec<String> = values_of(&records.own_paths, task).into_iter().collect();
    TaskFacts {
        task_id: task.task_id.clone(),
        short: task.short(),
        title: task.title.clone(),
        status: task.status.clone(),
        category: task.category.clone(),
        supersedes_task_id: task.supersedes_task_id.clone(),
        time: life
            .and_then(|life| time_split(records, task, &events, &waits, life))
            .unwrap_or_default(),
        open_question_s: life
            .filter(|_| messages.recorded)
            .map(|life| open_question_seconds(&questions, life)),
        wait_spans: WaitSpans {
            recorded: !waits.is_empty(),
            spans: waits,
        },
        questions: Rows {
            recorded: messages.recorded,
            rows: questions,
        },
        messages,
        compactions: Rows::of(sorted(
            records
                .compactions
                .iter()
                .filter(|c| c.task_id.as_deref() == id),
            |c| c.compaction_id,
        )),
        replacements: Rows::of(replacements(records, task)),
        substitutions: substitutions(records, task),
        steps: sorted(
            records.steps.iter().filter(|s| s.task_id == task.task_id),
            |s| (s.attempt, s.worker_id.clone(), s.seq),
        ),
        conflicts: Rows::of(sorted(
            records
                .conflicts
                .iter()
                .filter(|c| c.task_id.as_deref() == id),
            |c| (c.at.clone(), c.conflict_id),
        )),
        changed_files: changed_files(values_of(&records.changed_files, task), &own),
        own_paths: own,
        searches: Rows::of(
            searches
                .iter()
                .filter(|s| s.task_id.as_deref() == id)
                .cloned()
                .collect(),
        ),
        files: Rows::of(files_of(records, id)),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Period {
    from: DateTime<Utc>,
    to: DateTime<Utc>,
}

impl Period {
    fn new(from: &str, to: Option<&str>, now: DateTime<Utc>) -> Option<Period> {
        let to = match to {
            Some(to) => clock::parse(to)?.min(now),
            None => now,
        };
        Some(Period {
            from: clock::parse(from)?,
            to,
        })
    }

    fn within(self, other: Period) -> Period {
        Period {
            from: self.from.max(other.from),
            to: self.to.min(other.to),
        }
    }

    fn seconds(self) -> i64 {
        (self.to - self.from).num_seconds().max(0)
    }
}

fn life_of(run: &Run, task: &Task, now: DateTime<Utc>) -> Option<Period> {
    let end = task.finished_at.as_deref().or(run.ended_at.as_deref());
    Period::new(&task.created_at, end, now)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Queued,
    Held,
    Working,
    Landing,
    Ended,
}

fn phase_after(event: &Event) -> Option<Phase> {
    if event.is_hold() {
        return Some(Phase::Held);
    }
    match EventKind::parse(&event.kind).ok()? {
        EventKind::Claimed | EventKind::LandRed => Some(Phase::Working),
        EventKind::LandStarted => Some(Phase::Landing),
        EventKind::Unlanded => Some(Phase::Held),
        EventKind::Reaped | EventKind::Requeued | EventKind::Reopened => Some(Phase::Queued),
        EventKind::Done | EventKind::Cancelled => Some(Phase::Ended),
        _ => None,
    }
}

fn phases(events: &[Event], life: Period) -> Vec<(Phase, Period)> {
    let mut phases = Vec::new();
    let (mut phase, mut from) = (Phase::Queued, life.from);
    for event in events {
        let (Some(next), Some(at)) = (phase_after(event), clock::parse(&event.at)) else {
            continue;
        };
        phases.push((phase, Period { from, to: at }.within(life)));
        (phase, from) = (next, at);
    }
    phases.push((phase, Period { from, to: life.to }));
    phases
}

fn time_split(
    records: &RunRecords,
    task: &Task,
    events: &[Event],
    waits: &[WaitSpan],
    life: Period,
) -> Option<TimeSplit> {
    let was_claimed = events.iter().any(|e| e.is(EventKind::Claimed));
    let needs_a_claim = !matches!(
        task.status().ok()?,
        TaskStatus::Queued | TaskStatus::Cancelled
    );
    if needs_a_claim && !was_claimed {
        return None;
    }
    let phases = phases(events, life);
    let total = |wanted: Phase| -> i64 {
        phases
            .iter()
            .filter(|(phase, _)| *phase == wanted)
            .map(|(_, period)| period.seconds())
            .sum()
    };
    let ready = Period {
        from: ready_at(records, task, life),
        to: life.to,
    };
    let holds: Vec<Period> = waits
        .iter()
        .filter(|w| w.reason == TaskWaitReason::Held.as_str())
        .filter_map(|w| Period::new(&w.started_at, w.ended_at.as_deref(), life.to))
        .collect();
    let queued = phases.iter().filter(|(phase, _)| *phase == Phase::Queued);
    let (mut dep_wait, mut ready_wait) = (0, 0);
    for (_, period) in queued {
        let startable = period.within(ready);
        let held: i64 = holds.iter().map(|h| startable.within(*h).seconds()).sum();
        dep_wait += period.seconds() - startable.seconds();
        ready_wait += startable.seconds() - held;
    }
    Some(TimeSplit {
        dep_wait_s: Some(dep_wait),
        ready_wait_s: Some(ready_wait),
        work_s: Some(total(Phase::Working)),
        landing_s: Some(total(Phase::Landing)),
    })
}

fn ready_at(records: &RunRecords, task: &Task, life: Period) -> DateTime<Utc> {
    let blockers = values_of(&records.blockers, task);
    records
        .tasks
        .iter()
        .filter(|t| blockers.contains(&t.task_id))
        .map(|blocker| {
            let done = blocker.status == TaskStatus::Done.as_str();
            let finished = blocker.finished_at.as_deref().filter(|_| done);
            finished.and_then(clock::parse).unwrap_or(life.to)
        })
        .fold(life.from, DateTime::max)
}

fn questions(records: &RunRecords, events: &[Event]) -> Vec<Question> {
    events
        .iter()
        .filter(|e| e.is_question())
        .map(|asked| {
            let answer = records
                .events
                .iter()
                .filter(|e| e.is(EventKind::Answered) && e.mail_id == asked.mail_id)
                .filter(|e| e.event_id > asked.event_id)
                .min_by_key(|e| e.event_id);
            Question {
                mail_id: asked.mail_id.clone(),
                kind: asked.kind.clone(),
                from_role: asked.from_role.clone(),
                asked_at: asked.at.clone(),
                answered_at: answer.map(|a| a.at.clone()),
                wait_s: answer.and_then(|a| util::seconds_between(&asked.at, &a.at)),
                open: answer.is_none(),
                question_event_id: asked.event_id,
                answer_event_id: answer.map(|a| a.event_id),
            }
        })
        .collect()
}

fn open_question_seconds(questions: &[Question], life: Period) -> i64 {
    let mut counted_to = life.from;
    let mut total = 0;
    for question in questions {
        let Some(open) = Period::new(&question.asked_at, question.answered_at.as_deref(), life.to)
        else {
            continue;
        };
        let new = Period {
            from: open.from.max(counted_to),
            to: open.to,
        };
        total += new.seconds();
        counted_to = counted_to.max(open.to);
    }
    total
}

fn replacements(records: &RunRecords, task: &Task) -> Vec<Replacement> {
    let replaced_by = records
        .tasks
        .iter()
        .filter(|t| t.supersedes_task_id.as_ref() == Some(&task.task_id));
    sorted(replaced_by, |t| t.seq)
        .into_iter()
        .map(|t| Replacement {
            short: t.short(),
            task_id: t.task_id,
            title: t.title,
        })
        .collect()
}

fn substitutions(records: &RunRecords, task: &Task) -> Rows<Substitution> {
    let workers = sorted(
        records
            .workers
            .iter()
            .filter(|w| w.task_id.as_ref() == Some(&task.task_id)),
        |w| (w.attempt, w.worker_id.clone()),
    );
    let names_a_request = workers.iter().any(|w| w.requested_persona.is_some());
    let rows: Vec<Substitution> = workers
        .into_iter()
        .filter_map(|w| substitution(w, task))
        .collect();
    Rows {
        recorded: names_a_request || !rows.is_empty(),
        rows,
    }
}

fn substitution(worker: Worker, task: &Task) -> Option<Substitution> {
    let is_the_fallback = task.fallback_reason.is_some()
        && worker.persona == task.fallback_persona
        && worker.persona != task.primary_persona;
    let replaced = worker
        .substituted_from
        .or_else(|| task.primary_persona.clone().filter(|_| is_the_fallback))?;
    Some(Substitution {
        worker_id: worker.worker_id,
        role: worker.role,
        persona: worker.persona,
        requested_persona: worker.requested_persona,
        substituted_from: replaced,
        reason: worker
            .substitution_reason
            .or_else(|| task.fallback_reason.clone()),
    })
}

fn changed_files(files: BTreeSet<String>, own: &[String]) -> ChangedFiles {
    let recorded = !files.is_empty();
    let outside_own = files
        .iter()
        .filter(|file| !own.iter().any(|path| util::paths_overlap(path, file)))
        .cloned()
        .collect();
    let own_unused = own
        .iter()
        .filter(|path| recorded && !files.iter().any(|file| util::paths_overlap(path, file)))
        .cloned()
        .collect();
    ChangedFiles {
        recorded,
        files,
        outside_own,
        own_unused,
    }
}

fn files_of(records: &RunRecords, task_id: Option<&str>) -> Vec<RunFile> {
    sorted(
        records
            .files
            .iter()
            .filter(|f| f.task_id.as_deref() == task_id),
        |f| {
            (
                f.original_path.clone(),
                f.recorded_at.clone(),
                f.file_id.clone(),
            )
        },
    )
}

fn auto_spawns(records: &RunRecords) -> Vec<Event> {
    sorted(
        records
            .events
            .iter()
            .filter(|e| e.is(EventKind::AutoSpawned) || e.is(EventKind::AutoSpawnRefused)),
        |e| (e.at.clone(), e.event_id),
    )
}

fn searches(records: &RunRecords) -> Vec<Search> {
    let mut searches = sorted(&records.searches, |s| (s.at.clone(), s.search_id));
    for search in &mut searches {
        let hits = records
            .hits
            .iter()
            .filter(|h| h.search_id == search.search_id);
        search.hits = sorted(hits, |h| h.rank);
        for hit in &mut search.hits {
            hit.score = (hit.score * 10_000.0).round() / 10_000.0;
        }
        search.chosen_ids = search
            .hits
            .iter()
            .filter(|h| h.followed_at.is_some())
            .map(|h| h.result_id.clone())
            .collect();
    }
    searches
}

pub fn load_waits(conn: &Connection, run_id: &str) -> Result<Vec<WaitSpan>> {
    rows(conn, run_id, WAITS_SQL, wait_row)
}

fn load_records(conn: &Connection, run_id: &str) -> Result<RunRecords> {
    let run = runs::get(conn, run_id)?;
    Ok(RunRecords {
        tasks: tasks::of_run(conn, run_id)?,
        workers: workers::of_run(conn, run_id)?,
        blockers: rows(conn, run_id, BLOCKERS_SQL, of_task_row)?,
        own_paths: rows(conn, run_id, &own_paths_sql(), of_task_row)?,
        changed_files: rows(conn, run_id, CHANGED_FILES_SQL, of_task_row)?,
        events: rows(conn, run_id, EVENTS_SQL, event_row)?,
        waits: load_waits(conn, run_id)?,
        states: rows(conn, run_id, STATES_SQL, state_row)?,
        conflicts: rows(conn, run_id, CONFLICTS_SQL, conflict_row)?,
        compactions: rows(conn, run_id, COMPACTIONS_SQL, compaction_row)?,
        steps: rows(conn, run_id, STEPS_SQL, step_row)?,
        files: rows(conn, run_id, FILES_SQL, file_row)?,
        searches: rows(conn, run_id, SEARCHES_SQL, search_row)?,
        hits: rows(conn, run_id, HITS_SQL, hit_row)?,
        merges: rows(conn, run_id, MERGES_SQL, merge_row)?,
        run,
    })
}

const BLOCKERS_SQL: &str = "SELECT d.task_id, d.blocked_by AS value FROM task_deps d
    JOIN tasks t ON t.task_id = d.task_id WHERE t.run_id = ?1";
const CHANGED_FILES_SQL: &str = "SELECT c.task_id, c.path AS value FROM task_changed_files c
    JOIN tasks t ON t.task_id = c.task_id WHERE t.run_id = ?1";
const EVENTS_SQL: &str = "SELECT * FROM events WHERE run_id = ?1";
const WAITS_SQL: &str = "SELECT * FROM task_waits WHERE run_id = ?1";
const STATES_SQL: &str = "SELECT * FROM run_states WHERE run_id = ?1";
const CONFLICTS_SQL: &str = "SELECT * FROM task_conflicts WHERE run_id = ?1";
const COMPACTIONS_SQL: &str = "SELECT * FROM compactions WHERE run_id = ?1";
const STEPS_SQL: &str = "SELECT s.*, w.attempt FROM task_steps s
    JOIN tasks t ON t.task_id = s.task_id
    JOIN workers w ON w.worker_id = s.worker_id WHERE t.run_id = ?1";
const FILES_SQL: &str = "SELECT * FROM run_files WHERE run_id = ?1";
const SEARCHES_SQL: &str = "SELECT * FROM searches WHERE run_id = ?1";
const HITS_SQL: &str = "SELECT h.* FROM search_hits h
    JOIN searches s ON s.search_id = h.search_id WHERE s.run_id = ?1";
const MERGES_SQL: &str = "SELECT * FROM run_merges WHERE run_id = ?1";

fn own_paths_sql() -> String {
    format!(
        "SELECT f.task_id, f.path AS value FROM task_files f
         JOIN tasks t ON t.task_id = f.task_id WHERE t.run_id = ?1 AND f.mode = '{}'",
        FileMode::Own
    )
}

fn rows<T>(
    conn: &Connection,
    run_id: &str,
    sql: &str,
    read: fn(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt
        .query_map([run_id], read)?
        .collect::<rusqlite::Result<Vec<T>>>()
        .with_context(|| format!("reading the facts of run {run_id} with: {sql}"))?;
    Ok(rows)
}

fn json_column<T: DeserializeOwned>(r: &Row<'_>, column: &str) -> rusqlite::Result<T> {
    let text: String = r.get(column)?;
    let index = r.as_ref().column_index(column)?;
    serde_json::from_str(&text)
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(index, Type::Text, Box::new(e)))
}

fn of_task_row(r: &Row<'_>) -> rusqlite::Result<OfTask> {
    Ok(OfTask {
        task_id: r.get("task_id")?,
        value: r.get("value")?,
    })
}

fn event_row(r: &Row<'_>) -> rusqlite::Result<Event> {
    Ok(Event {
        event_id: r.get("event_id")?,
        at: r.get("at")?,
        kind: r.get("kind")?,
        actor: r.get("actor")?,
        task_id: r.get("task_id")?,
        worker_id: r.get("worker_id")?,
        mail_id: r.get("mail_id")?,
        from_role: r.get("from_role")?,
        to_role: r.get("to_role")?,
        text: r.get("text")?,
        ref_path: r.get("ref_path")?,
    })
}

fn wait_row(r: &Row<'_>) -> rusqlite::Result<WaitSpan> {
    Ok(WaitSpan {
        wait_id: r.get("wait_id")?,
        task_id: r.get("task_id")?,
        reason: r.get("reason")?,
        sub_reason: r.get("sub_reason")?,
        cause_ref: r.get("cause_ref")?,
        started_at: r.get("started_at")?,
        ended_at: r.get("ended_at")?,
    })
}

fn state_row(r: &Row<'_>) -> rusqlite::Result<StateSpan> {
    Ok(StateSpan {
        state_id: r.get("state_id")?,
        state: r.get("state")?,
        item_kind: r.get("item_kind")?,
        item_ref: r.get("item_ref")?,
        started_at: r.get("started_at")?,
        ended_at: r.get("ended_at")?,
    })
}

fn conflict_row(r: &Row<'_>) -> rusqlite::Result<Conflict> {
    Ok(Conflict {
        conflict_id: r.get("conflict_id")?,
        at: r.get("at")?,
        task_id: r.get("task_id")?,
        worker_id: r.get("worker_id")?,
        target_branch: r.get("target_branch")?,
        target_sha: r.get("target_sha")?,
        files: json_column(r, "files_json")?,
    })
}

fn compaction_row(r: &Row<'_>) -> rusqlite::Result<Compaction> {
    Ok(Compaction {
        compaction_id: r.get("compaction_id")?,
        task_id: r.get("task_id")?,
        worker_id: r.get("worker_id")?,
        role: r.get("role")?,
        requested_at: r.get("requested_at")?,
        ready_at: r.get("ready_at")?,
        completed_at: r.get("completed_at")?,
        tokens_before: r.get("tokens_before")?,
        tokens_after: r.get("tokens_after")?,
        threshold: r.get("threshold")?,
        handoff_evidence_path: r.get("handoff_evidence_path")?,
        outcome: r.get("outcome")?,
        note: r.get("note")?,
    })
}

fn step_row(r: &Row<'_>) -> rusqlite::Result<Step> {
    Ok(Step {
        task_id: r.get("task_id")?,
        worker_id: r.get("worker_id")?,
        attempt: r.get("attempt")?,
        seq: r.get("seq")?,
        name: r.get("name")?,
        status: r.get("status")?,
        rounds: r.get("rounds")?,
        verdict: r.get("verdict")?,
        evidence_path: r.get("evidence_path")?,
        answers_path: r.get("answers_path")?,
        started_at: r.get("started_at")?,
        ended_at: r.get("ended_at")?,
        note: r.get("note")?,
    })
}

fn file_row(r: &Row<'_>) -> rusqlite::Result<RunFile> {
    Ok(RunFile {
        file_id: r.get("file_id")?,
        task_id: r.get("task_id")?,
        worker_id: r.get("worker_id")?,
        kind: r.get("kind")?,
        original_path: r.get("original_path")?,
        evidence_path: r.get("evidence_path")?,
        sha256: r.get("sha256")?,
        recorded_at: r.get("recorded_at")?,
    })
}

fn search_row(r: &Row<'_>) -> rusqlite::Result<Search> {
    Ok(Search {
        search_id: r.get("search_id")?,
        at: r.get("at")?,
        kind: r.get("kind")?,
        source: r.get("source")?,
        worker_id: r.get("worker_id")?,
        role: r.get("role")?,
        persona: r.get("persona")?,
        task_id: r.get("task_id")?,
        query_terms: r.get("query_terms")?,
        query_sha256: r.get("query_sha256")?,
        hits: Vec::new(),
        chosen_ids: Vec::new(),
    })
}

fn hit_row(r: &Row<'_>) -> rusqlite::Result<SearchHit> {
    Ok(SearchHit {
        search_id: r.get("search_id")?,
        rank: r.get("rank")?,
        result_id: r.get("result_id")?,
        score: r.get("score")?,
        hit_class: r.get("hit_class")?,
        in_start_together: r.get("in_start_together")?,
        followed_at: r.get("followed_at")?,
        followed_via: r.get("followed_via")?,
    })
}

fn merge_row(r: &Row<'_>) -> rusqlite::Result<MergeCheck> {
    Ok(MergeCheck {
        merge_id: r.get("merge_id")?,
        at: r.get("at")?,
        actor: r.get("actor")?,
        outcome: r.get("outcome")?,
        pr_number: r.get("pr_number")?,
        pr_tip_sha: r.get("pr_tip_sha")?,
        conditions: json_column(r, "conditions_json")?,
        merge_commit: r.get("merge_commit")?,
    })
}

const NOT_RECORDED: &str = "not recorded";

pub fn render_text(facts: &RunFacts) -> String {
    let mut lines = run_lines(&facts.run);
    lines.extend(state_lines(&facts.run_states));
    for task in &facts.tasks {
        lines.extend(task_lines(facts, task));
    }
    lines.extend(section("Searches", &facts.searches, search_line));
    lines.extend(section("Run files", &facts.run_files, file_line));
    lines.extend(section("Auto spawns", &facts.auto_spawns, event_line));
    lines.extend(section("Merge checks", &facts.auto_merge, merge_line));
    lines.join("\n")
}

fn run_lines(run: &RunInfo) -> Vec<String> {
    let spawn = match (run.auto_spawn_paused, &run.auto_spawn_paused_reason) {
        (true, Some(reason)) => format!("paused ({reason})"),
        (true, None) => "paused".to_string(),
        (false, _) => "on".to_string(),
    };
    let merge = match run.auto_merge {
        true => format!("on ({})", or_dash(&run.merge_method)),
        false => "off".to_string(),
    };
    let pr = match (run.pr_number, &run.pr_merged_at) {
        (None, _) => "none".to_string(),
        (Some(n), None) => format!("#{n}, merge time {NOT_RECORDED}"),
        (Some(n), Some(at)) => format!("#{n}, merged {at} as {}", or_dash(&run.pr_merge_commit)),
    };
    vec![
        format!(
            "Run {} ({}): {}, elapsed {}.",
            run.slug,
            run.run_id,
            run.status,
            seconds(run.elapsed_s)
        ),
        format!(
            "Remote: {}",
            run.remote.as_deref().unwrap_or("none (local only)")
        ),
        format!("Auto spawn: {spawn}"),
        format!("Auto merge: {merge}"),
        format!("PR: {pr}"),
    ]
}

fn state_lines(states: &RunStates) -> Vec<String> {
    let Some(totals) = &states.totals_s else {
        return vec![format!("Run state: {NOT_RECORDED}")];
    };
    let item = states
        .current_item
        .as_ref()
        .map(|i| format!(" ({} {})", i.kind, or_dash(&i.reference)))
        .unwrap_or_default();
    let current = states.current_state.as_deref().unwrap_or("none open");
    let mut lines = vec![format!("Run state: {current}{item}")];
    lines.extend(
        totals
            .iter()
            .map(|(state, total)| format!("  {state} {total} s")),
    );
    lines
}

fn task_lines(facts: &RunFacts, task: &TaskFacts) -> Vec<String> {
    let category = task
        .category
        .as_ref()
        .map(|c| format!(" [{c}]"))
        .unwrap_or_default();
    let mut lines = vec![
        format!("{} {}{category}: {}", task.short, task.status, task.title),
        format!(
            "  Time: dependency wait {}, ready wait {}, work {}, landing {}, open questions {}",
            seconds(task.time.dep_wait_s),
            seconds(task.time.ready_wait_s),
            seconds(task.time.work_s),
            seconds(task.time.landing_s),
            seconds(task.open_question_s)
        ),
    ];
    lines.extend(task.supersedes_task_id.as_ref().map(|old| {
        let known = facts.tasks.iter().find(|t| &t.task_id == old);
        format!("  Supersedes: {}", known.map_or(old, |t| &t.short))
    }));
    lines.extend(indented(task_sections(task)));
    lines
}

fn task_sections(task: &TaskFacts) -> Vec<String> {
    let waits = Rows {
        recorded: task.wait_spans.recorded,
        rows: task.wait_spans.spans.clone(),
    };
    let steps = Rows::of(task.steps.clone());
    [
        section("Wait spans", &waits, wait_line),
        section("Messages", &task.messages, event_line),
        section("Questions", &task.questions, question_line),
        section("Compactions", &task.compactions, compaction_line),
        section("Replaced by", &task.replacements, |r| {
            format!("{} {}", r.short, r.title)
        }),
        section("Substitutions", &task.substitutions, substitution_line),
        section("Steps", &steps, step_line),
        section("Conflicts", &task.conflicts, conflict_line),
        changed_lines(&task.changed_files),
        section("Searches", &task.searches, search_line),
        section("Files", &task.files, file_line),
    ]
    .concat()
}

fn section<T>(label: &str, rows: &Rows<T>, line: impl Fn(&T) -> String) -> Vec<String> {
    let head = match (rows.recorded, rows.rows.len()) {
        (false, _) => NOT_RECORDED.to_string(),
        (true, count) => count.to_string(),
    };
    let mut lines = vec![format!("{label}: {head}")];
    lines.extend(indented(rows.rows.iter().map(line)));
    lines
}

fn indented(lines: impl IntoIterator<Item = String>) -> impl Iterator<Item = String> {
    lines.into_iter().map(|line| format!("  {line}"))
}

fn changed_lines(changed: &ChangedFiles) -> Vec<String> {
    if !changed.recorded {
        return vec![format!("Changed files: {NOT_RECORDED}")];
    }
    let mut lines = vec![format!("Changed files: {}", changed.files.len())];
    lines.extend(changed.files.iter().map(|f| format!("  {f}")));
    lines.extend(
        changed
            .outside_own
            .iter()
            .map(|f| format!("  outside Own: {f}")),
    );
    lines.extend(
        changed
            .own_unused
            .iter()
            .map(|f| format!("  unchanged Own: {f}")),
    );
    lines
}

fn wait_line(wait: &WaitSpan) -> String {
    let detail: Vec<&str> = [&wait.sub_reason, &wait.cause_ref]
        .into_iter()
        .flatten()
        .map(String::as_str)
        .collect();
    let end = wait.ended_at.as_deref().unwrap_or("open");
    format!(
        "{} to {end}: {} {}",
        wait.started_at,
        wait.reason,
        detail.join(", ")
    )
    .trim_end()
    .to_string()
}

fn event_line(event: &Event) -> String {
    let route = match (&event.from_role, &event.to_role) {
        (None, None) => String::new(),
        (from, to) => format!(" {} to {}", or_dash(from), or_dash(to)),
    };
    let mail = event
        .mail_id
        .as_ref()
        .map(|id| format!(" #{id}"))
        .unwrap_or_default();
    let text = event.text.lines().next().unwrap_or_default();
    format!("{} {}{mail}{route}: {text}", event.at, event.kind)
}

fn question_line(question: &Question) -> String {
    let answer = match question.open {
        true => "open".to_string(),
        false => format!("answered after {}", seconds(question.wait_s)),
    };
    format!(
        "#{} {} from {}: {answer}",
        or_dash(&question.mail_id),
        question.kind,
        or_dash(&question.from_role)
    )
}

fn compaction_line(compaction: &Compaction) -> String {
    let tokens = |n: Option<i64>| n.map_or("-".to_string(), |n| n.to_string());
    format!(
        "{} {}: {} to {} tokens",
        or_dash(&compaction.requested_at),
        compaction.outcome,
        tokens(compaction.tokens_before),
        tokens(compaction.tokens_after)
    )
}

fn substitution_line(change: &Substitution) -> String {
    format!(
        "{}: {} for {} ({})",
        change.role.as_deref().unwrap_or(&change.worker_id),
        or_dash(&change.persona),
        change.substituted_from,
        or_dash(&change.reason)
    )
}

fn step_line(step: &Step) -> String {
    let answers = step
        .answers_path
        .as_ref()
        .map(|path| format!(", answers {path}"))
        .unwrap_or_default();
    format!(
        "{} {}, {} rounds{answers}",
        step.name, step.status, step.rounds
    )
}

fn conflict_line(conflict: &Conflict) -> String {
    let files: Vec<&str> = conflict.files.iter().map(String::as_str).collect();
    format!(
        "{} on {}: {}",
        conflict.at,
        or_dash(&conflict.target_branch),
        files.join(", ")
    )
}

fn search_line(search: &Search) -> String {
    let chosen = match search.chosen_ids.is_empty() {
        true => "none".to_string(),
        false => search.chosen_ids.join(", "),
    };
    format!(
        "{} {} {}: {} terms, {} hits, chosen {chosen}",
        search.at,
        search.kind,
        search.source,
        search.query_terms,
        search.hits.len()
    )
}

fn file_line(file: &RunFile) -> String {
    let path = file.evidence_path.as_ref().unwrap_or(&file.original_path);
    format!("{} {path} sha256 {}", file.kind, file.sha256)
}

fn merge_line(check: &MergeCheck) -> String {
    format!("{} {}: {}", check.at, check.outcome, check.conditions)
}

fn seconds(value: Option<i64>) -> String {
    value.map_or(NOT_RECORDED.to_string(), |s| format!("{s} s"))
}

fn or_dash(value: &Option<String>) -> &str {
    value.as_deref().unwrap_or("-")
}
