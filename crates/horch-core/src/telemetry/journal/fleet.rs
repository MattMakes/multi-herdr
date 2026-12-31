use crate::clock::civil::{DateTime, Utc};

use super::correlate::Owners;
use super::{
    in_time_order, last_prompt, last_tool, one_line, project_matches, time, FleetEntry, FleetLive,
    JournalInputs, ProgressNote, RunGroup, Window,
};
use crate::clock;
use crate::execution::legacy::{Record, STATUS_WORKING};
use crate::taskledger::model::{TaskStatus, WorkerKind, WorkerStatus};
use crate::taskledger::runs::Run;
use crate::taskledger::tasks::Task;
use crate::taskledger::workers::Worker;
use crate::telemetry::hooks::HookEvent;

pub(super) struct Fleet<'a> {
    pub(super) inputs: &'a JournalInputs,
    pub(super) owners: &'a Owners<'a>,
    pub(super) window: &'a Window,
    pub(super) filter: Option<&'a str>,
}

struct Trail<'a> {
    seeds: Vec<(Option<DateTime<Utc>>, String)>,
    hooks: Vec<&'a HookEvent>,
}

impl<'a> Trail<'a> {
    fn sessions(&self) -> Vec<String> {
        let hooks = self
            .hooks
            .iter()
            .map(|e| (time(&e.ts), e.session_id.clone()));
        let mut all: Vec<(Option<DateTime<Utc>>, String)> =
            self.seeds.iter().cloned().chain(hooks).collect();
        all.sort_by_key(|(at, _)| *at);
        let mut out: Vec<String> = Vec::new();
        for (_, session) in all {
            if !out.contains(&session) {
                out.push(session);
            }
        }
        out
    }

    fn touches(&self, window: &Window) -> bool {
        self.hooks
            .iter()
            .any(|e| time(&e.ts).is_some_and(|t| window.holds(t)))
    }

    fn live(&self, note: Option<&ProgressNote>) -> FleetLive {
        FleetLive {
            last_hook_at: self
                .hooks
                .last()
                .and_then(|e| time(&e.ts))
                .map(clock::stamp),
            last_tool_name: last_tool(&self.hooks),
            progress_line: note
                .map(|n| one_line(&n.text))
                .or_else(|| last_prompt(&self.hooks)),
        }
    }
}

fn worker_start(w: &Worker) -> Option<DateTime<Utc>> {
    [&w.started_at, &w.claimed_at, &w.spawned_at]
        .into_iter()
        .find_map(|t| t.as_deref().and_then(time))
}

fn is_live(w: &Worker) -> bool {
    WorkerStatus::parse(&w.status).is_ok_and(WorkerStatus::is_live)
}

fn is_orchestrator(w: &Worker) -> bool {
    w.kind == WorkerKind::Orchestrator.as_str()
}

fn done_text(record: &Record) -> Option<String> {
    record
        .history
        .iter()
        .rev()
        .find(|h| h.event == "done")
        .map(|h| one_line(&h.text))
}

struct Span {
    start: DateTime<Utc>,
    end: Option<DateTime<Utc>>,
    in_flight: bool,
}

impl Span {
    fn on(&self, window: &Window) -> bool {
        let until = match (self.end, self.in_flight) {
            (_, true) => window.now,
            (Some(end), false) => end,
            (None, false) => self.start,
        };
        window.covers(self.start, until)
    }
}

impl<'a> Fleet<'a> {
    fn trail(&self, workers: &[(usize, &'a Worker)]) -> Trail<'a> {
        let mut hooks: Vec<&HookEvent> = workers
            .iter()
            .flat_map(|(i, _)| self.owners.of_worker(*i).iter().copied())
            .collect();
        in_time_order(&mut hooks);
        Trail {
            seeds: workers
                .iter()
                .filter_map(|(_, w)| Some((worker_start(w), w.session_id.clone()?)))
                .collect(),
            hooks,
        }
    }

    fn workers_where(&self, keep: impl Fn(&Worker) -> bool) -> Vec<(usize, &'a Worker)> {
        let mut found: Vec<(usize, &Worker)> = self
            .inputs
            .workers
            .iter()
            .enumerate()
            .filter(|(_, w)| keep(w))
            .collect();
        found.sort_by_key(|(_, w)| worker_start(w));
        found
    }

    fn task_entry(&self, task: &Task) -> Option<FleetEntry> {
        let workers = self.workers_where(|w| {
            !is_orchestrator(w) && w.task_id.as_deref() == Some(task.task_id.as_str())
        });
        let trail = self.trail(&workers);
        let start = workers.iter().find_map(|(_, w)| worker_start(w))?;
        let last_end = workers
            .iter()
            .filter_map(|(_, w)| w.ended_at.as_deref().and_then(time))
            .max();
        let status = TaskStatus::parse(&task.status).ok();
        let ended = matches!(status, Some(TaskStatus::Done | TaskStatus::Cancelled));
        let running = matches!(status, Some(TaskStatus::Running | TaskStatus::Landing));
        let in_flight = !ended && (running || workers.iter().any(|(_, w)| is_live(w)));
        let end = match (ended, in_flight) {
            (true, _) => task.finished_at.as_deref().and_then(time).or(last_end),
            (false, true) => None,
            (false, false) => last_end,
        };
        let mut notes: Vec<&ProgressNote> = self
            .inputs
            .progress
            .iter()
            .filter(|n| n.task_id == task.task_id)
            .collect();
        notes.sort_by_key(|n| time(&n.at));
        let span = Span {
            start,
            end,
            in_flight,
        };
        let noted = notes
            .iter()
            .any(|n| time(&n.at).is_some_and(|t| self.window.holds(t)));
        if !(span.on(self.window) || noted || trail.touches(self.window)) {
            return None;
        }
        let latest = workers
            .iter()
            .rev()
            .find(|(_, w)| is_live(w))
            .or(workers.last())
            .map(|(_, w)| *w);
        Some(FleetEntry {
            task_id: Some(task.short()),
            title: task.title.clone(),
            status: task.status.clone(),
            in_flight,
            started_at: Some(clock::stamp(start)),
            ended_at: end.map(clock::stamp),
            session_ids: trail.sessions(),
            role: latest.and_then(|w| w.role.clone()),
            persona: latest.and_then(|w| w.persona.clone()),
            harness: latest.and_then(|w| w.harness.clone()),
            summary: ended
                .then(|| task.summary.as_deref().map(one_line))
                .flatten(),
            live: in_flight.then(|| trail.live(notes.last().copied())),
        })
    }

    fn run_group(&self, run: &Run) -> Option<RunGroup> {
        if !project_matches(self.filter, Some(&run.project_root)) {
            return None;
        }
        let mut tasks: Vec<(i64, FleetEntry)> = self
            .inputs
            .tasks
            .iter()
            .filter(|t| t.run_id == run.run_id)
            .filter_map(|t| Some((t.seq, self.task_entry(t)?)))
            .collect();
        if tasks.is_empty() {
            return None;
        }
        tasks.sort_by(|(a_seq, a), (b_seq, b)| (&a.started_at, a_seq).cmp(&(&b.started_at, b_seq)));
        let orchestrators =
            self.workers_where(|w| is_orchestrator(w) && w.run_id.as_deref() == Some(&run.run_id));
        Some(RunGroup {
            run_id: run.run_id.clone(),
            slug: run.slug.clone(),
            title: run.title.clone(),
            project: run.project_root.clone(),
            status: run.status.clone(),
            branch: run.run_branch.clone(),
            pr_url: run.pr_url.clone(),
            orchestrator_session_ids: self.trail(&orchestrators).sessions(),
            tasks: tasks.into_iter().map(|(_, e)| e).collect(),
        })
    }

    pub(super) fn runs(&self) -> Vec<RunGroup> {
        let mut groups: Vec<RunGroup> = self
            .inputs
            .runs
            .iter()
            .filter_map(|r| self.run_group(r))
            .collect();
        groups.sort_by(|a, b| a.tasks[0].started_at.cmp(&b.tasks[0].started_at));
        groups
    }

    fn worker_entry(&self, index: usize, w: &'a Worker) -> Option<FleetEntry> {
        let record = self
            .owners
            .record_of_worker(index)
            .and_then(|i| self.inputs.records.get(i));
        let trail = self.trail(&[(index, w)]);
        let run_root = self
            .inputs
            .runs
            .iter()
            .find(|r| Some(&r.run_id) == w.run_id.as_ref())
            .map(|r| r.project_root.clone());
        let project = run_root
            .or_else(|| record.and_then(|r| r.project.clone()))
            .or_else(|| trail.hooks.iter().rev().find_map(|e| e.project.clone()));
        let in_flight = is_live(w);
        let span = Span {
            start: worker_start(w)?,
            end: w.ended_at.as_deref().and_then(time),
            in_flight,
        };
        let keep = project_matches(self.filter, project.as_deref())
            && (span.on(self.window) || trail.touches(self.window));
        keep.then(|| FleetEntry {
            task_id: None,
            title: w.label().to_string(),
            status: w.status.clone(),
            in_flight,
            started_at: Some(clock::stamp(span.start)),
            ended_at: span.end.map(clock::stamp),
            session_ids: trail.sessions(),
            role: w.role.clone(),
            persona: w.persona.clone(),
            harness: w.harness.clone(),
            summary: (!in_flight)
                .then(|| {
                    let own = w.summary.as_deref().map(one_line);
                    own.or_else(|| record.and_then(done_text))
                })
                .flatten(),
            live: in_flight.then(|| trail.live(None)),
        })
    }

    fn record_entry(&self, index: usize, r: &Record) -> Option<FleetEntry> {
        let mut hooks = self.owners.of_record(index).to_vec();
        in_time_order(&mut hooks);
        let start = time(&r.created_at)?;
        let trail = Trail {
            seeds: r
                .session_id
                .iter()
                .map(|s| (Some(start), s.clone()))
                .collect(),
            hooks,
        };
        let in_flight = r.finished_at.is_none() && r.status == STATUS_WORKING;
        let span = Span {
            start,
            end: r.finished_at.as_deref().and_then(time),
            in_flight,
        };
        let keep = project_matches(self.filter, r.project.as_deref())
            && (span.on(self.window) || trail.touches(self.window));
        keep.then(|| FleetEntry {
            task_id: None,
            title: r.role.clone(),
            status: r.status.clone(),
            in_flight,
            started_at: Some(clock::stamp(start)),
            ended_at: span.end.map(clock::stamp),
            session_ids: trail.sessions(),
            role: Some(r.role.clone()),
            persona: None,
            harness: Some(r.agent.clone()),
            summary: (!in_flight).then(|| done_text(r)).flatten(),
            live: in_flight.then(|| trail.live(None)),
        })
    }

    pub(super) fn standalone(&self) -> Vec<FleetEntry> {
        let workers = self
            .inputs
            .workers
            .iter()
            .enumerate()
            .filter(|(_, w)| !is_orchestrator(w) && w.task_id.is_none())
            .filter_map(|(i, w)| self.worker_entry(i, w));
        let records = self
            .inputs
            .records
            .iter()
            .enumerate()
            .filter(|(i, _)| self.owners.worker_of_record(*i).is_none())
            .filter_map(|(i, r)| self.record_entry(i, r));
        let mut out: Vec<FleetEntry> = workers.chain(records).collect();
        out.sort_by(|a, b| a.started_at.cmp(&b.started_at));
        out
    }
}
