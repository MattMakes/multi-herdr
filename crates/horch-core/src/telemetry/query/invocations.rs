use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::HashMap;

use anyhow::{bail, ensure, Result};
use chrono::{DateTime, Datelike, Timelike, Utc};
use serde::Serialize;

use super::{
    median, Bucket, Buckets, Filter, InvocationKey, QueryKey, SortDir, TimeRange, TimeWindow,
    DEFAULT_LIMIT, MAX_LIMIT,
};
use crate::clock;
use crate::telemetry::invocations::{Invocation, InvocationMode, InvocationOutcome, InvokedBy};

const TOTAL: &str = "total";
const MISSING: &str = "-";
const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

words!(InvocationView, "mode", {
    Series => "series",
    Breakdown => "breakdown",
    Flows => "flows",
    Rhythm => "rhythm",
    Rows => "rows",
});

words!(InvocationSort, "sort", {
    Ts => "ts",
    Requested => "requested",
    RanAs => "ran_as",
    Outcome => "outcome",
    Pool => "pool",
    LaunchMs => "launch_ms",
});

#[derive(Debug, Clone, PartialEq)]
pub struct InvocationQuery {
    pub mode: InvocationView,
    pub bucket: Bucket,
    pub range: TimeRange,
    pub by: Vec<InvocationKey>,
    pub filter: Filter<InvocationKey>,
    pub limit: usize,
    pub offset: usize,
    pub sort: InvocationSort,
    pub dir: SortDir,
}

impl Default for InvocationQuery {
    fn default() -> Self {
        InvocationQuery {
            mode: InvocationView::Rows,
            bucket: Bucket::Auto,
            range: TimeRange::default(),
            by: Vec::new(),
            filter: Filter::default(),
            limit: DEFAULT_LIMIT,
            offset: 0,
            sort: InvocationSort::Ts,
            dir: SortDir::Desc,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InvocationResponse {
    pub from: String,
    pub to: String,
    pub complete_since: Option<String>,
    pub total: u64,
    #[serde(flatten)]
    pub body: InvocationBody,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum InvocationBody {
    Series {
        bucket: Bucket,
        buckets: Vec<String>,
        series: Vec<InvocationSeries>,
    },
    Breakdown {
        by: [InvocationKey; 1],
        rows: Vec<InvocationRow>,
    },
    Pivot {
        by: [InvocationKey; 2],
        row_keys: Vec<String>,
        col_keys: Vec<String>,
        cells: Vec<InvocationCell>,
    },
    Flows {
        links: Vec<InvocationLink>,
    },
    Rhythm {
        weekdays: Vec<String>,
        hours: Vec<String>,
        counts: Vec<[u64; 24]>,
    },
    Rows {
        limit: usize,
        offset: usize,
        rows: Vec<Invocation>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InvocationSeries {
    pub key: String,
    pub values: Vec<u64>,
    pub total: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InvocationRow {
    pub key: String,
    pub count: u64,
    pub share: Option<f64>,
    pub spawned: u64,
    pub substituted: u64,
    pub refused: u64,
    pub launch_failed: u64,
    pub median_launch_ms: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InvocationCell {
    pub row: String,
    pub col: String,
    pub count: u64,
    pub spawned: u64,
    pub substituted: u64,
    pub refused: u64,
    pub launch_failed: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InvocationLink {
    pub requested: String,
    pub target: String,
    pub outcome: InvocationOutcome,
    pub count: u64,
}

struct Attempt<'a> {
    row: &'a Invocation,
    at: DateTime<Utc>,
}

pub fn query_invocations(
    rows: &[Invocation],
    complete_since: Option<&str>,
    q: &InvocationQuery,
    now: DateTime<Utc>,
) -> Result<InvocationResponse> {
    check_by(&q.by)?;
    let window = q.range.resolve(now)?;
    let attempts = select(rows, &q.filter, window);
    let body = match q.mode {
        InvocationView::Series => series(&attempts, q, window)?,
        InvocationView::Breakdown => breakdown(&attempts, &q.by)?,
        InvocationView::Flows => flows(&attempts),
        InvocationView::Rhythm => rhythm(&attempts),
        InvocationView::Rows => page(attempts.iter().collect(), q)?,
    };
    Ok(InvocationResponse {
        from: clock::stamp(window.from),
        to: clock::stamp(window.to),
        complete_since: complete_since.map(String::from),
        total: attempts.len() as u64,
        body,
    })
}

fn check_by(by: &[InvocationKey]) -> Result<()> {
    ensure!(
        by.len() <= 2,
        "invalid by `{}`: give 1 or 2 keys",
        names(by)
    );
    Ok(())
}

fn names(by: &[InvocationKey]) -> String {
    let names: Vec<&str> = by.iter().map(|key| key.as_str()).collect();
    names.join(",")
}

fn select<'a>(
    rows: &'a [Invocation],
    filter: &Filter<InvocationKey>,
    window: TimeWindow,
) -> Vec<Attempt<'a>> {
    rows.iter()
        .filter_map(|row| {
            let at = clock::parse(&row.ts).filter(|t| window.contains(*t))?;
            Some(Attempt { row, at })
        })
        .filter(|attempt| {
            let mut clauses = filter.clauses();
            clauses.all(|(key, values)| values.contains(&*attempt.value(key)))
        })
        .collect()
}

impl<'a> Attempt<'a> {
    fn value(&self, key: InvocationKey) -> Cow<'a, str> {
        match key.time() {
            Some(time) => Cow::Owned(time.label(time.ordinal(self.at))),
            None => Cow::Borrowed(field(self.row, key).unwrap_or(MISSING)),
        }
    }

    fn target(&self) -> &'a str {
        let outcome = outcome_word(self.row.outcome);
        self.row.ran_as.as_deref().unwrap_or(outcome)
    }
}

fn field(row: &Invocation, key: InvocationKey) -> Option<&str> {
    match key {
        InvocationKey::Requested => Some(&row.requested),
        InvocationKey::RanAs => row.ran_as.as_deref(),
        InvocationKey::Outcome => Some(outcome_word(row.outcome)),
        InvocationKey::By => Some(by_word(row.by)),
        InvocationKey::Mode => Some(mode_word(row.mode)),
        InvocationKey::Project => row.project.as_deref(),
        InvocationKey::Run => row.run.as_deref(),
        InvocationKey::Task => row.task.as_deref(),
        InvocationKey::Pool => row.pool.as_deref(),
        InvocationKey::RanPool => row.ran_pool.as_deref(),
        InvocationKey::PoolState => row.pool_state.as_deref(),
        InvocationKey::Teammate => Some(row.ran_as.as_deref().unwrap_or(&row.requested)),
        InvocationKey::Agent => row.agent.as_deref(),
        InvocationKey::Model => row.model.as_deref(),
        InvocationKey::Phase => row.phase.as_deref(),
        InvocationKey::Role => row.role.as_deref(),
        InvocationKey::Record => row.record_id.as_deref(),
        InvocationKey::Date | InvocationKey::Hour | InvocationKey::Weekday => None,
    }
}

fn outcome_word(outcome: InvocationOutcome) -> &'static str {
    match outcome {
        InvocationOutcome::Spawned => "spawned",
        InvocationOutcome::Substituted => "substituted",
        InvocationOutcome::Refused => "refused",
        InvocationOutcome::LaunchFailed => "launch_failed",
    }
}

fn by_word(by: InvokedBy) -> &'static str {
    match by {
        InvokedBy::Orchestrator => "orchestrator",
        InvokedBy::Operator => "operator",
        InvokedBy::Horch => "horch",
        InvokedBy::Respawn => "respawn",
    }
}

fn mode_word(mode: InvocationMode) -> &'static str {
    match mode {
        InvocationMode::Fresh => "fresh",
        InvocationMode::Resume => "resume",
        InvocationMode::Replace => "replace",
    }
}

fn series(attempts: &[Attempt], q: &InvocationQuery, window: TimeWindow) -> Result<InvocationBody> {
    ensure!(
        q.by.len() <= 1,
        "invalid by `{}`: series takes 1 key",
        names(&q.by)
    );
    let by = q.by.first().copied();
    let buckets = Buckets::new(q.bucket, window)?;
    let empty = || vec![0; buckets.len()];
    let mut groups: HashMap<Cow<str>, Vec<u64>> = HashMap::new();
    if by.is_none() {
        groups.insert(TOTAL.into(), empty());
    }
    for attempt in attempts {
        let key = by.map_or(TOTAL.into(), |key| attempt.value(key));
        groups.entry(key).or_insert_with(empty)[buckets.index(attempt.at)] += 1;
    }
    let mut series: Vec<InvocationSeries> = groups
        .into_iter()
        .map(|(key, values)| InvocationSeries {
            key: key.into_owned(),
            total: values.iter().sum(),
            values,
        })
        .collect();
    series.sort_by(|a, b| b.total.cmp(&a.total).then_with(|| a.key.cmp(&b.key)));
    Ok(InvocationBody::Series {
        bucket: buckets.bucket,
        buckets: buckets.stamps(),
        series,
    })
}

#[derive(Default)]
struct Tally {
    count: u64,
    spawned: u64,
    substituted: u64,
    refused: u64,
    launch_failed: u64,
    launch_ms: Vec<f64>,
}

impl Tally {
    fn add(&mut self, row: &Invocation) {
        self.count += 1;
        match row.outcome {
            InvocationOutcome::Spawned => self.spawned += 1,
            InvocationOutcome::Substituted => self.substituted += 1,
            InvocationOutcome::Refused => self.refused += 1,
            InvocationOutcome::LaunchFailed => self.launch_failed += 1,
        }
        self.launch_ms.extend(row.launch_ms.map(|ms| ms as f64));
    }

    fn row(self, key: String, total: usize) -> InvocationRow {
        InvocationRow {
            key,
            count: self.count,
            share: (total > 0).then(|| self.count as f64 / total as f64),
            spawned: self.spawned,
            substituted: self.substituted,
            refused: self.refused,
            launch_failed: self.launch_failed,
            median_launch_ms: median(self.launch_ms),
        }
    }

    fn cell(&self, row: &str, col: &str) -> InvocationCell {
        InvocationCell {
            row: row.to_string(),
            col: col.to_string(),
            count: self.count,
            spawned: self.spawned,
            substituted: self.substituted,
            refused: self.refused,
            launch_failed: self.launch_failed,
        }
    }
}

fn breakdown(attempts: &[Attempt], by: &[InvocationKey]) -> Result<InvocationBody> {
    match *by {
        [key] => Ok(rows(attempts, key)),
        [row, col] => Ok(pivot(attempts, [row, col])),
        _ => bail!("breakdown has no by: give 1 or 2 keys"),
    }
}

fn rows(attempts: &[Attempt], key: InvocationKey) -> InvocationBody {
    let mut groups: HashMap<Cow<str>, Tally> = HashMap::new();
    for attempt in attempts {
        groups
            .entry(attempt.value(key))
            .or_default()
            .add(attempt.row);
    }
    let mut rows: Vec<InvocationRow> = groups
        .into_iter()
        .map(|(key, tally)| tally.row(key.into_owned(), attempts.len()))
        .collect();
    rows.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.key.cmp(&b.key)));
    InvocationBody::Breakdown { by: [key], rows }
}

fn pivot(attempts: &[Attempt], by: [InvocationKey; 2]) -> InvocationBody {
    let mut tallies: HashMap<[Cow<str>; 2], Tally> = HashMap::new();
    for attempt in attempts {
        let at = by.map(|key| attempt.value(key));
        tallies.entry(at).or_default().add(attempt.row);
    }
    let [row_keys, col_keys] = by.map(|key| axis(attempts, key));
    let cells = row_keys
        .iter()
        .flat_map(|row| col_keys.iter().map(move |col| (row, col)))
        .filter_map(|(row, col)| {
            let at = [row, col].map(|key| Cow::Borrowed(key.as_str()));
            Some(tallies.get(&at)?.cell(row, col))
        })
        .collect();
    InvocationBody::Pivot {
        by,
        row_keys,
        col_keys,
        cells,
    }
}

fn axis(attempts: &[Attempt], key: InvocationKey) -> Vec<String> {
    let mut counts: HashMap<Cow<str>, u64> = HashMap::new();
    for attempt in attempts {
        *counts.entry(attempt.value(key)).or_default() += 1;
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    counts
        .into_iter()
        .map(|(key, _)| key.into_owned())
        .collect()
}

fn flows(attempts: &[Attempt]) -> InvocationBody {
    let mut counts: HashMap<(&str, &str, &str), InvocationLink> = HashMap::new();
    for attempt in attempts {
        let row = attempt.row;
        let target = attempt.target();
        counts
            .entry((&row.requested, target, outcome_word(row.outcome)))
            .or_insert_with(|| InvocationLink {
                requested: row.requested.clone(),
                target: target.to_string(),
                outcome: row.outcome,
                count: 0,
            })
            .count += 1;
    }
    let mut links: Vec<_> = counts.into_iter().collect();
    links.sort_by(|(a, x), (b, y)| y.count.cmp(&x.count).then_with(|| a.cmp(b)));
    InvocationBody::Flows {
        links: links.into_iter().map(|(_, link)| link).collect(),
    }
}

fn rhythm(attempts: &[Attempt]) -> InvocationBody {
    let mut counts = vec![[0; 24]; WEEKDAYS.len()];
    for attempt in attempts {
        let weekday = attempt.at.weekday().num_days_from_sunday() as usize;
        counts[weekday][attempt.at.hour() as usize] += 1;
    }
    InvocationBody::Rhythm {
        weekdays: WEEKDAYS.map(String::from).to_vec(),
        hours: (0..24).map(|hour| format!("{hour:02}")).collect(),
        counts,
    }
}

fn page(mut attempts: Vec<&Attempt>, q: &InvocationQuery) -> Result<InvocationBody> {
    ensure!(
        q.limit <= MAX_LIMIT,
        "invalid limit `{}`: the maximum is {MAX_LIMIT}",
        q.limit
    );
    attempts.sort_by(|a, b| {
        let order = order(q.sort, a, b);
        match q.dir {
            SortDir::Asc => order,
            SortDir::Desc => order.reverse(),
        }
    });
    let rows = attempts.into_iter().skip(q.offset).take(q.limit);
    Ok(InvocationBody::Rows {
        limit: q.limit,
        offset: q.offset,
        rows: rows.map(|attempt| attempt.row.clone()).collect(),
    })
}

fn order(sort: InvocationSort, a: &Attempt, b: &Attempt) -> Ordering {
    let by_text = |key| field(a.row, key).cmp(&field(b.row, key));
    let order = match sort {
        InvocationSort::Ts => Ordering::Equal,
        InvocationSort::Requested => by_text(InvocationKey::Requested),
        InvocationSort::RanAs => by_text(InvocationKey::RanAs),
        InvocationSort::Outcome => by_text(InvocationKey::Outcome),
        InvocationSort::Pool => by_text(InvocationKey::Pool),
        InvocationSort::LaunchMs => a.row.launch_ms.cmp(&b.row.launch_ms),
    };
    order
        .then_with(|| a.at.cmp(&b.at))
        .then_with(|| a.row.invocation_id.cmp(&b.row.invocation_id))
}
