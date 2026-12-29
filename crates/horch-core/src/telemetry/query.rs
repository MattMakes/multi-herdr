use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::str::FromStr;

use crate::clock::civil::{DateTime, Duration, NaiveDate, Utc};
use anyhow::{bail, ensure, Context, Result};

use super::store::{Kept, Row, Table};
use crate::clock;
use crate::execution::legacy::Record;

macro_rules! words {
    ($name:ident, $what:literal, { $($variant:ident => $word:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $word),+
                }
            }
        }

        impl std::str::FromStr for $name {
            type Err = anyhow::Error;

            fn from_str(raw: &str) -> anyhow::Result<$name> {
                $name::ALL
                    .iter()
                    .copied()
                    .find(|v| v.as_str() == raw)
                    .ok_or_else(|| anyhow::anyhow!("unknown {} `{raw}`", $what))
            }
        }

        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(self.as_str())
            }
        }
    };
}

pub mod agents;
pub mod events;
pub mod invocations;
pub mod quota_history;
pub mod run_board;
pub mod sessions;
pub mod skill_graph;

pub use agents::*;
pub use events::*;
pub use invocations::*;
pub use quota_history::*;
pub use sessions::*;

pub const DEFAULT_LIMIT: usize = 200;
pub const MAX_LIMIT: usize = 1000;
pub const DEFAULT_SPAN_DAYS: i64 = 30;
pub const MAX_BUCKETS: i64 = 200_000;

const DAY: i64 = 86_400;
const MONDAY: i64 = 4 * DAY;

words!(EventKey, "event key", {
    Teammate => "teammate",
    Via => "via",
    Phase => "phase",
    Agent => "agent",
    Model => "model",
    Effort => "effort",
    Project => "project",
    Plan => "plan",
    Run => "run",
    Kind => "kind",
    Pool => "pool",
    Role => "role",
    Record => "record",
    Date => "date",
    Hour => "hour",
    Weekday => "weekday",
});

words!(InvocationKey, "invocation key", {
    Requested => "requested",
    RanAs => "ran_as",
    Outcome => "outcome",
    By => "by",
    Mode => "mode",
    Project => "project",
    Run => "run",
    Task => "task",
    Pool => "pool",
    RanPool => "ran_pool",
    PoolState => "pool_state",
    Teammate => "teammate",
    Agent => "agent",
    Model => "model",
    Phase => "phase",
    Role => "role",
    Record => "record",
    Date => "date",
    Hour => "hour",
    Weekday => "weekday",
});

words!(SortDir, "dir", {
    Asc => "asc",
    Desc => "desc",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeKey {
    Date,
    Hour,
    Weekday,
}

impl TimeKey {
    pub fn ordinal(self, t: DateTime<Utc>) -> i64 {
        match self {
            TimeKey::Date => t.timestamp().div_euclid(DAY),
            TimeKey::Hour => i64::from(t.hour()),
            TimeKey::Weekday => i64::from(t.weekday().num_days_from_sunday()),
        }
    }

    pub fn label(self, ordinal: i64) -> String {
        match self {
            TimeKey::Date => at(ordinal * DAY).format("%Y-%m-%d").to_string(),
            TimeKey::Hour | TimeKey::Weekday => ordinal.to_string(),
        }
    }

    pub fn parse(self, raw: &str) -> Result<i64> {
        let bad = || format!("invalid {} `{raw}`", self.as_str());
        match self {
            TimeKey::Date => {
                let date = NaiveDate::parse_from_str(raw, "%Y-%m-%d").with_context(bad)?;
                let midnight = date.and_hms_opt(0, 0, 0).with_context(bad)?;
                Ok(self.ordinal(midnight.and_utc()))
            }
            TimeKey::Hour => small(raw, 24).with_context(bad),
            TimeKey::Weekday => small(raw, 7).with_context(bad),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            TimeKey::Date => "date",
            TimeKey::Hour => "hour",
            TimeKey::Weekday => "weekday",
        }
    }
}

fn small(raw: &str, end: u32) -> Result<i64> {
    let n: u32 = raw.parse()?;
    ensure!(n < end, "not below {end}");
    Ok(i64::from(n))
}

fn at(secs: i64) -> DateTime<Utc> {
    DateTime::from_timestamp(secs, 0).unwrap_or(DateTime::UNIX_EPOCH)
}

pub trait QueryKey: Copy + Ord + FromStr<Err = anyhow::Error> {
    fn time(self) -> Option<TimeKey>;
}

impl QueryKey for EventKey {
    fn time(self) -> Option<TimeKey> {
        match self {
            EventKey::Date => Some(TimeKey::Date),
            EventKey::Hour => Some(TimeKey::Hour),
            EventKey::Weekday => Some(TimeKey::Weekday),
            _ => None,
        }
    }
}

impl QueryKey for InvocationKey {
    fn time(self) -> Option<TimeKey> {
        match self {
            InvocationKey::Date => Some(TimeKey::Date),
            InvocationKey::Hour => Some(TimeKey::Hour),
            InvocationKey::Weekday => Some(TimeKey::Weekday),
            _ => None,
        }
    }
}

impl EventKey {
    fn dim(self, row: &Row) -> u32 {
        match self {
            EventKey::Teammate => row.teammate(),
            EventKey::Via => row.via(),
            EventKey::Phase => row.phase(),
            EventKey::Agent => row.agent(),
            EventKey::Model => row.model(),
            EventKey::Effort => row.effort(),
            EventKey::Project => row.project(),
            EventKey::Plan => row.plan(),
            EventKey::Run => row.run(),
            EventKey::Kind => row.kind(),
            EventKey::Pool => row.pool(),
            EventKey::Role => row.role(),
            EventKey::Record | EventKey::Date | EventKey::Hour | EventKey::Weekday => row.record,
        }
    }

    pub(crate) fn group(self, row: &Row, t: DateTime<Utc>) -> i64 {
        match self.time() {
            Some(time) => time.ordinal(t),
            None => i64::from(self.dim(row)),
        }
    }

    pub(crate) fn group_name(self, table: &Table, group: i64) -> String {
        match self.time() {
            Some(time) => time.label(group),
            None => table.names.names[group as usize].to_string(),
        }
    }
}

pub fn parse_by<K: QueryKey>(raw: &str) -> Result<Vec<K>> {
    let keys = raw
        .split(',')
        .map(|part| part.trim().parse())
        .collect::<Result<Vec<K>>>()
        .with_context(|| format!("invalid by `{raw}`"))?;
    ensure!(
        matches!(keys.len(), 1 | 2),
        "invalid by `{raw}`: give 1 or 2 keys"
    );
    Ok(keys)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filter<K: Ord> {
    clauses: BTreeMap<K, BTreeSet<String>>,
}

impl<K: Ord> Default for Filter<K> {
    fn default() -> Self {
        Filter {
            clauses: BTreeMap::new(),
        }
    }
}

impl<K: QueryKey> Filter<K> {
    pub fn parse<'a>(params: impl IntoIterator<Item = &'a str>) -> Result<Filter<K>> {
        let mut filter = Filter::default();
        for pair in params.into_iter().flat_map(|p| p.split(',')) {
            if !pair.is_empty() {
                filter.add_pair(pair)?;
            }
        }
        Ok(filter)
    }

    fn add_pair(&mut self, pair: &str) -> Result<()> {
        let Some((key, value)) = pair.split_once(':') else {
            bail!("filter `{pair}` is not key:value");
        };
        let key: K = key.trim().parse().context("filter")?;
        let value = percent_decode(value)?;
        let value = match key.time() {
            Some(time) => time.label(time.parse(&value)?),
            None => value,
        };
        self.clauses.entry(key).or_default().insert(value);
        Ok(())
    }

    pub fn clauses(&self) -> impl Iterator<Item = (K, &BTreeSet<String>)> {
        self.clauses.iter().map(|(k, v)| (*k, v))
    }

    pub fn is_empty(&self) -> bool {
        self.clauses.is_empty()
    }
}

fn percent_decode(raw: &str) -> Result<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = hex_pair(&bytes[i + 1..]);
            out.push(hex.with_context(|| format!("invalid percent escape in `{raw}`"))?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).with_context(|| format!("`{raw}` is not UTF-8"))
}

fn hex_pair(rest: &[u8]) -> Option<u8> {
    let [hi, lo, ..] = rest else {
        return None;
    };
    let digit = |b: u8| char::from(b).to_digit(16);
    u8::try_from(digit(*hi)? * 16 + digit(*lo)?).ok()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TimeRange {
    pub from: Option<String>,
    pub to: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeWindow {
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
}

impl TimeRange {
    pub fn resolve(&self, now: DateTime<Utc>) -> Result<TimeWindow> {
        let given = |name: &str, raw: &Option<String>| match raw {
            Some(raw) => clock::parse(raw)
                .map(Some)
                .with_context(|| format!("invalid {name} `{raw}`: give an RFC 3339 time")),
            None => Ok(None),
        };
        let to = given("to", &self.to)?.unwrap_or(now);
        let from =
            given("from", &self.from)?.unwrap_or_else(|| now - Duration::days(DEFAULT_SPAN_DAYS));
        ensure!(
            from < to,
            "from `{}` is not before to `{}`",
            clock::stamp(from),
            clock::stamp(to)
        );
        Ok(TimeWindow { from, to })
    }
}

impl TimeWindow {
    pub fn contains(&self, t: DateTime<Utc>) -> bool {
        self.from <= t && t < self.to
    }
}

words!(Bucket, "bucket", {
    FiveMinutes => "5m",
    Hour => "1h",
    Day => "1d",
    Week => "1w",
    Auto => "auto",
});

impl Bucket {
    pub fn resolve(self, window: TimeWindow) -> Bucket {
        let span = window.to - window.from;
        match self {
            Bucket::Auto if span <= Duration::hours(6) => Bucket::FiveMinutes,
            Bucket::Auto if span <= Duration::hours(48) => Bucket::Hour,
            Bucket::Auto if span <= Duration::days(90) => Bucket::Day,
            Bucket::Auto => Bucket::Week,
            fixed => fixed,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Buckets {
    pub bucket: Bucket,
    first: i64,
    step: i64,
    len: usize,
}

impl Buckets {
    pub fn new(bucket: Bucket, window: TimeWindow) -> Result<Buckets> {
        let bucket = bucket.resolve(window);
        let (step, origin) = match bucket {
            Bucket::FiveMinutes => (300, 0),
            Bucket::Hour => (3600, 0),
            Bucket::Day => (DAY, 0),
            Bucket::Week | Bucket::Auto => (7 * DAY, MONDAY),
        };
        let from = window.from.timestamp();
        let first = from - (from - origin).rem_euclid(step);
        let last = (window.to - Duration::nanoseconds(1)).timestamp();
        let len = (last - first).div_euclid(step) + 1;
        ensure!(
            len <= MAX_BUCKETS,
            "bucket `{}` makes {len} buckets, the limit is {MAX_BUCKETS}",
            bucket.as_str()
        );
        Ok(Buckets {
            bucket,
            first,
            step,
            len: len as usize,
        })
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn index(&self, t: DateTime<Utc>) -> usize {
        (t.timestamp() - self.first).div_euclid(self.step) as usize
    }

    pub fn stamps(&self) -> Vec<String> {
        (0..self.len as i64)
            .map(|i| clock::stamp(at(self.first + i * self.step)))
            .collect()
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Hit<'t> {
    pub event: &'t Kept,
    pub row: &'t Row,
    pub at: DateTime<Utc>,
}

pub(crate) fn select<'t>(
    table: &'t Table,
    filter: &Filter<EventKey>,
    window: TimeWindow,
) -> impl Iterator<Item = Hit<'t>> {
    let row_ok = matching_rows(table, filter);
    let times = time_clauses(filter);
    table.kept.iter().filter_map(move |event| {
        if !row_ok[event.row as usize] {
            return None;
        }
        let at = clock::parse(&event.ts).filter(|t| window.contains(*t))?;
        let on_time = times.iter().all(|(k, v)| v.contains(&k.ordinal(at)));
        on_time.then(|| Hit {
            event,
            row: &table.rows[event.row as usize],
            at,
        })
    })
}

fn matching_rows(table: &Table, filter: &Filter<EventKey>) -> Vec<bool> {
    let clauses: Vec<(EventKey, BTreeSet<u32>)> = filter
        .clauses()
        .filter(|(key, _)| key.time().is_none())
        .map(|(key, values)| {
            let ids = values.iter().filter_map(|v| table.names.get(v)).collect();
            (key, ids)
        })
        .collect();
    let matches = |row: &Row| clauses.iter().all(|(k, ids)| ids.contains(&k.dim(row)));
    table.rows.iter().map(matches).collect()
}

fn time_clauses(filter: &Filter<EventKey>) -> Vec<(TimeKey, BTreeSet<i64>)> {
    filter
        .clauses()
        .filter_map(|(key, values)| {
            let time = key.time()?;
            let ordinals = values.iter().filter_map(|v| time.parse(v).ok()).collect();
            Some((time, ordinals))
        })
        .collect()
}

pub fn session_minutes(
    record: &Record,
    last_event: Option<&str>,
    now: DateTime<Utc>,
) -> Option<f64> {
    let start = clock::parse(&record.created_at)?;
    let end = if record.execution_status().is_live() {
        now
    } else {
        let ends = [
            record.finished_at.as_deref(),
            last_event,
            Some(record.updated_at.as_str()),
        ];
        ends.into_iter().flatten().find_map(clock::parse)?
    };
    Some((end - start).num_seconds().max(0) as f64 / 60.0)
}

pub fn last_events(table: &Table) -> HashMap<&str, &str> {
    let mut last: HashMap<&str, &str> = HashMap::new();
    for event in &table.kept {
        let record = table.rows[event.row as usize].record;
        let at = last
            .entry(&table.names.names[record as usize])
            .or_insert(&event.ts);
        *at = (*at).max(&event.ts);
    }
    last
}

pub fn session_durations(
    records: &[Record],
    table: &Table,
    now: DateTime<Utc>,
) -> HashMap<String, f64> {
    let last = last_events(table);
    records
        .iter()
        .filter_map(|r| {
            let minutes = session_minutes(r, last.get(r.record_id.as_str()).copied(), now)?;
            Some((r.record_id.clone(), minutes))
        })
        .collect()
}

pub fn median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    let mid = values.len() / 2;
    let upper = *values.get(mid)?;
    if values.len() % 2 == 1 {
        return Some(upper);
    }
    Some((values[mid - 1] + upper) / 2.0)
}
