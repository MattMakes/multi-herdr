use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use anyhow::{anyhow, Context, Result};
use horch_core::digest::sha256_bytes;
use horch_core::roster::{Roster, Teammate};
use horch_core::skill_graph::search::{SearchRequest, Searcher};
use horch_core::skill_graph::{
    Category, Inputs, LinkType, SkillGraph, SkillsFrom, Strength, TeammatesFrom,
};
use horch_core::skills::SkillCatalog;
use horch_core::workflows::catalog::WorkflowCatalog;
use horch_core::workflows::graph::{is_id, Edge, Graph, Problem};
use horch_core::workflows::named::{NamedWorkflows, StoreError, Stored};
use horch_core::workflows::schema::{Phase, Workflow};
use horch_core::workflows::validate::task::can_write_a_report;
use horch_core::workflows::validate::{self, Surroundings};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::api::Params;
use super::{Ctx, Reply};
use crate::cmd::load_roster_unwarned;

const BUILT_IN: &str = "built-in";
const YOURS: &str = "yours";
const MAX_HITS: usize = 20;
const MAX_TEAMMATE_HITS: usize = 5;

type Answer = Result<Value, Reply>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SaveBody {
    graph: Graph,
    revision: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeleteBody {
    id: String,
    revision: String,
}

#[derive(Serialize)]
struct Row {
    id: String,
    name: String,
    description: String,
    source: &'static str,
    nodes: usize,
    skills: BTreeSet<String>,
    teammates: BTreeSet<String>,
    problems: usize,
    revision: String,
}

#[derive(Serialize)]
struct BuiltInGraph<'a> {
    version: u32,
    id: &'a str,
    name: &'a str,
    description: &'a str,
    nodes: Vec<BuiltInNode<'a>>,
    edges: Vec<Edge>,
}

#[derive(Serialize)]
struct BuiltInNode<'a> {
    id: &'a str,
    title: &'a str,
    skill: &'a str,
    skills: &'a [String],
    teammate: &'a str,
    instructions: &'a str,
}

#[derive(Serialize)]
struct SkillPart {
    id: String,
    description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    category: Option<Category>,
    teammates: Vec<String>,
}

#[derive(Serialize)]
struct Hit {
    kind: &'static str,
    id: String,
    description: String,
    why: String,
}

#[derive(Default)]
pub struct PartSearch(OnceLock<Result<Searcher, String>>);

impl PartSearch {
    fn searcher(&self, library: &Library) -> Result<&Searcher, Reply> {
        let load = || {
            let skills = SkillsFrom::Catalog(&library.skills);
            Inputs::load(skills, TeammatesFrom::Roster(&library.roster))
                .map(|inputs| Searcher::new(&inputs))
                .map_err(|e| format!("{e:#}"))
        };
        let loaded = self.0.get_or_init(load).as_ref();
        loaded.map_err(|e| broken(anyhow!(e.clone())))
    }
}

pub fn get(ctx: &Ctx, path: &str, query: &str) -> Option<Reply> {
    let answer = match path {
        "/api/workflows" => list(ctx),
        "/api/workflow-parts" => parts(ctx),
        "/api/workflow-parts/search" => search(ctx, query),
        _ => detail(ctx, path.strip_prefix("/api/workflows/")?),
    };
    Some(reply(answer))
}

pub fn save(ctx: &Ctx, body: &[u8]) -> Reply {
    reply(saved(ctx, body))
}

pub fn delete(ctx: &Ctx, body: &[u8]) -> Reply {
    reply(deleted(ctx, body))
}

fn list(ctx: &Ctx) -> Answer {
    let library = Library::load(ctx)?;
    let mut rows = Vec::new();
    for stored in library.named.list().map_err(refused)? {
        rows.push(library.named_row(&stored));
    }
    for id in library.built_in.ids() {
        let workflow = library.built_in_workflow(&id)?;
        if !workflow.not_fired {
            rows.push(library.built_in_row(workflow)?);
        }
    }
    Ok(json!({ "workflows": rows }))
}

fn detail(ctx: &Ctx, id: &str) -> Answer {
    let library = Library::load(ctx)?;
    if library.is_built_in(id) {
        let workflow = library.built_in_workflow(id)?;
        return Ok(json!({
            "source": BUILT_IN,
            "revision": library.built_in_revision(id)?,
            "graph": built_in_graph(&workflow),
            "problems": library.built_in_problems(id),
            "hints": [],
        }));
    }
    let stored = library.named.read(id).map_err(refused)?;
    let graph = readable_graph(&stored);
    Ok(json!({
        "source": YOURS,
        "revision": stored.revision,
        "problems": stored.problems(&library.around()),
        "hints": library.hints(graph.as_ref()),
        "graph": graph,
    }))
}

fn parts(ctx: &Ctx) -> Answer {
    let library = Library::load(ctx)?;
    let graph = ctx.live.wake.skill_graph.graph(&ctx.runtime);
    let graph = graph.map_err(|e| broken(anyhow!(e)))?;
    let category_of = |skill: &str| Some(graph.skills.get(skill)?.logic.as_ref()?.category());
    let skills: Vec<SkillPart> = library
        .skills
        .entries()
        .map(|entry| SkillPart {
            id: entry.id.to_string(),
            description: entry.description.clone(),
            category: category_of(entry.id.as_str()),
            teammates: library.strongest_users(&graph, entry.id.as_str()),
        })
        .collect();
    let teammates: Vec<Value> = graph
        .teammates
        .keys()
        .filter_map(|name| library.usable(name))
        .map(|t| json!({ "id": t.name, "description": t.brief_description }))
        .collect();
    Ok(json!({ "skills": skills, "teammates": teammates }))
}

fn search(ctx: &Ctx, query: &str) -> Answer {
    let params = Params::parse(query)?;
    let words = params
        .one("q")
        .ok_or_else(|| Reply::error(400, "missing q: give the words to search for"))?;
    let library = Library::load(ctx)?;
    let searcher = ctx.part_search.searcher(&library)?;
    let request = SearchRequest {
        skill_limit: MAX_HITS,
        teammate_limit: MAX_HITS,
        ..SearchRequest::new(words)
    };
    let found = searcher
        .search(&request)
        .map_err(|e| Reply::error(400, &e.to_string()))?;
    let teammates = found.teammates.into_iter().filter_map(|hit| {
        let teammate = library.usable(&hit.name)?;
        Some(Hit {
            kind: "teammate",
            description: teammate.brief_description.clone(),
            id: hit.name,
            why: hit.reason,
        })
    });
    let teammates: Vec<Hit> = teammates.take(MAX_TEAMMATE_HITS).collect();
    let skills = found.skills.into_iter().filter_map(|hit| {
        let entry = library.skills.lookup(&hit.id)?;
        Some(Hit {
            kind: "skill",
            description: entry.description.clone(),
            id: hit.id,
            why: hit.reason,
        })
    });
    let mut hits: Vec<Hit> = skills.take(MAX_HITS - teammates.len()).collect();
    hits.extend(teammates);
    Ok(json!({ "hits": hits }))
}

fn saved(ctx: &Ctx, body: &[u8]) -> Answer {
    let SaveBody { graph, revision } = parsed(body)?;
    let is_unnamed = graph.id.is_empty() && revision.is_none();
    if !is_unnamed && !is_id(&graph.id) {
        return Err(refused(StoreError::BadId { id: graph.id }));
    }
    let library = Library::load(ctx)?;
    let problems = graph.problems(&library.around());
    let hints = library.hints(Some(&graph));
    let saved = match revision {
        Some(revision) => library.named.replace(&graph, &revision),
        None => library.named.create(graph),
    }
    .map_err(refused)?;
    Ok(json!({
        "id": saved.id,
        "revision": saved.revision,
        "problems": problems,
        "hints": hints,
    }))
}

fn deleted(ctx: &Ctx, body: &[u8]) -> Answer {
    let DeleteBody { id, revision } = parsed(body)?;
    if WorkflowCatalog::bundled().ids().contains(&id) {
        let text = format!("'{id}' is a built-in workflow: it cannot be deleted");
        return Err(Reply::error(403, &text));
    }
    named(ctx).delete(&id, &revision).map_err(refused)?;
    Ok(json!({ "ok": true, "id": id }))
}

struct Library {
    built_in: WorkflowCatalog,
    named: NamedWorkflows,
    skills: SkillCatalog,
    roster: Roster,
}

impl Library {
    fn load(ctx: &Ctx) -> Result<Library, Reply> {
        let skills = SkillCatalog::installed(&ctx.runtime.paths.data_root)
            .context("reading the skills")
            .map_err(broken)?;
        let roster = load_roster_unwarned(&ctx.runtime, None)
            .context("reading the roster")
            .map_err(broken)?;
        Ok(Library {
            built_in: WorkflowCatalog::bundled(),
            named: named(ctx),
            skills,
            roster,
        })
    }

    fn around(&self) -> Surroundings<'_> {
        Surroundings {
            roster: &self.roster,
            skills: &self.skills,
        }
    }

    fn hints(&self, graph: Option<&Graph>) -> Vec<Problem> {
        graph.map_or(Vec::new(), |graph| graph.hints(&self.skills))
    }

    fn usable(&self, teammate: &str) -> Option<&Teammate> {
        let teammate = self.roster.get(teammate)?;
        can_write_a_report(teammate).then_some(teammate)
    }

    fn strongest_users(&self, graph: &SkillGraph, skill: &str) -> Vec<String> {
        let mut strongest: BTreeMap<&str, LinkType> = BTreeMap::new();
        let links = graph.links.iter().filter(|link| {
            link.skill == skill
                && link.link_type.strength() != Strength::None
                && self.usable(&link.teammate).is_some()
        });
        for link in links {
            let best = strongest.entry(&link.teammate).or_insert(link.link_type);
            *best = link.link_type.min(*best);
        }
        let mut users: Vec<_> = strongest.into_iter().map(|(name, t)| (t, name)).collect();
        users.sort();
        users.into_iter().map(|(_, name)| name.into()).collect()
    }

    fn is_built_in(&self, id: &str) -> bool {
        self.built_in.ids().iter().any(|known| known == id)
    }

    fn built_in_workflow(&self, id: &str) -> Result<Workflow, Reply> {
        self.built_in.load(id).map_err(|e| broken(e.into()))
    }

    fn built_in_revision(&self, id: &str) -> Result<String, Reply> {
        let yaml = self.built_in.yaml(id).map_err(|e| broken(e.into()))?;
        Ok(sha256_bytes(yaml.as_bytes()).hex())
    }

    fn built_in_problems(&self, id: &str) -> Vec<Problem> {
        validate::check(&self.built_in, id, &self.around())
            .into_iter()
            .map(|problem| Problem {
                node: problem.at.strip_prefix("phase ").map(str::to_string),
                text: problem.text,
            })
            .collect()
    }

    fn built_in_row(&self, workflow: Workflow) -> Result<Row, Reply> {
        let phases = &workflow.phases;
        Ok(Row {
            source: BUILT_IN,
            skills: phases.iter().flat_map(|p| p.skills.clone()).collect(),
            teammates: phases.iter().map(|p| p.teammate.primary.clone()).collect(),
            nodes: workflow.phases.len(),
            problems: self.built_in_problems(&workflow.id).len(),
            revision: self.built_in_revision(&workflow.id)?,
            id: workflow.id,
            name: workflow.title,
            description: workflow.intent,
        })
    }

    fn named_row(&self, stored: &Stored) -> Row {
        let (description, nodes) = readable_graph(stored)
            .map(|graph| (graph.description, graph.nodes))
            .unwrap_or_default();
        Row {
            source: YOURS,
            name: stored.label().to_string(),
            description,
            nodes: nodes.len(),
            skills: nodes.iter().map(|n| n.skill.clone()).collect(),
            teammates: nodes.into_iter().map(|n| n.teammate).collect(),
            problems: stored.problems(&self.around()).len(),
            revision: stored.revision.clone(),
            id: stored.id.clone(),
        }
    }
}

fn named(ctx: &Ctx) -> NamedWorkflows {
    NamedWorkflows::in_data_root(&ctx.runtime.paths.data_root)
}

fn readable_graph(stored: &Stored) -> Option<Graph> {
    serde_json::from_str(&stored.text).ok()
}

fn built_in_graph(workflow: &Workflow) -> BuiltInGraph<'_> {
    BuiltInGraph {
        version: workflow.version,
        id: &workflow.id,
        name: &workflow.title,
        description: &workflow.intent,
        nodes: workflow.phases.iter().map(built_in_node).collect(),
        edges: workflow.phases.iter().flat_map(edges_into).collect(),
    }
}

fn built_in_node(phase: &Phase) -> BuiltInNode<'_> {
    BuiltInNode {
        id: &phase.id,
        title: &phase.title,
        skill: phase.skills.first().map_or("", String::as_str),
        skills: &phase.skills,
        teammate: &phase.teammate.primary,
        instructions: &phase.goal,
    }
}

fn edges_into(phase: &Phase) -> impl Iterator<Item = Edge> + '_ {
    phase.after.iter().map(|earlier| Edge {
        from: earlier.clone(),
        to: phase.id.clone(),
    })
}

fn parsed<'a, T: Deserialize<'a>>(body: &'a [u8]) -> Result<T, Reply> {
    serde_json::from_slice(body)
        .map_err(|e| Reply::error(400, &format!("invalid request body: {e}")))
}

fn reply(answer: Answer) -> Reply {
    answer.map_or_else(|refusal| refusal, |value| Reply::json(200, &value))
}

fn refused(error: StoreError) -> Reply {
    let status = match error {
        StoreError::Absent { .. } => 404,
        StoreError::Conflict { .. } => 409,
        StoreError::File { .. } => return broken(error.into()),
        _ => 400,
    };
    Reply::error(status, &format!("{:#}", anyhow::Error::new(error)))
}

fn broken(error: anyhow::Error) -> Reply {
    eprintln!("horch telemetry: workflows failed: {error:#}");
    Reply::error(500, &format!("{error:#}"))
}
