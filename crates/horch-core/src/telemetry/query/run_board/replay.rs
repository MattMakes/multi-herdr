use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

use crate::clock::civil::{DateTime, Utc};

use super::types::{
    EventRow, FanOutGroup, HeldKind, QueueBatch, RunRow, RunSnapshot, TaskRow, TaskState, WaitKind,
    WaitSegment, WorkerRow,
};
use crate::taskledger::model::HeldReason;

const BURST_GAP_S: i64 = 120;
const BURST_MIN: usize = 5;
const FAN_OUT_MIN: usize = 3;
const GROUP_TITLE_MIN_WORDS: usize = 3;
const LINK_WORDS: [&str; 13] = [
    "a", "an", "and", "for", "from", "in", "into", "of", "on", "or", "the", "to", "with",
];

pub(super) fn is_live(run: &RunRow, as_of: Option<DateTime<Utc>>, now: DateTime<Utc>) -> bool {
    match (as_of, run.ended_at) {
        (None, _) => true,
        (Some(at), Some(end)) => at >= end,
        (Some(at), None) => at >= now,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct StateAt {
    pub(super) state: TaskState,
    pub(super) held_kind: Option<HeldKind>,
}

pub(super) fn task_state(
    task: &TaskRow,
    events: &[&EventRow],
    at: DateTime<Utc>,
    live: bool,
) -> StateAt {
    if at < task.created_at {
        return plain(TaskState::Future);
    }
    if live {
        return live_state(task);
    }
    replayed_state(task, events, at)
}

fn plain(state: TaskState) -> StateAt {
    StateAt {
        state,
        held_kind: None,
    }
}

fn live_state(task: &TaskRow) -> StateAt {
    match task.status.as_str() {
        "done" => plain(TaskState::Done),
        "cancelled" => plain(TaskState::Cancelled),
        _ if task.held_reason.is_some() => StateAt {
            state: TaskState::Held,
            held_kind: task.held_reason.as_deref().map(held_kind),
        },
        "landing" => plain(TaskState::Landing),
        "running" => plain(TaskState::Running),
        _ => plain(TaskState::Queued),
    }
}

pub(super) fn held_kind(reason: &str) -> HeldKind {
    if reason.starts_with(HeldReason::OPERATOR_PREFIX) {
        HeldKind::OperatorHold
    } else if reason.starts_with(HeldReason::GATE_PREFIX) {
        HeldKind::WorkflowGate
    } else {
        HeldKind::Unlanded
    }
}

fn replayed_state(task: &TaskRow, events: &[&EventRow], at: DateTime<Utc>) -> StateAt {
    let mut current = plain(TaskState::Queued);
    let mut terminal = false;
    for event in events.iter().filter(|e| e.at <= at) {
        if let Some(next) = transition(&event.kind) {
            terminal = matches!(next.state, TaskState::Done | TaskState::Cancelled);
            current = next;
        }
    }
    if !terminal && task.finished_at.is_some_and(|f| f <= at) {
        return match task.status.as_str() {
            "cancelled" => plain(TaskState::Cancelled),
            _ => plain(TaskState::Done),
        };
    }
    current
}

fn transition(kind: &str) -> Option<StateAt> {
    let state = match kind {
        "claimed" | "land_red" => TaskState::Running,
        "land_started" => TaskState::Landing,
        "unlanded" => {
            return Some(StateAt {
                state: TaskState::Held,
                held_kind: Some(HeldKind::Unlanded),
            })
        }
        "reaped" | "requeued" | "reopened" => TaskState::Queued,
        "done" => TaskState::Done,
        "cancelled" => TaskState::Cancelled,
        _ => return None,
    };
    Some(plain(state))
}

pub(super) fn events_by_task(snapshot: &RunSnapshot) -> BTreeMap<&str, Vec<&EventRow>> {
    let mut by_task: BTreeMap<&str, Vec<&EventRow>> = BTreeMap::new();
    for event in &snapshot.events {
        if let Some(task) = event.task_id.as_deref() {
            by_task.entry(task).or_default().push(event);
        }
    }
    for events in by_task.values_mut() {
        events.sort_by_key(|e| (e.at, e.event_id));
    }
    by_task
}

pub(super) fn fold_reviews(tasks: &[TaskRow]) -> BTreeMap<String, Vec<String>> {
    let work: BTreeSet<&str> = tasks
        .iter()
        .filter(|t| t.is_work())
        .map(|t| t.task_id.as_str())
        .collect();
    let mut folded: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for task in tasks.iter().filter(|t| !t.is_work()) {
        if let Some(parent) = task.parent_task_id.as_deref().filter(|p| work.contains(p)) {
            folded
                .entry(parent.to_string())
                .or_default()
                .push(task.task_id.clone());
        }
    }
    folded
}

pub(super) fn visible_tasks<'a>(
    tasks: &'a [TaskRow],
    folded: &BTreeMap<String, Vec<String>>,
) -> Vec<&'a TaskRow> {
    let hidden: BTreeSet<&str> = folded.values().flatten().map(String::as_str).collect();
    let mut visible: Vec<&TaskRow> = tasks
        .iter()
        .filter(|t| !hidden.contains(t.task_id.as_str()))
        .collect();
    visible.sort_by_key(|t| (t.created_at, t.seq));
    visible
}

pub(super) fn queue_batches(tasks: &[&TaskRow]) -> Vec<QueueBatch> {
    let mut batches: Vec<(&TaskRow, QueueBatch)> = Vec::new();
    let mut by_date: BTreeMap<String, Vec<&TaskRow>> = BTreeMap::new();
    for run in bursts(tasks) {
        if run.len() >= BURST_MIN {
            let first = run[0];
            let label = format!(
                "queued together · {}",
                first.created_at.format("%m-%d %H:%M")
            );
            batches.push((first, batch(label, true, &run)));
        } else {
            for task in run {
                by_date
                    .entry(task.created_at.format("%m-%d").to_string())
                    .or_default()
                    .push(task);
            }
        }
    }
    for (date, members) in by_date {
        let label = format!("added 1 by 1 · {date}");
        batches.push((members[0], batch(label, false, &members)));
    }
    batches.sort_by_key(|(first, _)| (first.created_at, first.seq));
    batches
        .into_iter()
        .enumerate()
        .map(|(index, (_, batch))| QueueBatch { index, ..batch })
        .collect()
}

fn batch(label: String, burst: bool, members: &[&TaskRow]) -> QueueBatch {
    QueueBatch {
        index: 0,
        label,
        burst,
        tasks: members.iter().map(|t| t.task_id.clone()).collect(),
    }
}

fn bursts<'a>(tasks: &[&'a TaskRow]) -> Vec<Vec<&'a TaskRow>> {
    let mut runs: Vec<Vec<&TaskRow>> = Vec::new();
    for task in tasks {
        match runs.last_mut() {
            Some(run)
                if (task.created_at - run[run.len() - 1].created_at).num_seconds()
                    <= BURST_GAP_S =>
            {
                run.push(task)
            }
            _ => runs.push(vec![task]),
        }
    }
    runs
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Column {
    pub(super) label: String,
    pub(super) index: i64,
}

pub(super) fn columns(
    batch: &QueueBatch,
    tasks: &BTreeMap<&str, &TaskRow>,
    blockers: &BTreeMap<&str, Vec<&str>>,
) -> BTreeMap<String, Column> {
    let members: Vec<&TaskRow> = batch
        .tasks
        .iter()
        .filter_map(|id| tasks.get(id.as_str()).copied())
        .collect();
    let waves: BTreeSet<i64> = members.iter().filter_map(|t| t.wave).collect();
    if members.iter().all(|t| t.wave.is_some()) && waves.len() >= 2 {
        return members
            .iter()
            .filter_map(|t| t.wave.map(|w| (t.task_id.clone(), column("W", w))))
            .collect();
    }
    let in_batch: BTreeSet<&str> = batch.tasks.iter().map(String::as_str).collect();
    let mut depths: BTreeMap<&str, i64> = BTreeMap::new();
    for task in &members {
        depth(
            &task.task_id,
            &in_batch,
            blockers,
            &mut depths,
            &mut BTreeSet::new(),
        );
    }
    depths
        .into_iter()
        .map(|(id, d)| (id.to_string(), column("d", d)))
        .collect()
}

fn column(prefix: &str, index: i64) -> Column {
    Column {
        label: format!("{prefix}{index}"),
        index,
    }
}

fn depth<'a>(
    id: &'a str,
    in_batch: &BTreeSet<&'a str>,
    blockers: &BTreeMap<&'a str, Vec<&'a str>>,
    memo: &mut BTreeMap<&'a str, i64>,
    visiting: &mut BTreeSet<&'a str>,
) -> i64 {
    if let Some(d) = memo.get(id) {
        return *d;
    }
    if !visiting.insert(id) {
        return 0;
    }
    let d = blockers
        .get(id)
        .into_iter()
        .flatten()
        .filter(|b| in_batch.contains(*b))
        .map(|b| depth(b, in_batch, blockers, memo, visiting) + 1)
        .max()
        .unwrap_or(0);
    visiting.remove(id);
    memo.insert(id, d);
    d
}

pub(super) fn title_pattern(title: &str) -> String {
    let words: Vec<&str> = strip_ticket_prefix(title)
        .split_whitespace()
        .take(2)
        .collect();
    words.join(" ")
}

fn group_title(titles: &[&str]) -> String {
    let common = common_words(titles);
    if common.len() >= GROUP_TITLE_MIN_WORDS {
        return common.join(" ");
    }
    let first = strip_ticket_prefix(titles[0]).split_whitespace();
    format!(
        "{} +{}",
        first.collect::<Vec<_>>().join(" "),
        titles.len() - 1
    )
}

fn common_words<'a>(titles: &[&'a str]) -> Vec<&'a str> {
    let words: Vec<Vec<&str>> = titles
        .iter()
        .map(|t| strip_ticket_prefix(t).split_whitespace().collect())
        .collect();
    let mut common: Vec<&str> = words[0]
        .iter()
        .enumerate()
        .take_while(|(i, word)| words.iter().all(|w| w.get(*i) == Some(word)))
        .map(|(_, word)| *word)
        .collect();
    while common
        .last()
        .is_some_and(|w| LINK_WORDS.contains(&w.trim_end_matches(',')))
    {
        common.pop();
    }
    common
}

fn strip_ticket_prefix(title: &str) -> &str {
    let mut chars = title.char_indices();
    let starts_with_code = matches!(chars.next(), Some((_, c)) if c.is_ascii_uppercase())
        && matches!(chars.next(), Some((_, c)) if c.is_ascii_digit());
    if !starts_with_code {
        return title;
    }
    let Some(colon) = title.find(':') else {
        return title;
    };
    let code = &title[..colon];
    if code
        .chars()
        .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
    {
        title[colon + 1..].trim_start()
    } else {
        title
    }
}

pub(super) struct GroupInput<'a> {
    pub(super) task: &'a TaskRow,
    pub(super) blockers: Vec<String>,
    pub(super) batch: usize,
    pub(super) column: Column,
}

pub(super) fn fan_out_groups(inputs: &[GroupInput<'_>]) -> Vec<FanOutGroup> {
    type Key = (usize, i64, String, Option<String>, Vec<String>);
    let mut buckets: BTreeMap<Key, Vec<&GroupInput<'_>>> = BTreeMap::new();
    for input in inputs.iter().filter(|i| i.task.is_work()) {
        let mut blockers = input.blockers.clone();
        blockers.sort();
        let key = (
            input.batch,
            input.column.index,
            title_pattern(&input.task.title),
            input.task.primary_persona.clone(),
            blockers,
        );
        buckets.entry(key).or_default().push(input);
    }
    let mut groups: Vec<(i64, FanOutGroup)> = buckets
        .into_iter()
        .filter(|(_, members)| members.len() >= FAN_OUT_MIN)
        .map(|((_, _, _, persona, blocked_by), mut members)| {
            members.sort_by_key(|m| m.task.seq);
            let titles: Vec<&str> = members.iter().map(|m| m.task.title.as_str()).collect();
            let group = FanOutGroup {
                id: String::new(),
                title_pattern: group_title(&titles),
                persona,
                blocked_by,
                column: members[0].column.label.clone(),
                tasks: members.iter().map(|m| m.task.task_id.clone()).collect(),
                members: Vec::new(),
            };
            (members[0].task.seq, group)
        })
        .collect();
    groups.sort_by_key(|(seq, _)| *seq);
    groups
        .into_iter()
        .enumerate()
        .map(|(i, (_, group))| FanOutGroup {
            id: format!("G{}", i + 1),
            ..group
        })
        .collect()
}

pub(super) fn paths_overlap(a: &str, b: &str) -> bool {
    let (a, b) = (canonical_path(a), canonical_path(b));
    if a.is_empty() || b.is_empty() || a == b {
        return true;
    }
    b.strip_prefix(a).is_some_and(|rest| rest.starts_with('/'))
        || a.strip_prefix(b).is_some_and(|rest| rest.starts_with('/'))
}

fn canonical_path(path: &str) -> &str {
    let trimmed = path.trim();
    let trimmed = trimmed.strip_prefix("./").unwrap_or(trimmed);
    let trimmed = trimmed.trim_end_matches('/');
    if trimmed == "." {
        ""
    } else {
        trimmed
    }
}

pub(super) fn quartiles(samples: &[u64]) -> Option<[u64; 3]> {
    if samples.is_empty() {
        return None;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let last = (sorted.len() - 1) as u64;
    let at = |quarter: u64| -> u64 {
        let position = quarter * last;
        let low = (position / 4) as usize;
        let high = position.div_ceil(4) as usize;
        let fraction = position % 4;
        let scaled = sorted[low] * 4 + (sorted[high] - sorted[low]) * fraction;
        (scaled + 2) / 4
    };
    Some([at(1), at(2), at(3)])
}

pub(super) struct WaitInputs<'a> {
    pub(super) task: &'a TaskRow,
    pub(super) tasks: &'a BTreeMap<&'a str, &'a TaskRow>,
    pub(super) blockers: &'a [&'a str],
    pub(super) own: &'a BTreeMap<&'a str, Vec<&'a str>>,
    pub(super) workers: &'a [WorkerRow],
    pub(super) as_of: DateTime<Utc>,
}

pub(super) fn wait_segments(inputs: &WaitInputs<'_>) -> Vec<WaitSegment> {
    let start = inputs.task.created_at;
    let end = queued_until(inputs);
    if end <= start {
        return Vec::new();
    }
    let mut cuts: BTreeSet<DateTime<Utc>> = BTreeSet::from([start, end]);
    for blocker in inputs.blockers {
        if let Some(done) = inputs.tasks.get(blocker).and_then(|t| t.finished_at) {
            cuts.insert(done);
        }
    }
    let holders = holders(inputs, start, end);
    for holder in &holders {
        cuts.insert(holder.claim);
        cuts.insert(holder.release);
    }
    let cuts: Vec<DateTime<Utc>> = cuts
        .into_iter()
        .filter(|t| *t >= start && *t <= end)
        .collect();
    let mut sweep = Sweep::new(&holders);
    let mut segments: Vec<WaitSegment> = Vec::new();
    for pair in cuts.windows(2) {
        sweep.advance(pair[0]);
        let active = sweep.active();
        count_sweep_steps(1 + active.len());
        let (kind, holders) = classify(inputs, &active, pair[0]);
        push_segment(&mut segments, kind, holders, pair[0], pair[1]);
    }
    segments
}

thread_local! {
    static SWEEP_STEPS: Cell<u64> = const { Cell::new(0) };
}

pub(super) fn sweep_steps() -> u64 {
    SWEEP_STEPS.with(Cell::get)
}

fn count_sweep_steps(steps: usize) {
    SWEEP_STEPS.with(|count| count.set(count.get() + steps as u64));
}

struct Sweep<'h, 'a> {
    starts: Vec<&'h Holder<'a>>,
    ends: Vec<&'h Holder<'a>>,
    next_start: usize,
    next_end: usize,
    active: BTreeMap<&'a str, (usize, &'h Holder<'a>)>,
}

impl<'h, 'a> Sweep<'h, 'a> {
    fn new(holders: &'h [Holder<'a>]) -> Sweep<'h, 'a> {
        let mut starts: Vec<&Holder<'a>> = holders.iter().collect();
        starts.sort_by_key(|h| h.claim);
        let mut ends = starts.clone();
        ends.sort_by_key(|h| h.release);
        Sweep {
            starts,
            ends,
            next_start: 0,
            next_end: 0,
            active: BTreeMap::new(),
        }
    }

    fn advance(&mut self, at: DateTime<Utc>) {
        while let Some(h) = self.starts.get(self.next_start).filter(|h| h.claim <= at) {
            self.active
                .entry(h.task.task_id.as_str())
                .or_insert((0, h))
                .0 += 1;
            self.next_start += 1;
        }
        while let Some(h) = self.ends.get(self.next_end).filter(|h| h.release <= at) {
            let id = h.task.task_id.as_str();
            if let Some(entry) = self.active.get_mut(id) {
                entry.0 -= 1;
                if entry.0 == 0 {
                    self.active.remove(id);
                }
            }
            self.next_end += 1;
        }
    }

    fn active(&self) -> Vec<&'h Holder<'a>> {
        self.active.values().map(|(_, h)| *h).collect()
    }
}

fn queued_until(inputs: &WaitInputs<'_>) -> DateTime<Utc> {
    inputs
        .workers
        .iter()
        .filter(|w| w.task_id.as_deref() == Some(inputs.task.task_id.as_str()))
        .filter_map(|w| w.claimed_at)
        .min()
        .or(inputs.task.finished_at)
        .unwrap_or(inputs.as_of)
        .min(inputs.as_of)
}

struct Holder<'a> {
    task: &'a TaskRow,
    claim: DateTime<Utc>,
    release: DateTime<Utc>,
    overlaps: bool,
}

fn holders<'a>(
    inputs: &WaitInputs<'a>,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Vec<Holder<'a>> {
    let mine = own_paths(inputs.own, &inputs.task.task_id);
    let holders: Vec<Holder<'a>> = inputs
        .workers
        .iter()
        .filter(|w| w.claimed_at.is_some_and(|claim| claim < end))
        .filter(|w| w.ended_at.is_none_or(|ended| ended > start))
        .filter_map(|w| {
            let task = *inputs.tasks.get(w.task_id.as_deref()?)?;
            let claim = w.claimed_at?;
            let release = w.ended_at.or(task.finished_at).unwrap_or(inputs.as_of);
            let other = task.task_id != inputs.task.task_id && task.is_work();
            (other && claim < release && release > start).then_some((task, claim, release))
        })
        .map(|(task, claim, release)| Holder {
            task,
            claim,
            release,
            overlaps: own_paths(inputs.own, &task.task_id)
                .iter()
                .any(|p| mine.iter().any(|m| paths_overlap(m, p))),
        })
        .collect();
    holders
}

fn classify(
    inputs: &WaitInputs<'_>,
    active: &[&Holder<'_>],
    at: DateTime<Utc>,
) -> (WaitKind, Vec<String>) {
    let open_blockers: Vec<String> = inputs
        .blockers
        .iter()
        .filter(|b| {
            inputs
                .tasks
                .get(*b)
                .and_then(|t| t.finished_at)
                .is_none_or(|done| done > at)
        })
        .map(|b| b.to_string())
        .collect();
    if !open_blockers.is_empty() {
        return (WaitKind::BlockedBy, open_blockers);
    }
    let pick = |pred: &dyn Fn(&Holder<'_>) -> bool| -> Vec<String> {
        active
            .iter()
            .filter(|h| pred(h))
            .map(|h| h.task.task_id.clone())
            .collect()
    };
    let overlap = pick(&|h| h.overlaps);
    if !overlap.is_empty() {
        return (WaitKind::OwnOverlap, overlap);
    }
    let exclusive = pick(&|h| !h.task.parallel || !inputs.task.parallel);
    if !exclusive.is_empty() {
        return (WaitKind::Exclusive, exclusive);
    }
    let shared =
        pick(&|h| h.task.worktree_mode == "shared" && inputs.task.worktree_mode == "shared");
    if !shared.is_empty() {
        return (WaitKind::SharedCheckout, shared);
    }
    (WaitKind::NoWorker, Vec::new())
}

fn own_paths<'a>(own: &'a BTreeMap<&'a str, Vec<&'a str>>, task: &str) -> &'a [&'a str] {
    own.get(task).map_or(&[], Vec::as_slice)
}

fn push_segment(
    segments: &mut Vec<WaitSegment>,
    kind: WaitKind,
    holders: Vec<String>,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) {
    if let Some(last) = segments.last_mut() {
        if last.kind == kind && last.holders == holders && last.end == start {
            last.end = end;
            last.duration_s = seconds(last.start, end);
            return;
        }
    }
    segments.push(WaitSegment {
        kind,
        start,
        end,
        duration_s: seconds(start, end),
        holders,
    });
}

pub(super) fn seconds(from: DateTime<Utc>, to: DateTime<Utc>) -> u64 {
    u64::try_from((to - from).num_seconds()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quartiles_interpolate_linearly_between_sorted_samples() {
        assert_eq!(quartiles(&[]), None);
        assert_eq!(quartiles(&[40]), Some([40, 40, 40]));
        assert_eq!(quartiles(&[400, 100, 300, 200]), Some([175, 250, 325]));
        assert_eq!(quartiles(&[10, 20, 30, 40, 50]), Some([20, 30, 40]));
    }

    #[test]
    fn paths_overlap_on_the_same_path_or_a_folder_prefix_only() {
        assert!(paths_overlap("src/a", "./src/a/"));
        assert!(paths_overlap("src/a/", "src/a/b.rs"));
        assert!(paths_overlap(".", "src/a"));
        assert!(!paths_overlap("src/a", "src/ab.rs"));
        assert!(!paths_overlap("src/a/x.rs", "src/a/y.rs"));
    }

    #[test]
    fn title_pattern_drops_a_ticket_code_and_keeps_2_words() {
        assert_eq!(title_pattern("T12-a: Port   module alpha"), "Port module");
        assert_eq!(title_pattern("Port module alpha"), "Port module");
        assert_eq!(title_pattern("Fix: crash on start"), "Fix: crash");
        assert_eq!(title_pattern("solo"), "solo");
    }

    #[test]
    fn group_title_is_the_common_words_of_the_titles_without_a_trailing_link_word() {
        let titles = [
            "Write the tickets of run-board",
            "Write the tickets of run-facts",
            "Write the tickets of parallel-map",
        ];
        assert_eq!(group_title(&titles), "Write the tickets");
        let parts = [
            "Run cargo mutants on the skill graph files, part A: inputs",
            "Run cargo mutants on the skill graph files, part B: search",
            "K3-x: Run cargo mutants on the skill graph files, part C: load",
        ];
        assert_eq!(
            group_title(&parts),
            "Run cargo mutants on the skill graph files, part"
        );
    }

    #[test]
    fn group_title_is_the_first_title_plus_the_others_when_under_3_words_are_common() {
        let titles = [
            "T1-a: Analyze skill alpha into graph",
            "Analyze skill beta into graph",
            "Analyze skill gamma into graph",
        ];
        assert_eq!(group_title(&titles), "Analyze skill alpha into graph +2");
    }
}
