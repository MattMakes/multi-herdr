use serde::Serialize;

use super::{Bucket, Filter, InvocationKey, SortDir, TimeRange, DEFAULT_LIMIT};
use crate::telemetry::invocations::{Invocation, InvocationOutcome};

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
        counts: [[u64; 24]; 7],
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
