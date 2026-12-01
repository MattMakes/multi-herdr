use serde::{Deserialize, Serialize};

use crate::routing::quota::State;

pub const QUOTA_HISTORY_RETENTION_DAYS: i64 = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverrideHold {
    UntilProbe,
    Pinned,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowOverride {
    pub pool: String,
    pub window: String,
    pub minutes: u64,
    pub scope_model: Option<String>,
    pub used: f64,
    pub resets_at: Option<String>,
    pub set_at: String,
    pub hold: OverrideHold,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StateOverride {
    pub pool: String,
    pub force_state: State,
    pub resets_at: Option<String>,
    pub set_at: String,
    pub hold: OverrideHold,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuotaOverrides {
    pub schema: u32,
    pub overrides: Vec<WindowOverride>,
    pub state_overrides: Vec<StateOverride>,
}

impl Default for QuotaOverrides {
    fn default() -> Self {
        QuotaOverrides {
            schema: 1,
            overrides: Vec::new(),
            state_overrides: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuotaHistoryEntry {
    pub ts: String,
    pub pool: String,
    pub window: Option<String>,
    pub minutes: Option<u64>,
    pub scope_model: Option<String>,
    pub used: Option<f64>,
    pub resets_at: Option<String>,
    pub state: State,
    pub source: String,
    pub action: Option<String>,
    pub note: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_spec_quota_overrides_round_trip() {
        let want = json!({
            "schema": 1,
            "overrides": [{
                "pool": "claude",
                "window": "7d",
                "minutes": 10080,
                "scope_model": null,
                "used": 0.85,
                "resets_at": "2026-12-04T14:00:00Z",
                "set_at": "2026-12-01T19:50:00Z",
                "hold": "until_probe",
                "note": "claude.ai settings page shows 85%"
            }],
            "state_overrides": [{
                "pool": "claude",
                "force_state": "exhausted",
                "resets_at": null,
                "set_at": "2026-12-01T19:55:00Z",
                "hold": "pinned",
                "note": "Marked exhausted"
            }]
        });
        let read: QuotaOverrides = serde_json::from_value(want.clone()).unwrap();
        assert_eq!(read.overrides[0].hold, OverrideHold::UntilProbe);
        assert_eq!(read.state_overrides[0].force_state, State::Exhausted);
        assert_eq!(serde_json::to_value(&read).unwrap(), want);
    }

    #[test]
    fn no_overrides_is_an_empty_file_of_schema_1() {
        assert_eq!(
            serde_json::to_value(QuotaOverrides::default()).unwrap(),
            json!({"schema": 1, "overrides": [], "state_overrides": []})
        );
    }

    #[test]
    fn the_spec_quota_history_entry_round_trips() {
        let want = json!({
            "ts": "2026-12-01T19:45:00Z",
            "pool": "claude",
            "window": "7d",
            "minutes": 10080,
            "scope_model": null,
            "used": 0.79,
            "resets_at": "2026-12-04T14:00:00Z",
            "state": "tight",
            "source": "get_usage",
            "action": null,
            "note": null
        });
        let read: QuotaHistoryEntry = serde_json::from_value(want.clone()).unwrap();
        assert_eq!(serde_json::to_value(&read).unwrap(), want);
    }
}
