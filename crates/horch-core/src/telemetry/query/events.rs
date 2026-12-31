use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::clock::civil::{DateTime, Utc};
use anyhow::{bail, Result};
use serde::Serialize;

use super::{median, select, Bucket, Buckets, EventKey, Filter, Hit, TimeRange, TimeWindow};
use crate::clock;
use crate::execution::legacy::KIND_ORCHESTRATOR;
use crate::telemetry::store::{Kept, Table, UnpricedRow};
use crate::telemetry::TokenClasses;

const TOTAL: &str = "total";

words!(Metric, "metric", {
    Cost => "cost",
    Tokens => "tokens",
    Fresh => "fresh",
    CacheRead => "cache_read",
    Output => "output",
    Events => "events",
});

#[derive(Debug, Clone, PartialEq)]
pub struct SeriesQuery {
    pub metric: Metric,
    pub bucket: Bucket,
    pub range: TimeRange,
    pub by: Option<EventKey>,
    pub filter: Filter<EventKey>,
}

impl Default for SeriesQuery {
    fn default() -> Self {
        SeriesQuery {
            metric: Metric::Cost,
            bucket: Bucket::Auto,
            range: TimeRange::default(),
            by: None,
            filter: Filter::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Amount {
    Cost(f64),
    Count(u64),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Amounts {
    Cost(Vec<f64>),
    Count(Vec<u64>),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Series {
    pub key: String,
    pub values: Amounts,
    pub total: Amount,
    pub unpriced_events: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SeriesResponse {
    pub metric: Metric,
    pub bucket: Bucket,
    pub from: String,
    pub to: String,
    pub data_starts_at: Option<String>,
    pub buckets: Vec<String>,
    pub series: Vec<Series>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct BreakdownQuery {
    pub range: TimeRange,
    pub by: Vec<EventKey>,
    pub filter: Filter<EventKey>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BreakdownRow {
    pub key: String,
    pub tokens: TokenClasses,
    pub cost_usd: f64,
    pub share: Option<f64>,
    pub records: u64,
    pub done: u64,
    pub cache_hit: Option<f64>,
    pub cost_per_done: Option<f64>,
    pub median_minutes: Option<f64>,
    pub unpriced_events: u64,
    pub events: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BreakdownTotals {
    pub tokens: TokenClasses,
    pub cost_usd: f64,
    pub records: u64,
    pub done: u64,
    pub cache_hit: Option<f64>,
    pub cost_per_done: Option<f64>,
    pub orchestrator_share: Option<f64>,
    pub idle_spend_share: Option<f64>,
    pub unpriced_events: u64,
    pub events: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UnpricedModel {
    #[serde(flatten)]
    pub usage: UnpricedRow,
    pub last_event_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BreakdownCell {
    pub row: String,
    pub col: String,
    pub tokens: TokenClasses,
    pub cost_usd: f64,
    pub records: u64,
    pub done: u64,
    pub cache_hit: Option<f64>,
    pub cost_per_done: Option<f64>,
    pub unpriced_events: u64,
    pub events: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Breakdown {
    pub from: String,
    pub to: String,
    pub by: [EventKey; 1],
    pub data_starts_at: Option<String>,
    pub rows: Vec<BreakdownRow>,
    pub unpriced: Vec<UnpricedModel>,
    pub totals: BreakdownTotals,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pivot {
    pub from: String,
    pub to: String,
    pub by: [EventKey; 2],
    pub data_starts_at: Option<String>,
    pub row_keys: Vec<String>,
    pub col_keys: Vec<String>,
    pub cells: Vec<BreakdownCell>,
    pub unpriced: Vec<UnpricedModel>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum BreakdownResponse {
    Rows(Breakdown),
    Pivot(Pivot),
}

impl Amounts {
    fn zeros(metric: Metric, len: usize) -> Amounts {
        match metric {
            Metric::Cost => Amounts::Cost(vec![0.0; len]),
            _ => Amounts::Count(vec![0; len]),
        }
    }

    fn add(&mut self, i: usize, metric: Metric, event: &Kept) {
        match self {
            Amounts::Cost(values) => values[i] += event.cost.unwrap_or(0.0),
            Amounts::Count(values) => values[i] += count(metric, &event.tokens),
        }
    }

    fn total(&self) -> Amount {
        match self {
            Amounts::Cost(values) => Amount::Cost(values.iter().sum()),
            Amounts::Count(values) => Amount::Count(values.iter().sum()),
        }
    }
}

fn count(metric: Metric, tokens: &TokenClasses) -> u64 {
    match metric {
        Metric::Tokens => tokens.total(),
        Metric::Fresh => tokens.fresh(),
        Metric::CacheRead => tokens.cache_read,
        Metric::Output => tokens.output,
        Metric::Cost | Metric::Events => 1,
    }
}

impl Amount {
    fn order(&self, other: &Amount) -> Ordering {
        match (self, other) {
            (Amount::Cost(a), Amount::Cost(b)) => a.total_cmp(b),
            (Amount::Count(a), Amount::Count(b)) => a.cmp(b),
            _ => Ordering::Equal,
        }
    }
}

pub fn query_series(table: &Table, q: &SeriesQuery, now: DateTime<Utc>) -> Result<SeriesResponse> {
    let window = q.range.resolve(now)?;
    let buckets = Buckets::new(q.bucket, window)?;
    Ok(SeriesResponse {
        metric: q.metric,
        bucket: buckets.bucket,
        from: clock::stamp(window.from),
        to: clock::stamp(window.to),
        data_starts_at: table.earliest().map(String::from),
        buckets: buckets.stamps(),
        series: fold_series(table, q, window, &buckets),
    })
}

fn fold_series(
    table: &Table,
    q: &SeriesQuery,
    window: TimeWindow,
    buckets: &Buckets,
) -> Vec<Series> {
    let empty = || (Amounts::zeros(q.metric, buckets.len()), 0u64);
    let mut groups: HashMap<i64, (Amounts, u64)> = HashMap::new();
    if q.by.is_none() {
        groups.insert(0, empty());
    }
    for hit in select(table, &q.filter, window) {
        let group = q.by.map_or(0, |key| key.group(hit.row, hit.at));
        let (values, unpriced) = groups.entry(group).or_insert_with(empty);
        values.add(buckets.index(hit.at), q.metric, hit.event);
        *unpriced += u64::from(hit.event.cost.is_none());
    }
    let name = |group| match q.by {
        Some(key) => key.group_name(table, group),
        None => TOTAL.to_string(),
    };
    let mut series: Vec<Series> = groups
        .into_iter()
        .map(|(group, (values, unpriced_events))| Series {
            key: name(group),
            total: values.total(),
            values,
            unpriced_events,
        })
        .collect();
    series.sort_by(|a, b| b.total.order(&a.total).then_with(|| a.key.cmp(&b.key)));
    series
}

#[derive(Debug, Default)]
struct Sums {
    tokens: TokenClasses,
    cost: f64,
    done_cost: f64,
    records: HashSet<u32>,
    unpriced: u64,
    events: u64,
}

impl Sums {
    fn add(&mut self, hit: &Hit, done: bool) {
        let cost = hit.event.cost.unwrap_or(0.0);
        self.tokens.add(&hit.event.tokens);
        self.cost += cost;
        self.done_cost += if done { cost } else { 0.0 };
        self.records.insert(hit.row.record);
        self.unpriced += u64::from(hit.event.cost.is_none());
        self.events += 1;
    }
}

struct Records<'a> {
    table: &'a Table,
    done: Vec<bool>,
    minutes: &'a HashMap<String, f64>,
}

impl<'a> Records<'a> {
    fn new(
        table: &'a Table,
        done_ids: &BTreeSet<String>,
        minutes: &'a HashMap<String, f64>,
    ) -> Records<'a> {
        let names = table.names.names.iter();
        Records {
            table,
            done: names.map(|n| done_ids.contains(&**n)).collect(),
            minutes,
        }
    }

    fn is_done(&self, record: u32) -> bool {
        self.done[record as usize]
    }

    fn done_count(&self, sums: &Sums) -> u64 {
        sums.records.iter().filter(|r| self.is_done(**r)).count() as u64
    }

    fn cost_per_done(&self, sums: &Sums) -> Option<f64> {
        share(sums.done_cost, self.done_count(sums) as f64)
    }

    fn median_minutes(&self, sums: &Sums) -> Option<f64> {
        let name = |r: &u32| &*self.table.names.names[*r as usize];
        let minutes = sums
            .records
            .iter()
            .filter_map(|r| self.minutes.get(name(r)));
        median(minutes.copied().collect())
    }
}

fn share(part: f64, whole: f64) -> Option<f64> {
    (whole > 0.0).then_some(part / whole)
}

fn by_spend(table: &Table, key: EventKey, spend: HashMap<i64, f64>) -> Vec<(i64, String)> {
    let mut groups: Vec<(f64, i64, String)> = spend
        .into_iter()
        .map(|(group, cost)| (cost, group, key.group_name(table, group)))
        .collect();
    groups.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.2.cmp(&b.2)));
    groups.into_iter().map(|(_, g, name)| (g, name)).collect()
}

#[derive(Default)]
struct Unpriced<'t>(BTreeMap<&'t str, (UnpricedRow, &'t str)>);

impl<'t> Unpriced<'t> {
    fn add(&mut self, table: &'t Table, event: &'t Kept) {
        if event.cost.is_some() {
            return;
        }
        let model = &*table.names.names[event.model as usize];
        let (row, last) = self.0.entry(model).or_insert_with(|| {
            let row = UnpricedRow {
                model: model.to_string(),
                ..UnpricedRow::default()
            };
            (row, &event.ts)
        });
        row.events += 1;
        row.tokens.add(&event.tokens);
        *last = (*last).max(&event.ts);
    }

    fn rows(self) -> Vec<UnpricedModel> {
        let model = |(usage, last): (UnpricedRow, &str)| UnpricedModel {
            usage,
            last_event_at: last.to_string(),
        };
        self.0.into_values().map(model).collect()
    }
}

pub fn query_breakdown(
    table: &Table,
    done_ids: &BTreeSet<String>,
    durations_min: &HashMap<String, f64>,
    q: &BreakdownQuery,
    now: DateTime<Utc>,
) -> Result<BreakdownResponse> {
    let window = q.range.resolve(now)?;
    let records = Records::new(table, done_ids, durations_min);
    match q.by[..] {
        [key] => Ok(BreakdownResponse::Rows(rows(&records, q, window, key))),
        [row, col] => Ok(BreakdownResponse::Pivot(pivot(
            &records,
            q,
            window,
            [row, col],
        ))),
        _ => bail!("by has {} keys: give 1 or 2 keys", q.by.len()),
    }
}

fn rows(records: &Records, q: &BreakdownQuery, window: TimeWindow, key: EventKey) -> Breakdown {
    let table = records.table;
    let mut groups: HashMap<i64, Sums> = HashMap::new();
    let mut totals = Totals::default();
    let mut unpriced = Unpriced::default();
    for hit in select(table, &q.filter, window) {
        let done = records.is_done(hit.row.record);
        groups
            .entry(key.group(hit.row, hit.at))
            .or_default()
            .add(&hit, done);
        totals.add(table, &hit, done);
        unpriced.add(table, hit.event);
    }
    let spend = groups.iter().map(|(g, s)| (*g, s.cost)).collect();
    let rows = by_spend(table, key, spend)
        .into_iter()
        .map(|(group, name)| row(records, name, &groups[&group], totals.all.cost))
        .collect();
    Breakdown {
        from: clock::stamp(window.from),
        to: clock::stamp(window.to),
        by: [key],
        data_starts_at: table.earliest().map(String::from),
        rows,
        unpriced: unpriced.rows(),
        totals: totals.finish(records),
    }
}

fn row(records: &Records, key: String, sums: &Sums, total_cost: f64) -> BreakdownRow {
    BreakdownRow {
        key,
        tokens: sums.tokens,
        cost_usd: sums.cost,
        share: share(sums.cost, total_cost),
        records: sums.records.len() as u64,
        done: records.done_count(sums),
        cache_hit: sums.tokens.cache_hit(),
        cost_per_done: records.cost_per_done(sums),
        median_minutes: records.median_minutes(sums),
        unpriced_events: sums.unpriced,
        events: sums.events,
    }
}

#[derive(Default)]
struct Totals {
    all: Sums,
    orchestrator: f64,
    idle: f64,
}

impl Totals {
    fn add(&mut self, table: &Table, hit: &Hit, done: bool) {
        self.all.add(hit, done);
        let cost = hit.event.cost.unwrap_or(0.0);
        if &*table.names.names[hit.row.kind() as usize] == KIND_ORCHESTRATOR {
            self.orchestrator += cost;
        }
        if hit.event.idle {
            self.idle += cost;
        }
    }

    fn finish(&self, records: &Records) -> BreakdownTotals {
        let all = &self.all;
        BreakdownTotals {
            tokens: all.tokens,
            cost_usd: all.cost,
            records: all.records.len() as u64,
            done: records.done_count(all),
            cache_hit: all.tokens.cache_hit(),
            cost_per_done: records.cost_per_done(all),
            orchestrator_share: share(self.orchestrator, all.cost),
            idle_spend_share: share(self.idle, all.cost),
            unpriced_events: all.unpriced,
            events: all.events,
        }
    }
}

fn pivot(records: &Records, q: &BreakdownQuery, window: TimeWindow, by: [EventKey; 2]) -> Pivot {
    let table = records.table;
    let mut cells: BTreeMap<[i64; 2], Sums> = BTreeMap::new();
    let mut unpriced = Unpriced::default();
    for hit in select(table, &q.filter, window) {
        let at = by.map(|key| key.group(hit.row, hit.at));
        let done = records.is_done(hit.row.record);
        cells.entry(at).or_default().add(&hit, done);
        unpriced.add(table, hit.event);
    }
    let [row_groups, col_groups] = [0, 1].map(|axis| axis_groups(table, by[axis], axis, &cells));
    let cells = row_groups
        .iter()
        .flat_map(|row| col_groups.iter().map(move |col| (row, col)))
        .filter_map(|(row, col)| Some(cell(records, &row.1, &col.1, cells.get(&[row.0, col.0])?)))
        .collect();
    let names = |groups: Vec<(i64, String)>| groups.into_iter().map(|(_, name)| name).collect();
    Pivot {
        from: clock::stamp(window.from),
        to: clock::stamp(window.to),
        by,
        data_starts_at: table.earliest().map(String::from),
        row_keys: names(row_groups),
        col_keys: names(col_groups),
        cells,
        unpriced: unpriced.rows(),
    }
}

fn axis_groups(
    table: &Table,
    key: EventKey,
    axis: usize,
    cells: &BTreeMap<[i64; 2], Sums>,
) -> Vec<(i64, String)> {
    let mut spend: HashMap<i64, f64> = HashMap::new();
    for (at, sums) in cells {
        *spend.entry(at[axis]).or_default() += sums.cost;
    }
    by_spend(table, key, spend)
}

fn cell(records: &Records, row: &str, col: &str, sums: &Sums) -> BreakdownCell {
    BreakdownCell {
        row: row.to_string(),
        col: col.to_string(),
        tokens: sums.tokens,
        cost_usd: sums.cost,
        records: sums.records.len() as u64,
        done: records.done_count(sums),
        cache_hit: sums.tokens.cache_hit(),
        cost_per_done: records.cost_per_done(sums),
        unpriced_events: sums.unpriced,
        events: sums.events,
    }
}
