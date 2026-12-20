#![cfg(unix)]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::time::Duration;

use horch_core::clock;
use horch_core::memory::lifecycle::{
    abstract_principle, approve_proposal, mark_recall, retire_memory, rewrite_memory,
    AbstractPrincipleInput, MemoryEdit,
};
use horch_core::memory::model::{
    AppliesWhen, CausalLesson, Citation, CitationKind, LessonPolarity, MemoryContent,
    ProposalInput, RecallVerdict,
};
use horch_core::memory::staleness::sweep_project_staleness;
use horch_core::memory::store::MemoryStore;
use horch_core::memory::{default_path, project_key};
use horch_e2e::harness::{self, fixtures, Harness};
use serde_json::Value;

const RUN: &str = "run-memory";

struct Collector {
    child: Child,
}

impl Drop for Collector {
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

struct Served {
    _collector: Collector,
    port: u16,
    token: String,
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

fn send(port: u16, method: &str, path: &str, headers: &[(&str, String)]) -> Resp {
    let mut raw = format!("{method} {path} HTTP/1.1\r\nConnection: close\r\n");
    for (name, value) in headers {
        raw.push_str(&format!("{name}: {value}\r\n"));
    }
    raw.push_str("Content-Length: 0\r\n\r\n");
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    stream.write_all(raw.as_bytes()).unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head.split(' ').nth(1).and_then(|s| s.parse().ok());
    Resp {
        status: status.unwrap_or(0),
        body: body.to_string(),
    }
}

fn get(s: &Served, path: &str) -> Resp {
    send(
        s.port,
        "GET",
        path,
        &[("Host", format!("127.0.0.1:{}", s.port))],
    )
}

fn ok(s: &Served, path: &str) -> Value {
    let got = get(s, path);
    assert_eq!(got.status, 200, "{path}: {}", got.body);
    got.json()
}

fn world(name: &str) -> Harness {
    let mut h = Harness::new(name);
    h.set("HORCH_NOW", "2026-09-28T18:00:00Z");
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.set(
        "HORCH_QUOTA_FILE",
        fixtures().join("quota/all-ok.json").to_string_lossy(),
    );
    h
}

fn serve(h: &Harness) -> Served {
    let child = h
        .horch(&["telemetry"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("starting horch telemetry");
    let collector = Collector { child };
    let file = h.state.join("telemetry/server.json");
    let info: Value = harness::wait_for("telemetry/server.json", || {
        serde_json::from_str(&std::fs::read_to_string(&file).ok()?).ok()
    });
    let served = Served {
        _collector: collector,
        port: u16::try_from(info["port"].as_u64().unwrap()).unwrap(),
        token: info["token"].as_str().unwrap().to_string(),
    };
    harness::wait_for("the server answers", || {
        (get(&served, "/api/snapshot").status == 200).then_some(())
    });
    served
}

struct Seeded {
    key: String,
    helpful: i64,
    idle: i64,
    stale: i64,
    retired: i64,
    proposal: i64,
    principle: i64,
}

struct Seeder {
    root: PathBuf,
    key: String,
    store: MemoryStore,
}

fn citation(kind: CitationKind, reference: &str) -> Citation {
    Citation {
        kind,
        reference: reference.to_string(),
        cited_at: "2026-09-01".to_string(),
        file_digest: None,
    }
}

impl Seeder {
    fn new(h: &Harness) -> Seeder {
        let root = h.root.join("memory-project");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/lib.rs"), "pub fn a() {}\n").unwrap();
        std::fs::write(root.join("src/stale.rs"), "pub fn b() {}\n").unwrap();
        let key = project_key(&root).unwrap();
        let store = MemoryStore::open_in_state(&h.state).unwrap();
        Seeder { root, key, store }
    }

    fn lesson(&self, context: &str, file: &str) -> ProposalInput {
        ProposalInput {
            content: MemoryContent::Lesson(CausalLesson {
                context: "the memory store".to_string(),
                action: "a busy timeout on every connection".to_string(),
                polarity: LessonPolarity::NecessaryTo,
                goal: "avoid lost writes".to_string(),
                cause: "a second writer otherwise fails at once".to_string(),
            }),
            applies_when: AppliesWhen {
                project_key: Some(self.key.clone()),
                context: context.to_string(),
                ..AppliesWhen::default()
            },
            summary: format!("Lesson about {context}"),
            body: format!("Body about {context}"),
            citations: vec![
                citation(CitationKind::Task, "T-3"),
                citation(CitationKind::File, file),
            ],
            run_id: None,
            task_id: Some("T-3".to_string()),
            proposed_by: Some("rust-developer-1".to_string()),
        }
    }

    fn propose(&mut self, context: &str, file: &str) -> i64 {
        let input = self.lesson(context, file);
        self.store.propose(&input, &self.root).unwrap()
    }

    fn active(&mut self, context: &str, file: &str) -> i64 {
        let id = self.propose(context, file);
        approve_proposal(&self.store, id, &self.root, &[]).unwrap();
        id
    }

    fn closed_runs(&mut self, prefix: &str, enabled: bool, count: u32) {
        for n in 0..count {
            let run = format!("{prefix}-{n}");
            self.store
                .record_run_start(&run, &self.key, enabled)
                .unwrap();
            self.store.record_run_close(&run).unwrap();
        }
    }

    fn after_next_second(&self, id: i64) {
        let created = self.store.get(id).unwrap().created_at;
        harness::wait_for("the clock passes the memory's created_at", || {
            (clock::now_stamp() > created).then_some(())
        });
    }

    fn recalled(&mut self, id: i64, verdicts: &[RecallVerdict]) {
        for verdict in verdicts {
            let recall = self
                .store
                .record_recall(RUN, "T-1", "rust-developer-1", id)
                .unwrap();
            mark_recall(&self.store, recall.recall_id, *verdict, None).unwrap();
        }
    }

    fn stale(&mut self) -> i64 {
        let id = self.active("sqlite readers", "src/stale.rs");
        std::fs::write(self.root.join("src/stale.rs"), "pub fn c() {}\n").unwrap();
        sweep_project_staleness(&self.store, &self.key, &self.root).unwrap();
        id
    }

    fn helpful(&mut self) -> i64 {
        let id = self.active("sqlite writers", "src/lib.rs");
        self.recalled(id, &[RecallVerdict::Helpful, RecallVerdict::Harmless]);
        let edit = MemoryEdit {
            summary: Some("Rewritten lesson".to_string()),
            ..MemoryEdit::default()
        };
        rewrite_memory(&self.store, id, &edit, &self.root, Some("clearer")).unwrap();
        id
    }

    fn principle(&mut self, sources: Vec<i64>) -> i64 {
        let input = AbstractPrincipleInput {
            source_ids: sources,
            context: "every store with more than 1 writer".to_string(),
            summary: "Concurrent writers need a wait".to_string(),
            body: String::new(),
            evidence_worked: Vec::new(),
            evidence_failed: Vec::new(),
            evidence_not_tried: Vec::new(),
            proposed_by: None,
            operator_approved: true,
        };
        abstract_principle(&self.store, &input).unwrap().memory_id
    }
}

fn seed(h: &Harness) -> Seeded {
    let mut s = Seeder::new(h);
    let idle = s.active("ledger writers", "src/lib.rs");
    let stale = s.stale();
    let retired = s.active("queue readers", "src/lib.rs");
    retire_memory(&s.store, retired, "the queue is gone").unwrap();
    s.after_next_second(retired);
    s.closed_runs("on", true, 10);
    s.closed_runs("off", false, 2);
    s.store.record_run_start(RUN, &s.key, true).unwrap();
    let helpful = s.helpful();
    let second = s.active("cache writers", "src/lib.rs");
    let principle = s.principle(vec![helpful, second]);
    let proposal = s.propose("queue writers", "src/lib.rs");
    Seeded {
        key: s.key,
        helpful,
        idle,
        stale,
        retired,
        proposal,
        principle,
    }
}

fn ids(list: &Value) -> Vec<i64> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|item| item["memory_id"].as_i64().unwrap())
        .collect()
}

fn item(list: &Value, id: i64) -> &Value {
    list.as_array()
        .unwrap()
        .iter()
        .find(|item| item["memory_id"] == id)
        .unwrap_or_else(|| panic!("memory {id} is not in {list}"))
}

fn store_file(h: &Harness) -> PathBuf {
    default_path(&h.state)
}

fn assert_absent(path: &Path) {
    assert!(!path.exists(), "a GET created {}", path.display());
    assert!(
        !path.parent().unwrap().exists(),
        "a GET created {}",
        path.parent().unwrap().display()
    );
}

fn assert_empty_overview(body: &Value) {
    for (name, value) in body["stats"].as_object().unwrap() {
        assert_eq!(value, 0, "stats.{name}");
    }
    for list in [
        "projects",
        "active",
        "needs_recheck",
        "never_recalled",
        "pending_proposals",
        "seed_pending",
        "retired",
    ] {
        assert_eq!(body[list], Value::Array(Vec::new()), "{list}");
    }
}

#[test]
fn memory_on_a_fresh_state_dir_is_empty_and_creates_no_store() {
    let h = world("tmem-empty");
    let s = serve(&h);
    let body = ok(&s, "/api/memory");
    assert_empty_overview(&body);
    let detail = get(&s, "/api/memory/detail?id=1");
    assert_eq!(detail.status, 404, "{}", detail.body);
    assert_absent(&store_file(&h));
}

fn assert_stats(body: &Value) {
    let stats = &body["stats"];
    assert_eq!(stats["memory_on_runs"], 11);
    assert_eq!(stats["memory_off_runs"], 2);
    assert_eq!(stats["total_recalled"], 2);
    assert_eq!(stats["helpful_count"], 1);
    assert_eq!(stats["harmless_count"], 1);
    assert_eq!(stats["proposed_count"], 1);
    assert_eq!(stats["needs_recheck_count"], 1);
    assert_eq!(stats["never_recalled_count"], 1);
    assert_eq!(stats["retired_count"], 1);
}

fn assert_lists(body: &Value, seeded: &Seeded) {
    let helpful = item(&body["active"], seeded.helpful);
    assert_eq!(helpful["verdicts"]["recall_count"], 2);
    assert_eq!(helpful["verdicts"]["helpful"], 1);
    assert_eq!(helpful["citations"].as_array().unwrap().len(), 2);
    assert_eq!(ids(&body["needs_recheck"]), vec![seeded.stale]);
    assert_eq!(
        body["needs_recheck"][0]["recheck_reason"],
        "cited_file_changed"
    );
    let never = &body["never_recalled"][0];
    assert_eq!(never["memory"]["memory_id"], seeded.idle);
    assert_eq!(never["runs_since_match"], 10);
    assert_eq!(ids(&body["pending_proposals"]), vec![seeded.proposal]);
    let retired = item(&body["retired"], seeded.retired);
    assert_eq!(retired["end_reason"], "the queue is gone");
    assert!(retired["ended_at"].is_string());
    assert_eq!(body["projects"], serde_json::json!([seeded.key]));
}

fn assert_filters(s: &Served, seeded: &Seeded) {
    let principles = ok(s, "/api/memory?kind=principle");
    assert_eq!(ids(&principles["active"]), vec![seeded.principle]);
    let retired = ok(s, "/api/memory?status=retired");
    assert!(ids(&retired["active"]).is_empty());
    assert_eq!(ids(&retired["retired"]), vec![seeded.retired]);
    let mine = ok(s, &format!("/api/memory?project={}", seeded.key));
    assert!(ids(&mine["active"]).contains(&seeded.helpful));
    let other = ok(s, "/api/memory?project=another");
    assert_eq!(ids(&other["active"]), vec![seeded.principle]);
    assert!(ids(&other["retired"]).is_empty());
}

#[test]
fn memory_overview_reports_totals_lists_and_filters() {
    let h = world("tmem-overview");
    let seeded = seed(&h);
    let s = serve(&h);
    let body = ok(&s, "/api/memory");
    assert_stats(&body);
    assert_lists(&body, &seeded);
    assert_filters(&s, &seeded);
}

fn assert_detail(body: &Value, seeded: &Seeded) {
    assert_eq!(body["memory"]["memory_id"], seeded.helpful);
    assert_eq!(body["body"], "Body about sqlite writers");
    assert_eq!(body["memory"]["applies_when"]["context"], "sqlite writers");
    assert_eq!(body["memory"]["citations"].as_array().unwrap().len(), 2);
    let links = body["links"].as_array().unwrap();
    assert_eq!(links.len(), 1);
    assert_eq!(links[0]["memory_id"], seeded.principle);
    assert_eq!(links[0]["kind"], "abstracted_from");
    let verdicts: Vec<&Value> = body["recalls"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| &r["verdict"])
        .collect();
    assert_eq!(verdicts, vec!["helpful", "harmless"]);
    let revisions = body["revisions"].as_array().unwrap();
    assert_eq!(revisions.len(), 1);
    assert_eq!(revisions[0]["prior_summary"], "Lesson about sqlite writers");
    assert_eq!(revisions[0]["note"], "clearer");
}

#[test]
fn memory_detail_returns_the_full_memory_and_its_history() {
    let h = world("tmem-detail");
    let seeded = seed(&h);
    let s = serve(&h);
    let path = format!("/api/memory/detail?id={}", seeded.helpful);
    assert_detail(&ok(&s, &path), &seeded);
}

fn assert_error(got: &Resp, status: u16, what: &str) {
    assert_eq!(got.status, status, "{what}: {}", got.body);
    assert!(got.json()["error"].is_string(), "{what}: {}", got.body);
}

#[test]
fn memory_routes_refuse_bad_input_foreign_hosts_and_writes() {
    let h = world("tmem-refuse");
    seed(&h);
    let s = serve(&h);
    for (path, status) in [
        ("/api/memory/detail?id=999999", 404),
        ("/api/memory/detail", 400),
        ("/api/memory/detail?id=", 400),
        ("/api/memory/detail?id=abc", 400),
        ("/api/memory?kind=essay", 400),
        ("/api/memory?status=asleep", 400),
    ] {
        assert_error(&get(&s, path), status, path);
    }
    let foreign = [("Host", format!("evil.example:{}", s.port))];
    assert_error(
        &send(s.port, "GET", "/api/memory", &foreign),
        403,
        "a foreign host",
    );
    let credentials = [
        ("Host", format!("127.0.0.1:{}", s.port)),
        ("Origin", format!("http://127.0.0.1:{}", s.port)),
        ("X-Horch-Token", s.token.clone()),
    ];
    let post = send(s.port, "POST", "/api/memory", &credentials);
    assert!(
        matches!(post.status, 404 | 405),
        "POST /api/memory: {} {}",
        post.status,
        post.body
    );
}
