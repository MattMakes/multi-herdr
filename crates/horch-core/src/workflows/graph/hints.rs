use std::collections::{BTreeMap, BTreeSet};

use super::{Graph, Problem};
use crate::skill_graph::schema::{SkillEdge, SkillEdgeType};
use crate::skills::SkillCatalog;
use crate::taskledger::map::skill_logic;

impl Graph {
    pub fn hints(&self, skills: &SkillCatalog) -> Vec<Problem> {
        let links: BTreeMap<&str, Vec<SkillEdge>> = self
            .nodes
            .iter()
            .map(|node| node.skill.as_str())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter_map(|id| Some((id, skill_logic(skills, id)?.skill_links)))
            .collect();
        let mut found = self.absent_needs(&links);
        found.extend(self.conflicts(&links));
        found
    }

    fn absent_needs(&self, links: &BTreeMap<&str, Vec<SkillEdge>>) -> Vec<Problem> {
        let mut found = Vec::new();
        for node in &self.nodes {
            let earlier = self.skills_before(&node.id);
            let needs = links.get(node.skill.as_str()).into_iter().flatten();
            let absent = needs
                .filter(|link| link.edge_type == SkillEdgeType::DependsOn)
                .filter(|link| !earlier.contains(link.target.as_str()));
            found.extend(absent.map(|link| {
                let text = format!(
                    "{} needs {} before it: {}",
                    node.skill, link.target, link.reason
                );
                Problem::of_node(&node.id, text)
            }));
        }
        found
    }

    fn skills_before(&self, id: &str) -> BTreeSet<&str> {
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut left: Vec<&str> = self.links_into(id);
        while let Some(id) = left.pop() {
            if seen.insert(id) {
                left.extend(self.links_into(id));
            }
        }
        let nodes = self.nodes.iter().filter(|n| seen.contains(n.id.as_str()));
        nodes.map(|n| n.skill.as_str()).collect()
    }

    fn conflicts(&self, links: &BTreeMap<&str, Vec<SkillEdge>>) -> Vec<Problem> {
        let mut told = BTreeSet::new();
        let mut found = Vec::new();
        for node in &self.nodes {
            let skill = node.skill.as_str();
            let conflicts = links.get(skill).into_iter().flatten();
            for link in conflicts.filter(|l| l.edge_type == SkillEdgeType::ConflictsWith) {
                let target = link.target.as_str();
                let pair = (skill.min(target), skill.max(target));
                if links.contains_key(target) && told.insert(pair) {
                    let text = format!("{skill} conflicts with {target}: {}", link.reason);
                    found.push(Problem::of_node(&node.id, text));
                }
            }
        }
        found
    }
}
