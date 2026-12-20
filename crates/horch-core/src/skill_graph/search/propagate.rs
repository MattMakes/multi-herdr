use std::collections::BTreeMap;

use super::super::graph::SkillGraph;
use super::super::schema::{skill_node, SkillEdgeType};
use super::params::{DAMPING, REVERSE_DEPENDS_ON};
use super::{ScoreBreakdown, Scored, SkillHit};

pub(super) struct Arc {
    from: usize,
    to: usize,
    weight: f64,
    label: String,
}

pub(super) fn arcs_of(graph: &SkillGraph) -> Vec<Arc> {
    let at: BTreeMap<&str, usize> = graph
        .skills
        .keys()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();
    let mut keyed: BTreeMap<(String, String, String), f64> = BTreeMap::new();
    for (id, node) in &graph.skills {
        let Some(logic) = &node.logic else { continue };
        for edge in &logic.skill_links {
            if edge.target == *id || !graph.skills.contains_key(&edge.target) {
                continue;
            }
            for (from, to, weight, label) in edge_arcs(id, &edge.target, edge.edge_type) {
                keyed.insert((from.to_owned(), to.to_owned(), label), weight);
            }
        }
    }
    let mut degree: BTreeMap<String, usize> = BTreeMap::new();
    for (from, _, _) in keyed.keys() {
        *degree.entry(from.clone()).or_insert(0) += 1;
    }
    keyed
        .into_iter()
        .map(|((from, to, label), weight)| Arc {
            weight: weight / degree[&from] as f64,
            from: at[from.as_str()],
            to: at[to.as_str()],
            label,
        })
        .collect()
}

fn edge_arcs<'a>(
    a: &'a str,
    b: &'a str,
    edge: SkillEdgeType,
) -> Vec<(&'a str, &'a str, f64, String)> {
    match edge {
        SkillEdgeType::DependsOn => vec![
            (a, b, 1.0, format!("depends_on: needed by {a}")),
            (
                b,
                a,
                REVERSE_DEPENDS_ON,
                format!("depends_on: builds on {b}"),
            ),
        ],
        SkillEdgeType::Specializes => both_ways(a, b, "specializes", 1.0),
        SkillEdgeType::ComposesWith => both_ways(a, b, "composes_with", 1.0),
        SkillEdgeType::SimilarTo => both_ways(a, b, "similar_to", 1.0),
        SkillEdgeType::ConflictsWith => both_ways(a, b, "conflicts_with", -1.0),
    }
}

fn both_ways<'a>(
    a: &'a str,
    b: &'a str,
    name: &str,
    weight: f64,
) -> Vec<(&'a str, &'a str, f64, String)> {
    vec![
        (a, b, weight, format!("{name} link from {a}")),
        (b, a, weight, format!("{name} link from {b}")),
    ]
}

pub(super) struct Inflow {
    pub(super) label: String,
}

struct Strongest {
    amount: f64,
    arc: usize,
}

fn hop(arcs: &[Arc], mass: &[f64], factor: f64, inflow: &mut [Option<Strongest>]) -> Vec<f64> {
    let mut next = vec![0.0; mass.len()];
    for (at, arc) in arcs.iter().enumerate() {
        let source = mass[arc.from].max(0.0);
        if source == 0.0 {
            continue;
        }
        let amount = source * arc.weight;
        next[arc.to] += amount;
        let stronger = inflow[arc.to]
            .as_ref()
            .is_none_or(|i| (amount * factor).abs() > i.amount.abs());
        if stronger {
            inflow[arc.to] = Some(Strongest {
                amount: amount * factor,
                arc: at,
            });
        }
    }
    next
}

pub(super) fn propagate(arcs: &[Arc], scored: &mut BTreeMap<String, Scored>) {
    let seed: Vec<f64> = scored.values().map(|s| s.components.seed()).collect();
    let mut inflow: Vec<Option<Strongest>> = seed.iter().map(|_| None).collect();
    let first = hop(arcs, &seed, DAMPING, &mut inflow);
    let second = hop(arcs, &first, DAMPING * DAMPING, &mut inflow);
    for (at, s) in scored.values_mut().enumerate() {
        let cap = s.components.seed().max(0.0);
        s.components.graph =
            (DAMPING * first[at] + DAMPING * DAMPING * second[at]).clamp(-cap, cap);
        s.graph = inflow[at].take().map(|i| Inflow {
            label: arcs[i.arc].label.clone(),
        });
    }
}

fn prerequisites<'g>(graph: &'g SkillGraph, id: &str) -> Vec<&'g str> {
    graph
        .skills
        .get(id)
        .and_then(|n| n.logic.as_ref())
        .map(|logic| {
            logic
                .skill_links
                .iter()
                .filter(|e| e.edge_type == SkillEdgeType::DependsOn)
                .map(|e| e.target.as_str())
                .filter(|t| *t != id && graph.skills.contains_key(*t))
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn add_prerequisites(graph: &SkillGraph, hits: &mut Vec<SkillHit>, limit: usize) {
    let mut at = 0;
    while at < hits.len() && hits.len() < limit {
        let Some((parent, needed)) = graph
            .skills
            .get_key_value(&hits[at].id)
            .map(|(id, _)| (id.as_str(), prerequisites(graph, id)))
        else {
            at += 1;
            continue;
        };
        let share = DAMPING * hits[at].score / needed.len().max(1) as f64;
        for target in needed {
            if hits.len() < limit && hits.iter().all(|h| h.id != target) {
                hits.push(prerequisite_hit(target, parent, share));
            }
        }
        at += 1;
    }
}

fn prerequisite_hit(id: &str, parent: &str, share: f64) -> SkillHit {
    let components = ScoreBreakdown {
        graph: share,
        ..ScoreBreakdown::default()
    };
    SkillHit {
        node: skill_node(id),
        id: id.to_owned(),
        score: components.total(),
        components,
        reason: format!("prerequisite: depends_on: needed by {parent}"),
        matched: 0,
        key_match: false,
        key_matched: 0,
        link: None,
    }
}
