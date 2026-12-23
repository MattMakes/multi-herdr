use std::collections::BTreeSet;

use crate::roster::offer::pattern_problem;
use crate::roster::{Roster, Teammate, FLEET_ORCHESTRATORS, ORCHESTRATOR_ONLY_SKILLS};
use crate::skill_graph::graph::TeammateNode;
use crate::skill_graph::{Category, LinkType, SkillGraph};
use crate::skills::catalog::CatalogSource;
use crate::skills::SkillCatalog;

pub(super) fn skill_links_rules(t: &Teammate) -> Vec<String> {
    let who = &t.name;
    let no_skills = t.agent.capabilities().skill_exposure == crate::harness::SkillExposure::None;
    let mut problems = Vec::new();
    for (skill, link) in &t.skill_links {
        if link.when.is_empty() {
            problems.push(format!(
                "{who}: skill_links '{skill}' has no when predicate"
            ));
        }
        if no_skills && link.body_source.is_none() {
            problems.push(format!(
                "{who}: skill_links '{skill}' needs body_source, because {} loads no skills",
                t.agent
            ));
        }
    }
    problems
}

const MAX_CATEGORIES: usize = 2;

pub(super) fn category_rules(t: &Teammate) -> Vec<String> {
    let who = &t.name;
    if t.generic {
        return match t.categories.is_empty() {
            true => Vec::new(),
            false => vec![format!(
                "{who}: a generic teammate takes no categories; delete the categories line"
            )],
        };
    }
    let mut problems = Vec::new();
    if t.categories.is_empty() {
        problems.push(format!(
            "{who}: categories is empty; a teammate that is not generic needs 1 or {MAX_CATEGORIES}"
        ));
    }
    if t.categories.len() > MAX_CATEGORIES {
        problems.push(format!(
            "{who}: categories has {} values; a teammate holds at most {MAX_CATEGORIES}",
            t.categories.len()
        ));
    }
    let mut seen = BTreeSet::new();
    for category in &t.categories {
        if !seen.insert(*category) {
            problems.push(format!("{who}: categories names {category} twice"));
        }
    }
    problems
}

pub(super) fn category_coverage_problems(roster: &Roster) -> Vec<String> {
    let held: BTreeSet<Category> = roster
        .teammates
        .values()
        .filter(|t| t.offered || !t.generic)
        .flat_map(|t| t.categories.iter().copied())
        .collect();
    Category::ALL
        .into_iter()
        .filter(|c| *c != Category::General && !held.contains(c))
        .map(|c| {
            format!("category {c} has no offered or non-generic teammate; label 1 in teammates/")
        })
        .collect()
}

pub(super) fn coverage_problems(graph: &SkillGraph, catalog: &SkillCatalog) -> Vec<String> {
    let linked: BTreeSet<&str> = graph
        .links
        .iter()
        .filter(|l| l.link_type != LinkType::Blocks)
        .map(|l| l.skill.as_str())
        .collect();
    catalog
        .entries()
        .filter(|e| {
            matches!(
                e.source,
                CatalogSource::Bundled | CatalogSource::Operator { .. }
            )
        })
        .map(|e| e.id.as_str())
        .filter(|id| !linked.contains(id))
        .map(|id| {
            format!(
                "skill '{id}' has no teammate link; name it in a teammate's skills, \
                 available_skills or skills_when, or in skill_links with body_source \
                 (disabled_skills does not count)"
            )
        })
        .collect()
}

pub(super) fn teammate_link_problems(
    graph: &SkillGraph,
    node: &TeammateNode,
    catalog: &SkillCatalog,
) -> Vec<String> {
    let who = &node.name;
    let activated: BTreeSet<&str> = graph
        .links_of(who)
        .filter(|l| !matches!(l.link_type, LinkType::BodyRef | LinkType::Blocks))
        .map(|l| l.skill.as_str())
        .collect();
    node.skill_links
        .iter()
        .filter_map(|(skill, spec)| {
            if catalog.lookup(skill).is_none() {
                Some(format!(
                    "{who}: skill_links names '{skill}', which is not a catalog skill"
                ))
            } else if spec.body_source.is_none() && !activated.contains(skill.as_str()) {
                Some(format!(
                    "{who}: skill_links '{skill}' is not activated by skills, available_skills, \
                     phase or skills_when; add body_source"
                ))
            } else {
                None
            }
        })
        .collect()
}

pub(super) fn skills_when_pattern_problems(
    who: &str,
    (pattern, skills): (&str, &[String]),
    catalog: Option<&SkillCatalog>,
    t: &Teammate,
) -> Vec<String> {
    let mut problems = Vec::new();
    if let Some(problem) = pattern_problem(pattern) {
        problems.push(format!("{who}: skills_when pattern '{pattern}' {problem}"));
    }
    if skills.is_empty() {
        problems.push(format!("{who}: skills_when '{pattern}' names no skill"));
    }
    for name in skills {
        problems.extend(skill_name_problems(who, pattern, name, catalog, t));
    }
    problems
}

fn is_disabled_skill(t: &Teammate, name: &str) -> bool {
    t.disabled_skills
        .iter()
        .any(|d| d == name || *d == format!("horch:{name}"))
}

fn skill_name_problems(
    who: &str,
    pattern: &str,
    name: &str,
    catalog: Option<&SkillCatalog>,
    t: &Teammate,
) -> Vec<String> {
    let mut problems = Vec::new();
    if catalog.is_some_and(|c| c.lookup(name).is_none()) {
        problems.push(format!(
            "{who}: skills_when '{pattern}' names unknown skill '{name}'"
        ));
    }
    if t.skills.iter().any(|s| s == name) {
        problems.push(format!(
            "{who}: '{name}' is both in skills and in skills_when '{pattern}'"
        ));
    }
    if is_disabled_skill(t, name) {
        problems.push(format!(
            "{who}: '{name}' is both in skills_when '{pattern}' and in \
             disabled_skills"
        ));
    }
    if !FLEET_ORCHESTRATORS.contains(&who) && ORCHESTRATOR_ONLY_SKILLS.contains(&name) {
        problems.push(format!(
            "{who}: skill '{name}' belongs to the orchestrator only"
        ));
    }
    problems
}

#[cfg(test)]
mod tests;
