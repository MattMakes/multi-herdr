use crate::clock::civil::{DateTime, Utc};
use anyhow::Result;
use serde::Serialize;

use super::TimeRange;
use crate::clock;
use crate::routing::quota_override::QuotaHistoryEntry;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct QuotaHistoryQuery {
    pub range: TimeRange,
    pub pool: Option<String>,
    pub window: Option<String>,
    pub scope_model: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct QuotaHistoryResponse {
    pub from: String,
    pub to: String,
    pub data_starts_at: Option<String>,
    pub entries: Vec<QuotaHistoryEntry>,
}

pub fn query_quota_history(
    entries: &[QuotaHistoryEntry],
    q: &QuotaHistoryQuery,
    now: DateTime<Utc>,
) -> Result<QuotaHistoryResponse> {
    let window = q.range.resolve(now)?;
    let mut timed: Vec<(DateTime<Utc>, &QuotaHistoryEntry)> = entries
        .iter()
        .filter_map(|entry| Some((clock::parse(&entry.ts)?, entry)))
        .collect();
    timed.sort_by_key(|(at, _)| *at);
    Ok(QuotaHistoryResponse {
        from: clock::stamp(window.from),
        to: clock::stamp(window.to),
        data_starts_at: timed.first().map(|(at, _)| clock::stamp(*at)),
        entries: timed
            .into_iter()
            .filter(|(at, entry)| window.contains(*at) && q.matches(entry))
            .map(|(_, entry)| entry.clone())
            .collect(),
    })
}

impl QuotaHistoryQuery {
    fn matches(&self, entry: &QuotaHistoryEntry) -> bool {
        let scope = self.scope_model.as_deref().map(str::to_lowercase);
        accepts(self.pool.as_deref(), Some(&entry.pool))
            && accepts(self.window.as_deref(), entry.window.as_deref())
            && accepts(scope.as_deref(), entry.scope_model.as_deref())
    }
}

fn accepts(want: Option<&str>, got: Option<&str>) -> bool {
    want.is_none_or(|want| got == Some(want))
}
