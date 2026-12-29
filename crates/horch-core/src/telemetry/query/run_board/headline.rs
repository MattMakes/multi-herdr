use std::collections::BTreeSet;

use crate::clock::civil::{DateTime, Utc};
use serde::Serialize;

use super::checkin::{self, Estimates, TaskEstimate, TimeLeft};
use super::replay;
use super::types::{
    BoardParams, Fact, ProjectHistory, RunRow, RunSnapshot, StageLine, TailEstimate, TaskRow,
    TaskState,
};
use super::{facts, records, waits, Index};

const MIN_PAST_RUNS: usize = 3;
const RATIO_SCALE: u128 = 1_000_000;
const LIVE_WORKER_STATUSES: [&str; 4] = ["spawning", "starting", "claiming", "working"];
const PROGRESS_CARD: &str = "checkin-card-3";
const TIME_TO_LAND_TABLE: &str = "checkin-time-to-land";
const NEEDS_YOU_CARD: &str = "checkin-card-1";
const PART_SEPARATOR: &str = " · ";
const FROM_PAST_RUNS: &str = "from past runs";
const NOT_ESTIMATED: &str = "not estimated";
const FROM_RECORDED_WAITS: &str = "from recorded waits";
const FROM_BOTH: &str = "from past runs and recorded waits";
const WAIT_SOURCES: [&str; 2] = ["questions", "gates"];
const TASK_WORK: &str = "task work";
const RUN_GATE: &str = "run gate";
const CI: &str = "CI";
const MERGE_WAIT: &str = "merge wait";
const CLOSE_WAIT: &str = "close wait";
const EXPECTED_WAITING: &str = "expected waiting";
const WAITING_HISTORY: &str = "waiting history";
const NOT_RECORDED_YET: &str = "not recorded yet";
const PR_NOT_OPENED: &str = "PR not opened yet";
const PR_OPEN: &str = "PR open, merge not recorded yet";
const RUN_NOT_CLOSED: &str = "run not closed yet";
const FURTHEST_FROM_LANDING_FIRST: [&str; 3] = [PR_NOT_OPENED, PR_OPEN, RUN_NOT_CLOSED];

#[derive(Debug, Clone, Serialize)]
pub struct Headline {
    pub text: String,
    pub done_by_work_time: DoneByWorkTime,
    pub left: Left,
    pub lands_in: LandsIn,
    pub waits_on_you: WaitsOnYou,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PartStatus {
    Known,
    About,
    AtLeast,
    NoEstimate,
    NotEstimated,
}

#[derive(Debug, Clone, Serialize)]
pub struct DoneByWorkTime {
    pub text: String,
    pub target: &'static str,
    pub status: PartStatus,
    pub pct: Option<u8>,
    pub done_tasks: u64,
    pub total_tasks: u64,
    pub done_work_s: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Left {
    pub text: String,
    pub target: &'static str,
    pub status: PartStatus,
    pub open_tasks: u64,
    pub thin_open_count: u64,
    pub rough_open_count: u64,
    pub open_p50_s: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct LandsIn {
    pub text: String,
    pub target: &'static str,
    pub total: Total,
}

#[derive(Debug, Clone, Serialize)]
pub struct WaitsOnYou {
    pub text: String,
    pub target: &'static str,
    pub recorded_count: u64,
    pub has_unrecorded_sources: bool,
    pub unrecorded_sources: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TimeToLand {
    pub target: &'static str,
    pub task_work: Fact<Estimate>,
    pub finish_tail: FinishTail,
    pub expected_waiting: Fact<ExpectedWaiting>,
    pub total: Total,
    pub text: TimeToLandText,
}

#[derive(Debug, Clone, Serialize)]
pub struct TimeToLandText {
    pub task_work: String,
    pub finish_tail: String,
    pub run_gate: String,
    pub ci: String,
    pub merge_wait: String,
    pub expected_waiting: String,
    pub total: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FinishTail {
    pub total: Fact<Estimate>,
    pub run_gate: Fact<Estimate>,
    pub ci: Fact<Estimate>,
    pub merge_wait: Fact<Estimate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExpectedWaiting {
    pub live_workers: u64,
    pub capacity_queue: Option<[u64; 3]>,
    pub historical_wait: Option<[u64; 3]>,
    pub past_runs: usize,
    pub recorded_runs: usize,
    pub wait_reasons_recorded: bool,
    pub source_label: Option<&'static str>,
    pub estimate: Estimate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Estimate {
    Range {
        p25: u64,
        p50: u64,
        p75: u64,
    },
    About {
        p25: u64,
        p50: u64,
        p75: u64,
        rough_tasks: u64,
    },
    AtLeast {
        p25: u64,
        p50: u64,
        p75: u64,
        missing: Vec<String>,
    },
    NoEstimate {
        reason: String,
    },
    NotApplicable,
    InMergeWait,
    NotEstimated,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Total {
    Range {
        low_s: u64,
        high_s: u64,
    },
    About {
        low_s: u64,
        high_s: u64,
        rough_tasks: u64,
    },
    AtLeast {
        low_s: u64,
        high_s: u64,
        missing: Vec<String>,
    },
    NoEstimate {
        missing: Vec<String>,
    },
    NotEstimated,
    RunGateNotRun {
        gate: Box<Total>,
    },
    TasksDone {
        waits_for: &'static str,
    },
    Landed,
    Abandoned,
}

pub(super) fn check_in_line(
    index: &Index<'_>,
    history: &ProjectHistory,
    stage: &StageLine,
    params: &BoardParams,
) -> (Headline, TimeToLand) {
    let work = Work::measure(index, history);
    let time_to_land = time_to_land(index, history, stage, params, &work);
    let local_only = index.snapshot.run.is_local_only();
    let effort = work.effort();
    let headline = if stage.is_pre_build {
        Headline::new(
            effort.done_by_work_time().not_estimated(),
            effort.left().not_estimated(),
            LandsIn::new(Total::NotEstimated, local_only),
            waits_on_you(index),
        )
    } else {
        Headline::new(
            effort.done_by_work_time(),
            effort.left(),
            LandsIn::new(time_to_land.total.clone(), local_only),
            waits_on_you(index),
        )
    };
    (headline, time_to_land)
}

pub(super) fn total(headlines: &[&Headline]) -> Headline {
    let effort = Effort {
        done_tasks: headlines
            .iter()
            .map(|h| h.done_by_work_time.done_tasks)
            .sum(),
        done_work_s: headlines
            .iter()
            .map(|h| h.done_by_work_time.done_work_s)
            .sum(),
        open_tasks: headlines.iter().map(|h| h.left.open_tasks).sum(),
        thin_open_count: headlines.iter().map(|h| h.left.thin_open_count).sum(),
        rough_open_count: headlines.iter().map(|h| h.left.rough_open_count).sum(),
        open_p50_s: headlines.iter().map(|h| h.left.open_p50_s).sum(),
    };
    let waits = WaitsOnYou::new(
        headlines
            .iter()
            .map(|h| h.waits_on_you.recorded_count)
            .sum(),
        WAIT_SOURCES
            .into_iter()
            .filter(|source| {
                headlines
                    .iter()
                    .any(|h| h.waits_on_you.unrecorded_sources.contains(source))
            })
            .collect(),
    );
    let lands = parallel_total(headlines.iter().map(|h| &h.lands_in.total));
    Headline::new(
        effort.done_by_work_time(),
        effort.left(),
        LandsIn::new(lands, false),
        waits,
    )
}

impl Headline {
    fn new(
        done_by_work_time: DoneByWorkTime,
        left: Left,
        lands_in: LandsIn,
        waits_on_you: WaitsOnYou,
    ) -> Headline {
        let text = [
            done_by_work_time.text.as_str(),
            left.text.as_str(),
            lands_in.text.as_str(),
            waits_on_you.text.as_str(),
        ]
        .join(PART_SEPARATOR);
        Headline {
            text,
            done_by_work_time,
            left,
            lands_in,
            waits_on_you,
        }
    }
}

struct Effort {
    done_tasks: u64,
    done_work_s: u64,
    open_tasks: u64,
    thin_open_count: u64,
    rough_open_count: u64,
    open_p50_s: u64,
}

impl Effort {
    fn done_by_work_time(&self) -> DoneByWorkTime {
        let total_tasks = self.done_tasks + self.open_tasks;
        let pct = self.percent_done(total_tasks);
        let count = format!("{}/{total_tasks} tasks", self.done_tasks);
        let (status, text) = match (pct, self.rough_open_count) {
            (None, _) => (PartStatus::NoEstimate, format!("no estimate ({count})")),
            (Some(pct), 0) => (
                PartStatus::Known,
                format!("{pct} % done by work time ({count})"),
            ),
            (Some(pct), rough) => (
                PartStatus::About,
                format!(
                    "about {pct} % done by work time ({count}, {})",
                    rough_tasks(rough)
                ),
            ),
        };
        DoneByWorkTime {
            text,
            target: PROGRESS_CARD,
            status,
            pct,
            done_tasks: self.done_tasks,
            total_tasks,
            done_work_s: self.done_work_s,
        }
    }

    fn percent_done(&self, total_tasks: u64) -> Option<u8> {
        let denominator = u128::from(self.done_work_s + self.open_p50_s);
        if total_tasks == 0 {
            None
        } else if self.open_tasks == 0 {
            Some(100)
        } else if self.thin_open_count > 0 || denominator == 0 {
            None
        } else {
            let rounded = (u128::from(self.done_work_s) * 200 + denominator) / (2 * denominator);
            Some(rounded.min(99) as u8)
        }
    }

    fn left(&self) -> Left {
        let tasks = tasks_left(self.open_tasks);
        let hours = worker_time(self.open_p50_s);
        let about = about_worker_time(self.open_p50_s);
        let (status, text) = if self.open_tasks == 0 {
            (PartStatus::Known, tasks)
        } else if self.thin_open_count == self.open_tasks {
            (PartStatus::NoEstimate, format!("{tasks}, no estimate"))
        } else if self.thin_open_count > 0 {
            (
                PartStatus::AtLeast,
                format!(
                    "{tasks}, at least {hours} ({} no estimate)",
                    self.thin_open_count
                ),
            )
        } else if self.rough_open_count > 0 {
            (
                PartStatus::About,
                format!("{tasks}, {about} ({})", rough_tasks(self.rough_open_count)),
            )
        } else {
            (PartStatus::Known, format!("{tasks}, {about}"))
        };
        Left {
            text,
            target: PROGRESS_CARD,
            status,
            open_tasks: self.open_tasks,
            thin_open_count: self.thin_open_count,
            rough_open_count: self.rough_open_count,
            open_p50_s: self.open_p50_s,
        }
    }
}

impl DoneByWorkTime {
    fn not_estimated(self) -> DoneByWorkTime {
        DoneByWorkTime {
            text: NOT_ESTIMATED.to_string(),
            status: PartStatus::NotEstimated,
            pct: None,
            ..self
        }
    }
}

impl Left {
    fn not_estimated(self) -> Left {
        Left {
            text: NOT_ESTIMATED.to_string(),
            status: PartStatus::NotEstimated,
            ..self
        }
    }
}

impl LandsIn {
    fn new(total: Total, local_only: bool) -> LandsIn {
        LandsIn {
            text: lands_in_text(&total, local_only),
            target: TIME_TO_LAND_TABLE,
            total,
        }
    }
}

impl WaitsOnYou {
    fn new(recorded_count: u64, unrecorded_sources: Vec<&'static str>) -> WaitsOnYou {
        let has_unrecorded_sources = !unrecorded_sources.is_empty();
        let text = if recorded_count == 0 && has_unrecorded_sources {
            format!(
                "waits on you: 0 held ({} not recorded yet)",
                unrecorded_sources.join("/")
            )
        } else {
            format!("waits on you: {recorded_count}")
        };
        WaitsOnYou {
            text,
            target: NEEDS_YOU_CARD,
            recorded_count,
            has_unrecorded_sources,
            unrecorded_sources,
        }
    }
}

fn waits_on_you(index: &Index<'_>) -> WaitsOnYou {
    let questions = recorded_len(&facts::fact_open_questions(index));
    let (held, other_gates) = match facts::fact_operator_gates(index) {
        Fact::Recorded { value } => (value.held.len() as u64, recorded_len(&value.other_gates)),
        Fact::NotRecorded { .. } => (0, None),
    };
    WaitsOnYou::new(
        held + questions.unwrap_or(0) + other_gates.unwrap_or(0),
        WAIT_SOURCES
            .into_iter()
            .zip([questions, other_gates])
            .filter(|(_, count)| count.is_none())
            .map(|(source, _)| source)
            .collect(),
    )
}

fn recorded_len<T>(fact: &Fact<Vec<T>>) -> Option<u64> {
    match fact {
        Fact::Recorded { value } => Some(value.len() as u64),
        Fact::NotRecorded { .. } => None,
    }
}

#[derive(Default)]
struct ParallelTotal {
    bound: Option<(u64, u64)>,
    partial: bool,
    rough_tasks: u64,
    missing: BTreeSet<String>,
}

fn parallel_total<'a>(totals: impl Iterator<Item = &'a Total>) -> Total {
    let unlanded: Vec<&Total> = totals.filter(|t| **t != Total::Landed).collect();
    if unlanded.is_empty() {
        return Total::Landed;
    }
    if let Some(done) = all_tasks_done(&unlanded) {
        return done;
    }
    let mut acc = ParallelTotal::default();
    for total in unlanded {
        acc.add(total);
    }
    acc.total()
}

fn all_tasks_done(totals: &[&Total]) -> Option<Total> {
    let mut gates = Vec::new();
    let mut waits = Vec::new();
    for total in totals {
        match total {
            Total::RunGateNotRun { gate } => gates.push(gate.as_ref()),
            Total::TasksDone { waits_for } => waits.push(*waits_for),
            _ => return None,
        }
    }
    if gates.is_empty() {
        let waits_for = waits
            .into_iter()
            .min_by_key(|w| FURTHEST_FROM_LANDING_FIRST.iter().position(|f| f == w))?;
        return Some(Total::TasksDone { waits_for });
    }
    Some(Total::RunGateNotRun {
        gate: Box::new(parallel_total(gates.into_iter())),
    })
}

impl ParallelTotal {
    fn add(&mut self, total: &Total) {
        if let Total::RunGateNotRun { gate } = total {
            return self.add(gate);
        }
        let (known, gaps) = match total {
            Total::Range { low_s, high_s } => (Some((*low_s, *high_s)), None),
            Total::About {
                low_s,
                high_s,
                rough_tasks,
            } => {
                self.rough_tasks += rough_tasks;
                (Some((*low_s, *high_s)), None)
            }
            Total::AtLeast {
                low_s,
                high_s,
                missing,
            } => (Some((*low_s, *high_s)), Some(missing.as_slice())),
            Total::NoEstimate { missing } => (None, Some(missing.as_slice())),
            Total::NotEstimated | Total::Abandoned => (None, Some(&[][..])),
            Total::TasksDone { .. } | Total::Landed | Total::RunGateNotRun { .. } => (None, None),
        };
        if let Some(gaps) = gaps {
            self.partial = true;
            self.missing.extend(gaps.iter().cloned());
        }
        if let Some((low, high)) = known {
            self.bound = Some(
                self.bound
                    .map_or((low, high), |(l, h)| (l.max(low), h.max(high))),
            );
        }
    }

    fn total(self) -> Total {
        let missing: Vec<String> = self.missing.into_iter().collect();
        match self.bound {
            None => Total::NoEstimate { missing },
            Some((low_s, high_s)) if self.partial => Total::AtLeast {
                low_s,
                high_s,
                missing,
            },
            Some((low_s, high_s)) if self.rough_tasks > 0 => Total::About {
                low_s,
                high_s,
                rough_tasks: self.rough_tasks,
            },
            Some((low_s, high_s)) => Total::Range { low_s, high_s },
        }
    }
}

struct Work<'a> {
    estimates: Estimates<'a>,
    critical_path: TimeLeft,
    done_tasks: u64,
    done_work_s: u64,
}

impl<'a> Work<'a> {
    fn measure(index: &Index<'a>, history: &ProjectHistory) -> Work<'a> {
        let estimates = checkin::open_task_estimates(index, history);
        let critical_path = checkin::critical_path(index, &estimates);
        let done: Vec<&TaskRow> = index
            .visible
            .iter()
            .copied()
            .filter(|t| t.is_work() && state_of(index, t) == TaskState::Done)
            .collect();
        Work {
            estimates,
            critical_path,
            done_tasks: done.len() as u64,
            done_work_s: done.iter().map(|t| work_seconds(index, t)).sum(),
        }
    }

    fn effort(&self) -> Effort {
        Effort {
            done_tasks: self.done_tasks,
            done_work_s: self.done_work_s,
            open_tasks: self.open_tasks(),
            thin_open_count: self.thin_open_count(),
            rough_open_count: self.rough_open_count(),
            open_p50_s: self.remaining()[1],
        }
    }

    fn open_tasks(&self) -> u64 {
        self.estimates.len() as u64
    }

    fn thin_open_count(&self) -> u64 {
        self.estimates.values().filter(|e| e.is_none()).count() as u64
    }

    fn rough_open_count(&self) -> u64 {
        self.estimates
            .values()
            .flatten()
            .filter(|e| e.rough)
            .count() as u64
    }

    fn remaining(&self) -> [u64; 3] {
        self.estimates
            .values()
            .flatten()
            .fold([0; 3], |sum, e| add(sum, &e.quartiles))
    }

    fn qualified(&self, quartiles: [u64; 3], missing: &str) -> Estimate {
        match (self.thin_open_count(), self.rough_open_count()) {
            (0, 0) => range(quartiles),
            (0, rough_tasks) => {
                let [p25, p50, p75] = quartiles;
                Estimate::About {
                    p25,
                    p50,
                    p75,
                    rough_tasks,
                }
            }
            _ => at_least(quartiles, missing),
        }
    }
}

fn path_quartiles(path: &TimeLeft) -> [u64; 3] {
    match path {
        TimeLeft::Range { p25, p50, p75, .. } => [*p25, *p50, *p75],
        TimeLeft::Zero | TimeLeft::NoEstimate { .. } => [0; 3],
    }
}

fn state_of(index: &Index<'_>, task: &TaskRow) -> TaskState {
    index
        .states
        .get(task.task_id.as_str())
        .map_or(TaskState::Queued, |s| s.state)
}

fn work_seconds(index: &Index<'_>, task: &TaskRow) -> u64 {
    let finished = task.finished_at.filter(|f| *f <= index.at);
    match (first_claim(index, task), finished) {
        (Some(claimed), Some(finished)) => replay::seconds(claimed, finished),
        _ => 0,
    }
}

fn first_claim(index: &Index<'_>, task: &TaskRow) -> Option<DateTime<Utc>> {
    let id = task.task_id.as_str();
    let workers = index
        .snapshot
        .workers
        .iter()
        .filter(|w| w.task_id.as_deref() == Some(id))
        .filter_map(|w| w.claimed_at);
    let events = index
        .events
        .get(id)
        .into_iter()
        .flatten()
        .filter(|e| e.kind == "claimed")
        .map(|e| e.at);
    workers.chain(events).min()
}

fn time_to_land(
    index: &Index<'_>,
    history: &ProjectHistory,
    stage: &StageLine,
    params: &BoardParams,
    work: &Work<'_>,
) -> TimeToLand {
    let run = &index.snapshot.run;
    let live_workers = live_workers(index, params);
    if stage.current == "merged" || stage.current == "closed" {
        return settled(run.is_local_only(), live_workers, zero(), Total::Landed);
    }
    if run.status == "abandoned" {
        return settled(
            run.is_local_only(),
            live_workers,
            Estimate::NotEstimated,
            Total::Abandoned,
        );
    }
    if stage.is_pre_build {
        return settled(
            run.is_local_only(),
            live_workers,
            Estimate::NotEstimated,
            Total::NotEstimated,
        );
    }
    let task_work = task_work(work);
    let finish_tail = finish_tail(history, index);
    let expected_waiting = expected_waiting(work, live_workers, &wait_ratios(index, history));
    let merge_name = merge_wait_name(run.is_local_only());
    let waiting = Fact::recorded(expected_waiting.estimate.clone());
    let total = match work.open_tasks() {
        0 => pending_gate(&finish_tail.run_gate).map_or_else(
            || Total::TasksDone {
                waits_for: waits_for(run),
            },
            |gate| Total::RunGateNotRun {
                gate: Box::new(gate),
            },
        ),
        _ => roll_up(&[
            (TASK_WORK, &task_work),
            (RUN_GATE, &finish_tail.run_gate),
            (CI, &finish_tail.ci),
            (merge_name, &finish_tail.merge_wait),
            (EXPECTED_WAITING, &waiting),
        ])
        .total(),
    };
    let expected_waiting = Fact::recorded(expected_waiting.ordered());
    TimeToLand {
        target: target(run.is_local_only()),
        text: TimeToLandText::new(
            &task_work,
            &finish_tail,
            &expected_waiting,
            &total,
            run.is_local_only(),
        ),
        task_work,
        finish_tail,
        expected_waiting,
        total,
    }
}

fn pending_gate(run_gate: &Fact<Estimate>) -> Option<Total> {
    match run_gate {
        Fact::Recorded {
            value: Estimate::NotApplicable | Estimate::Range { p75: 0, .. },
        } => None,
        Fact::Recorded {
            value: Estimate::Range { p25, p75, .. },
        } => Some(Total::Range {
            low_s: *p25,
            high_s: *p75,
        }),
        _ => Some(Total::NoEstimate {
            missing: vec![RUN_GATE.to_string()],
        }),
    }
}

fn waits_for(run: &RunRow) -> &'static str {
    match (run.is_local_only(), run.pr_number) {
        (true, _) => RUN_NOT_CLOSED,
        (false, Some(_)) => PR_OPEN,
        (false, None) => PR_NOT_OPENED,
    }
}

impl TimeToLandText {
    fn new(
        task_work: &Fact<Estimate>,
        tail: &FinishTail,
        waiting: &Fact<ExpectedWaiting>,
        total: &Total,
        local_only: bool,
    ) -> TimeToLandText {
        let waiting = match waiting {
            Fact::Recorded { value } => estimate_text(&value.estimate),
            Fact::NotRecorded { .. } => NOT_RECORDED_YET.to_string(),
        };
        TimeToLandText {
            task_work: fact_text(task_work),
            finish_tail: fact_text(&tail.total),
            run_gate: fact_text(&tail.run_gate),
            ci: fact_text(&tail.ci),
            merge_wait: fact_text(&tail.merge_wait),
            expected_waiting: waiting,
            total: total_text(total, local_only),
        }
    }
}

fn fact_text(fact: &Fact<Estimate>) -> String {
    match fact {
        Fact::Recorded { value } => estimate_text(value),
        Fact::NotRecorded { .. } => NOT_RECORDED_YET.to_string(),
    }
}

pub fn estimate_text(estimate: &Estimate) -> String {
    match estimate {
        Estimate::Range { p25, p75, .. } => span(*p25, *p75),
        Estimate::About {
            p25,
            p75,
            rough_tasks: rough,
            ..
        } => format!("about {} ({})", span(*p25, *p75), rough_tasks(*rough)),
        Estimate::AtLeast { p25, p75, .. } => format!("at least {}", span(*p25, *p75)),
        Estimate::NoEstimate { .. } => "no estimate".to_string(),
        Estimate::NotApplicable => "not applicable".to_string(),
        Estimate::InMergeWait => "in the merge wait".to_string(),
        Estimate::NotEstimated => NOT_ESTIMATED.to_string(),
    }
}

fn lands_in_text(total: &Total, local_only: bool) -> String {
    match total {
        Total::Range { .. } | Total::About { .. } | Total::AtLeast { .. } => {
            format!("lands in {}", total_text(total, local_only))
        }
        Total::NoEstimate { .. } => "lands in: no estimate".to_string(),
        _ => total_text(total, local_only),
    }
}

fn total_text(total: &Total, local_only: bool) -> String {
    match total {
        Total::RunGateNotRun { gate } => format!(
            "all tasks done{PART_SEPARATOR}run gate not run yet, {}",
            lands_in_text(gate, local_only)
        ),
        Total::Range { low_s, high_s } => span(*low_s, *high_s),
        Total::About {
            low_s,
            high_s,
            rough_tasks: rough,
        } => format!("about {} ({})", span(*low_s, *high_s), rough_tasks(*rough)),
        Total::AtLeast { low_s, high_s, .. } => format!("at least {}", span(*low_s, *high_s)),
        Total::NoEstimate { .. } => "no estimate".to_string(),
        Total::NotEstimated => NOT_ESTIMATED.to_string(),
        Total::TasksDone { waits_for } => format!("all tasks done{PART_SEPARATOR}{waits_for}"),
        Total::Landed if local_only => "closed".to_string(),
        Total::Landed => "merged".to_string(),
        Total::Abandoned => "abandoned".to_string(),
    }
}

fn span(low_s: u64, high_s: u64) -> String {
    match low_s == high_s {
        true => duration_text(low_s),
        false => format!("{} to {}", duration_text(low_s), duration_text(high_s)),
    }
}

fn rough_tasks(count: u64) -> String {
    match count {
        1 => "1 task rough".to_string(),
        n => format!("{n} tasks rough"),
    }
}

impl ExpectedWaiting {
    fn ordered(self) -> ExpectedWaiting {
        ExpectedWaiting {
            capacity_queue: self.capacity_queue.map(sorted),
            estimate: self.estimate.ordered(),
            ..self
        }
    }
}

impl Estimate {
    fn ordered(self) -> Estimate {
        match self {
            Estimate::Range { p25, p50, p75 } => range(sorted([p25, p50, p75])),
            Estimate::About {
                p25,
                p50,
                p75,
                rough_tasks,
            } => {
                let [p25, p50, p75] = sorted([p25, p50, p75]);
                Estimate::About {
                    p25,
                    p50,
                    p75,
                    rough_tasks,
                }
            }
            Estimate::AtLeast {
                p25,
                p50,
                p75,
                missing,
            } => {
                let [p25, p50, p75] = sorted([p25, p50, p75]);
                Estimate::AtLeast {
                    p25,
                    p50,
                    p75,
                    missing,
                }
            }
            other => other,
        }
    }
}

fn sorted(mut scenarios: [u64; 3]) -> [u64; 3] {
    scenarios.sort_unstable();
    scenarios
}

fn target(local_only: bool) -> &'static str {
    if local_only {
        "run_closed"
    } else {
        "pr_merged"
    }
}

fn merge_wait_name(local_only: bool) -> &'static str {
    if local_only {
        CLOSE_WAIT
    } else {
        MERGE_WAIT
    }
}

fn settled(local_only: bool, live_workers: u64, part: Estimate, total: Total) -> TimeToLand {
    let fact = || Fact::recorded(part.clone());
    let task_work = fact();
    let finish_tail = FinishTail {
        total: fact(),
        run_gate: fact(),
        ci: fact(),
        merge_wait: fact(),
    };
    let expected_waiting = Fact::recorded(ExpectedWaiting {
        live_workers,
        capacity_queue: None,
        historical_wait: None,
        past_runs: 0,
        recorded_runs: 0,
        wait_reasons_recorded: false,
        source_label: Some(FROM_PAST_RUNS),
        estimate: part.clone(),
    });
    TimeToLand {
        target: target(local_only),
        text: TimeToLandText::new(
            &task_work,
            &finish_tail,
            &expected_waiting,
            &total,
            local_only,
        ),
        task_work,
        finish_tail,
        expected_waiting,
        total,
    }
}

fn zero() -> Estimate {
    range([0; 3])
}

fn range([p25, p50, p75]: [u64; 3]) -> Estimate {
    Estimate::Range { p25, p50, p75 }
}

fn at_least([p25, p50, p75]: [u64; 3], part: &str) -> Estimate {
    Estimate::AtLeast {
        p25,
        p50,
        p75,
        missing: vec![part.to_string()],
    }
}

fn task_work(work: &Work<'_>) -> Fact<Estimate> {
    Fact::recorded(match &work.critical_path {
        TimeLeft::Zero => zero(),
        TimeLeft::NoEstimate { .. } => Estimate::NoEstimate {
            reason: "no task history on the critical path".to_string(),
        },
        path @ TimeLeft::Range { .. } => work.qualified(path_quartiles(path), TASK_WORK),
    })
}

fn finish_tail(history: &ProjectHistory, index: &Index<'_>) -> FinishTail {
    let run_gate = from_tail(facts::fact_finish_tail_gate(history, index));
    let ci = from_tail(facts::fact_finish_tail_ci(history, index));
    let merge_wait = from_tail(facts::fact_finish_tail_merge_wait(history, index));
    let merge_name = merge_wait_name(index.snapshot.run.is_local_only());
    let total = roll_up(&[(RUN_GATE, &run_gate), (CI, &ci), (merge_name, &merge_wait)]).part();
    FinishTail {
        total,
        run_gate,
        ci,
        merge_wait,
    }
}

fn from_tail(fact: Fact<TailEstimate>) -> Fact<Estimate> {
    match fact {
        Fact::Recorded { value } => Fact::recorded(match value {
            TailEstimate::NotApplicable => Estimate::NotApplicable,
            TailEstimate::InMergeWait => Estimate::InMergeWait,
            TailEstimate::NoEstimate { samples } => Estimate::NoEstimate {
                reason: format!("{samples} of {MIN_PAST_RUNS} past runs"),
            },
            TailEstimate::Range { p25, p50, p75, .. } => range([p25, p50, p75]),
        }),
        Fact::NotRecorded { reason } => Fact::not_recorded(reason),
    }
}

struct Rollup {
    sum: [u64; 3],
    known: bool,
    missing: Vec<String>,
    has_no_estimate: bool,
    rough_tasks: u64,
}

fn roll_up(parts: &[(&str, &Fact<Estimate>)]) -> Rollup {
    let mut rollup = Rollup {
        sum: [0; 3],
        known: false,
        missing: Vec::new(),
        has_no_estimate: false,
        rough_tasks: 0,
    };
    for (name, fact) in parts {
        match fact {
            Fact::Recorded { value } => rollup.add(name, value),
            Fact::NotRecorded { .. } => rollup.miss(name),
        }
    }
    rollup
}

impl Rollup {
    fn add(&mut self, name: &str, estimate: &Estimate) {
        match estimate {
            Estimate::Range { p25, p50, p75 } => self.known([*p25, *p50, *p75]),
            Estimate::About {
                p25,
                p50,
                p75,
                rough_tasks,
            } => {
                self.known([*p25, *p50, *p75]);
                self.rough_tasks = self.rough_tasks.max(*rough_tasks);
            }
            Estimate::AtLeast {
                p25,
                p50,
                p75,
                missing,
            } => {
                self.known([*p25, *p50, *p75]);
                missing.iter().for_each(|m| self.miss(m));
            }
            Estimate::NoEstimate { .. } | Estimate::NotEstimated => {
                self.miss(name);
                self.has_no_estimate = true;
            }
            Estimate::NotApplicable | Estimate::InMergeWait => {}
        }
    }

    fn known(&mut self, quartiles: [u64; 3]) {
        self.sum = add(self.sum, &quartiles);
        self.known = true;
    }

    fn miss(&mut self, name: &str) {
        if !self.missing.iter().any(|m| m == name) {
            self.missing.push(name.to_string());
        }
    }

    fn part(self) -> Fact<Estimate> {
        let list = self.missing.join(", ");
        match (self.missing.is_empty(), self.known) {
            (true, _) if self.rough_tasks > 0 => {
                let [p25, p50, p75] = self.sum;
                Fact::recorded(Estimate::About {
                    p25,
                    p50,
                    p75,
                    rough_tasks: self.rough_tasks,
                })
            }
            (true, _) => Fact::recorded(range(self.sum)),
            (false, true) => {
                let [p25, p50, p75] = self.sum;
                Fact::recorded(Estimate::AtLeast {
                    p25,
                    p50,
                    p75,
                    missing: self.missing,
                })
            }
            (false, false) if self.has_no_estimate => Fact::recorded(Estimate::NoEstimate {
                reason: format!("no estimate for {list}"),
            }),
            (false, false) => Fact::not_recorded(format!("not recorded yet: {list}")),
        }
    }

    fn total(self) -> Total {
        let [low_s, _, high_s] = self.sum;
        match (self.missing.is_empty(), self.known) {
            (true, _) if self.rough_tasks > 0 => Total::About {
                low_s,
                high_s,
                rough_tasks: self.rough_tasks,
            },
            (true, _) => Total::Range { low_s, high_s },
            (false, true) => Total::AtLeast {
                low_s,
                high_s,
                missing: self.missing,
            },
            (false, false) => Total::NoEstimate {
                missing: self.missing,
            },
        }
    }
}

fn add(sum: [u64; 3], part: &[u64; 3]) -> [u64; 3] {
    [sum[0] + part[0], sum[1] + part[1], sum[2] + part[2]]
}

fn live_workers(index: &Index<'_>, params: &BoardParams) -> u64 {
    let run = &index.snapshot.run;
    let live = replay::is_live(run, params.as_of, params.now);
    index
        .snapshot
        .workers
        .iter()
        .filter(|w| w.kind == "worker" && run.orchestrator_worker_id.as_ref() != Some(&w.worker_id))
        .filter(|w| {
            if live {
                LIVE_WORKER_STATUSES.contains(&w.status.as_str())
            } else {
                w.claimed_at.is_some_and(|c| c <= index.at)
                    && w.ended_at.is_none_or(|e| e > index.at)
            }
        })
        .count() as u64
}

fn expected_waiting(work: &Work<'_>, live_workers: u64, samples: &[WaitRatio]) -> ExpectedWaiting {
    let recorded_runs = samples.iter().filter(|s| s.recorded).count();
    let ratios: Vec<u64> = samples.iter().map(|s| s.ratio).collect();
    let mut waiting = ExpectedWaiting {
        live_workers,
        capacity_queue: None,
        historical_wait: None,
        past_runs: samples.len(),
        recorded_runs,
        wait_reasons_recorded: recorded_runs > 0 && recorded_runs == samples.len(),
        source_label: Some(match recorded_runs {
            0 => FROM_PAST_RUNS,
            all if all == samples.len() => FROM_RECORDED_WAITS,
            _ => FROM_BOTH,
        }),
        estimate: zero(),
    };
    let open_tasks = work.open_tasks();
    if open_tasks == 0 {
        return waiting;
    }
    if live_workers == 0 {
        waiting.estimate = no_estimate("0 live workers running now");
        return waiting;
    }
    let thin = work.thin_open_count();
    if thin == open_tasks {
        waiting.estimate = no_estimate("no task history for the open tasks");
        return waiting;
    }
    let critical = path_quartiles(&work.critical_path);
    let remaining = work.remaining();
    let queue: [u64; 3] = std::array::from_fn(|q| {
        critical[q]
            .max(remaining[q].div_ceil(live_workers))
            .saturating_sub(critical[q])
    });
    waiting.capacity_queue = Some(queue);
    let ratio = (ratios.len() >= MIN_PAST_RUNS)
        .then(|| replay::quartiles(&ratios))
        .flatten();
    waiting.estimate = match ratio {
        Some(ratio) => {
            let historical: [u64; 3] = std::array::from_fn(|q| scale(critical[q], ratio[q]));
            waiting.historical_wait = Some(historical);
            work.qualified(
                std::array::from_fn(|q| queue[q].max(historical[q])),
                TASK_WORK,
            )
        }
        None if queue[1] > 0 => at_least(queue, WAITING_HISTORY),
        None => no_estimate("fewer than 3 past runs for waiting history"),
    };
    waiting
}

fn no_estimate(reason: &str) -> Estimate {
    Estimate::NoEstimate {
        reason: reason.to_string(),
    }
}

fn scale(seconds: u64, ratio: u64) -> u64 {
    ((u128::from(seconds) * u128::from(ratio) + RATIO_SCALE / 2) / RATIO_SCALE) as u64
}

struct WaitRatio {
    ratio: u64,
    recorded: bool,
}

fn wait_ratios(index: &Index<'_>, history: &ProjectHistory) -> Vec<WaitRatio> {
    let this_run = recorded_wait_ratio(index).map(|ratio| WaitRatio {
        ratio,
        recorded: true,
    });
    history
        .runs
        .iter()
        .filter(|r| r.run.run_id != index.snapshot.run.run_id && r.run.status == "done")
        .filter(|r| r.run.ended_at.is_some_and(|end| end <= index.at))
        .filter_map(|r| wait_ratio(r, index.at))
        .chain(this_run)
        .collect()
}

fn wait_ratio(run: &RunSnapshot, now: DateTime<Utc>) -> Option<WaitRatio> {
    let past = Index::new(run, &BoardParams::live(now));
    if let Some(ratio) = recorded_wait_ratio(&past) {
        return Some(WaitRatio {
            ratio,
            recorded: true,
        });
    }
    let last_work = done_work(&past).filter_map(|t| t.finished_at).max()?;
    let (critical, _) = done_critical_path(&past);
    let build = replay::seconds(run.run.started_at, last_work);
    Some(WaitRatio {
        ratio: ratio_of(build.saturating_sub(critical), critical)?,
        recorded: false,
    })
}

fn recorded_wait_ratio(index: &Index<'_>) -> Option<u64> {
    if !records::waits_cover_the_run(index) {
        return None;
    }
    let (critical, path) = done_critical_path(index);
    let waited = path
        .iter()
        .filter_map(|id| index.tasks.get(id.as_str()))
        .map(|task| {
            let claimed = first_claim(index, task).unwrap_or(index.at);
            waits::seconds_ready(index, task, claimed.min(index.at))
        })
        .sum();
    ratio_of(waited, critical)
}

fn done_work<'a>(index: &Index<'a>) -> impl Iterator<Item = &'a TaskRow> {
    let at = index.at;
    index
        .snapshot
        .tasks
        .iter()
        .filter(move |t| t.is_work() && t.status == "done" && t.finished_at <= Some(at))
}

fn done_critical_path(index: &Index<'_>) -> (u64, Vec<String>) {
    let estimates: Estimates<'_> = done_work(index)
        .map(|t| {
            let seconds = work_seconds(index, t);
            (t.task_id.as_str(), Some(TaskEstimate::firm([seconds; 3])))
        })
        .collect();
    let path = checkin::critical_path(index, &estimates);
    let seconds = path_quartiles(&path)[1];
    match path {
        TimeLeft::Range { tasks, .. } => (seconds, tasks),
        TimeLeft::Zero | TimeLeft::NoEstimate { .. } => (seconds, Vec::new()),
    }
}

fn ratio_of(waited: u64, critical: u64) -> Option<u64> {
    let (waited, critical) = (u128::from(waited), u128::from(critical));
    (critical > 0).then(|| ((waited * RATIO_SCALE + critical / 2) / critical) as u64)
}

fn tasks_left(open_tasks: u64) -> String {
    match open_tasks {
        1 => "1 task left".to_string(),
        n => format!("{n} tasks left"),
    }
}

fn about_worker_time(seconds: u64) -> String {
    match seconds {
        0 => "under 1 m".to_string(),
        _ => format!("about {}", worker_time(seconds)),
    }
}

fn worker_time(seconds: u64) -> String {
    format!(
        "{} of worker time",
        duration_text(seconds.div_ceil(60) * 60)
    )
}

pub fn duration_text(seconds: u64) -> String {
    let (hours, minutes) = (seconds / 3600, seconds % 3600 / 60);
    match (hours, minutes) {
        (0, 0) => format!("{seconds} s"),
        (0, minutes) => format!("{minutes} m"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes:02}"),
    }
}
