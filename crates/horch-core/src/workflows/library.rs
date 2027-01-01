use std::collections::BTreeSet;

use serde::Serialize;
use serde_json::{json, Map, Value};

use super::catalog::{LoadError, WorkflowCatalog};
use super::graph::{fallback_of, not_proven, Graph, Problem};
use super::named::{copy_name, NamedWorkflows, StoreError, Stored};
use super::schema::{Phase, Workflow};
use super::share;
use super::validate::{self, Surroundings};
use crate::harness::HarnessKind;
use crate::roster::Roster;
use crate::routing::runs_on::{options, HarnessOption, ThisComputer};
use crate::skills::SkillCatalog;
use crate::taskledger::tasks::approval::{Approval, ShownApprovals};

pub const BUILT_IN: &str = "built-in";
pub const YOURS: &str = "yours";
const KEYS_TO_READ: [&str; 7] = [
    "title",
    "goal",
    "rule",
    "done_when",
    "gate",
    "review",
    "when",
];

pub struct Library {
    pub built_in: WorkflowCatalog,
    pub named: NamedWorkflows,
    pub skills: SkillCatalog,
    pub roster: Roster,
    pub computer: ThisComputer,
}

#[derive(Debug, Clone, Serialize)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub description: String,
    pub source: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fork_of: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub not_fired: bool,
    pub nodes: usize,
    pub skills: BTreeSet<String>,
    pub teammates: BTreeSet<String>,
    pub problems: usize,
    pub revision: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Detail {
    pub source: &'static str,
    pub revision: String,
    pub graph: Option<Value>,
    pub problems: Vec<Problem>,
    pub hints: Vec<Problem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SavedGraph {
    pub id: String,
    pub revision: String,
    pub problems: Vec<Problem>,
    pub hints: Vec<Problem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SavedBy {
    Operator,
    FleetPane,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareFile {
    pub name: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportCheck {
    pub graph: Value,
    pub problems: Vec<Problem>,
    pub hints: Vec<Problem>,
    pub suggested_name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Choices {
    pub teammate: String,
    pub default: DefaultSeat,
    pub fallback: String,
    pub harnesses: Vec<HarnessOption>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DefaultSeat {
    pub harness: HarnessKind,
    pub model: Option<String>,
    pub effort: Option<String>,
}

impl Library {
    pub fn choices(&self, name: &str) -> Result<Choices, StoreError> {
        let absent = || StoreError::NoTeammate {
            name: name.to_string(),
        };
        let teammate = self.roster.get(name).ok_or_else(absent)?;
        Ok(Choices {
            teammate: teammate.name.clone(),
            default: DefaultSeat {
                harness: teammate.agent,
                model: teammate.model.clone(),
                effort: teammate.effort.clone(),
            },
            fallback: fallback_of(&teammate.name, &[], &self.around()),
            harnesses: options(&self.roster, teammate, &self.computer),
        })
    }

    pub fn around(&self) -> Surroundings<'_> {
        Surroundings {
            roster: &self.roster,
            skills: &self.skills,
            computer: &self.computer,
        }
    }

    pub fn is_built_in(&self, id: &str) -> bool {
        self.built_in.ids().iter().any(|known| known == id)
    }

    pub fn detail(&self, id: &str) -> Result<Detail, StoreError> {
        if self.is_built_in(id) {
            let workflow = self.built_in.load(id)?;
            return Ok(Detail {
                source: BUILT_IN,
                revision: self.built_in.revision(id)?,
                graph: Some(graph_of_a_built_in(&workflow)),
                problems: self.problems_of_a_built_in(id),
                hints: match workflow.not_fired {
                    true => vec![Problem::of_graph(not_proven(id))],
                    false => Vec::new(),
                },
            });
        }
        let stored = self.named.read(id)?;
        let graph = stored.readable_graph();
        Ok(Detail {
            source: YOURS,
            problems: stored.problems(&self.around()),
            hints: self.hints(graph.as_ref()),
            graph: graph.as_ref().map(graph_to_read),
            revision: stored.revision,
        })
    }

    pub fn shown_approvals(&self) -> Result<ShownApprovals, StoreError> {
        let mut shown = ShownApprovals::default();
        for stored in self.named.list()? {
            let Ok(graph) = &stored.graph else { continue };
            let approvals = graph.approvals(&self.around()).into_iter();
            let of_the_ledger = approvals.map(|approved| Approval {
                persona: approved.teammate,
                model: approved.model,
            });
            shown.add(&stored.id, of_the_ledger);
        }
        Ok(shown)
    }

    pub fn row(&self, stored: &Stored) -> Row {
        let graph = stored.readable_graph().unwrap_or_default();
        Row {
            source: YOURS,
            not_fired: graph.original().is_some_and(|w| w.not_fired),
            name: stored.label().to_string(),
            nodes: graph.nodes.len(),
            skills: graph.nodes.iter().flat_map(|n| n.all_skills()).collect(),
            teammates: graph.nodes.iter().flat_map(|n| n.all_teammates()).collect(),
            description: graph.description,
            fork_of: graph.fork_of,
            problems: stored.problems(&self.around()).len(),
            revision: stored.revision.clone(),
            id: stored.id.clone(),
        }
    }

    pub fn row_of_a_built_in(&self, workflow: &Workflow) -> Result<Row, StoreError> {
        let phases = &workflow.phases;
        Ok(Row {
            id: workflow.id.clone(),
            name: workflow.title.clone(),
            description: workflow.intent.clone(),
            source: BUILT_IN,
            fork_of: None,
            not_fired: workflow.not_fired,
            nodes: phases.len(),
            skills: phases.iter().flat_map(|p| p.skills.clone()).collect(),
            teammates: phases.iter().map(|p| p.teammate.primary.clone()).collect(),
            problems: self.problems_of_a_built_in(&workflow.id).len(),
            revision: self.built_in.revision(&workflow.id)?,
        })
    }

    pub fn copy(&self, from: &str, name: &str) -> Result<SavedGraph, StoreError> {
        self.save_without_approvals(self.graph_to_copy(from, name)?)
    }

    pub fn export(&self, id: &str) -> Result<ShareFile, StoreError> {
        if !self.is_built_in(id) {
            let stored = self.named.read(id)?;
            stored.graph?;
            return Ok(ShareFile {
                name: share::file_name(id),
                text: stored.text,
            });
        }
        let title = self.built_in.load(id)?.title;
        let graph = self.graph_to_copy(id, &copy_name(&title, 1))?;
        Ok(ShareFile {
            name: share::file_name(&graph.id),
            text: graph.written()?,
        })
    }

    pub fn check_import(&self, text: &str) -> Result<ImportCheck, StoreError> {
        let mut graph = share::read(text, None)?;
        let mut hints = graph.take_approvals(&self.around());
        hints.extend(self.hints(Some(&graph)));
        Ok(ImportCheck {
            problems: graph.problems(&self.around()),
            hints,
            suggested_name: self.named.free_name(&graph.name)?,
            graph: graph_to_read(&graph),
        })
    }

    pub fn import(&self, text: &str, name: &str) -> Result<SavedGraph, StoreError> {
        self.save_without_approvals(share::read(text, Some(name))?)
    }

    fn save_without_approvals(&self, mut graph: Graph) -> Result<SavedGraph, StoreError> {
        let mut hints = graph.take_approvals(&self.around());
        let saved = self.save(graph, None, SavedBy::FleetPane)?;
        hints.extend(saved.hints);
        Ok(SavedGraph { hints, ..saved })
    }

    fn require_no_new_approval(
        &self,
        graph: &Graph,
        revision: Option<&str>,
    ) -> Result<(), StoreError> {
        let around = self.around();
        let mut new = graph.approvals(&around);
        if !new.is_empty() && revision.is_some() {
            let stored = self.named.read(&graph.id)?.readable_graph();
            let old = stored.map(|stored| stored.approvals(&around));
            new.retain(|approved| !old.iter().flatten().any(|known| known == approved));
        }
        let nodes: BTreeSet<String> = new.into_iter().map(|approved| approved.node).collect();
        match nodes.is_empty() {
            true => Ok(()),
            false => Err(StoreError::NotApprovedByTheOperator {
                nodes: nodes.into_iter().collect(),
            }),
        }
    }

    pub fn save(
        &self,
        graph: Graph,
        revision: Option<&str>,
        by: SavedBy,
    ) -> Result<SavedGraph, StoreError> {
        if by == SavedBy::FleetPane {
            self.require_no_new_approval(&graph, revision)?;
        }
        let problems = graph.problems(&self.around());
        let hints = self.hints(Some(&graph));
        let saved = match revision {
            Some(revision) => self.named.replace(&graph, revision)?,
            None => self.named.create(graph)?,
        };
        Ok(SavedGraph {
            id: saved.id,
            revision: saved.revision,
            problems,
            hints,
        })
    }

    fn graph_to_copy(&self, from: &str, name: &str) -> Result<Graph, StoreError> {
        if self.is_built_in(from) {
            let workflow = self.built_in.load(from)?;
            let revision = self.built_in.revision(from)?;
            return Ok(Graph::copy_of(&workflow, revision, name));
        }
        Ok(Graph {
            name: name.to_string(),
            ..self.named.read(from)?.graph?
        })
    }

    fn hints(&self, graph: Option<&Graph>) -> Vec<Problem> {
        graph.map_or(Vec::new(), |graph| graph.hints(&self.around()))
    }

    fn problems_of_a_built_in(&self, id: &str) -> Vec<Problem> {
        validate::check(&self.built_in, id, &self.around())
            .into_iter()
            .map(|problem| Problem {
                node: problem.at.strip_prefix("phase ").map(str::to_string),
                text: problem.text,
            })
            .collect()
    }
}

impl From<LoadError> for StoreError {
    fn from(source: LoadError) -> Self {
        StoreError::BuiltIn { source }
    }
}

fn graph_to_read(graph: &Graph) -> Value {
    let original = graph.original();
    let mut value = json!(graph);
    let nodes = value["nodes"].as_array_mut().into_iter().flatten();
    for (node, shown) in graph.nodes.iter().zip(nodes) {
        let mut phases = original.iter().flat_map(|w| &w.phases);
        let phase = phases.find(|p| node.phase.as_ref() == Some(&p.id));
        if node
            .team
            .as_ref()
            .is_some_and(|team| team.is_reports_only())
        {
            shown["reports_only"] = json!(true);
        }
        if let (Some(phase), Some(shown)) = (phase, shown.as_object_mut()) {
            shown.insert("skills".into(), json!(node.all_skills()));
            shown.extend(text_of(phase));
        }
    }
    value
}

fn graph_of_a_built_in(workflow: &Workflow) -> Value {
    let node = |phase: &Phase| {
        let mut shown = text_of(phase);
        shown.insert("id".into(), json!(phase.id));
        shown.insert("phase".into(), json!(phase.id));
        shown.insert("skill".into(), json!(phase.skills.first()));
        shown.insert("skills".into(), json!(phase.skills));
        shown.insert("teammate".into(), json!(phase.teammate.primary));
        shown.insert("instructions".into(), json!(phase.goal));
        shown
    };
    let links = |phase: &Phase| {
        let link = |earlier: &String| json!({ "from": earlier, "to": phase.id });
        phase.after.iter().map(link).collect::<Vec<_>>()
    };
    json!({
        "version": workflow.version,
        "id": workflow.id,
        "name": workflow.title,
        "description": workflow.intent,
        "nodes": workflow.phases.iter().map(node).collect::<Vec<_>>(),
        "edges": workflow.phases.iter().flat_map(links).collect::<Vec<_>>(),
    })
}

fn text_of(phase: &Phase) -> Map<String, Value> {
    let Value::Object(mut keys) = json!(phase) else {
        return Map::new();
    };
    keys.retain(|key, _| KEYS_TO_READ.contains(&key.as_str()));
    keys
}

#[cfg(test)]
mod tests;
