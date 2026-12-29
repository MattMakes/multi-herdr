use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{anyhow, Context, Result};
use horch_core::clock;
use horch_core::clock::civil::{DateTime, Utc};
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger;
use horch_core::telemetry::query::run_board::types::{
    BoardParams, BoardScope, RunList, SCHEMA_VERSION,
};
use horch_core::telemetry::query::run_board::{
    query_chain_dive, query_resource_dive, query_run_board, query_run_graph, query_run_list,
    query_run_map, query_task_dive, RunBoardMiss,
};
use horch_core::workflows::catalog::WorkflowCatalog;
use horch_core::workflows::graph::Edge;
use horch_core::workflows::named::NamedWorkflows;
use horch_core::workflows::plan::{RunGraph, RunPhase};
use rusqlite::Connection;
use serde::Serialize;

use super::{runs_file, snapshot, Ctx, Reply};

pub const PREFIX: &str = "/api/runs";
const LIST_MAX_AGE: Duration = Duration::from_secs(60);

static LIST_CACHE: Mutex<Option<CachedList>> = Mutex::new(None);

struct CachedList {
    key: ListKey,
    made: Instant,
    list: RunList,
}

#[derive(PartialEq, Eq)]
struct ListKey {
    project: Option<String>,
    files: Vec<(PathBuf, Option<(u64, SystemTime)>)>,
}

impl ListKey {
    fn of(db: &Path, project: Option<&str>) -> ListKey {
        let wal = PathBuf::from(format!("{}-wal", db.display()));
        let files = [db.to_path_buf(), wal]
            .into_iter()
            .map(|path| {
                let stamp = std::fs::metadata(&path)
                    .and_then(|m| Ok((m.len(), m.modified()?)))
                    .ok();
                (path, stamp)
            })
            .collect();
        ListKey {
            project: project.map(String::from),
            files,
        }
    }
}

enum Target {
    Query(Route),
    File(String),
}

enum Route {
    List,
    Board(String),
    Map(String),
    Workflow(String),
    Task(String, String),
    Resource(String, String),
    Chain(String, String),
}

pub fn is_runs_path(path: &str) -> bool {
    path.strip_prefix(PREFIX)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

pub fn refuse_write() -> Reply {
    Reply::error(405, "the run board is read-only: use GET")
}

pub fn get(ctx: &Ctx, path: &str, query: &str) -> Reply {
    let live: BTreeSet<String> = snapshot::read(ctx)
        .snapshot
        .live
        .iter()
        .map(|row| row.record_id.clone())
        .collect();
    serve(&ctx.runtime, &live, path, query)
}

fn serve(runtime: &RuntimeContext, live: &BTreeSet<String>, path: &str, query: &str) -> Reply {
    let Some(target) = path.strip_prefix(PREFIX).and_then(parse_target) else {
        return Reply::not_found();
    };
    let query = match Query::parse(query) {
        Ok(query) => query,
        Err(e) => return Reply::error(400, &format!("{e:#}")),
    };
    let mut route = match target {
        Target::File(slug) => return runs_file::serve(runtime, &slug, &query.0),
        Target::Query(route) => route,
    };
    if let Route::Resource(_, path) = &mut route {
        let Some(given) = query.one("path") else {
            return Reply::error(400, "missing path: give the resource path in `path`");
        };
        *path = given.to_string();
    }
    let now = clock::now();
    let params = match query.board_params(&route, now) {
        Ok(params) => BoardParams {
            state_root: Some(runtime.paths.state_root.clone()),
            ..params
        },
        Err(e) => return Reply::error(400, &format!("{e:#}")),
    };
    let store = match taskledger::open_existing_read_only(runtime) {
        Ok(store) => store,
        Err(e) => return Reply::error(500, &format!("{e:#}")),
    };
    let source = Source {
        db: &runtime.paths.ledger_db,
        project: query.one("project"),
        live,
        data_root: &runtime.paths.data_root,
    };
    let answer = match &store {
        Some(store) => answer(store.conn(), &route, &params, &source),
        None => without_ledger(&route, now),
    };
    match answer {
        Ok(value) => Reply::json(200, &value),
        Err(e) => match e.downcast_ref::<RunBoardMiss>() {
            Some(miss) => Reply::error(404, &miss.to_string()),
            None => Reply::error(500, &format!("{e:#}")),
        },
    }
}

fn parse_target(rest: &str) -> Option<Target> {
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    if rest.is_empty() {
        return Some(Target::Query(Route::List));
    }
    let parts: Vec<String> = rest.split('/').map(decode).collect::<Result<_>>().ok()?;
    let slug = parts.first()?.clone();
    let route = match parts.get(1..)? {
        [view] if view == "file" => return Some(Target::File(slug)),
        [view] if view == "board" => Route::Board(slug),
        [view] if view == "map" => Route::Map(slug),
        [view] if view == "workflow" => Route::Workflow(slug),
        [view] if view == "resource" => Route::Resource(slug, String::new()),
        [view, task] if view == "tasks" => Route::Task(slug, task.clone()),
        [view, chain] if view == "chains" => Route::Chain(slug, chain.clone()),
        _ => return None,
    };
    Some(Target::Query(route))
}

fn cached_list(
    conn: &Connection,
    db: &Path,
    project: Option<&str>,
    now: DateTime<Utc>,
) -> Result<RunList> {
    let key = ListKey::of(db, project);
    let mut cache = LIST_CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(hit) = cache
        .as_ref()
        .filter(|c| c.key == key && c.made.elapsed() < LIST_MAX_AGE)
    {
        return Ok(hit.list.clone());
    }
    let list = query_run_list(conn, project, now)?;
    *cache = Some(CachedList {
        key,
        made: Instant::now(),
        list: list.clone(),
    });
    Ok(list)
}

fn with_live_orchestrators(mut list: RunList, live: &BTreeSet<String>) -> RunList {
    for group in &mut list.workspaces {
        let is_live = group
            .orchestrator
            .as_ref()
            .and_then(|o| o.record_id.as_ref())
            .is_some_and(|id| live.contains(id));
        if !is_live {
            group.orchestrator = None;
        }
    }
    list
}

struct Source<'a> {
    db: &'a Path,
    project: Option<&'a str>,
    live: &'a BTreeSet<String>,
    data_root: &'a Path,
}

fn answer(
    conn: &Connection,
    route: &Route,
    params: &BoardParams,
    source: &Source<'_>,
) -> Result<serde_json::Value> {
    match route {
        Route::List => {
            let list = cached_list(conn, source.db, source.project, params.now)?;
            json(with_live_orchestrators(list, source.live))
        }
        Route::Board(slug) => json(query_run_board(conn, slug, params)?),
        Route::Map(slug) => json(query_run_map(conn, slug, params)?),
        Route::Workflow(slug) => json(workflow_of_run(conn, slug, source.data_root)?),
        Route::Task(slug, task) => json(query_task_dive(conn, slug, task, params)?),
        Route::Resource(slug, path) => json(query_resource_dive(conn, slug, path, params)?),
        Route::Chain(slug, chain) => json(query_chain_dive(conn, slug, chain, params)?),
    }
}

#[derive(Serialize)]
struct RunWorkflow {
    schema_version: u32,
    workflows: Vec<WorkflowName>,
    nodes: Vec<RunPhase>,
    edges: Vec<Edge>,
}

#[derive(Serialize)]
struct WorkflowName {
    id: String,
    name: String,
}

fn workflow_of_run(conn: &Connection, run: &str, data_root: &Path) -> Result<RunWorkflow> {
    let RunGraph {
        workflows,
        nodes,
        edges,
    } = query_run_graph(conn, run)?;
    let named = |id: String| WorkflowName {
        name: name_of(&id, data_root),
        id,
    };
    Ok(RunWorkflow {
        schema_version: SCHEMA_VERSION,
        workflows: workflows.into_iter().map(named).collect(),
        nodes,
        edges,
    })
}

fn name_of(workflow: &str, data_root: &Path) -> String {
    let named = NamedWorkflows::in_data_root(data_root);
    match (
        WorkflowCatalog::bundled().load(workflow),
        named.read(workflow),
    ) {
        (Ok(built_in), _) => built_in.title,
        (_, Ok(stored)) => stored.label().to_string(),
        _ => workflow.to_string(),
    }
}

fn without_ledger(route: &Route, now: DateTime<Utc>) -> Result<serde_json::Value> {
    match route {
        Route::List => json(RunList {
            schema_version: SCHEMA_VERSION,
            generated_at: now,
            default_run: None,
            default_mode: "plan",
            workspaces: Vec::new(),
            pre_run_ideas: Vec::new(),
        }),
        Route::Board(run)
        | Route::Map(run)
        | Route::Workflow(run)
        | Route::Task(run, _)
        | Route::Resource(run, _)
        | Route::Chain(run, _) => Err(RunBoardMiss::NoRun { run: run.clone() }.into()),
    }
}

fn json(value: impl Serialize) -> Result<serde_json::Value> {
    serde_json::to_value(value).context("encoding the run board")
}

struct Query(BTreeMap<String, String>);

impl Query {
    fn parse(query: &str) -> Result<Query> {
        let pairs = query.split('&').filter(|p| !p.is_empty()).map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let key = decode(key).with_context(|| format!("invalid parameter `{key}`"))?;
            let value = decode(value).with_context(|| format!("invalid {key} `{value}`"))?;
            Ok((key, value))
        });
        pairs.collect::<Result<_>>().map(Query)
    }

    fn one(&self, name: &str) -> Option<&str> {
        self.0
            .get(name)
            .map(String::as_str)
            .filter(|v| !v.is_empty())
    }

    fn board_params(&self, route: &Route, now: DateTime<Utc>) -> Result<BoardParams> {
        let scope = match self.one("scope") {
            None => BoardScope::Run,
            Some("run") => BoardScope::Run,
            Some("project") => BoardScope::Project,
            Some(raw) => return Err(anyhow!("invalid scope `{raw}`: give run or project")),
        };
        let as_of = self
            .one("as_of")
            .map(|raw| {
                DateTime::parse_from_rfc3339(raw)
                    .map(|t| t.with_timezone(&Utc))
                    .map_err(|_| anyhow!("invalid as_of `{raw}`: give an RFC 3339 time"))
            })
            .transpose()?;
        let project_runs = match self.one("project_runs") {
            None => BoardParams::DEFAULT_PROJECT_RUNS,
            Some(raw) => raw
                .parse::<usize>()
                .ok()
                .filter(|n| (1..=BoardParams::MAX_PROJECT_RUNS).contains(n))
                .ok_or_else(|| {
                    anyhow!(
                        "invalid project_runs `{raw}`: give a whole number from 1 to {}",
                        BoardParams::MAX_PROJECT_RUNS
                    )
                })?,
        };
        let project_runs = match route {
            Route::Board(_) | Route::Map(_) | Route::Resource(..) => project_runs,
            _ => 0,
        };
        Ok(BoardParams {
            scope,
            as_of,
            project_runs,
            ..BoardParams::live(now)
        })
    }
}

fn decode(raw: &str) -> Result<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let (byte, used) = match bytes[i] {
            b'+' => (b' ', 1),
            b'%' => {
                let pair = bytes.get(i + 1..i + 3).context("bad percent escape")?;
                let text = std::str::from_utf8(pair).context("bad percent escape")?;
                (
                    u8::from_str_radix(text, 16).context("bad percent escape")?,
                    3,
                )
            }
            other => (other, 1),
        };
        out.push(byte);
        i += used;
    }
    String::from_utf8(out).context("not UTF-8")
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use horch_core::runtime::MapEnv;
    use horch_core::taskledger::model::Actor;
    use horch_core::taskledger::runs::{self, NewRun};
    use horch_core::taskledger::tasks::{self, NewTask};
    use horch_core::taskledger::Store;
    use horch_core::telemetry::collect::{Collector, Probing};
    use horch_core::usage::Locations;
    use serde_json::Value;

    use super::*;
    use crate::cmd::telemetry::collector::Live;

    struct Fixture {
        _tmp: tempfile::TempDir,
        db: PathBuf,
        runtime: RuntimeContext,
    }

    fn fixture(with_run: bool) -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("ledger.sqlite3");
        if with_run {
            seed(&db);
        }
        let env = MapEnv::new("/")
            .with("HORCH_LEDGER_DB", &db.to_string_lossy())
            .with(
                "HORCH_STATE_DIR",
                &tmp.path().join("state").to_string_lossy(),
            )
            .with("HORCH_TELEMETRY_PORT", "0");
        let runtime = RuntimeContext::from_env(&env).unwrap();
        Fixture {
            _tmp: tmp,
            db,
            runtime,
        }
    }

    fn seed(db: &Path) {
        let mut store = Store::open(db).unwrap();
        store
            .immediate(|tx| {
                let run = runs::create(
                    tx,
                    Path::new("/repo"),
                    &NewRun {
                        slug: "board".into(),
                        run_branch: Some("fleet/board".into()),
                        ..Default::default()
                    },
                )?;
                let task = NewTask::work("alpha", "tickets/alpha.md", "dev");
                tasks::add(tx, &run, &task, Actor::Orchestrator)
            })
            .unwrap();
    }

    fn call(f: &Fixture, path: &str, query: &str) -> (u16, Value) {
        let reply = serve(&f.runtime, &BTreeSet::new(), path, query);
        (reply.status, serde_json::from_slice(&reply.body).unwrap())
    }

    #[test]
    fn get_runs_lists_the_ledger_runs_with_schema_version_1() {
        let f = fixture(true);
        let (status, body) = call(&f, "/api/runs", "");
        assert_eq!(status, 200);
        assert_eq!(body["schema_version"], 1);
        assert_eq!(body["default_run"], "board");
        assert_eq!(body["workspaces"][0]["runs"][0]["slug"], "board");
    }

    #[test]
    fn get_board_serves_the_run_and_its_tasks() {
        let f = fixture(true);
        let (status, body) = call(&f, "/api/runs/board/board", "scope=project&project_runs=5");
        assert_eq!(status, 200);
        assert_eq!(body["schema_version"], 1);
        assert_eq!(body["scope"], "project");
        assert_eq!(body["run"]["branch"], "fleet/board");
        assert_eq!(body["tasks"][0]["title"], "alpha");
        assert_eq!(body["tasks"][0]["state"], "queued");
    }

    #[test]
    fn get_map_serves_the_resource_map_of_a_run_and_404_for_an_unknown_run() {
        let f = fixture(true);
        let (status, body) = call(&f, "/api/runs/board/map", "scope=project");
        assert_eq!(status, 200);
        assert_eq!(body["treemap"], serde_json::json!([]));
        assert_eq!(call(&f, "/api/runs/nope/map", "").0, 404);
    }

    #[test]
    fn get_task_dive_finds_a_task_by_its_t_number() {
        let f = fixture(true);
        let (status, body) = call(&f, "/api/runs/board/tasks/T-1", "");
        assert_eq!(status, 200);
        assert_eq!(body["task"]["title"], "alpha");
        assert_eq!(body["questions"]["recorded"], false);
    }

    fn queue_phase(db: &Path, phase: &str) {
        let mut store = Store::open(db).unwrap();
        store
            .immediate(|tx| {
                let run = runs::of_project(tx, Path::new("/repo"))?.remove(0);
                let task = NewTask {
                    phase: Some(phase.into()),
                    ..NewTask::work("Phase", "tickets/phase.md", "opus")
                };
                tasks::add(tx, &run, &task, Actor::Orchestrator)
            })
            .unwrap();
    }

    #[test]
    fn get_workflow_names_the_workflow_of_a_run_and_is_empty_without_one() {
        let f = fixture(true);
        let (status, body) = call(&f, "/api/runs/board/workflow", "");
        assert_eq!(
            (status, &body["workflows"], &body["nodes"]),
            (200, &serde_json::json!([]), &serde_json::json!([]))
        );
        queue_phase(&f.db, "wf-video/01");
        queue_phase(&f.db, "deleted-one/01");
        let (_, body) = call(&f, "/api/runs/board/workflow", "");
        let title = WorkflowCatalog::bundled().load("wf-video").unwrap().title;
        assert_eq!(
            body["workflows"],
            serde_json::json!([
                {"id": "deleted-one", "name": "deleted-one"},
                {"id": "wf-video", "name": title},
            ])
        );
        assert_eq!(body["nodes"][1]["id"], "wf-video/01");
        assert_eq!(body["nodes"][1]["state"], "queued");
        assert_eq!(body["nodes"][1]["task"], "T-2");
        assert_eq!(call(&f, "/api/runs/nope/workflow", "").0, 404);
    }

    #[test]
    fn get_refuses_bad_parameters_with_400_and_names_the_field() {
        let f = fixture(true);
        for (query, field) in [
            ("as_of=yesterday", "as_of"),
            ("scope=fleet", "scope"),
            ("project_runs=0", "project_runs"),
            ("project_runs=51", "project_runs"),
        ] {
            let (status, body) = call(&f, "/api/runs/board/board", query);
            assert_eq!(status, 400, "{query}");
            assert!(
                body["error"].as_str().unwrap().contains(field),
                "{query}: {body}"
            );
        }
        let (status, body) = call(&f, "/api/runs/board/resource", "");
        assert_eq!(
            (status, body["error"].as_str().unwrap().contains("path")),
            (400, true)
        );
    }

    #[test]
    fn get_answers_404_for_an_unknown_run_task_chain_or_route() {
        let f = fixture(true);
        let cases = [
            ("/api/runs/nope/board", "no run `nope`"),
            ("/api/runs/board/tasks/T-9", "no task `T-9` in run `board`"),
            ("/api/runs/board/chains/7", "no chain `7` in run `board`"),
            ("/api/runs/board/other", "not found"),
        ];
        for (path, error) in cases {
            let (status, body) = call(&f, path, "");
            assert_eq!(
                (status, body["error"].as_str().unwrap()),
                (404, error),
                "{path}"
            );
        }
    }

    #[test]
    fn without_a_ledger_the_list_is_empty_and_a_board_is_404() {
        let f = fixture(false);
        let (status, body) = call(&f, "/api/runs", "");
        assert_eq!(
            (status, body["workspaces"].as_array().unwrap().len()),
            (200, 0)
        );
        assert_eq!(call(&f, "/api/runs/board/board", "").0, 404);
        assert!(!f.db.exists(), "a read must not create the ledger");
    }

    fn set_orchestrator(db: &Path, record_id: &str) {
        let store = Store::open(db).unwrap();
        store
            .conn()
            .execute_batch(&format!(
                "INSERT INTO workers (worker_id, run_id, kind, persona, role, host, attempt, status,
                    legacy_record_id)
                 SELECT 'orch-1', run_id, 'orchestrator', 'orchestrator', 'orchestrator', 'local', 1,
                    'working', '{record_id}' FROM runs;
                 UPDATE runs SET orchestrator_worker_id = 'orch-1';"
            ))
            .unwrap();
    }

    fn list_with_live(f: &Fixture, live: &[&str]) -> Value {
        let live: BTreeSet<String> = live.iter().map(|id| id.to_string()).collect();
        let reply = serve(&f.runtime, &live, "/api/runs", "");
        serde_json::from_slice(&reply.body).unwrap()
    }

    #[test]
    fn the_list_names_an_orchestrator_only_while_its_session_is_live() {
        let f = fixture(true);
        set_orchestrator(&f.db, "rec-orch");

        let dead = list_with_live(&f, &[]);
        let live = list_with_live(&f, &["rec-orch"]);

        assert_eq!(dead["workspaces"][0]["orchestrator"], Value::Null);
        assert_eq!(
            live["workspaces"][0]["orchestrator"]["record_id"],
            "rec-orch"
        );
    }

    #[test]
    fn the_cached_list_changes_when_the_ledger_changes() {
        let f = fixture(true);
        let before = list_with_live(&f, &[]);
        let mut store = Store::open(&f.db).unwrap();
        store
            .immediate(|tx| {
                runs::create(
                    tx,
                    Path::new("/repo"),
                    &NewRun {
                        slug: "second".into(),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        drop(store);

        let after = list_with_live(&f, &[]);

        let slugs = |list: &Value| -> Vec<String> {
            list["workspaces"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|w| w["runs"].as_array().unwrap().clone())
                .map(|r| r["slug"].as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(slugs(&before), ["board"]);
        assert_eq!(slugs(&after).len(), 2, "{after}");
    }

    #[test]
    fn is_runs_path_matches_the_prefix_as_a_whole_segment() {
        assert!(is_runs_path("/api/runs"));
        assert!(is_runs_path("/api/runs/x/board"));
        assert!(!is_runs_path("/api/runsx"));
    }

    fn locations(home: PathBuf) -> Locations {
        Locations {
            claude_projects: home.join(".claude/projects"),
            codex_sessions: home.join(".codex/sessions"),
            pi_sessions: home.join(".pi/agent/sessions"),
            opencode_db: home.join("opencode.db"),
            sqlite3: PathBuf::from("sqlite3"),
            home,
        }
    }

    fn post(port: u16, path: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let raw = format!(
            "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}"
        );
        stream.write_all(raw.as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    #[test]
    fn post_to_api_runs_is_405_and_leaves_the_ledger_unchanged() {
        let f = fixture(true);
        let before = std::fs::read(&f.db).unwrap();
        let state = f.runtime.paths.state_root.clone();
        let collector = Collector::open_in(
            &f.runtime,
            locations(state.join("home")),
            Probing::Never,
            clock::now(),
        )
        .unwrap();
        let live = Live {
            shared: collector.shared(),
            wake: Arc::default(),
        };
        let server = super::super::start_with(&f.runtime, live, super::super::IDLE).unwrap();
        let port: u16 = server
            .url()
            .trim_end_matches('/')
            .rsplit(':')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        for path in ["/api/runs", "/api/runs/board/board"] {
            let answer = post(port, path);
            assert!(answer.starts_with("HTTP/1.1 405"), "{path}: {answer}");
        }
        assert_eq!(std::fs::read(&f.db).unwrap(), before);
    }
}
