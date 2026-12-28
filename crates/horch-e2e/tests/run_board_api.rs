#![cfg(unix)]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime};

use horch_core::taskledger::Store;
use horch_e2e::harness::{self, copy_tree, fixtures, Harness};
use read_only::shared_board;
use serde_json::{json, Value};

const SERVER_NOW: &str = "2026-12-19T18:00:00Z";
const TICKET_WORDS: &str = "sentinel-ticket-7f3a";
const EVENT_WORDS: &str = "sentinel-event-9c1b";
const DONE_WORDS: &str = "sentinel-done-4d2e";
const TRANSCRIPT_WORDS: &str = "sentinel-transcript-6a8f";
const IDEA_WORDS: &str = "sentinel-idea-2b5c";
const OUTSIDE_WORDS: &str = "sentinel-outside-8e0d";
const SOLO: &str = "solo-beta-fix";
const LIVE_PERSONA: &str = "codex-terra";
const NOT_ALLOWED: &str = "file kind is not allowed on the run board";
const GONE: &str = "recorded file is no longer on disk";

struct World {
    h: Harness,
    alpha_worker: String,
    solo_worker: String,
}

#[derive(Clone, Copy, PartialEq)]
enum AlphaWorker {
    LedgerOnly,
    LivePane,
}

fn ledger_harness(name: &str) -> Harness {
    let mut h = Harness::new(name).with_git();
    let db = h.root.join("ledger.sqlite3");
    h.set("HORCH_LEDGER_DB", db.to_string_lossy());
    h.set("HORCH_NO_WAKE", "1");
    h.set("HORCH_NO_WATCHDOG", "1");
    h.set("HORCH_NOW", SERVER_NOW);
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.set("HORCH_FAKE_SCENARIO", "exec,stay");
    let quota = fixtures().join("quota/all-ok.json");
    h.set("HORCH_QUOTA_FILE", quota.to_string_lossy());
    let trap = format!(
        "#!/bin/sh\necho \"$@\" >> '{}'\nexit 1\n",
        h.root.join("gh-calls").display()
    );
    h.write_bin("gh", trap.as_bytes());
    h
}

fn horch_at(h: &Harness, time: &str, worker: Option<&str>, args: &[&str]) -> Command {
    let mut cmd = h.horch(args);
    cmd.env("HORCH_NOW", time);
    if let Some(worker) = worker {
        cmd.env("HORCH_WORKER_ID", worker);
    }
    cmd
}

fn succeed(mut cmd: Command) -> String {
    let out = cmd.output().expect("running horch");
    assert!(
        out.status.success(),
        "{cmd:?}\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn ledger(h: &Harness, time: &str, args: &[&str]) -> String {
    succeed(horch_at(h, time, None, args))
}

fn as_worker(h: &Harness, time: &str, worker: &str, args: &[&str]) -> String {
    succeed(horch_at(h, time, Some(worker), args))
}

fn new_run(h: &Harness, time: &str, slug: &str) {
    let args = [
        "ledger",
        "run",
        "new",
        slug,
        "--no-push",
        "--steps",
        "check,land,cleanup",
        "--check",
        "true",
    ];
    ledger(h, time, &args);
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
    std::fs::write(path, text).expect("writing a fixture");
}

fn write_ticket(h: &Harness, path: &str, persona: &str) {
    let text = format!(
        "# Ticket\n\n**Persona:** primary `{persona}` · **Parallel:** yes\n\
         **Own:** `src/lib.rs`\n\nTicket body {TICKET_WORDS}.\n"
    );
    write(&h.project.join(path), &text);
}

fn ledger_worker(h: &Harness, time: &str, run: &str, persona: &str) -> String {
    let args = [
        "ledger",
        "worker",
        "new",
        "--persona",
        persona,
        "--run",
        run,
    ];
    ledger(h, time, &args).trim().to_string()
}

fn spawned_worker(h: &Harness, time: &str) -> String {
    let args = [
        "spawn",
        LIVE_PERSONA,
        "--from-pane",
        "w1:p1",
        "--no-tile",
        "--force",
    ];
    ledger(h, time, &args);
    let board = ["ledger", "status", "--run", "alpha", "--json"];
    let board = horch_at(h, time, None, &board)
        .output()
        .expect("running horch");
    let status: Value = serde_json::from_slice(&board.stdout).expect("status JSON");
    status["workers"]
        .as_array()
        .expect("workers")
        .iter()
        .find(|w| w["worker"]["kind"] == "worker")
        .and_then(|w| w["worker"]["worker_id"].as_str())
        .expect("spawn wrote a worker row")
        .to_string()
}

fn abandoned_runs(h: &Harness) {
    let mut solo = horch_at(h, "2026-12-19T08:00:00Z", None, &[]);
    solo.args(["ledger", "run", "new", "homeless", "--no-push"]);
    solo.env_remove("HORCH_WORKSPACE_ID");
    succeed(solo);
    let close = |time: &str, run: &str| {
        let args = ["ledger", "run", "close", "--run", run, "--abandon", "old"];
        ledger(h, time, &args);
    };
    close("2026-12-19T08:30:00Z", "homeless");
    new_run(h, "2026-12-19T09:00:00Z", "old");
    close("2026-12-19T09:30:00Z", "old");
}

fn shipped_run(h: &Harness) {
    let plan = h.project.join("ai_docs/plans/shipped");
    write(&plan.join("brief.md"), "# brief\n");
    write(&plan.join("spec.md"), "# spec\n");
    write(&plan.join("tickets/MAP.md"), "# map\n");
    new_run(h, "2026-12-19T10:00:00Z", "shipped");
    let ticket = "ai_docs/plans/shipped/tickets/01.md";
    write_ticket(h, ticket, "opus");
    let mut add = vec!["ledger", "add", "--run", "shipped", "--file", ticket];
    add.extend(["--primary", "opus", "--own", "worker.txt"]);
    add.extend(["--check", "test -f worker.txt"]);
    ledger(h, "2026-12-19T10:01:00Z", &add);
    let w = ledger_worker(h, "2026-12-19T10:02:00Z", "shipped", "opus");
    finish_task(h, &w);
    ledger(
        h,
        "2026-12-19T10:40:00Z",
        &["ledger", "run", "gate", "--run", "shipped"],
    );
    ledger(
        h,
        "2026-12-19T10:45:00Z",
        &["ledger", "run", "close", "--run", "shipped"],
    );
}

fn finish_task(h: &Harness, worker: &str) {
    as_worker(h, "2026-12-19T10:03:00Z", worker, &["ledger", "claim"]);
    let made = as_worker(
        h,
        "2026-12-19T10:04:00Z",
        worker,
        &["ledger", "worktree", "new", "feature"],
    );
    let tree = made
        .lines()
        .find_map(|l| l.strip_prefix("path: "))
        .expect("a worktree path");
    write(&Path::new(tree).join("worker.txt"), "work\n");
    for args in [
        &["add", "worker.txt"][..],
        &["commit", "--quiet", "--no-gpg-sign", "-m", "work"],
    ] {
        let mut git = h.git_cmd(args);
        git.current_dir(tree);
        succeed(git);
    }
    as_worker(
        h,
        "2026-12-19T10:20:00Z",
        worker,
        &["ledger", "finish", "--wait"],
    );
    as_worker(
        h,
        "2026-12-19T10:30:00Z",
        worker,
        &["ledger", "done", &format!("Shipped it. {DONE_WORDS}")],
    );
}

fn alpha_run(h: &Harness, kind: AlphaWorker) -> String {
    write(&h.project.join("ai_docs/plans/alpha/brief.md"), "# brief\n");
    new_run(h, "2026-12-19T12:00:00Z", "alpha");
    let persona = match kind {
        AlphaWorker::LedgerOnly => "opus",
        AlphaWorker::LivePane => LIVE_PERSONA,
    };
    let map = "ai_docs/plans/alpha/tickets/MAP.md";
    for ticket in ["01.md", "02.md"] {
        write_ticket(h, &format!("ai_docs/plans/alpha/tickets/{ticket}"), persona);
    }
    write(
        &h.project.join(map),
        "# Map\n\n| # | Title | Blocked by | Wave |\n|---|---|---|---|\n\
         | [01](01.md) | Parser | - | 1 |\n| [02](02.md) | Lexer | 01 | 2 |\n",
    );
    let add = ["ledger", "add-map", map, "--run", "alpha"];
    ledger(h, "2026-12-19T12:01:00Z", &add);
    let worker = match kind {
        AlphaWorker::LedgerOnly => ledger_worker(h, "2026-12-19T12:01:30Z", "alpha", persona),
        AlphaWorker::LivePane => spawned_worker(h, "2026-12-19T12:02:00Z"),
    };
    as_worker(h, "2026-12-19T12:03:00Z", &worker, &["ledger", "claim"]);
    let note = format!("parser compiles {EVENT_WORDS}");
    as_worker(
        h,
        "2026-12-19T12:04:00Z",
        &worker,
        &["ledger", "progress", &note],
    );
    worker
}

fn solo_run(h: &Harness) -> String {
    let task = ["ledger", "task", "beta fix", "--persona", "opus"];
    ledger(h, "2026-12-19T13:00:00Z", &task);
    let worker = ledger_worker(h, "2026-12-19T13:02:00Z", SOLO, "opus");
    as_worker(h, "2026-12-19T13:03:00Z", &worker, &["ledger", "claim"]);
    worker
}

fn seeded_with(name: &str, kind: AlphaWorker) -> World {
    let h = ledger_harness(name);
    if kind == AlphaWorker::LivePane {
        h.seed_workspaces(&[("w1", "alpha", 1)]);
    }
    write(
        &h.project.join("ai_docs/plans/idea-x/brief.md"),
        &format!("# idea\n{IDEA_WORDS}\n"),
    );
    abandoned_runs(&h);
    shipped_run(&h);
    let alpha_worker = alpha_run(&h, kind);
    let solo_worker = solo_run(&h);
    World {
        h,
        alpha_worker,
        solo_worker,
    }
}

fn seeded(name: &str) -> World {
    seeded_with(name, AlphaWorker::LedgerOnly)
}

struct Served {
    child: Child,
    port: u16,
    token: String,
}

impl Drop for Served {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            let pid = self.child.id();
            if let Some(started) = horch_core::procid::start_time(pid) {
                horch_core::procid::signal_same(pid, started, libc::SIGTERM);
            }
            let _ = self.child.wait();
        }
    }
}

fn write_token(h: &Harness) -> String {
    let dir = horch_core::harness::codex::page_key_dir(&h.state).unwrap();
    let text = std::fs::read_to_string(dir.join("telemetry.json")).unwrap();
    let access: Value = serde_json::from_str(&text).unwrap();
    access["token"].as_str().unwrap().to_string()
}

fn serve(h: &Harness) -> Served {
    let child = h
        .horch(&["telemetry"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("starting horch telemetry");
    let file = h.state.join("telemetry/server.json");
    let info: Value = harness::wait_for("telemetry/server.json", || {
        serde_json::from_str(&std::fs::read_to_string(&file).ok()?).ok()
    });
    let served = Served {
        child,
        port: u16::try_from(info["port"].as_u64().expect("port")).expect("a port"),
        token: write_token(h),
    };
    harness::wait_for("a snapshot after 1 tick", || {
        let got = get(&served, "/api/snapshot");
        let body: Value = serde_json::from_str(&got.body).ok()?;
        (got.status == 200 && body["server"]["tick_count"].as_u64()? >= 1).then_some(())
    });
    served
}

mod read_only {
    use std::sync::{Arc, Mutex, PoisonError, Weak};

    use super::{seeded, serve, write, Served, World, OUTSIDE_WORDS};

    pub struct ReadOnlyBoard {
        server: Served,
        world: World,
    }

    static LIVE_BOARD: Mutex<Weak<ReadOnlyBoard>> = Mutex::new(Weak::new());

    pub fn shared_board() -> Arc<ReadOnlyBoard> {
        let mut live = LIVE_BOARD.lock().unwrap_or_else(PoisonError::into_inner);
        live.upgrade().unwrap_or_else(|| {
            let board = Arc::new(ReadOnlyBoard::start());
            *live = Arc::downgrade(&board);
            board
        })
    }

    impl ReadOnlyBoard {
        fn start() -> Self {
            let world = seeded("rbapi-shared");
            write(&world.h.root.join("outside.md"), OUTSIDE_WORDS);
            let server = serve(&world.h);
            Self { server, world }
        }

        pub fn server(&self) -> &Served {
            &self.server
        }

        pub fn absolute_project_path(&self, path: &str) -> String {
            let path = self.world.h.project.join(path);
            path.to_string_lossy().into_owned()
        }

        pub fn assert_no_gh_call(&self) {
            super::assert_no_gh_call(&self.world.h);
        }
    }
}

struct Resp {
    status: u16,
    body: String,
}

impl Resp {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("{e}: {}", self.body))
    }
}

fn send(s: &Served, method: &str, path: &str, headers: &[(&str, String)], body: &str) -> Resp {
    let mut raw = format!("{method} {path} HTTP/1.1\r\nConnection: close\r\n");
    for (name, value) in headers {
        raw.push_str(&format!("{name}: {value}\r\n"));
    }
    raw.push_str(&format!("Content-Length: {}\r\n\r\n{body}", body.len()));
    let mut stream = TcpStream::connect(("127.0.0.1", s.port)).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(60)))
        .expect("a timeout");
    stream.write_all(raw.as_bytes()).expect("send");
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).expect("read");
    let text = String::from_utf8_lossy(&bytes);
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    Resp {
        status: head
            .split(' ')
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0),
        body: body.to_string(),
    }
}

fn host(s: &Served) -> (&'static str, String) {
    ("Host", format!("127.0.0.1:{}", s.port))
}

fn credentials(s: &Served) -> Vec<(&'static str, String)> {
    vec![
        host(s),
        ("Origin", format!("http://127.0.0.1:{}", s.port)),
        ("X-Horch-Token", s.token.clone()),
    ]
}

fn get(s: &Served, path: &str) -> Resp {
    send(s, "GET", path, &[host(s)], "")
}

fn ok(s: &Served, path: &str) -> Value {
    let got = get(s, path);
    assert_eq!(got.status, 200, "{path}: {}", got.body);
    got.json()
}

fn assert_refused(s: &Served, path: &str, status: u16, error: &str) {
    let got = get(s, path);
    assert_eq!(got.status, status, "{path}: {}", got.body);
    assert_eq!(got.json()["error"], error, "{path}");
}

fn encoded(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn file_url(run: &str, path: &str) -> String {
    format!("/api/runs/{run}/file?path={}", encoded(path))
}

fn texts<'a>(rows: &'a Value, key: &str) -> Vec<&'a str> {
    rows.as_array()
        .unwrap_or_else(|| panic!("not a list: {rows:#}"))
        .iter()
        .map(|row| row[key].as_str().unwrap_or_default())
        .collect()
}

fn row<'a>(rows: &'a Value, key: &str, value: &str) -> &'a Value {
    rows.as_array()
        .and_then(|all| all.iter().find(|r| r[key] == value))
        .unwrap_or_else(|| panic!("no row with {key}={value} in {rows:#}"))
}

fn assert_no_gh_call(h: &Harness) {
    let calls = std::fs::read_to_string(h.root.join("gh-calls")).unwrap_or_default();
    assert_eq!(calls, "", "the run board called gh");
}

fn assert_headline(headline: &Value, done: u64, total: u64, open: u64) {
    assert_eq!(
        headline["done_by_work_time"]["done_tasks"], done,
        "{headline:#}"
    );
    assert_eq!(
        headline["done_by_work_time"]["total_tasks"], total,
        "{headline:#}"
    );
    assert_eq!(headline["left"]["open_tasks"], open, "{headline:#}");
    let parts = ["done_by_work_time", "left", "lands_in", "waits_on_you"]
        .map(|part| headline[part]["text"].as_str().unwrap_or_default());
    assert_eq!(headline["text"], parts.join(" · "), "{headline:#}");
}

#[test]
fn the_run_list_groups_runs_by_workspace_with_active_runs_first() {
    let board = shared_board();
    let s = board.server();
    let list = ok(s, "/api/runs");
    assert_eq!(list["default_run"], SOLO);
    assert_eq!(list["default_mode"], "checkin");
    assert_eq!(
        texts(&list["workspaces"], "label"),
        ["w1", "(no workspace)"]
    );
    let runs = &list["workspaces"][0]["runs"];
    assert_eq!(texts(runs, "slug"), [SOLO, "alpha", "shipped", "old"]);
    assert_eq!(
        texts(runs, "status"),
        ["active", "active", "done", "abandoned"]
    );
    assert_eq!(texts(&list["workspaces"][1]["runs"], "slug"), ["homeless"]);
    assert_headline(&runs[0]["headline"], 0, 1, 1);
    assert_headline(&runs[1]["headline"], 0, 2, 2);
    assert_eq!(runs[1]["stage_line"]["current"], "build");
    assert!(runs[2]["headline"].is_null(), "{runs:#}");
    assert!(runs[2]["stage_line"].is_null(), "{runs:#}");
    assert_headline(&list["workspaces"][0]["workspace_total_headline"], 0, 3, 3);
    assert!(list["workspaces"][1]["workspace_total_headline"].is_null());
    board.assert_no_gh_call();
}

#[test]
fn the_run_list_shows_a_plan_folder_with_no_run_as_an_idea_without_its_text() {
    let board = shared_board();
    let s = board.server();
    let got = get(s, "/api/runs");
    assert_eq!(got.status, 200, "{}", got.body);
    let ideas = &got.json()["pre_run_ideas"];
    assert_eq!(texts(ideas, "slug"), ["idea-x"]);
    assert_eq!(ideas[0]["estimate"], "not estimated");
    assert_eq!(ideas[0]["stage_line"]["current"], "brief");
    assert!(!got.body.contains(IDEA_WORDS), "{}", got.body);
}

fn assert_board(s: &Served, run: &str, status: &str, stage: &str) {
    let board = ok(s, &format!("/api/runs/{run}/board"));
    assert_eq!(board["run"]["status"], status, "{run}");
    assert_eq!(board["stage_line"]["current"], stage, "{run}");
    assert_eq!(board["plan_folder"]["recorded"], true, "{run}");
    for key in ["headline", "time_to_land"] {
        assert!(board[key].is_object(), "{run} {key}: {board:#}");
    }
}

fn assert_dives(s: &Served, run: &str, own: &str, tasks: &[&str]) {
    let dive = ok(s, &format!("/api/runs/{run}/tasks/T-1"));
    assert_eq!(dive["task"]["seq"], 1, "{run}");
    let resource = ok(
        s,
        &format!("/api/runs/{run}/resource?path={}", encoded(own)),
    );
    assert_eq!(
        resource["tasks"].as_array().map(Vec::len),
        Some(tasks.len())
    );
    let chain = ok(s, &format!("/api/runs/{run}/chains/longest"));
    assert_eq!(chain["tasks"].as_array().map(Vec::len), Some(tasks.len()));
}

#[test]
fn the_board_and_dive_routes_answer_for_an_active_and_a_closed_run_without_gh() {
    let board = shared_board();
    let s = board.server();
    assert_board(s, "alpha", "active", "build");
    assert_board(s, "shipped", "done", "closed");
    assert_dives(s, "alpha", "src/lib.rs", &["T-1", "T-2"]);
    assert_dives(s, "shipped", "worker.txt", &["T-1"]);
    let shipped = ok(s, "/api/runs/shipped/tasks/T-1");
    assert!(
        shipped["summary"].as_str().unwrap().contains(DONE_WORDS),
        "{shipped:#}"
    );
    let active = get(s, "/api/runs/alpha/tasks/T-1");
    assert!(active.body.contains(EVENT_WORDS), "{}", active.body);
    board.assert_no_gh_call();
}

#[test]
fn unknown_names_get_404_and_bad_parameters_get_400() {
    let board = shared_board();
    let s = board.server();
    assert_refused(s, "/api/runs/nope/board", 404, "no run `nope`");
    assert_refused(s, &file_url("nope", "notes.txt"), 404, "no run `nope`");
    let task = "no task `T-9` in run `alpha`";
    assert_refused(s, "/api/runs/alpha/tasks/T-9", 404, task);
    let chain = "no chain `7` in run `alpha`";
    assert_refused(s, "/api/runs/alpha/chains/7", 404, chain);
    for query in ["as_of=yesterday", "scope=fleet"] {
        let got = get(s, &format!("/api/runs/alpha/board?{query}"));
        assert_eq!(got.status, 400, "{query}: {}", got.body);
    }
}

fn task_file_of<'a>(dive: &'a Value, kind: &str) -> &'a str {
    row(&dive["files"], "kind", kind)["path"]
        .as_str()
        .expect("a path")
}

#[test]
fn the_file_route_serves_a_ticket_from_disk_and_then_from_its_snapshot() {
    let w = seeded("rbapi-ticket");
    let s = serve(&w.h);
    let ticket = "ai_docs/plans/alpha/tickets/01.md";
    let url = file_url("alpha", ticket);
    let disk = ok(&s, &url);
    assert_eq!(
        (disk["kind"].as_str(), disk["source"].as_str()),
        (Some("ticket"), Some("disk"))
    );
    assert!(disk["content"].as_str().unwrap().contains(TICKET_WORDS));
    std::fs::remove_file(w.h.project.join(ticket)).unwrap();
    let kept = ok(&s, &url);
    assert_eq!(kept["source"], "snapshot");
    assert_eq!(kept["content"], disk["content"]);
}

#[test]
fn the_file_route_serves_the_handoff_and_the_finish_reports_of_a_run() {
    let w = seeded("rbapi-report");
    let handoff = w.h.state.join("handoffs/solo-next.md");
    write(&handoff, "next: write the parser\n");
    let handoff = handoff.to_string_lossy().into_owned();
    as_worker(
        &w.h,
        "2026-12-19T13:30:00Z",
        &w.solo_worker,
        &["ledger", "handoff", &handoff],
    );
    let s = serve(&w.h);
    let solo = ok(&s, &format!("/api/runs/{SOLO}/tasks/T-1"));
    let got = ok(&s, &file_url(SOLO, task_file_of(&solo, "handoff")));
    assert_eq!(got["kind"], "handoff");
    assert_eq!(got["content"], "next: write the parser\n");

    let dive = ok(&s, "/api/runs/shipped/tasks/T-1");
    let report = ok(&s, &file_url("shipped", task_file_of(&dive, "report")));
    assert_eq!(report["kind"], "report");
    let board = ok(&s, "/api/runs/shipped/board");
    let gate = row(&board["run_files"]["value"], "label", "run gate log");
    let log = ok(&s, &file_url("shipped", gate["path"].as_str().unwrap()));
    assert!(log["content"].as_str().unwrap().contains("# exit: Some(0)"));
}

#[test]
fn the_file_route_refuses_a_path_that_the_run_does_not_name() {
    let board = shared_board();
    let s = board.server();
    let brief = "ai_docs/plans/idea-x/brief.md";
    let absolute = board.absolute_project_path(brief);
    for path in [
        "notes.txt",
        brief,
        &absolute,
        "../../outside.md",
        "ai_docs/plans/shipped/tickets/01.md",
    ] {
        let error = "file is not referenced by run `alpha`";
        assert_refused(s, &file_url("alpha", path), 403, error);
    }
}

fn name_as_handoff(w: &World, path: &str) {
    let text = format!("handoff: {path}");
    as_worker(
        &w.h,
        "2026-12-19T14:00:00Z",
        &w.alpha_worker,
        &["ledger", "progress", &text],
    );
}

fn denied_files(h: &Harness) -> Vec<String> {
    let outside = h.root.join("outside.md");
    write(&outside, OUTSIDE_WORDS);
    let mut paths: Vec<String> = [
        "session.jsonl",
        "spawn-brief.json",
        "briefs/opus.md",
        "bundles/opus/SKILL.md",
        "screens/w1p2.md",
        "pane-7.txt",
    ]
    .map(String::from)
    .to_vec();
    for path in &paths {
        write(&h.project.join(path), TRANSCRIPT_WORDS);
    }
    write(&h.project.join("blob.md"), "a\0b");
    std::os::unix::fs::symlink(&outside, h.project.join("escape.md")).unwrap();
    let transcript = h.home.join(".claude/projects/-work-alpha/live.md");
    write(&transcript, TRANSCRIPT_WORDS);
    paths.extend(
        [
            "blob.md",
            "escape.md",
            "../../outside.md",
            "ai_docs/../notes.txt",
        ]
        .map(String::from),
    );
    paths.push(outside.to_string_lossy().into_owned());
    paths.push(transcript.to_string_lossy().into_owned());
    paths
}

#[test]
fn the_file_route_refuses_each_denied_kind_even_when_the_run_names_it() {
    let w = seeded("rbapi-denied");
    let paths = denied_files(&w.h);
    for path in &paths {
        name_as_handoff(&w, path);
    }
    let s = serve(&w.h);
    for path in &paths {
        assert_refused(&s, &file_url("alpha", path), 403, NOT_ALLOWED);
    }
}

#[test]
fn the_file_route_refuses_the_gate_log_of_another_run() {
    let w = seeded("rbapi-gate");
    let s = serve(&w.h);
    let board = ok(&s, "/api/runs/shipped/board");
    let gate = row(&board["run_files"]["value"], "label", "run gate log");
    let log = gate["path"].as_str().unwrap();
    name_as_handoff(&w, log);
    assert_refused(&s, &file_url("alpha", log), 403, NOT_ALLOWED);
    let mut sibling = PathBuf::from(log);
    sibling.set_file_name("gate-unrecorded.log");
    write(&sibling, "# exit: Some(0)\n");
    let sibling = sibling.to_string_lossy().into_owned();
    name_as_handoff(&w, &sibling);
    assert_refused(&s, &file_url("alpha", &sibling), 403, NOT_ALLOWED);
}

#[test]
fn the_file_route_refuses_an_evidence_file_that_the_ledger_does_not_record_for_the_run() {
    let w = seeded("rbapi-unrecorded");
    let handoff = w.h.state.join("handoffs/solo-next.md");
    write(&handoff, "next: write the parser\n");
    as_worker(
        &w.h,
        "2026-12-19T13:30:00Z",
        &w.solo_worker,
        &["ledger", "handoff", &handoff.to_string_lossy()],
    );
    let s = serve(&w.h);
    let solo = ok(&s, &format!("/api/runs/{SOLO}/tasks/T-1"));
    let archived = task_file_of(&solo, "handoff");
    let unrecorded = Path::new(archived).with_file_name("unrecorded-handoff.md");
    write(&unrecorded, "not recorded\n");
    for path in [archived, &unrecorded.to_string_lossy()] {
        name_as_handoff(&w, path);
        assert_refused(&s, &file_url("alpha", path), 403, NOT_ALLOWED);
    }
}

#[test]
fn the_file_route_gets_404_for_a_named_file_that_is_gone_and_has_no_snapshot() {
    let w = seeded("rbapi-gone");
    name_as_handoff(&w, "notes/never-written.md");
    let s = serve(&w.h);
    let url = file_url("alpha", "notes/never-written.md");
    assert_refused(&s, &url, 404, GONE);
}

#[derive(Debug, PartialEq)]
struct LedgerMark {
    data_version: i64,
    modified: SystemTime,
    bytes: Vec<u8>,
}

fn ledger_mark(watch: &Store, db: &Path) -> LedgerMark {
    LedgerMark {
        data_version: watch
            .conn()
            .query_row("PRAGMA data_version", [], |r| r.get(0))
            .expect("data_version"),
        modified: std::fs::metadata(db).unwrap().modified().unwrap(),
        bytes: std::fs::read(db).unwrap(),
    }
}

fn run_routes() -> Vec<String> {
    let mut routes = vec!["/api/runs".to_string()];
    for run in ["alpha", "shipped"] {
        for route in ["board", "tasks/T-1", "resource?path=src%2Flib.rs"] {
            routes.push(format!("/api/runs/{run}/{route}"));
        }
        routes.push(format!("/api/runs/{run}/chains/longest"));
    }
    routes.push(file_url("alpha", "ai_docs/plans/alpha/tickets/01.md"));
    routes
}

#[test]
fn no_run_board_request_writes_the_task_ledger() {
    let w = seeded("rbapi-ro");
    let s = serve(&w.h);
    let db: PathBuf = w.h.root.join("ledger.sqlite3");
    let watch = Store::open_read_only(&db).expect("watching the ledger");
    let before = ledger_mark(&watch, &db);
    for route in run_routes() {
        ok(&s, &route);
    }
    for route in ["/api/runs", "/api/runs/alpha/board", "/api/runs/alpha/file"] {
        for method in ["POST", "PUT", "DELETE"] {
            for headers in [vec![host(&s)], credentials(&s)] {
                let got = send(&s, method, route, &headers, "{}");
                assert_eq!(got.status, 405, "{method} {route}: {}", got.body);
            }
        }
    }
    assert!(ledger_mark(&watch, &db) == before, "the ledger changed");
    name_as_handoff(&w, "notes.txt");
    assert_ne!(
        ledger_mark(&watch, &db).data_version,
        before.data_version,
        "the watch does not see a write"
    );
}

#[test]
fn a_foreign_host_gets_403_on_every_run_board_route() {
    let board = shared_board();
    let s = board.server();
    let foreign = [("Host", format!("evil.example:{}", s.port))];
    for route in run_routes() {
        let got = send(s, "GET", &route, &foreign, "");
        assert_eq!(got.status, 403, "{route}: {}", got.body);
        assert!(!got.body.contains(TICKET_WORDS), "{route}: {}", got.body);
    }
}

fn focus_calls(h: &Harness) -> Vec<String> {
    h.calls_of("herdr")
        .iter()
        .filter_map(|call| {
            let argv: Vec<&str> = call["argv"]
                .as_array()?
                .iter()
                .filter_map(Value::as_str)
                .collect();
            (argv.get(1) == Some(&"focus")).then(|| argv.join(" "))
        })
        .collect()
}

fn running_record_id(s: &Served) -> String {
    let board = ok(s, "/api/runs/alpha/board");
    let task = row(&board["tasks"], "state", "running");
    task["record_id"]
        .as_str()
        .unwrap_or_else(|| panic!("no record_id: {task:#}"))
        .to_string()
}

#[test]
fn jump_focuses_the_pane_of_a_running_task_once_and_only_with_credentials() {
    let w = seeded_with("rbapi-jump", AlphaWorker::LivePane);
    let s = serve(&w.h);
    let id = running_record_id(&s);
    let agents = ok(&s, "/api/agents");
    let agent = row(&agents["rows"], "record_id", &id);
    assert_eq!(agent["reachable"], true, "{agent:#}");
    let body = json!({ "record_id": id }).to_string();
    for missing in ["Host", "Origin", "X-Horch-Token"] {
        let headers: Vec<_> = credentials(&s)
            .into_iter()
            .filter(|(name, _)| *name != missing)
            .collect();
        let got = send(&s, "POST", "/api/focus", &headers, &body);
        assert_eq!(got.status, 403, "without {missing}: {}", got.body);
    }
    assert_eq!(focus_calls(&w.h), Vec::<String>::new());
    let got = send(&s, "POST", "/api/focus", &credentials(&s), &body);
    assert_eq!(got.status, 200, "{}", got.body);
    let pane = agent["pane_id"].as_str().expect("a pane");
    assert_eq!(focus_calls(&w.h), [format!("agent focus {pane}")]);
    assert_no_gh_call(&w.h);
}

fn files_below(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).expect("read_dir").flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(files_below(&path));
        } else {
            found.push(path);
        }
    }
    found
}

fn telemetry_store(h: &Harness) -> Vec<(PathBuf, String)> {
    files_below(&h.state.join("telemetry"))
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl") || p.ends_with("snapshot.json"))
        .map(|p| {
            let text = String::from_utf8_lossy(&std::fs::read(&p).unwrap()).into_owned();
            (p, text)
        })
        .collect()
}

fn add_sentinel_transcript(h: &Harness) {
    let projects = h.home.join(".claude/projects");
    copy_tree(&fixtures().join("claude"), &projects);
    let file = projects.join("-work-alpha/22222222-2222-4222-8222-222222222222.jsonl");
    let line = json!({
        "type": "user",
        "timestamp": "2026-12-19T12:05:00Z",
        "message": { "role": "user", "content": TRANSCRIPT_WORDS },
    });
    let text = std::fs::read_to_string(&file).unwrap();
    write(&file, &format!("{}\n{line}\n", text.trim_end()));
}

fn refresh_and_wait(s: &Served) {
    let tick = |s: &Served| ok(s, "/api/snapshot")["server"]["tick_count"].as_u64();
    let before = tick(s);
    let got = send(s, "POST", "/api/refresh", &credentials(s), "");
    assert_eq!(got.status, 200, "{}", got.body);
    harness::wait_for("1 more tick", || (tick(s) > before).then_some(()));
}

fn run_board_answers(s: &Served) -> String {
    run_routes()
        .iter()
        .map(|route| ok(s, route).to_string())
        .collect()
}

#[test]
fn trail_and_file_text_is_served_on_request_and_never_stored_by_telemetry() {
    let w = seeded_with("rbapi-tel11", AlphaWorker::LivePane);
    add_sentinel_transcript(&w.h);
    let s = serve(&w.h);
    let answers = run_board_answers(&s);
    for words in [TICKET_WORDS, EVENT_WORDS, DONE_WORDS] {
        assert!(answers.contains(words), "no {words} in the answers");
    }
    assert!(!answers.contains(TRANSCRIPT_WORDS));
    refresh_and_wait(&s);
    let store = telemetry_store(&w.h);
    let has = |name: &str| {
        store
            .iter()
            .any(|(p, _)| p.to_string_lossy().contains(name))
    };
    assert!(has("snapshot.json") && has(".jsonl"), "{:?}", store.len());
    for (path, text) in &store {
        for words in [TICKET_WORDS, EVENT_WORDS, DONE_WORDS, TRANSCRIPT_WORDS] {
            assert!(!text.contains(words), "{words} in {}", path.display());
        }
    }
}
