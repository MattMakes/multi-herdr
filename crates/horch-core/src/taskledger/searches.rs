use std::path::Path;

use crate::clock::civil::Duration;
use anyhow::{Context, Result};
use rusqlite::{params, Connection, Row, ToSql};
use serde::Serialize;

use super::git::Git;
use super::model::{RunStatus, SearchFollowVia, SearchHitClass, SearchKind, SearchSource};
use super::runs::{self, Run};
use super::store::{optional, Store};
use super::workers;
use crate::clock;
use crate::digest;
use crate::runtime::RuntimeContext;
use crate::skill_graph::search::{tokenize, SearchResponse, SkillHit, TeammateClass, TeammateHit};
use crate::telemetry::query::TimeWindow;

pub const FOLLOW_UP_WINDOW_MINUTES: i64 = 30;

pub fn record_search(store: &mut Store, search: &NewSearch<'_>) -> Result<i64> {
    store.immediate(|tx| {
        let caller = resolve_caller(tx, search.caller)?;
        insert_search(tx, search, &caller)
    })
}

pub fn attribute_skill_follow_up(store: &mut Store, follow: &SkillFollowUp<'_>) -> Result<bool> {
    let earliest = follow_up_window_start(follow.at)?;
    store.immediate(|tx| {
        let caller = resolve_caller(tx, follow.caller)?;
        let scope = match &caller.worker_id {
            Some(worker) => Scope {
                condition: "s.worker_id = ?5",
                values: vec![worker],
            },
            None => Scope {
                condition: "s.role = ?5 AND s.task_id IS ?6 AND s.workspace IS ?7
                    AND s.project IS ?8 AND s.at >= ?9",
                values: vec![
                    &caller.role,
                    &caller.task_id,
                    &follow.caller.workspace,
                    &follow.caller.project,
                    &earliest,
                ],
            },
        };
        let followed = Followed {
            kind: SearchKind::Skill,
            result_id: follow.skill_id,
            via: follow.via,
            at: follow.at,
        };
        mark_latest_offer(tx, &followed, &scope)
    })
}

pub fn attribute_teammate_follow_up(
    store: &mut Store,
    follow: &TeammateFollowUp<'_>,
) -> Result<bool> {
    let earliest = follow_up_window_start(follow.at)?;
    let scope = Scope {
        condition: "(s.run_id = ?5 OR (s.run_id IS NULL AND s.workspace = ?6)) AND s.at >= ?7",
        values: vec![&follow.run_id, &follow.workspace, &earliest],
    };
    let followed = Followed {
        kind: SearchKind::Teammate,
        result_id: follow.persona,
        via: follow.via,
        at: follow.at,
    };
    store.immediate(|tx| mark_latest_offer(tx, &followed, &scope))
}

pub fn list_searches(conn: &Connection, window: Option<&TimeWindow>) -> Result<Vec<SearchRecord>> {
    let mut statement = conn.prepare(
        "SELECT s.*, r.slug AS run_slug, h.rank, h.result_id, h.score, h.hit_class,
                h.in_start_together, h.followed_at, h.followed_via
           FROM searches s
           LEFT JOIN runs r ON r.run_id = s.run_id
           LEFT JOIN search_hits h ON h.search_id = s.search_id
          ORDER BY s.at, s.search_id, h.rank",
    )?;
    let mut rows = statement.query([])?;
    let mut searches: Vec<SearchRecord> = Vec::new();
    while let Some(row) = rows.next()? {
        let search_id: i64 = row.get("search_id")?;
        if searches.last().map(|s| s.search_id) != Some(search_id) {
            searches.push(SearchRecord::from_row(row)?);
        }
        if let (Some(search), Some(hit)) = (searches.last_mut(), SearchHit::from_row(row)?) {
            search.hits.push(hit);
        }
    }
    searches
        .retain(|s| window.is_none_or(|w| clock::parse(&s.at).is_some_and(|at| w.contains(at))));
    Ok(searches)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Caller {
    pub worker_id: Option<String>,
    pub run_key: Option<String>,
    pub role: Option<String>,
    pub persona: Option<String>,
    pub project: Option<String>,
    pub workspace: Option<String>,
}

impl Caller {
    pub fn of(ctx: &RuntimeContext) -> Caller {
        let worker = ctx.worker.clone().unwrap_or_default();
        Caller {
            worker_id: worker.worker_id,
            run_key: ctx.settings.run_id.clone(),
            role: worker.role,
            persona: worker.teammate,
            project: ctx
                .paths
                .project_dir
                .as_deref()
                .map(|dir| project_root(ctx, dir)),
            workspace: ctx.herdr.workspace.as_ref().map(|w| w.as_str().to_owned()),
        }
    }
}

fn project_root(ctx: &RuntimeContext, dir: &Path) -> String {
    Git::new(&ctx.bins.harness.git).main_root(dir).map_or_else(
        || runs::root_key(dir),
        |root| root.to_string_lossy().into_owned(),
    )
}

#[derive(Debug, Clone, Copy)]
pub struct NewSearch<'a> {
    pub caller: &'a Caller,
    pub kind: SearchKind,
    pub source: SearchSource,
    pub query: &'a str,
    pub hits: &'a [NewHit],
    pub at: &'a str,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewHit {
    pub result_id: String,
    pub score: f64,
    pub hit_class: Option<SearchHitClass>,
    pub in_start_together: bool,
}

impl From<&SkillHit> for NewHit {
    fn from(hit: &SkillHit) -> NewHit {
        NewHit {
            result_id: hit.id.clone(),
            score: hit.score,
            hit_class: None,
            in_start_together: false,
        }
    }
}

impl From<&TeammateHit> for NewHit {
    fn from(hit: &TeammateHit) -> NewHit {
        NewHit {
            result_id: hit.name.clone(),
            score: hit.score,
            hit_class: hit.class.map(|class| match class {
                TeammateClass::Eligible => SearchHitClass::Eligible,
                TeammateClass::Related => SearchHitClass::Related,
            }),
            in_start_together: false,
        }
    }
}

pub fn offered_teammates(response: &SearchResponse) -> Vec<NewHit> {
    let ranked = response.teammates.iter().map(|hit| NewHit {
        in_start_together: response.start_together.contains(&hit.name),
        ..NewHit::from(hit)
    });
    let fallbacks = response.fallbacks.iter().map(|hit| NewHit {
        hit_class: Some(SearchHitClass::Fallback),
        ..NewHit::from(hit)
    });
    ranked.chain(fallbacks).collect()
}

#[derive(Debug, Clone, Copy)]
pub struct SkillFollowUp<'a> {
    pub caller: &'a Caller,
    pub skill_id: &'a str,
    pub via: SearchFollowVia,
    pub at: &'a str,
}

#[derive(Debug, Clone, Copy)]
pub struct TeammateFollowUp<'a> {
    pub run_id: Option<&'a str>,
    pub workspace: Option<&'a str>,
    pub persona: &'a str,
    pub via: SearchFollowVia,
    pub at: &'a str,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SearchRecord {
    pub search_id: i64,
    pub at: String,
    pub kind: String,
    pub source: String,
    pub run_id: Option<String>,
    pub run_slug: Option<String>,
    pub task_id: Option<String>,
    pub worker_id: Option<String>,
    pub role: Option<String>,
    pub persona: Option<String>,
    pub project: Option<String>,
    pub workspace: Option<String>,
    pub query_terms: i64,
    pub query_sha256: String,
    pub hits: Vec<SearchHit>,
}

impl SearchRecord {
    fn from_row(row: &Row<'_>) -> rusqlite::Result<SearchRecord> {
        Ok(SearchRecord {
            search_id: row.get("search_id")?,
            at: row.get("at")?,
            kind: row.get("kind")?,
            source: row.get("source")?,
            run_id: row.get("run_id")?,
            run_slug: row.get("run_slug")?,
            task_id: row.get("task_id")?,
            worker_id: row.get("worker_id")?,
            role: row.get("role")?,
            persona: row.get("persona")?,
            project: row.get("project")?,
            workspace: row.get("workspace")?,
            query_terms: row.get("query_terms")?,
            query_sha256: row.get("query_sha256")?,
            hits: Vec::new(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SearchHit {
    pub rank: i64,
    pub result_id: String,
    pub score: f64,
    pub hit_class: Option<String>,
    pub in_start_together: bool,
    pub followed_at: Option<String>,
    pub followed_via: Option<String>,
}

impl SearchHit {
    fn from_row(row: &Row<'_>) -> rusqlite::Result<Option<SearchHit>> {
        let Some(rank) = row.get("rank")? else {
            return Ok(None);
        };
        Ok(Some(SearchHit {
            rank,
            result_id: row.get("result_id")?,
            score: row.get("score")?,
            hit_class: row.get("hit_class")?,
            in_start_together: row.get("in_start_together")?,
            followed_at: row.get("followed_at")?,
            followed_via: row.get("followed_via")?,
        }))
    }
}

struct ResolvedCaller {
    worker_id: Option<String>,
    run_id: Option<String>,
    task_id: Option<String>,
    role: Option<String>,
    persona: Option<String>,
}

fn resolve_caller(conn: &Connection, caller: &Caller) -> Result<ResolvedCaller> {
    let worker = match &caller.worker_id {
        Some(id) => workers::find(conn, id)?,
        None => None,
    };
    let Some(worker) = worker else {
        return Ok(ResolvedCaller {
            worker_id: None,
            run_id: run_of_caller(conn, caller)?,
            task_id: None,
            role: caller.role.clone(),
            persona: caller.persona.clone(),
        });
    };
    let run_id = match worker.run_id {
        Some(run) => Some(run),
        None => run_of_caller(conn, caller)?,
    };
    Ok(ResolvedCaller {
        worker_id: Some(worker.worker_id),
        run_id,
        task_id: worker.task_id,
        role: worker.role.or_else(|| caller.role.clone()),
        persona: worker.persona.or_else(|| caller.persona.clone()),
    })
}

fn run_of_caller(conn: &Connection, caller: &Caller) -> Result<Option<String>> {
    if let Some(run) = named_run(conn, caller)? {
        return Ok(Some(run));
    }
    if let Some(workspace) = &caller.workspace {
        let active = runs::active_in(conn, workspace)?;
        if let Some(run) = only_planned(active.iter().collect()) {
            return Ok(Some(run));
        }
    }
    let Some(project) = &caller.project else {
        return Ok(None);
    };
    let of_project = runs::of_project(conn, Path::new(project))?;
    let active = of_project
        .iter()
        .filter(|r| r.status == RunStatus::Active.as_str())
        .filter(|r| caller.workspace.is_none() || r.workspace_id.is_none())
        .collect();
    Ok(only_planned(active))
}

fn named_run(conn: &Connection, caller: &Caller) -> Result<Option<String>> {
    optional(conn.query_row(
        "SELECT r.run_id FROM runs r JOIN projects p ON p.project_id = r.project_id
          WHERE r.run_id = ?1 OR (r.slug = ?1 AND p.root = ?2)
          ORDER BY r.run_id = ?1 DESC, r.status = ?3 DESC, r.started_at DESC, r.rowid DESC
          LIMIT 1",
        params![caller.run_key, caller.project, RunStatus::Active.as_str()],
        |row| row.get(0),
    ))
}

fn only_planned(active: Vec<&Run>) -> Option<String> {
    match runs::planned_first(active).as_slice() {
        [run] => Some(run.run_id.clone()),
        _ => None,
    }
}

fn insert_search(
    conn: &Connection,
    search: &NewSearch<'_>,
    caller: &ResolvedCaller,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO searches (run_id, task_id, worker_id, role, persona, project, workspace,
            kind, source, query_terms, query_sha256, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            caller.run_id,
            caller.task_id,
            caller.worker_id,
            caller.role,
            caller.persona,
            search.caller.project,
            search.caller.workspace,
            search.kind.as_str(),
            search.source.as_str(),
            tokenize(search.query).len() as i64,
            query_sha256(search.query),
            search.at,
        ],
    )?;
    let search_id = conn.last_insert_rowid();
    let mut insert_hit = conn.prepare(
        "INSERT INTO search_hits (search_id, rank, result_id, score, hit_class, in_start_together)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for (rank, hit) in (1_i64..).zip(search.hits) {
        insert_hit.execute(params![
            search_id,
            rank,
            hit.result_id,
            hit.score,
            hit.hit_class.map(SearchHitClass::as_str),
            hit.in_start_together,
        ])?;
    }
    Ok(search_id)
}

fn query_sha256(query: &str) -> String {
    let collapsed = query.split_whitespace().collect::<Vec<_>>().join(" ");
    digest::sha256_bytes(collapsed.as_bytes()).hex()
}

fn follow_up_window_start(at: &str) -> Result<String> {
    let at = clock::parse(at).with_context(|| format!("follow-up time {at} is not RFC 3339"))?;
    Ok(clock::stamp(
        at - Duration::minutes(FOLLOW_UP_WINDOW_MINUTES),
    ))
}

struct Followed<'a> {
    kind: SearchKind,
    result_id: &'a str,
    via: SearchFollowVia,
    at: &'a str,
}

struct Scope<'a> {
    condition: &'static str,
    values: Vec<&'a dyn ToSql>,
}

fn mark_latest_offer(
    conn: &Connection,
    followed: &Followed<'_>,
    scope: &Scope<'_>,
) -> Result<bool> {
    let (kind, via) = (followed.kind.as_str(), followed.via.as_str());
    let mut values: Vec<&dyn ToSql> = vec![&followed.at, &via, &kind, &followed.result_id];
    values.extend(&scope.values);
    let marked = conn.execute(
        &format!(
            "UPDATE search_hits SET followed_at = ?1, followed_via = ?2
              WHERE (search_id, rank) IN (
                SELECT h.search_id, h.rank
                  FROM search_hits h JOIN searches s ON s.search_id = h.search_id
                 WHERE s.kind = ?3 AND h.result_id = ?4 AND h.followed_at IS NULL
                   AND s.at <= ?1 AND {}
                 ORDER BY s.at DESC, s.search_id DESC, h.rank LIMIT 1)",
            scope.condition
        ),
        values.as_slice(),
    )?;
    Ok(marked > 0)
}
