use std::collections::BTreeMap;

use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, Utc};
use horch_core::clock;
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger;
use horch_core::telemetry::query::run_board::types::{
    BoardParams, BoardScope, RunList, SCHEMA_VERSION,
};
use horch_core::telemetry::query::run_board::{
    query_chain_dive, query_resource_dive, query_run_board, query_run_list, query_task_dive,
    RunBoardMiss,
};
use rusqlite::Connection;
use serde::Serialize;

use super::{runs_file, Reply};

pub const PREFIX: &str = "/api/runs";

enum Target {
    Query(Route),
    File(String),
}

enum Route {
    List,
    Board(String),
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

pub fn get(runtime: &RuntimeContext, path: &str, query: &str) -> Reply {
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
        Ok(params) => params,
        Err(e) => return Reply::error(400, &format!("{e:#}")),
    };
    let store = match taskledger::open_existing_read_only(runtime) {
        Ok(store) => store,
        Err(e) => return Reply::error(500, &format!("{e:#}")),
    };
    let answer = match &store {
        Some(store) => answer(store.conn(), &route, &query, &params),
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
        [view] if view == "resource" => Route::Resource(slug, String::new()),
        [view, task] if view == "tasks" => Route::Task(slug, task.clone()),
        [view, chain] if view == "chains" => Route::Chain(slug, chain.clone()),
        _ => return None,
    };
    Some(Target::Query(route))
}

fn answer(
    conn: &Connection,
    route: &Route,
    query: &Query,
    params: &BoardParams,
) -> Result<serde_json::Value> {
    match route {
        Route::List => json(query_run_list(conn, query.one("project"), params.now)?),
        Route::Board(slug) => json(query_run_board(conn, slug, params)?),
        Route::Task(slug, task) => json(query_task_dive(conn, slug, task, params)?),
        Route::Resource(slug, path) => json(query_resource_dive(conn, slug, path, params)?),
        Route::Chain(slug, chain) => json(query_chain_dive(conn, slug, chain, params)?),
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
            Route::Board(_) => project_runs,
            _ => 0,
        };
        Ok(BoardParams {
            scope,
            as_of,
            project_runs,
            now,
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
        let reply = get(&f.runtime, path, query);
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
    fn get_task_dive_finds_a_task_by_its_t_number() {
        let f = fixture(true);
        let (status, body) = call(&f, "/api/runs/board/tasks/T-1", "");
        assert_eq!(status, 200);
        assert_eq!(body["task"]["title"], "alpha");
        assert_eq!(body["messages"]["recorded"], false);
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
        let collector = Collector::open_at(
            &state,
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
