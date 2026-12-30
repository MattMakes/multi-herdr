#![cfg(unix)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::process::{Child, Output, Stdio};

use horch_core::messaging::mail::Mail;
use horch_core::review::blob::blob_sha;
use horch_e2e::harness::Harness;
use serde_json::{json, Value};

const SPEC: &str =
    "# Retry limit\n\nThe limit is 3.\nA negative limit \"waits\".\n\n## Notes\nOld.\n";
const FILE: &str = "ai_docs/plans/retry-limit/spec.md";
const SIDECAR: &str = "ai_docs/plans/retry-limit/spec.walk.yaml";
const NOTES: &str = "ai_docs/plans/retry-limit/review-spec-1.md";
const WALK: &str = "schema_version: 1\ntitle: Retry walk\nsteps:\n  - id: notes\n    title: The notes\n    spec_refs: [Notes]\n";
const BROKEN_WALK: &str = "schema_version: 1\ntitle: Retry walk\nsteps:\n  - id: notes\n    title: The notes\n    spec_refs: [Nowhere]\n";

fn text(output: &Output) -> String {
    format!(
        "status: {}\nstdout: {}\nstderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn project() -> Harness {
    let harness = Harness::new("review");
    std::fs::create_dir_all(harness.project.join(".git")).unwrap();
    std::fs::create_dir_all(harness.project.join("ai_docs/plans/retry-limit")).unwrap();
    std::fs::write(harness.project.join(FILE), SPEC).unwrap();
    harness
}

fn fleet() -> Harness {
    let mut harness = project();
    harness.set("HORCH_WORKSPACE_ID", "w1");
    let mut create = std::process::Command::new(harness.bin.join("herdr"));
    harness.seal(&mut create);
    let output = create
        .args(["workspace", "create", "--label", "review"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", text(&output));
    let mailbox = harness.state.join("herdr-orchestration-w1");
    std::fs::create_dir_all(&mailbox).unwrap();
    std::fs::write(mailbox.join("orchestrator.id"), "w1:p1").unwrap();
    harness
}

fn pending(harness: &Harness) -> Vec<String> {
    Mail::under(&harness.state, "w1")
        .pending()
        .unwrap()
        .into_iter()
        .map(|message| message.text)
        .collect()
}

struct Got {
    status: u16,
    head: String,
    body: String,
}

impl Got {
    fn header(&self, name: &str) -> Option<&str> {
        self.head.lines().find_map(|line| {
            let (field, value) = line.split_once(':')?;
            field.eq_ignore_ascii_case(name).then(|| value.trim())
        })
    }

    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("{e}: {}", self.body))
    }
}

struct Served {
    child: Child,
    port: u16,
    token: String,
}

impl Served {
    fn start(harness: &Harness, args: &[&str]) -> Served {
        let mut all = vec!["review"];
        all.extend(args);
        all.extend(["--no-open", "--port", "0"]);
        let stderr = std::fs::File::create(harness.root.join("review.stderr")).unwrap();
        let mut child = harness
            .horch(&all)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(stderr)
            .spawn()
            .expect("starting horch review");
        let mut line = String::new();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        stdout.read_line(&mut line).unwrap();
        let (port, key) = port_and_key(&line, harness);
        let mut served = Served {
            child,
            port,
            token: String::new(),
        };
        let opened = served.unlock(&key);
        assert_eq!(opened.status, 200, "{}", opened.body);
        served.token = opened.json()["token"].as_str().unwrap().to_string();
        assert_eq!(served.unlock(&key).status, 403, "a key works 1 time");
        served
    }

    fn local(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }

    fn call(&self, raw: &[u8]) -> Got {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.write_all(raw).unwrap();
        let _ = stream.shutdown(Shutdown::Write);
        let mut bytes = Vec::new();
        let _ = stream.read_to_end(&mut bytes);
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
        Got {
            status: head
                .split(' ')
                .nth(1)
                .and_then(|s| s.parse().ok())
                .unwrap_or(0),
            head: head.to_string(),
            body: body.to_string(),
        }
    }

    fn get_as(&self, path: &str, host: &str) -> Got {
        let raw = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
        self.call(raw.as_bytes())
    }

    fn get(&self, path: &str) -> Got {
        self.get_as(path, &self.local())
    }

    fn good_headers(&self) -> Vec<(String, String)> {
        vec![
            ("Host".into(), self.local()),
            ("Origin".into(), format!("http://{}", self.local())),
            ("X-Horch-Review".into(), "1".into()),
            ("X-Horch-Token".into(), self.token.clone()),
        ]
    }

    fn unlock(&self, key: &str) -> Got {
        let headers = self.without("X-Horch-Token");
        self.post_with("/api/unlock", &headers, &json!({ "key": key }))
    }

    fn without(&self, name: &str) -> Vec<(String, String)> {
        let mut headers = self.good_headers();
        headers.retain(|(field, _)| field != name);
        headers
    }

    fn post_with(&self, path: &str, headers: &[(String, String)], body: &Value) -> Got {
        let body = body.to_string();
        let mut raw = format!("POST {path} HTTP/1.1\r\nConnection: close\r\n");
        for (field, value) in headers {
            raw.push_str(&format!("{field}: {value}\r\n"));
        }
        raw.push_str(&format!("Content-Length: {}\r\n\r\n{body}", body.len()));
        self.call(raw.as_bytes())
    }

    fn post(&self, path: &str, body: &Value) -> Got {
        self.post_with(path, &self.good_headers(), body)
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        let pid = self.child.id();
        if let Some(started) = horch_core::procid::start_time(pid) {
            horch_core::procid::signal_same(pid, started, libc::SIGTERM);
        }
        let _ = self.child.wait();
    }
}

fn port_and_key(line: &str, harness: &Harness) -> (u16, String) {
    let stderr = std::fs::read_to_string(harness.root.join("review.stderr")).unwrap_or_default();
    line.trim_end()
        .strip_prefix("http://127.0.0.1:")
        .and_then(|rest| rest.split_once("/#key="))
        .and_then(|(port, key)| Some((port.parse().ok()?, key.to_string())))
        .unwrap_or_else(|| panic!("no link on stdout: {line:?}\nstderr: {stderr}"))
}

fn with_sidecar(harness: &Harness, walk: &str) {
    std::fs::write(harness.project.join(SIDECAR), walk).unwrap();
}

fn assert_page_is_locked_down(served: &Served) {
    let page = served.get("/");
    assert_eq!(page.status, 200, "{}", page.body);
    assert!(!page.body.contains(&served.token), "{}", page.body);
    let policy = page.header("Content-Security-Policy").unwrap_or_default();
    assert!(policy.contains("frame-ancestors 'none'"), "{policy}");
    assert_eq!(page.header("X-Content-Type-Options"), Some("nosniff"));
    assert_eq!(page.header("Cache-Control"), Some("no-store"));
    let script = served.get("/assets/app.js");
    assert_eq!(script.status, 200, "{}", script.head);
    assert_eq!(script.header("X-Content-Type-Options"), Some("nosniff"));
}

fn assert_state_uses_the_sidecar(served: &Served) {
    let state = served.get("/api/state").json();
    assert_eq!(state["document"], SPEC);
    assert_eq!(state["blob"], blob_sha(SPEC.as_bytes()));
    assert_eq!(state["target"], "spec");
    assert_eq!(state["slug"], "retry-limit");
    assert_eq!(state["round"], 1);
    assert_eq!(state["walkthrough"]["title"], "Retry walk");
    assert_eq!(state["walkthrough"]["steps"][0]["id"], "notes");
}

fn save_a_draft(served: &Served) {
    let draft = json!({ "notes": [{ "step": "notes", "text": "half done" }] });
    assert_eq!(served.post("/api/draft", &draft).json()["ok"], true);
    assert_eq!(served.get("/api/state").json()["draft"], draft);
}

fn ask_and_answer(harness: &Harness, served: &Served) {
    let asked = served.post("/api/ask", &json!({ "step": "notes", "text": "Why 3?" }));
    assert_eq!(asked.json()["ok"], true, "{}", asked.body);
    assert_eq!(asked.json()["item"]["id"], "q1");
    let mail = pending(harness);
    assert!(
        mail.iter().any(|line| line.starts_with(
            "[operator] NOTE: Review page question q1 (retry-limit/spec, step: notes): Why 3?"
        )),
        "{mail:?}"
    );
    let answered = harness.run(&["review", "answer", "q1", "It is the config default."]);
    assert!(answered.status.success(), "{}", text(&answered));
    let thread = served.get("/api/thread").json();
    assert_eq!(thread["thread"][0]["answer"], "It is the config default.");
}

fn review_of(document: &str, basis: Value) -> Value {
    json!({
        "blob": blob_sha(document.as_bytes()),
        "basis": basis,
        "verdict": "revise",
        "notes": [{ "step": "notes", "kind": "change", "start": 3, "end": 3, "text": "Read the limit from the config." }],
        "directions": [{ "title": "Limit", "answer": "3 tries", "picked": true }],
        "read": ["notes"]
    })
}

fn review_body() -> Value {
    review_of(SPEC, Value::Null)
}

fn sent_basis(served: &Served) -> Value {
    served.get("/api/state").json()["sent"]["round"].clone()
}

fn notices(harness: &Harness, round: u32, path: &str) -> usize {
    let notice = format!("[operator] NOTE: Review spec round {round} is annotated: {path}");
    pending(harness)
        .iter()
        .filter(|line| **line == notice)
        .count()
}

fn submit_and_check_the_notes(harness: &Harness, served: &Served) {
    let got = served
        .post("/api/submit", &review_of(SPEC, sent_basis(served)))
        .json();
    assert_eq!(
        got,
        json!({ "ok": true, "round": 1, "result": "annotated", "path": NOTES, "repeat": false })
    );
    let notes = std::fs::read_to_string(harness.project.join(NOTES)).unwrap();
    for line in [
        "# Review: spec, round 1".to_string(),
        format!("Reviewed: {FILE}"),
        format!("Blob: {}", blob_sha(SPEC.as_bytes())),
        "Result: annotated".to_string(),
        "Next: ".to_string(),
        "N1 change L3-L3 \"The limit is 3.\"".to_string(),
        "## Directions".to_string(),
        "## Steps marked as read".to_string(),
    ] {
        assert!(notes.contains(&line), "{line}\n{notes}");
    }
    assert_eq!(notices(harness, 1, NOTES), 1, "{:?}", pending(harness));
}

fn send_the_same_review_again(harness: &Harness, served: &Served) {
    assert_eq!(sent_basis(served), 1);
    let got = served
        .post("/api/submit", &review_of(SPEC, sent_basis(served)))
        .json();
    assert_eq!(
        got,
        json!({ "ok": true, "round": 1, "result": "annotated", "path": NOTES, "repeat": true, "retried": false })
    );
    assert_eq!(notices(harness, 1, NOTES), 1, "{:?}", pending(harness));
}

fn edit_and_send_round_2(harness: &Harness, served: &Served) {
    let edited = SPEC.replace("Old.", "New.");
    std::fs::write(harness.project.join(FILE), &edited).unwrap();
    let state = served.get("/api/state").json();
    assert_eq!(state["blob"], blob_sha(edited.as_bytes()));
    assert_eq!(state["round"], 2);
    let got = served
        .post("/api/submit", &review_of(&edited, sent_basis(served)))
        .json();
    let path = "ai_docs/plans/retry-limit/review-spec-2.md";
    assert_eq!(
        got,
        json!({ "ok": true, "round": 2, "result": "annotated", "path": path, "repeat": false })
    );
    let notes = std::fs::read_to_string(harness.project.join(path)).unwrap();
    assert!(notes.contains("# Review: spec, round 2"), "{notes}");
    assert_eq!(notices(harness, 2, path), 1, "{:?}", pending(harness));
    assert_eq!(notices(harness, 1, NOTES), 1, "{:?}", pending(harness));
}

#[test]
fn rev_e2e_the_full_review_lifecycle_runs_over_http() {
    let harness = fleet();
    with_sidecar(&harness, WALK);
    let served = Served::start(&harness, &[FILE]);
    assert_page_is_locked_down(&served);
    assert_state_uses_the_sidecar(&served);
    save_a_draft(&served);
    ask_and_answer(&harness, &served);
    submit_and_check_the_notes(&harness, &served);
    send_the_same_review_again(&harness, &served);
    edit_and_send_round_2(&harness, &served);
}

#[test]
fn rev_e2e_a_spec_without_a_sidecar_walks_its_headings() {
    let harness = project();
    let served = Served::start(&harness, &[FILE]);
    let walk = served.get("/api/state").json()["walkthrough"].clone();
    assert_eq!(walk["title"], "Retry limit");
    assert_eq!(walk["steps"].as_array().map(Vec::len), Some(1), "{walk}");
    assert_eq!(walk["steps"][0]["title"], "Notes");
}

#[test]
fn rev_e2e_the_server_refuses_foreign_and_unsigned_requests() {
    let harness = project();
    let served = Served::start(&harness, &[FILE]);
    let draft = json!({ "notes": [] });
    assert_eq!(served.get_as("/", "evil.example").status, 403);
    assert_eq!(served.get_as("/api/state", "evil.example:80").status, 403);
    for missing in ["X-Horch-Review", "X-Horch-Token"] {
        let got = served.post_with("/api/draft", &served.without(missing), &draft);
        assert_eq!(got.status, 403, "without {missing}: {}", got.body);
    }
    let mut foreign = served.without("Origin");
    foreign.push(("Origin".into(), "http://evil.example".into()));
    assert_eq!(served.post_with("/api/draft", &foreign, &draft).status, 403);
    assert_eq!(served.post("/api/draft", &draft).status, 200);
}

fn quoted_values(text: &str) -> Vec<String> {
    let mut values: Vec<String> = text.split('"').skip(1).step_by(2).map(Into::into).collect();
    values.push(String::new());
    values
}

#[test]
fn rev_e2e_nothing_in_the_page_can_send_a_review() {
    let harness = project();
    let served = Served::start(&harness, &[FILE]);
    for value in quoted_values(&served.get("/").body) {
        let mut headers = served.without("X-Horch-Token");
        headers.push(("X-Horch-Token".into(), value.clone()));
        let got = served.post_with("/api/submit", &headers, &review_body());
        assert_eq!(got.status, 403, "{value:?}: {}", got.body);
    }
    assert!(!harness.project.join(NOTES).exists());
}

#[test]
fn rev_e2e_a_review_with_no_workspace_still_writes_the_notes_file() {
    let harness = project();
    let served = Served::start(&harness, &[FILE]);
    let got = served.post("/api/submit", &review_body()).json();
    assert_eq!(got["ok"], false, "{got}");
    assert_eq!(got["path"], NOTES);
    assert!(harness.project.join(NOTES).is_file());
}

#[test]
fn rev_e2e_a_path_with_no_slug_exits_1_and_the_flags_fix_it() {
    let harness = project();
    std::fs::write(harness.project.join("idea.md"), "idea\n").unwrap();
    let refused = harness.run(&["review", "idea.md", "--no-open", "--port", "0"]);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("--slug"));
    let served = Served::start(&harness, &["idea.md", "--slug", "idea", "--target", "map"]);
    let state = served.get("/api/state").json();
    assert_eq!(
        (state["slug"].clone(), state["target"].clone()),
        (json!("idea"), json!("map"))
    );
}

#[test]
fn rev_e2e_check_passes_a_valid_sidecar_and_fails_broken_spec_refs() {
    let harness = project();
    with_sidecar(&harness, WALK);
    let valid = harness.run(&["review", "check", FILE]);
    assert_eq!(valid.status.code(), Some(0), "{}", text(&valid));
    with_sidecar(&harness, BROKEN_WALK);
    let broken = harness.run(&["review", "check", FILE]);
    assert_eq!(broken.status.code(), Some(1), "{}", text(&broken));
    assert!(
        String::from_utf8_lossy(&broken.stderr).contains("Nowhere"),
        "{}",
        text(&broken)
    );
}

#[test]
fn rev_e2e_the_help_shows_the_page_flags_and_no_terminal_flags() {
    let harness = project();
    let help = harness.run(&["review", "--help"]);
    let shown = String::from_utf8_lossy(&help.stdout).into_owned();
    assert!(
        shown.contains(
            "Usage: horch review <FILE> [--slug <SLUG>] [--target <spec|map>] [--no-open] [--port <PORT>]"
        ),
        "{shown}"
    );
    assert!(shown.contains("--no-open"), "{shown}");
    assert!(!shown.contains("scripted"), "{shown}");
}
