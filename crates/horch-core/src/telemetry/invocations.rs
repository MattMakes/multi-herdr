use serde::{Deserialize, Serialize};

pub const INVOCATION_RETENTION_DAYS: i64 = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InvocationOutcome {
    Spawned,
    Substituted,
    Refused,
    LaunchFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InvocationMode {
    Fresh,
    Resume,
    Replace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InvokedBy {
    Orchestrator,
    Operator,
    Horch,
    Respawn,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Invocation {
    pub ts: String,
    pub invocation_id: String,
    pub project: Option<String>,
    pub workspace: Option<String>,
    pub requested: String,
    pub ran_as: Option<String>,
    pub outcome: InvocationOutcome,
    pub reason: Option<String>,
    pub agent: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub phase: Option<String>,
    pub pool: Option<String>,
    pub pool_state: Option<String>,
    pub ran_pool: Option<String>,
    pub mode: InvocationMode,
    pub replaces: Option<String>,
    pub run: Option<String>,
    pub task: Option<String>,
    pub record_id: Option<String>,
    pub role: Option<String>,
    pub by: InvokedBy,
    pub flags: Vec<String>,
    pub launch_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub backfilled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackfillMeta {
    pub schema: u32,
    pub completed_at: String,
    pub complete_since: String,
    pub rows: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn example() -> Value {
        json!({
            "ts": "2026-12-01T19:40:02Z",
            "invocation_id": "7d1a4b2c-9a8f-4e3a-b1c2-0f9e8d7c6b5a",
            "project": "/Users/x/multi-herdr",
            "workspace": "w3R",
            "requested": "frontend-developer",
            "ran_as": "codex-sol",
            "outcome": "substituted",
            "reason": "claude 7d 79%",
            "agent": "codex",
            "model": "gpt-6.2-sol",
            "effort": "medium",
            "phase": "implementation",
            "pool": "claude",
            "pool_state": "tight",
            "ran_pool": "codex",
            "mode": "fresh",
            "replaces": null,
            "run": "telemetry-ui",
            "task": "T-4",
            "record_id": "2c8b1f0a-...",
            "role": "frontend-developer-1",
            "by": "orchestrator",
            "flags": ["exact"],
            "launch_ms": 8400
        })
    }

    #[test]
    fn the_spec_invocation_round_trips() {
        let row: Invocation = serde_json::from_value(example()).unwrap();
        assert_eq!(row.outcome, InvocationOutcome::Substituted);
        assert_eq!(row.mode, InvocationMode::Fresh);
        assert_eq!(row.by, InvokedBy::Orchestrator);
        assert_eq!(row.replaces, None);
        assert!(!row.backfilled);
        assert_eq!(serde_json::to_value(&row).unwrap(), example());
    }

    #[test]
    fn only_a_backfilled_invocation_writes_the_key() {
        let mut want = example();
        want["backfilled"] = true.into();
        let row: Invocation = serde_json::from_value(want.clone()).unwrap();
        assert!(row.backfilled);
        assert_eq!(serde_json::to_value(&row).unwrap(), want);
    }

    #[test]
    fn each_enum_value_has_the_spec_spelling() {
        use InvocationMode::*;
        use InvocationOutcome::*;
        use InvokedBy::*;
        assert_eq!(
            serde_json::to_value([Spawned, Substituted, Refused, LaunchFailed]).unwrap(),
            json!(["spawned", "substituted", "refused", "launch_failed"])
        );
        assert_eq!(
            serde_json::to_value([Fresh, Resume, Replace]).unwrap(),
            json!(["fresh", "resume", "replace"])
        );
        assert_eq!(
            serde_json::to_value([Orchestrator, Operator, Horch, Respawn]).unwrap(),
            json!(["orchestrator", "operator", "horch", "respawn"])
        );
    }

    #[test]
    fn the_spec_backfill_meta_round_trips() {
        let want = json!({
            "schema": 1,
            "completed_at": "2026-12-01T18:00:00Z",
            "complete_since": "2026-12-01T18:00:00Z",
            "rows": 412
        });
        let meta: BackfillMeta = serde_json::from_value(want.clone()).unwrap();
        assert_eq!(serde_json::to_value(&meta).unwrap(), want);
    }
}
