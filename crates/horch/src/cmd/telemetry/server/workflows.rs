use std::collections::BTreeMap;
use std::sync::OnceLock;

use anyhow::{anyhow, Result};
use horch_core::roster::Teammate;
use horch_core::skill_graph::search::{SearchRequest, Searcher};
use horch_core::skill_graph::{
    Category, Inputs, LinkType, SkillGraph, SkillsFrom, Strength, TeammatesFrom,
};
use horch_core::workflows::graph::{is_id, Graph, MAX_FILE_BYTES};
use horch_core::workflows::library::{Library, SavedBy};
use horch_core::workflows::named::StoreError;
use horch_core::workflows::validate::task::can_write_a_report;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::api::Params;
use super::{Ctx, Reply};
use crate::cmd::workflow;

const MAX_HITS: usize = 20;
const MAX_TEAMMATE_HITS: usize = 5;
const EXPORT: &str = "/export";
const BYTES_OF_A_BYTE_IN_JSON_TEXT: usize = 2;
const REST_OF_THE_BODY: usize = 1024;
pub const BODY_LIMIT: usize = MAX_FILE_BYTES * BYTES_OF_A_BYTE_IN_JSON_TEXT + REST_OF_THE_BODY;

type Answer = Result<Value, Reply>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SaveBody {
    graph: Graph,
    revision: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ForkBody {
    from: String,
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckBody {
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportBody {
    text: String,
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeleteBody {
    id: String,
    revision: String,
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
        "/api/workflow-search" => workflow_search(ctx, query),
        "/api/workflow-parts" => parts(ctx),
        "/api/workflow-parts/search" => search(ctx, query),
        "/api/workflow-parts/choices" => choices(ctx, query),
        _ => {
            let id = path.strip_prefix("/api/workflows/")?;
            match id.strip_suffix(EXPORT) {
                Some(id) => return Some(exported(ctx, id).unwrap_or_else(|refusal| refusal)),
                None => detail(ctx, id),
            }
        }
    };
    Some(reply(answer))
}

pub fn post(ctx: &Ctx, path: &str, body: &[u8]) -> Option<Reply> {
    let answer = match path.strip_prefix("/api/workflows/")? {
        "save" => saved(ctx, body),
        "fork" => forked(ctx, body),
        "import/check" => checked(ctx, body),
        "import" => imported(ctx, body),
        "delete" => deleted(ctx, body),
        _ => return None,
    };
    Some(reply(answer))
}

pub fn takes_a_file(path: &str) -> bool {
    let route = path.strip_prefix("/api/workflows/");
    route.is_some_and(|route| ["save", "import/check", "import"].contains(&route))
}

fn library(ctx: &Ctx) -> Result<Library, Reply> {
    workflow::library(&ctx.runtime).map_err(broken)
}

fn list(ctx: &Ctx) -> Answer {
    let library = library(ctx)?;
    let mut rows = Vec::new();
    for stored in library.named.list().map_err(refused)? {
        rows.push(library.row(&stored));
    }
    for id in library.built_in.ids() {
        let workflow = library.built_in.load(&id).map_err(|e| broken(e.into()))?;
        if !workflow.not_fired {
            rows.push(library.row_of_a_built_in(&workflow).map_err(refused)?);
        }
    }
    Ok(json!({ "workflows": rows }))
}

fn detail(ctx: &Ctx, id: &str) -> Answer {
    Ok(json!(library(ctx)?.detail(id).map_err(refused)?))
}

fn exported(ctx: &Ctx, id: &str) -> Result<Reply, Reply> {
    let file = library(ctx)?.export(id).map_err(refused)?;
    Ok(Reply::file(file.name, file.text))
}

fn workflow_search(ctx: &Ctx, query: &str) -> Answer {
    let words = words_of(query)?;
    let hits = workflow::matching(&ctx.runtime, &words).map_err(broken)?;
    Ok(json!({ "hits": hits }))
}

fn choices(ctx: &Ctx, query: &str) -> Answer {
    let params = Params::parse(query)?;
    let teammate = params
        .one("teammate")
        .ok_or_else(|| Reply::error(400, "missing teammate: give the id of a teammate"))?;
    Ok(json!(library(ctx)?.choices(teammate).map_err(refused)?))
}

fn words_of(query: &str) -> Result<String, Reply> {
    Params::parse(query)?
        .one("q")
        .map(str::to_string)
        .ok_or_else(|| Reply::error(400, "missing q: give the words to search for"))
}

fn parts(ctx: &Ctx) -> Answer {
    let library = library(ctx)?;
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
            teammates: strongest_users(&library, &graph, entry.id.as_str()),
        })
        .collect();
    let teammates: Vec<Value> = graph
        .teammates
        .keys()
        .filter_map(|name| usable(&library, name))
        .map(|t| json!({ "id": t.name, "description": t.brief_description }))
        .collect();
    Ok(json!({ "skills": skills, "teammates": teammates }))
}

fn search(ctx: &Ctx, query: &str) -> Answer {
    let words = words_of(query)?;
    let library = library(ctx)?;
    let searcher = ctx.part_search.searcher(&library)?;
    let request = SearchRequest {
        skill_limit: MAX_HITS,
        teammate_limit: MAX_HITS,
        ..SearchRequest::new(&words)
    };
    let found = searcher
        .search(&request)
        .map_err(|e| Reply::error(400, &e.to_string()))?;
    let teammates = found.teammates.into_iter().filter_map(|hit| {
        let teammate = usable(&library, &hit.name)?;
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
    let saved = library(ctx)?.save(graph, revision.as_deref(), SavedBy::Operator);
    Ok(json!(saved.map_err(refused)?))
}

fn forked(ctx: &Ctx, body: &[u8]) -> Answer {
    let ForkBody { from, name } = parsed(body)?;
    Ok(json!(library(ctx)?.copy(&from, &name).map_err(refused)?))
}

fn checked(ctx: &Ctx, body: &[u8]) -> Answer {
    let CheckBody { text } = parsed(body)?;
    Ok(json!(library(ctx)?.check_import(&text).map_err(refused)?))
}

fn imported(ctx: &Ctx, body: &[u8]) -> Answer {
    let ImportBody { text, name } = parsed(body)?;
    Ok(json!(library(ctx)?
        .import(&text, &name)
        .map_err(refused)?))
}

fn deleted(ctx: &Ctx, body: &[u8]) -> Answer {
    let DeleteBody { id, revision } = parsed(body)?;
    let library = library(ctx)?;
    if library.is_built_in(&id) {
        let text = format!("'{id}' is a built-in workflow: it cannot be deleted");
        return Err(Reply::error(403, &text));
    }
    library.named.delete(&id, &revision).map_err(refused)?;
    Ok(json!({ "ok": true, "id": id }))
}

fn usable<'a>(library: &'a Library, teammate: &str) -> Option<&'a Teammate> {
    let teammate = library.roster.get(teammate)?;
    can_write_a_report(teammate).then_some(teammate)
}

fn strongest_users(library: &Library, graph: &SkillGraph, skill: &str) -> Vec<String> {
    let mut strongest: BTreeMap<&str, LinkType> = BTreeMap::new();
    let links = graph.links.iter().filter(|link| {
        link.skill == skill
            && link.link_type.strength() != Strength::None
            && usable(library, &link.teammate).is_some()
    });
    for link in links {
        let best = strongest.entry(&link.teammate).or_insert(link.link_type);
        *best = link.link_type.min(*best);
    }
    let mut users: Vec<_> = strongest.into_iter().map(|(name, t)| (t, name)).collect();
    users.sort();
    users.into_iter().map(|(_, name)| name.into()).collect()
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
        StoreError::Absent { .. } | StoreError::NoTeammate { .. } => 404,
        StoreError::Conflict { .. } => 409,
        StoreError::File { .. } | StoreError::BuiltIn { .. } => return broken(error.into()),
        _ => 400,
    };
    let problems = match &error {
        StoreError::Refused { source } => source.problems(),
        _ => Vec::new(),
    };
    let text = format!("{:#}", anyhow::Error::new(error));
    Reply::json(status, &json!({ "error": text, "problems": problems }))
}

fn broken(error: anyhow::Error) -> Reply {
    eprintln!("horch telemetry: workflows failed: {error:#}");
    Reply::error(500, &format!("{error:#}"))
}
