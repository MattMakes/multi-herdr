use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use serde::Serialize;

use super::checkin::{self, Estimates, TimeLeft};
use super::replay;
use super::types::{
    BoardParams, Fact, ProjectHistory, RunSnapshot, StageLine, TailEstimate, TaskRow, TaskState,
};
use super::{facts, triage, Index};

const MIN_PAST_RUNS: usize = 3;
const RATIO_SCALE: u128 = 1_000_000;
const LIVE_WORKER_STATUSES: [&str; 4] = ["spawning", "starting", "claiming", "working"];
const PROGRESS_CARD: &str = "checkin-card-3";
const TIME_TO_LAND_TABLE: &str = "checkin-time-to-land";
const NEEDS_YOU_CARD: &str = "checkin-card-1";
const PART_SEPARATOR: &str = " · ";
const FROM_PAST_RUNS: &str = "from past runs";
const NOT_ESTIMATED: &str = "not estimated";
const TASK_WORK: &str = "task work";
const RUN_GATE: &str = "run gate";
const CI: &str = "CI";
const MERGE_WAIT: &str = "merge wait";
const CLOSE_WAIT: &str = "close wait";
const EXPECTED_WAITING: &str = "expected waiting";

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
}

#[derive(Debug, Clone, Serialize)]
pub struct TimeToLand {
    pub target: &'static str,
    pub task_work: Fact<Estimate>,
    pub finish_tail: FinishTail,
    pub expected_waiting: Fact<ExpectedWaiting>,
    pub total: Total,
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
    NotEstimated,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Total {
    Range {
        low_s: u64,
        high_s: u64,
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
        open_p50_s: headlines.iter().map(|h| h.left.open_p50_s).sum(),
    };
    let waits = WaitsOnYou::new(
        headlines
            .iter()
            .map(|h| h.waits_on_you.recorded_count)
            .sum(),
        headlines
            .iter()
            .any(|h| h.waits_on_you.has_unrecorded_sources),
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
    open_p50_s: u64,
}

impl Effort {
    fn done_by_work_time(&self) -> DoneByWorkTime {
        let total_tasks = self.done_tasks + self.open_tasks;
        let pct = self.percent_done(total_tasks);
        let count = format!("({}/{total_tasks} tasks)", self.done_tasks);
        let (status, text) = match pct {
            Some(pct) => (
                PartStatus::Known,
                format!("{pct} % done by work time {count}"),
            ),
            None => (PartStatus::NoEstimate, format!("no estimate {count}")),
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
            Some(rounded.min(100) as u8)
        }
    }

    fn left(&self) -> Left {
        let tasks = tasks_left(self.open_tasks);
        let hours = worker_hours(self.open_p50_s);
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
        } else {
            (PartStatus::Known, format!("{tasks}, about {hours}"))
        };
        Left {
            text,
            target: PROGRESS_CARD,
            status,
            open_tasks: self.open_tasks,
            thin_open_count: self.thin_open_count,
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
        let text = match &total {
            Total::Range { low_s, high_s } => {
                format!("lands in {} to {}", wall(*low_s), wall(*high_s))
            }
            Total::AtLeast { low_s, high_s, .. } => {
                format!("lands in at least {} to {}", wall(*low_s), wall(*high_s))
            }
            Total::NoEstimate { .. } => "lands in: no estimate".to_string(),
            Total::NotEstimated => NOT_ESTIMATED.to_string(),
            Total::Landed if local_only => "closed".to_string(),
            Total::Landed => "landed".to_string(),
            Total::Abandoned => "abandoned".to_string(),
        };
        LandsIn {
            text,
            target: TIME_TO_LAND_TABLE,
            total,
        }
    }
}

impl WaitsOnYou {
    fn new(recorded_count: u64, has_unrecorded_sources: bool) -> WaitsOnYou {
        let text = if recorded_count == 0 && has_unrecorded_sources {
            "waits on you: 0 held (questions/gates not recorded yet)".to_string()
        } else {
            format!("waits on you: {recorded_count}")
        };
        WaitsOnYou {
            text,
            target: NEEDS_YOU_CARD,
            recorded_count,
            has_unrecorded_sources,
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
        questions.is_none() || other_gates.is_none(),
    )
}

fn recorded_len<T>(fact: &Fact<Vec<T>>) -> Option<u64> {
    match fact {
        Fact::Recorded { value } => Some(value.len() as u64),
        Fact::NotRecorded { .. } => None,
    }
}

fn parallel_total<'a>(totals: impl Iterator<Item = &'a Total>) -> Total {
    let mut bound: Option<(u64, u64)> = None;
    let mut partial = false;
    let mut unlanded = false;
    let mut missing: BTreeSet<String> = BTreeSet::new();
    for total in totals {
        unlanded |= *total != Total::Landed;
        let (known, gaps) = match total {
            Total::Range { low_s, high_s } => (Some((*low_s, *high_s)), None),
            Total::AtLeast {
                low_s,
                high_s,
                missing,
            } => (Some((*low_s, *high_s)), Some(missing.as_slice())),
            Total::NoEstimate { missing } => (None, Some(missing.as_slice())),
            Total::NotEstimated | Total::Abandoned => (None, Some(&[][..])),
            Total::Landed => (None, None),
        };
        if let Some(gaps) = gaps {
            partial = true;
            missing.extend(gaps.iter().cloned());
        }
        if let Some((low, high)) = known {
            bound = Some(bound.map_or((low, high), |(l, h)| (l.max(low), h.max(high))));
        }
    }
    let missing: Vec<String> = missing.into_iter().collect();
    match bound {
        _ if !unlanded => Total::Landed,
        None => Total::NoEstimate { missing },
        Some((low_s, high_s)) if partial => Total::AtLeast {
            low_s,
            high_s,
            missing,
        },
        Some((low_s, high_s)) => Total::Range { low_s, high_s },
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
            open_p50_s: self.remaining()[1],
        }
    }

    fn open_tasks(&self) -> u64 {
        self.estimates.len() as u64
    }

    fn thin_open_count(&self) -> u64 {
        self.estimates.values().filter(|e| e.is_none()).count() as u64
    }

    fn remaining(&self) -> [u64; 3] {
        self.estimates.values().flatten().fold([0; 3], add)
    }

    fn critical_path_quartiles(&self) -> [u64; 3] {
        match self.critical_path {
            TimeLeft::Range { p25, p50, p75, .. } => [p25, p50, p75],
            TimeLeft::Zero | TimeLeft::NoEstimate { .. } => [0; 3],
        }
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
    let task_work = task_work(&work.critical_path);
    let finish_tail = finish_tail(history, index);
    let expected_waiting = expected_waiting(work, live_workers, &wait_ratios(index, history));
    let merge_name = merge_wait_name(run.is_local_only());
    let waiting = Fact::recorded(expected_waiting.estimate.clone());
    let total = roll_up(&[
        (TASK_WORK, &task_work),
        (RUN_GATE, &finish_tail.run_gate),
        (CI, &finish_tail.ci),
        (merge_name, &finish_tail.merge_wait),
        (EXPECTED_WAITING, &waiting),
    ])
    .total();
    TimeToLand {
        target: target(run.is_local_only()),
        task_work,
        finish_tail,
        expected_waiting: Fact::recorded(expected_waiting.ordered()),
        total,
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
    TimeToLand {
        target: target(local_only),
        task_work: fact(),
        finish_tail: FinishTail {
            total: fact(),
            run_gate: fact(),
            ci: fact(),
            merge_wait: fact(),
        },
        expected_waiting: Fact::recorded(ExpectedWaiting {
            live_workers,
            capacity_queue: None,
            historical_wait: None,
            past_runs: 0,
            wait_reasons_recorded: false,
            source_label: Some(FROM_PAST_RUNS),
            estimate: part.clone(),
        }),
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

fn task_work(critical_path: &TimeLeft) -> Fact<Estimate> {
    Fact::recorded(match critical_path {
        TimeLeft::Zero => zero(),
        TimeLeft::NoEstimate { .. } => Estimate::NoEstimate {
            reason: "no task history on the critical path".to_string(),
        },
        TimeLeft::Range {
            p25,
            p50,
            p75,
            thin_count,
            ..
        } if *thin_count > 0 => at_least([*p25, *p50, *p75], TASK_WORK),
        TimeLeft::Range { p25, p50, p75, .. } => range([*p25, *p50, *p75]),
    })
}

fn finish_tail(history: &ProjectHistory, index: &Index<'_>) -> FinishTail {
    let run_gate = from_tail(facts::fact_finish_tail_gate(history, index));
    let ci = from_tail(facts::fact_finish_tail_ci(index));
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
}

fn roll_up(parts: &[(&str, &Fact<Estimate>)]) -> Rollup {
    let mut rollup = Rollup {
        sum: [0; 3],
        known: false,
        missing: Vec::new(),
        has_no_estimate: false,
    };
    for (name, fact) in parts {
        match fact {
            Fact::Recorded { value } => rollup.add(name, value),
            Fact::NotRecorded { .. } => rollup.missing.push(name.to_string()),
        }
    }
    rollup
}

impl Rollup {
    fn add(&mut self, name: &str, estimate: &Estimate) {
        match estimate {
            Estimate::Range { p25, p50, p75 } => {
                self.sum = add(self.sum, &[*p25, *p50, *p75]);
                self.known = true;
            }
            Estimate::AtLeast {
                p25,
                p50,
                p75,
                missing,
            } => {
                self.sum = add(self.sum, &[*p25, *p50, *p75]);
                self.known = true;
                self.missing.extend(missing.iter().cloned());
            }
            Estimate::NoEstimate { .. } | Estimate::NotEstimated => {
                self.missing.push(name.to_string());
                self.has_no_estimate = true;
            }
            Estimate::NotApplicable => {}
        }
    }

    fn part(self) -> Fact<Estimate> {
        let list = self.missing.join(", ");
        match (self.missing.is_empty(), self.known) {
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

fn expected_waiting(work: &Work<'_>, live_workers: u64, ratios: &[u64]) -> ExpectedWaiting {
    let mut waiting = ExpectedWaiting {
        live_workers,
        capacity_queue: None,
        historical_wait: None,
        past_runs: ratios.len(),
        wait_reasons_recorded: false,
        source_label: Some(FROM_PAST_RUNS),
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
    let critical = work.critical_path_quartiles();
    let remaining = work.remaining();
    let work_wall: [u64; 3] =
        std::array::from_fn(|q| critical[q].max(remaining[q].div_ceil(live_workers)));
    let queue: [u64; 3] = std::array::from_fn(|q| work_wall[q] - critical[q]);
    waiting.capacity_queue = Some(queue);
    let ratio = (ratios.len() >= MIN_PAST_RUNS)
        .then(|| replay::quartiles(ratios))
        .flatten();
    waiting.estimate = match ratio {
        Some(ratio) => {
            let historical: [u64; 3] = std::array::from_fn(|q| scale(work_wall[q], ratio[q]));
            waiting.historical_wait = Some(historical);
            let part = add(queue, &historical);
            if thin > 0 {
                at_least(part, EXPECTED_WAITING)
            } else {
                range(part)
            }
        }
        None if queue[1] > 0 => at_least(queue, EXPECTED_WAITING),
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

fn wait_ratios(index: &Index<'_>, history: &ProjectHistory) -> Vec<u64> {
    history
        .runs
        .iter()
        .filter(|r| r.run.run_id != index.snapshot.run.run_id && r.run.status == "done")
        .filter(|r| r.run.ended_at.is_some_and(|end| end <= index.at))
        .filter_map(|r| wait_ratio(r, index.at))
        .collect()
}

fn wait_ratio(run: &RunSnapshot, now: DateTime<Utc>) -> Option<u64> {
    let last_work = run
        .tasks
        .iter()
        .filter(|t| t.is_work())
        .filter_map(|t| t.finished_at)
        .max()?;
    let past = Index::new(run, &BoardParams::live(now));
    let states = triage::sweep_window_states(&past, run.run.started_at, last_work);
    let state = |name: &str| u128::from(states.get(name).copied().unwrap_or(0));
    let working = state("working");
    let waiting = state("waiting_on_operator") + state("cause_not_recorded");
    (working > 0).then(|| ((waiting * RATIO_SCALE + working / 2) / working) as u64)
}

fn tasks_left(open_tasks: u64) -> String {
    match open_tasks {
        1 => "1 task left".to_string(),
        n => format!("{n} tasks left"),
    }
}

fn worker_hours(seconds: u64) -> String {
    if seconds < 3600 {
        return format!("{} worker-min", seconds.div_ceil(60));
    }
    match (seconds * 10 + 1800) / 3600 {
        10 => "1 worker-hour".to_string(),
        tenths if tenths % 10 == 0 => format!("{} worker-hours", tenths / 10),
        tenths => format!("{}.{} worker-hours", tenths / 10, tenths % 10),
    }
}

fn wall(seconds: u64) -> String {
    let (hours, minutes) = (seconds / 3600, seconds % 3600 / 60);
    match (hours, minutes) {
        (0, minutes) => format!("{minutes} m"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes:02}"),
    }
}
