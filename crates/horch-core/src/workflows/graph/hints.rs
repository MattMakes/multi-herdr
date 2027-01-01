use std::collections::{BTreeMap, BTreeSet};

use super::{Graph, Node, Problem};
use crate::skill_graph::schema::{SkillEdge, SkillEdgeType};
use crate::taskledger::map::skill_logic;
use crate::workflows::validate::Surroundings;

type Links = BTreeMap<String, Vec<SkillEdge>>;

impl Graph {
    pub fn hints(&self, around: &Surroundings) -> Vec<Problem> {
        let original = self.original();
        let is_chosen_here = |node: &&Node| {
            let mut originals = original.iter();
            !originals.any(|original| self.has_the_skills_of_its_phase(node, original))
        };
        let chosen: Vec<&Node> = self.nodes.iter().filter(is_chosen_here).collect();
        let links: Links = self
            .nodes
            .iter()
            .flat_map(Node::all_skills)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter_map(|id| {
                let logic = skill_logic(around.skills, &id)?;
                Some((id, logic.skill_links))
            })
            .collect();
        let mut found = match &original {
            Some(original) => self.hints_of_a_copy(original, around),
            None => Vec::new(),
        };
        found.extend(self.hints_of_the_choices(around));
        found.extend(self.absent_needs(&chosen, &links));
        found.extend(self.conflicts(&chosen, &links));
        found
    }

    fn absent_needs(&self, chosen: &[&Node], links: &Links) -> Vec<Problem> {
        let mut found = Vec::new();
        for node in chosen {
            let mut there = self.skills_before(&node.id);
            there.extend(node.all_skills());
            for skill in node.all_skills() {
                let needs = links.get(&skill).into_iter().flatten();
                let absent = needs
                    .filter(|link| link.edge_type == SkillEdgeType::DependsOn)
                    .filter(|link| !there.contains(&link.target));
                found.extend(absent.map(|link| {
                    let text = format!("{skill} needs {} before it: {}", link.target, link.reason);
                    Problem::of_node(&node.id, text)
                }));
            }
        }
        found
    }

    fn skills_before(&self, id: &str) -> BTreeSet<String> {
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut left: Vec<&str> = self.links_into(id);
        while let Some(id) = left.pop() {
            if seen.insert(id) {
                left.extend(self.links_into(id));
            }
        }
        let nodes = self.nodes.iter().filter(|n| seen.contains(n.id.as_str()));
        nodes.flat_map(Node::all_skills).collect()
    }

    fn conflicts(&self, chosen: &[&Node], links: &Links) -> Vec<Problem> {
        let chosen: BTreeSet<String> = chosen.iter().flat_map(|n| n.all_skills()).collect();
        let mut told = BTreeSet::new();
        let mut found = Vec::new();
        let uses = |node: &Node| {
            let id = node.id.clone();
            node.all_skills()
                .into_iter()
                .map(move |skill| (id.clone(), skill))
        };
        for (node, skill) in self.nodes.iter().flat_map(uses) {
            let conflicts = links.get(&skill).into_iter().flatten();
            for link in conflicts.filter(|l| l.edge_type == SkillEdgeType::ConflictsWith) {
                let target = &link.target;
                let is_chosen = chosen.contains(&skill) || chosen.contains(target);
                let pair = BTreeSet::from([skill.clone(), target.clone()]);
                if is_chosen && links.contains_key(target) && told.insert(pair) {
                    let text = format!("{skill} conflicts with {target}: {}", link.reason);
                    found.push(Problem::of_node(&node, text));
                }
            }
        }
        found
    }
}
