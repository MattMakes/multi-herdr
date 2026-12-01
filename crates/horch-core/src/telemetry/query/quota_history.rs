use serde::Serialize;

use super::TimeRange;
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
