use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::error::Category;

use super::flow::sorted_ids;
use super::schema::FORMAT_VERSION;
use super::text::slug;

mod compile;
mod copy;
mod hints;
pub use copy::{not_proven, NOT_PROVEN};
#[cfg(test)]
pub(super) mod tests;

pub const MAX_NODES: usize = 60;
pub const MAX_EDGES: usize = 400;
pub const MAX_NAME: usize = 80;
pub const MAX_DESCRIPTION: usize = 500;
pub const MAX_INSTRUCTIONS: usize = 4_000;
pub const MAX_SKILLS: usize = 3;
const MAX_PART: usize = 100;
const MAX_REVISION: usize = 64;
const TEXT_IN_A_NODE: usize = MAX_INSTRUCTIONS + (3 + MAX_SKILLS) * MAX_PART;
const MAX_TEXT: usize = MAX_NAME + MAX_DESCRIPTION + MAX_NODES * TEXT_IN_A_NODE;
const BYTES_OF_A_CHARACTER: usize = 4;
const FRAME_OF_AN_ENTRY: usize = 512;
pub const MAX_FILE_BYTES: usize =
    MAX_TEXT * BYTES_OF_A_CHARACTER + (1 + MAX_NODES + MAX_EDGES) * FRAME_OF_AN_ENTRY;
pub(super) const ID_FORM: &str =
    "1 to 63 lowercase letters, digits or dashes, with no 'wf-' at the start";
pub(super) const MAX_ID: usize = 63;
const MAX_NODE_ID: usize = 32;
const BUILT_IN_PREFIX: &str = "wf-";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Graph {
    pub version: u32,
    pub id: String,
    pub name: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fork_of: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fork_revision: Option<String>,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    pub skill: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<String>,
    pub teammate: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub instructions: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
}

impl Node {
    pub fn all_skills(&self) -> Vec<String> {
        match self.skills.is_empty() {
            true => vec![self.skill.clone()],
            false => self.skills.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edge {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    pub node: Option<String>,
    pub text: String,
}

impl Problem {
    pub(super) fn of_graph(text: impl Into<String>) -> Problem {
        Problem {
            node: None,
            text: text.into(),
        }
    }

    fn of_node(node: &str, text: impl Into<String>) -> Problem {
        Problem {
            node: Some(node.to_string()),
            text: text.into(),
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.node {
            Some(node) => write!(f, "node {node}: {}", self.text),
            None => f.write_str(&self.text),
        }
    }
}

#[derive(Debug)]
pub enum GraphError {
    Syntax { source: serde_json::Error },
    Refused { problems: Vec<Problem> },
}

impl GraphError {
    pub fn problems(&self) -> Vec<Problem> {
        match self {
            GraphError::Syntax { source } => vec![Problem::of_graph(syntax_text(source))],
            GraphError::Refused { problems } => problems.clone(),
        }
    }
}

impl fmt::Display for GraphError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let texts: Vec<String> = self.problems().iter().map(ToString::to_string).collect();
        f.write_str(&texts.join("; "))
    }
}

impl std::error::Error for GraphError {}

fn syntax_text(source: &serde_json::Error) -> String {
    match source.classify() {
        Category::Data => format!("{source}: correct the file at this place"),
        _ => format!("the text is not complete JSON: {source}"),
    }
}

pub(super) fn id_of(name: &str) -> String {
    let mut id = slug(name);
    id.truncate(MAX_ID);
    id.trim_end_matches('-').to_string()
}

pub fn is_id(id: &str) -> bool {
    id.len() <= MAX_ID
        && id.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !id.starts_with(BUILT_IN_PREFIX)
}

impl Graph {
    pub fn parse(text: &str) -> Result<Graph, GraphError> {
        let graph: Graph =
            serde_json::from_str(text).map_err(|source| GraphError::Syntax { source })?;
        graph.require_form()?;
        Ok(graph)
    }

    pub(super) fn written(&self) -> Result<String, GraphError> {
        let mut graph = self.clone();
        for node in graph.nodes.iter_mut().filter(|n| n.skills.len() == 1) {
            node.skills.clear();
        }
        let text = serde_json::to_string_pretty(&graph);
        Ok(text.map_err(|source| GraphError::Syntax { source })? + "\n")
    }

    pub fn require_form(&self) -> Result<(), GraphError> {
        let mut problems = self.head_problems();
        problems.extend(self.node_problems());
        problems.extend(self.edge_problems());
        if problems.is_empty() {
            problems.extend(self.cycle_problem());
        }
        match problems.is_empty() {
            true => Ok(()),
            false => Err(GraphError::Refused { problems }),
        }
    }

    fn head_problems(&self) -> Vec<Problem> {
        let mut texts = Vec::new();
        if self.version != FORMAT_VERSION {
            texts.push(format!(
                "version {} is unknown; this horch reads version {FORMAT_VERSION}",
                self.version
            ));
        }
        texts.extend(self.id_problem());
        texts.extend(text_problem("name", &self.name, MAX_NAME, &[]));
        if self.name.trim().is_empty() {
            texts.push("the workflow has no name".into());
        }
        texts.extend(text_problem(
            "description",
            &self.description,
            MAX_DESCRIPTION,
            &['\n'],
        ));
        texts.extend(self.copy_problem());
        if !(1..=MAX_NODES).contains(&self.nodes.len()) {
            let count = self.nodes.len();
            texts.push(format!(
                "a workflow has 1 to {MAX_NODES} nodes, and this one has {count}"
            ));
        }
        if self.edges.len() > MAX_EDGES {
            let count = self.edges.len();
            texts.push(format!(
                "a workflow has at most {MAX_EDGES} links, and this one has {count}"
            ));
        }
        texts.into_iter().map(Problem::of_graph).collect()
    }

    fn id_problem(&self) -> Option<String> {
        (!is_id(&self.id)).then(|| {
            let id = self.id.escape_debug();
            format!("the id '{id}' is not {ID_FORM}")
        })
    }

    fn node_problems(&self) -> Vec<Problem> {
        let mut seen = BTreeSet::new();
        let mut found = Vec::new();
        for node in &self.nodes {
            let mut add = |text: String| found.push(Problem::of_node(&node.id, text));
            if !is_node_id(&node.id) {
                add(format!(
                    "its id is not 1 to {MAX_NODE_ID} lowercase letters, digits or _"
                ));
            }
            if !seen.insert(&node.id) {
                add("its id is there 2 times".into());
            }
            form_of_node(node).into_iter().for_each(add);
        }
        found.extend(self.repeated_phases());
        found
    }

    fn copy_problem(&self) -> Option<String> {
        let Some(original) = &self.fork_of else {
            return self
                .fork_revision
                .is_some()
                .then(|| "it has a fork_revision and no fork_of: remove the fork_revision".into());
        };
        let revision = self.fork_revision.as_deref().unwrap_or_default();
        text_problem("fork_of", original, MAX_PART, &[])
            .or_else(|| text_problem("fork_revision", revision, MAX_REVISION, &[]))
    }

    fn repeated_phases(&self) -> Vec<Problem> {
        let mut seen = BTreeSet::new();
        let mut found = Vec::new();
        for node in &self.nodes {
            let Some(phase) = &node.phase else { continue };
            if self.fork_of.is_none() {
                let text = "it has a phase, and the workflow has no fork_of: remove the phase";
                found.push(Problem::of_node(&node.id, text));
            } else if !seen.insert(phase) {
                let phase = phase.escape_debug();
                let text = format!("another node is the phase '{phase}' too: delete 1 of them");
                found.push(Problem::of_node(&node.id, text));
            }
        }
        found
    }

    fn edge_problems(&self) -> Vec<Problem> {
        let ids: BTreeSet<&str> = self.nodes.iter().map(|n| n.id.as_str()).collect();
        let mut seen = BTreeSet::new();
        let mut found = Vec::new();
        for edge in &self.edges {
            let Edge { from, to } = edge;
            let link = format!("the link {} -> {}", from.escape_debug(), to.escape_debug());
            let unknown = [from, to].into_iter().find(|id| !ids.contains(id.as_str()));
            if let Some(id) = unknown {
                let id = id.escape_debug();
                found.push(Problem::of_graph(format!(
                    "{link} names '{id}', which is not a node"
                )));
            } else if from == to {
                found.push(Problem::of_node(from, "it has a link to itself"));
            } else if !seen.insert(edge) {
                found.push(Problem::of_graph(format!("{link} is there 2 times")));
            }
        }
        found
    }

    fn cycle_problem(&self) -> Option<Problem> {
        let cycle = self.order().err()?;
        let first = cycle.first()?;
        let text = format!(
            "these nodes wait for each other: {}. Remove 1 link of the circle",
            cycle.join(" -> ")
        );
        Some(Problem::of_node(first, text))
    }

    fn links_into(&self, id: &str) -> Vec<&str> {
        let is_into = |edge: &&Edge| edge.to == id;
        let edges = self.edges.iter().filter(is_into);
        edges.map(|e| e.from.as_str()).collect()
    }

    fn order(&self) -> Result<Vec<&Node>, Vec<String>> {
        let steps: Vec<(&str, Vec<&str>)> = self
            .nodes
            .iter()
            .map(|node| (node.id.as_str(), self.links_into(&node.id)))
            .collect();
        let order = sorted_ids(&steps).map_err(|cycle| cycle.0)?;
        Ok(order.into_iter().map(|at| &self.nodes[at]).collect())
    }
}

fn is_node_id(id: &str) -> bool {
    (1..=MAX_NODE_ID).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn form_of_node(node: &Node) -> Vec<String> {
    let parts = node.skills.iter().map(|skill| ("name of a skill", skill));
    let mut texts: Vec<String> = [("skill", &node.skill), ("teammate", &node.teammate)]
        .into_iter()
        .chain(node.phase.iter().map(|phase| ("phase", phase)))
        .chain(parts)
        .filter_map(|(what, text)| text_problem(what, text, MAX_PART, &[]))
        .collect();
    let instructions = &node.instructions;
    texts.extend(text_problem(
        "text of the instructions",
        instructions,
        MAX_INSTRUCTIONS,
        &['\n', '\t'],
    ));
    if node.skills.len() > MAX_SKILLS {
        let count = node.skills.len();
        texts.push(format!("it has {count} skills; the limit is {MAX_SKILLS}"));
    }
    if node
        .skills
        .first()
        .is_some_and(|first| *first != node.skill)
    {
        texts.push("skill is not the first item of skills: write the same skill in both".into());
    }
    if node.x.is_some() != node.y.is_some() {
        texts.push("it has only 1 of x and y: give both or none".into());
    }
    texts
}

fn text_problem(what: &str, text: &str, limit: usize, allowed: &[char]) -> Option<String> {
    let count = text.chars().count();
    if count > limit {
        return Some(format!(
            "the {what} has {count} characters; the limit is {limit}"
        ));
    }
    let is_refused = |c: char| c.is_control() && !allowed.contains(&c);
    text.contains(is_refused)
        .then(|| format!("the {what} has a control character"))
}
