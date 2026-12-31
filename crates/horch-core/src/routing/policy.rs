use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BalanceMode {
    Auto,
    Advise,
    Off,
}

impl std::str::FromStr for BalanceMode {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(BalanceMode::Auto),
            "advise" => Ok(BalanceMode::Advise),
            "off" => Ok(BalanceMode::Off),
            other => Err(format!(
                "unknown balance mode '{other}' (auto, advise, off)"
            )),
        }
    }
}

impl BalanceMode {
    pub fn as_str(self) -> &'static str {
        match self {
            BalanceMode::Auto => "auto",
            BalanceMode::Advise => "advise",
            BalanceMode::Off => "off",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Policy {
    pub tick_ms: u64,
    pub retention_days: i64,
    pub probe_interval_min: i64,
    pub probe_on_demand_age_min: i64,
    pub stale_after_min: i64,
    pub tight_used: f64,
    pub exhausted_used: f64,
    pub pace_factor: f64,
    pub pace_min_used: f64,
    pub headroom_ratio: f64,
    pub opencode_cooldown_min: i64,
    pub balance_mode: BalanceMode,
    pub auto_spawn_max_workers: Option<usize>,
    pub auto_spawn_max_load_factor: f64,
    pub auto_spawn_max_pace: f64,
    pub journal_idle_after_turn_min: i64,
    pub journal_idle_without_turn_min: i64,
}

impl Default for Policy {
    fn default() -> Self {
        Policy {
            tick_ms: 2000,
            retention_days: 35,
            probe_interval_min: 5,
            probe_on_demand_age_min: 10,
            stale_after_min: 30,
            tight_used: 0.85,
            exhausted_used: 0.98,
            pace_factor: 1.25,
            pace_min_used: 0.50,
            headroom_ratio: 2.0,
            opencode_cooldown_min: 60,
            balance_mode: BalanceMode::Auto,
            auto_spawn_max_workers: None,
            auto_spawn_max_load_factor: 1.0,
            auto_spawn_max_pace: 1.5,
            journal_idle_after_turn_min: 30,
            journal_idle_without_turn_min: 60,
        }
    }
}

pub fn path(state_root: &Path) -> PathBuf {
    state_root.join("policy.json")
}

pub fn default_max_workers(cpus: u32) -> usize {
    (cpus as usize / 2).max(2)
}

impl Policy {
    pub fn parse(text: &str) -> Result<Policy> {
        let policy: Policy =
            serde_json::from_str(text).map_err(|e| anyhow::anyhow!("policy.json: {e}"))?;
        policy.validate()?;
        Ok(policy)
    }

    fn validate(&self) -> Result<()> {
        for (name, v) in [
            ("tight_used", self.tight_used),
            ("exhausted_used", self.exhausted_used),
            ("pace_min_used", self.pace_min_used),
        ] {
            if !(0.0..=1.0).contains(&v) {
                bail!("policy.json: {name} must be between 0 and 1, got {v}");
            }
        }
        if self.tight_used > self.exhausted_used {
            bail!("policy.json: tight_used must not exceed exhausted_used");
        }
        if self.tick_ms < 100 {
            bail!("policy.json: tick_ms must be at least 100");
        }
        if self.auto_spawn_max_workers == Some(0) {
            bail!("policy.json: auto_spawn_max_workers must be at least 1");
        }
        for (name, v) in [
            (
                "auto_spawn_max_load_factor",
                self.auto_spawn_max_load_factor,
            ),
            ("auto_spawn_max_pace", self.auto_spawn_max_pace),
        ] {
            if !v.is_finite() || v <= 0.0 {
                bail!("policy.json: {name} must be a finite number above 0, got {v}");
            }
        }
        for (name, v) in [
            (
                "journal_idle_after_turn_min",
                self.journal_idle_after_turn_min,
            ),
            (
                "journal_idle_without_turn_min",
                self.journal_idle_without_turn_min,
            ),
        ] {
            if v < 1 {
                bail!("policy.json: {name} must be at least 1, got {v}");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quo_05_every_key_has_a_default_and_overrides_apply() {
        let p = Policy::parse("{}").unwrap();
        assert_eq!(p, Policy::default());
        let p = Policy::parse(r#"{"tight_used": 0.7, "balance_mode": "advise"}"#).unwrap();
        assert_eq!(p.tight_used, 0.7);
        assert_eq!(p.balance_mode, BalanceMode::Advise);
        assert_eq!(p.exhausted_used, 0.98);
    }

    #[test]
    fn the_probe_interval_defaults_to_5_min_and_policy_json_overrides_it() {
        assert_eq!(Policy::default().probe_interval_min, 5);
        let p = Policy::parse(r#"{"probe_interval_min": 20}"#).unwrap();
        assert_eq!(p.probe_interval_min, 20);
    }

    #[test]
    fn the_default_worker_cap_is_half_the_cpus_and_at_least_2() {
        for (cpus, cap) in [(1, 2), (4, 2), (6, 3), (32, 16)] {
            assert_eq!(default_max_workers(cpus), cap, "{cpus} CPUs");
        }
    }

    #[test]
    fn auto_spawn_limits_default_to_no_operator_cap_full_load_and_one_and_a_half_pace() {
        let p = Policy::parse("{}").unwrap();
        assert_eq!(p.auto_spawn_max_workers, None);
        assert_eq!(p.auto_spawn_max_load_factor, 1.0);
        assert_eq!(p.auto_spawn_max_pace, 1.5);
    }

    #[test]
    fn policy_json_overrides_each_auto_spawn_limit() {
        let p = Policy::parse(
            r#"{"auto_spawn_max_workers": 1, "auto_spawn_max_load_factor": 0.5, "auto_spawn_max_pace": 2.25}"#,
        )
        .unwrap();
        assert_eq!(p.auto_spawn_max_workers, Some(1));
        assert_eq!(p.auto_spawn_max_load_factor, 0.5);
        assert_eq!(p.auto_spawn_max_pace, 2.25);
    }

    #[test]
    fn a_non_finite_auto_spawn_limit_is_refused() {
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let load = Policy {
                auto_spawn_max_load_factor: v,
                ..Policy::default()
            };
            assert_eq!(
                load.validate().unwrap_err().to_string(),
                format!("policy.json: auto_spawn_max_load_factor must be a finite number above 0, got {v}")
            );
            let pace = Policy {
                auto_spawn_max_pace: v,
                ..Policy::default()
            };
            assert_eq!(
                pace.validate().unwrap_err().to_string(),
                format!(
                    "policy.json: auto_spawn_max_pace must be a finite number above 0, got {v}"
                )
            );
        }
    }

    #[test]
    fn the_journal_idle_thresholds_default_to_30_and_60_min_and_policy_json_overrides_them() {
        let p = Policy::default();
        assert_eq!(
            (
                p.journal_idle_after_turn_min,
                p.journal_idle_without_turn_min
            ),
            (30, 60)
        );
        let p = Policy::parse(
            r#"{"journal_idle_after_turn_min": 10, "journal_idle_without_turn_min": 20}"#,
        )
        .unwrap();
        assert_eq!(
            (
                p.journal_idle_after_turn_min,
                p.journal_idle_without_turn_min
            ),
            (10, 20)
        );
    }

    #[test]
    fn quo_05_an_unknown_key_is_named() {
        let err = Policy::parse(r#"{"tight_usd": 0.7}"#)
            .unwrap_err()
            .to_string();
        assert!(err.contains("tight_usd"), "{err}");
    }

    #[test]
    fn quo_05_each_validation_rule_refuses_alone() {
        for (text, why) in [
            (
                r#"{"tight_used": -0.1}"#,
                "tight_used must be between 0 and 1, got -0.1",
            ),
            (
                r#"{"exhausted_used": 1.5}"#,
                "exhausted_used must be between 0 and 1, got 1.5",
            ),
            (
                r#"{"pace_min_used": 2}"#,
                "pace_min_used must be between 0 and 1, got 2",
            ),
            (
                r#"{"tight_used": 0.9, "exhausted_used": 0.8}"#,
                "tight_used must not exceed exhausted_used",
            ),
            (r#"{"tick_ms": 99}"#, "tick_ms must be at least 100"),
            (
                r#"{"auto_spawn_max_workers": 0}"#,
                "auto_spawn_max_workers must be at least 1",
            ),
            (
                r#"{"auto_spawn_max_load_factor": 0}"#,
                "auto_spawn_max_load_factor must be a finite number above 0, got 0",
            ),
            (
                r#"{"auto_spawn_max_load_factor": -1.5}"#,
                "auto_spawn_max_load_factor must be a finite number above 0, got -1.5",
            ),
            (
                r#"{"auto_spawn_max_pace": 0}"#,
                "auto_spawn_max_pace must be a finite number above 0, got 0",
            ),
            (
                r#"{"auto_spawn_max_pace": -0.1}"#,
                "auto_spawn_max_pace must be a finite number above 0, got -0.1",
            ),
            (
                r#"{"journal_idle_after_turn_min": 0}"#,
                "journal_idle_after_turn_min must be at least 1, got 0",
            ),
            (
                r#"{"journal_idle_without_turn_min": -5}"#,
                "journal_idle_without_turn_min must be at least 1, got -5",
            ),
        ] {
            let err = Policy::parse(text).unwrap_err().to_string();
            assert_eq!(err, format!("policy.json: {why}"), "{text}");
        }
        let edge = r#"{"tight_used": 0, "exhausted_used": 0, "pace_min_used": 1, "tick_ms": 100}"#;
        let p = Policy::parse(edge).unwrap();
        assert_eq!(
            (p.tight_used, p.exhausted_used, p.pace_min_used, p.tick_ms),
            (0.0, 0.0, 1.0, 100)
        );
    }
}
