use serde::{Deserialize, Serialize};

use crate::harness::HarnessKind;
use crate::ids::{ModelId, TeammateName};
use crate::roster::{Roster, Teammate};
use crate::routing::quota::{QuotaView, State, POOL_LOCAL, POOL_UNKNOWN};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExclusionReason {
    NotInRoster,
    NotOffered,
    ReservedTier,
    TrainsOnInput,
    RemoteModel,
}

const NAMES: [&str; 5] = [
    "not_in_roster",
    "not_offered",
    "reserved_tier",
    "trains_on_input",
    "remote_model",
];

impl ExclusionReason {
    pub fn as_str(self) -> &'static str {
        NAMES[self as usize]
    }
}

impl std::fmt::Display for ExclusionReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verdict", content = "reason", rename_all = "snake_case")]
pub enum Verdict {
    Eligible,
    Excluded(ExclusionReason),
}

impl Verdict {
    pub fn is_eligible(&self) -> bool {
        *self == Verdict::Eligible
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EligibleEntry {
    pub teammate: TeammateName,
    pub harness: HarnessKind,
    pub model: Option<ModelId>,
    pub effort: Option<String>,
    pub fallback_index: Option<u32>,
    pub pool: String,
    pub pool_state: State,
    #[serde(flatten)]
    pub verdict: Verdict,
}

impl EligibleEntry {
    pub fn is_eligible(&self) -> bool {
        self.verdict.is_eligible()
    }
}

pub fn trains_on_input(t: &Teammate) -> bool {
    t.trains_on_input || t.agent == HarnessKind::OpenCode
}

fn entry(t: &Teammate, view: &QuotaView, fallback_index: Option<u32>) -> Option<EligibleEntry> {
    let model = t.model.as_deref().unwrap_or_default();
    let a = view.assess(t.agent.as_str(), model);
    Some(EligibleEntry {
        teammate: TeammateName::new(t.name.as_str()).ok()?,
        harness: t.agent,
        model: ModelId::new(model).ok(),
        effort: t.effort.clone(),
        fallback_index,
        pool: a.pool,
        pool_state: a.state,
        verdict: Verdict::Eligible,
    })
}

fn fallback_rule(req_pool: &str, f: &Teammate, view: &QuotaView) -> Option<ExclusionReason> {
    let f_model = f.model.as_deref().unwrap_or_default();
    let f_pool = view.pool_for_model(f.agent.as_str(), f_model);
    if !f.offered {
        Some(ExclusionReason::NotOffered)
    } else if Roster::is_routable(f).is_err() {
        Some(ExclusionReason::ReservedTier)
    } else if trains_on_input(f) {
        Some(ExclusionReason::TrainsOnInput)
    } else if req_pool == POOL_LOCAL && f.agent == HarnessKind::Pi && f_pool != POOL_LOCAL {
        Some(ExclusionReason::RemoteModel)
    } else {
        None
    }
}

fn verdict(reason: Option<ExclusionReason>) -> Verdict {
    reason.map_or(Verdict::Eligible, Verdict::Excluded)
}

pub fn eligible_fallbacks(req: &Teammate, roster: &Roster, view: &QuotaView) -> Vec<EligibleEntry> {
    let req_pool =
        view.pool_for_model(req.agent.as_str(), req.model.as_deref().unwrap_or_default());
    let mut out = Vec::new();
    if let Some(mut e) = entry(req, view, None) {
        e.verdict = verdict(
            Roster::is_spawnable(req)
                .is_err()
                .then_some(ExclusionReason::ReservedTier),
        );
        out.push(e);
    }
    for (i, name) in req.fallbacks.iter().enumerate() {
        let index = Some(i as u32);
        match roster.get(name) {
            Some(f) => {
                if let Some(mut e) = entry(f, view, index) {
                    e.verdict = verdict(fallback_rule(req_pool, f, view));
                    out.push(e);
                }
            }
            None => {
                let Ok(teammate) = TeammateName::new(name.as_str()) else {
                    continue;
                };
                out.push(EligibleEntry {
                    teammate,
                    harness: HarnessKind::None,
                    model: None,
                    effort: None,
                    fallback_index: index,
                    pool: POOL_UNKNOWN.to_string(),
                    pool_state: State::Unknown,
                    verdict: Verdict::Excluded(ExclusionReason::NotInRoster),
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reason_has_its_serde_name() {
        let names = [
            ExclusionReason::NotInRoster,
            ExclusionReason::NotOffered,
            ExclusionReason::ReservedTier,
            ExclusionReason::TrainsOnInput,
            ExclusionReason::RemoteModel,
        ];
        assert_eq!(names.len(), NAMES.len());
        for r in names {
            let json = serde_json::to_string(&r).unwrap();
            assert_eq!(r.as_str(), json.trim_matches('"'));
        }
    }
}
