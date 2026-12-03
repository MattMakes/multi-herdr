use std::collections::BTreeSet;

use anyhow::{bail, Result};

use super::catalog::SkillCatalog;
use crate::harness::SkillExposure;
use crate::roster::{Phase, Teammate};

pub(crate) fn phase_skills(phase: Phase) -> &'static [&'static str] {
    match phase {
        Phase::Research => &["brainstorm", "research-codebase", "trace", "handoff"],
        Phase::Plan => &["create-plan", "pre-flight", "handoff"],
        Phase::Implementation => &["execute", "tdd", "debug", "check", "handoff"],
        Phase::Validation => &[
            "check",
            "code-analysis",
            "code-review",
            "security-review",
            "document",
            "handoff",
        ],
    }
}

pub(crate) fn phased_names(teammate: &Teammate, phase: Option<Phase>) -> BTreeSet<String> {
    phase
        .map(phase_skills)
        .unwrap_or_default()
        .iter()
        .filter(|name| !drops(teammate, name))
        .map(|name| (*name).to_owned())
        .collect()
}

pub(crate) fn dropped_name(name: &str) -> String {
    format!("horch:{name}")
}

fn drops(teammate: &Teammate, name: &str) -> bool {
    teammate.disabled_skills.contains(&dropped_name(name))
}

pub fn selected(teammate: &Teammate) -> Result<Vec<String>> {
    let catalog = SkillCatalog::bundled()?;
    let mut names: BTreeSet<String> = teammate.skills.iter().cloned().collect();
    names.extend(phased_names(teammate, teammate.phase));
    names.extend(teammate.available_skills.iter().cloned());
    check(teammate, &names, &catalog)?;
    Ok(names.into_iter().collect())
}

pub(crate) fn operator_names(teammate: &Teammate) -> impl Iterator<Item = &str> {
    teammate
        .operator_skills
        .iter()
        .flat_map(|o| o.names.iter().map(String::as_str))
}

pub(crate) fn check(
    teammate: &Teammate,
    names: &BTreeSet<String>,
    catalog: &SkillCatalog,
) -> Result<()> {
    for name in names {
        if catalog.lookup(name).is_none() {
            bail!(
                "teammate '{}': unknown bundled skill '{name}'",
                teammate.name
            );
        }
    }
    check_loadable(
        teammate,
        !names.is_empty() || teammate.operator_skills.is_some(),
    )
}

fn check_loadable(teammate: &Teammate, any: bool) -> Result<()> {
    let exposes = teammate.agent.capabilities().skill_exposure != SkillExposure::None;
    if any && (teammate.disable_skills || !exposes) {
        bail!(
            "teammate '{}': selected skills cannot load with disabled skills or no agent",
            teammate.name
        );
    }
    Ok(())
}
