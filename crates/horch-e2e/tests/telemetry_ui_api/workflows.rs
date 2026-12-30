use std::path::PathBuf;

use horch_core::workflows::graph::{MAX_EDGES, MAX_FILE_BYTES, MAX_INSTRUCTIONS, MAX_NODES};
use serde_json::{json, Value};

use super::*;

const SAVE: &str = "/api/workflows/save";
const DELETE: &str = "/api/workflows/delete";
const FORK: &str = "/api/workflows/fork";
const CHECK: &str = "/api/workflows/import/check";
const IMPORT: &str = "/api/workflows/import";
const BUG_FIX: &str = "wf-bug-fix";
const LIMIT: usize = 64 * 1024;

struct Desk {
    h: Harness,
    s: Served,
}

impl Desk {
    fn open(name: &str) -> Desk {
        let mut h = Harness::new(name);
        h.set("HORCH_NOW", NOW);
        h.set("HORCH_DATA_DIR", h.root.join("data").to_string_lossy());
        h.set(
            "HORCH_QUOTA_FILE",
            fixtures().join("quota/all-ok.json").to_string_lossy(),
        );
        let s = serve(&h);
        Desk { h, s }
    }

    fn folder(&self) -> PathBuf {
        self.h.root.join("data/workflows")
    }

    fn files(&self) -> Vec<(String, String)> {
        let Ok(entries) = std::fs::read_dir(self.folder()) else {
            return Vec::new();
        };
        let mut files: Vec<(String, String)> = entries
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_file())
            .map(|path| {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                (name, std::fs::read_to_string(&path).unwrap())
            })
            .collect();
        files.sort();
        files
    }

    fn save(&self, graph: &Value, revision: Option<&str>) -> Resp {
        let body = json!({ "graph": graph, "revision": revision });
        post(&self.s, SAVE, &body.to_string())
    }

    fn saved(&self, graph: &Value) -> Value {
        let got = self.save(graph, None);
        assert_eq!(got.status, 200, "{}", got.body);
        got.json()
    }

    fn fork(&self, from: &str, name: &str) -> Resp {
        let body = json!({ "from": from, "name": name });
        post(&self.s, FORK, &body.to_string())
    }

    fn check(&self, text: &str) -> Resp {
        post(&self.s, CHECK, &json!({ "text": text }).to_string())
    }

    fn import(&self, text: &str, name: &str) -> Resp {
        let body = json!({ "text": text, "name": name });
        post(&self.s, IMPORT, &body.to_string())
    }

    fn export(&self, id: &str) -> Resp {
        get(self.s.port, &format!("/api/workflows/{id}/export"))
    }

    fn delete(&self, id: &str, revision: &str) -> Resp {
        let body = json!({ "id": id, "revision": revision });
        post(&self.s, DELETE, &body.to_string())
    }
}

fn node(id: &str, skill: &str, teammate: &str) -> Value {
    json!({ "id": id, "skill": skill, "teammate": teammate, "x": 120.5, "y": -80.0 })
}

fn graph() -> Value {
    json!({
        "version": 1,
        "id": "",
        "name": "Ship a feature",
        "description": "Use it to build 1 feature.",
        "nodes": [
            node("n1", "tdd", "rust-developer"),
            node("n2", "code-standard", "rust-developer"),
        ],
        "edges": [{ "from": "n1", "to": "n2" }],
    })
}

fn with(mut graph: Value, key: &str, value: Value) -> Value {
    graph[key] = value;
    graph
}

fn assert_refused(got: &Resp, status: u16, words: &str) {
    assert_eq!(got.status, status, "{words}: {}", got.body);
    let error = got.json()["error"].as_str().unwrap_or_default().to_string();
    assert!(error.contains(words), "{words}: {error}");
}

fn row<'a>(list: &'a Value, id: &str) -> Option<&'a Value> {
    let rows = list["workflows"].as_array().unwrap();
    rows.iter().find(|row| row["id"] == id)
}

#[test]
fn a_saved_graph_comes_back_as_it_was_sent() {
    let desk = Desk::open("twf-save");
    let saved = desk.saved(&graph());
    assert_eq!(saved["id"], "ship-a-feature");
    assert_eq!(saved["problems"], json!([]));

    let got = ok(&desk.s, "/api/workflows/ship-a-feature");
    assert_eq!(got["graph"], with(graph(), "id", json!("ship-a-feature")));
    assert_eq!(got["source"], "yours");
    assert_eq!(got["revision"], saved["revision"]);
    assert_eq!(got["problems"], json!([]));

    let list = ok(&desk.s, "/api/workflows");
    let expected = json!({
        "id": "ship-a-feature", "name": "Ship a feature",
        "description": "Use it to build 1 feature.", "source": "yours",
        "nodes": 2, "skills": ["code-standard", "tdd"], "teammates": ["rust-developer"],
        "problems": 0, "revision": saved["revision"],
    });
    assert_eq!(row(&list, "ship-a-feature"), Some(&expected));
}

#[test]
fn an_old_revision_gets_409_and_the_newer_file_stays() {
    let desk = Desk::open("twf-conflict");
    let first = desk.saved(&graph());
    let old = first["revision"].as_str().unwrap();
    let mine = with(graph(), "id", first["id"].clone());
    let renamed = with(mine.clone(), "name", json!("Ship it"));
    let second = desk.save(&renamed, Some(old));
    assert_eq!(second.status, 200, "{}", second.body);
    let new = second.json()["revision"].as_str().unwrap().to_string();
    let files = desk.files();

    assert_refused(&desk.save(&mine, Some(old)), 409, "ship-a-feature");
    assert_refused(&desk.delete("ship-a-feature", old), 409, "ship-a-feature");
    assert_eq!(desk.files(), files);

    assert_eq!(desk.delete("ship-a-feature", &new).status, 200);
    assert_eq!(desk.files(), []);
    assert_eq!(status_of(&desk.s, "/api/workflows/ship-a-feature"), 404);
}

#[test]
fn a_draft_with_a_problem_is_saved_and_names_the_node() {
    let desk = Desk::open("twf-draft");
    let nodes = json!([node("n1", "no-such-skill", "rust-developer")]);
    let draft = with(with(graph(), "nodes", nodes), "edges", json!([]));
    let saved = desk.saved(&draft);
    let problems = saved["problems"].as_array().unwrap();
    assert_eq!(problems[0]["node"], "n1", "{saved}");
    assert!(problems[0]["text"]
        .as_str()
        .unwrap()
        .contains("no-such-skill"));
    let list = ok(&desk.s, "/api/workflows");
    let row = row(&list, "ship-a-feature").unwrap();
    assert_eq!(row["problems"], problems.len());
}

#[test]
fn a_skill_without_the_one_it_needs_gives_a_hint_and_no_problem() {
    let desk = Desk::open("twf-hints");
    let nodes = json!([node("n1", "asc-crash-triage", "rust-developer")]);
    let saved = desk.saved(&with(with(graph(), "nodes", nodes), "edges", json!([])));
    assert_eq!(saved["problems"], json!([]));
    let hints = saved["hints"].as_array().unwrap();
    assert_eq!(hints[0]["node"], "n1", "{saved}");
    let text = hints[0]["text"].as_str().unwrap();
    assert!(text.contains("asc-cli-usage"), "{text}");
    let got = ok(&desk.s, "/api/workflows/ship-a-feature");
    assert_eq!(got["hints"], saved["hints"]);
}

fn refused_headers(s: &Served) -> Vec<(&'static str, String)> {
    let port = s.port;
    let host = format!("Host: 127.0.0.1:{port}\r\n");
    let origin = format!("Origin: http://127.0.0.1:{port}\r\n");
    let token = format!("X-Horch-Token: {}\r\n", s.token);
    let wrong_token = format!("X-Horch-Token: {}\r\n", "f".repeat(s.token.len()));
    vec![
        ("no token", format!("{host}{origin}")),
        ("a wrong token", format!("{host}{origin}{wrong_token}")),
        ("no origin", format!("{host}{token}")),
        (
            "a wrong origin",
            format!("{host}Origin: http://evil.example:{port}\r\n{token}"),
        ),
        (
            "a wrong host",
            format!("Host: evil.example:{port}\r\n{origin}{token}"),
        ),
    ]
}

#[test]
fn a_post_without_the_right_headers_gets_403_and_writes_nothing() {
    let desk = Desk::open("twf-403");
    let saved = desk.saved(&graph());
    let files = desk.files();
    let other = with(graph(), "name", json!("Another one"));
    let text = other.to_string();
    let bodies = [
        (FORK, json!({ "from": BUG_FIX, "name": "Another one" })),
        (CHECK, json!({ "text": text })),
        (IMPORT, json!({ "text": text, "name": "Another one" })),
        (SAVE, json!({ "graph": other, "revision": null })),
        (
            DELETE,
            json!({ "id": saved["id"], "revision": saved["revision"] }),
        ),
    ];
    for (path, body) in bodies {
        let body = body.to_string();
        for (what, headers) in refused_headers(&desk.s) {
            let raw = format!(
                "POST {path} HTTP/1.1\r\n{headers}Connection: close\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            let got = exchange(desk.s.port, &raw);
            assert_eq!(got.status, 403, "{path} with {what}: {}", got.body);
            assert_eq!(desk.files(), files, "{path} with {what}");
        }
    }
}

#[test]
fn a_body_over_the_limit_of_its_route_gets_413_and_writes_nothing() {
    let desk = Desk::open("twf-413");
    let long = "x".repeat(LIMIT);
    assert_refused(&desk.delete(&long, "r"), 413, "64 KiB");
    assert_refused(&desk.fork(BUG_FIX, &long), 413, "64 KiB");
    let port = desk.s.port;
    for path in [SAVE, CHECK, IMPORT] {
        let head = format!(
            "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\n\
             X-Horch-Token: {}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
            desk.s.token,
            2 * MAX_FILE_BYTES + LIMIT
        );
        assert_refused(&exchange(port, &head), 413, "KiB");
    }
    let big = with(graph(), "description", json!(long));
    assert_refused(
        &desk.save(&big, None),
        400,
        "description has 65536 characters",
    );
    assert_eq!(desk.files(), []);
}

fn largest() -> Value {
    let id = |at: usize| format!("node_{at:0>27}");
    let nodes: Vec<Value> = (0..MAX_NODES)
        .map(|at| {
            let mut full = node(&id(at), "tdd", "rust-developer");
            full["instructions"] = json!("😀".repeat(MAX_INSTRUCTIONS));
            full
        })
        .collect();
    let pairs = (0..MAX_NODES).flat_map(|to| (0..to).map(move |from| (from, to)));
    let edges: Vec<Value> = pairs
        .take(MAX_EDGES)
        .map(|(from, to)| json!({ "from": id(from), "to": id(to) }))
        .collect();
    with(with(graph(), "nodes", json!(nodes)), "edges", json!(edges))
}

#[test]
fn the_largest_graph_goes_through_save_export_check_and_import() {
    let desk = Desk::open("twf-largest");
    let full = largest();
    let saved = desk.saved(&full);
    let file = desk.export(saved["id"].as_str().unwrap());
    assert_eq!(file.status, 200, "{}", file.body);
    assert_eq!(desk.check(&file.body).status, 200);
    let imported = desk.import(&file.body, "Second");
    assert_eq!(imported.status, 200, "{}", imported.body);
    let got = ok(&desk.s, "/api/workflows/second");
    assert_eq!(got["graph"]["nodes"], full["nodes"]);
    assert_eq!(got["graph"]["edges"], full["edges"]);
}

#[test]
fn a_copy_of_a_built_in_workflow_is_exported_and_imported_with_its_phases() {
    let desk = Desk::open("twf-fork");
    let forked = desk.fork(BUG_FIX, "My fix");
    assert_eq!(forked.status, 200, "{}", forked.body);
    let forked = forked.json();
    assert_eq!(forked["id"], "my-fix");
    assert_eq!(forked["problems"], json!([]));
    assert_refused(&desk.fork(BUG_FIX, "MY  fix"), 400, "choose another name");
    assert_refused(&desk.fork("not-there", "Other"), 404, "not-there");

    let original = ok(&desk.s, "/api/workflows/wf-bug-fix");
    let copy = ok(&desk.s, "/api/workflows/my-fix");
    assert_eq!(copy["graph"]["fork_of"], BUG_FIX);
    assert_eq!(copy["graph"]["fork_revision"], original["revision"]);
    let gates = |detail: &Value| -> Vec<Value> {
        let nodes = detail["graph"]["nodes"].as_array().unwrap();
        nodes.iter().map(|node| node["gate"].clone()).collect()
    };
    assert_eq!(gates(&copy), gates(&original));
    assert!(gates(&copy).iter().any(Value::is_object));

    let file = desk.export("my-fix");
    let on_disk = desk.files().remove(0);
    assert_eq!(on_disk, ("my-fix.json".to_string(), file.body.clone()));
    let checked = desk.check(&file.body).json();
    assert_eq!(checked["suggested_name"], "My fix copy");
    assert_eq!(checked["problems"], json!([]));
    assert_eq!(desk.files().len(), 1);
    assert_refused(&desk.import(&file.body, "My fix"), 400, "my-fix");
    assert_eq!(desk.import(&file.body, "Second").status, 200);
    let second = ok(&desk.s, "/api/workflows/second");
    assert_eq!(second["graph"]["nodes"], copy["graph"]["nodes"]);
    let list = ok(&desk.s, "/api/workflows");
    assert_eq!(row(&list, "second").unwrap()["fork_of"], BUG_FIX);
}

#[test]
fn a_lost_approval_and_an_unproven_original_are_named_in_each_answer() {
    let desk = Desk::open("twf-lost");
    let forked = desk.fork("wf-unreal-game", "My arena").json();
    let has_hint = |answer: &Value, words: &str| {
        let hints = answer["hints"].as_array().unwrap();
        let found = hints
            .iter()
            .any(|h| h["text"].as_str().unwrap().contains(words));
        assert!(found, "no '{words}' in {answer}");
    };
    has_hint(&forked, "not proven by a live test");
    let list = ok(&desk.s, "/api/workflows");
    assert_eq!(row(&list, "my-arena").unwrap()["not_fired"], true);
    assert_eq!(row(&list, BUG_FIX).unwrap()["not_fired"], Value::Null);

    desk.fork(BUG_FIX, "My fix");
    let mut file: Value = serde_json::from_str(&desk.export("my-fix").body).unwrap();
    let links = file["edges"].as_array_mut().unwrap();
    links.retain(|link| link["from"] != "05");
    let lost = "no longer wait for the approval and the review of phase 05 (";
    has_hint(&desk.check(&file.to_string()).json(), lost);
    has_hint(&desk.import(&file.to_string(), "Second").json(), lost);
    has_hint(&ok(&desk.s, "/api/workflows/second"), lost);
}

#[test]
fn an_export_is_a_download_with_a_safe_file_name() {
    let desk = Desk::open("twf-export");
    let port = desk.s.port;
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let request = format!(
        "GET /api/workflows/{BUG_FIX}/export HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    );
    std::io::Write::write_all(&mut stream, request.as_bytes()).unwrap();
    let mut got = String::new();
    std::io::Read::read_to_string(&mut stream, &mut got).unwrap();
    let line = got.lines().find(|l| l.starts_with("Content-Disposition"));
    let line = line.unwrap_or_else(|| panic!("no Content-Disposition in:\n{got}"));
    assert!(line.contains("attachment; filename=\""), "{line}");
    assert!(line.trim_end().ends_with(".workflow.json\""), "{line}");
    for id in ["..", "a%0d%0ab", "not-there"] {
        assert!([400, 404].contains(&desk.export(id).status), "{id}");
    }
}

#[test]
fn a_file_that_is_no_workflow_or_brings_a_command_is_refused_and_writes_nothing() {
    let desk = Desk::open("twf-import");
    let mut command = graph();
    command["nodes"][0]["checks"] = json!(["rm -rf ~"]);
    let mut hidden = graph();
    hidden["nodes"][0]["instructions"] = json!("a\u{202e}b");
    let circle = json!([{ "from": "n1", "to": "n2" }, { "from": "n2", "to": "n1" }]);
    let cases = [
        ("no JSON".to_string(), "not complete JSON"),
        (command.to_string(), "unknown field `checks`"),
        (
            with(graph(), "hooks", json!({})).to_string(),
            "unknown field `hooks`",
        ),
        (hidden.to_string(), "U+202E"),
        (
            with(graph(), "edges", circle).to_string(),
            "wait for each other",
        ),
        (
            with(graph(), "version", json!(2)).to_string(),
            "version 2 is unknown",
        ),
    ];
    for (text, words) in cases {
        assert_refused(&desk.check(&text), 400, words);
        assert_refused(&desk.import(&text, "New"), 400, words);
    }
    assert_eq!(desk.files(), []);
}

#[test]
fn the_workflow_search_gives_the_hits_of_the_command() {
    let desk = Desk::open("twf-wfsearch");
    desk.saved(&with(
        graph(),
        "description",
        json!("Paint a door in blue."),
    ));
    let found = ok(&desk.s, "/api/workflow-search?q=paint+the+door");
    assert_eq!(found["hits"][0]["id"], "ship-a-feature", "{found}");
    let args = ["workflow", "search", "paint the door", "--json"];
    let of_the_command: Value = serde_json::from_slice(&desk.h.run(&args).stdout).unwrap();
    let ids = |hits: &Value| -> Vec<Value> {
        let hits = hits.as_array().unwrap().iter();
        hits.map(|hit| hit["id"].clone()).collect()
    };
    assert_eq!(ids(&found["hits"]), ids(&of_the_command));
    let missing = get(desk.s.port, "/api/workflow-search");
    assert_refused(&missing, 400, "missing q");
}

#[test]
fn an_id_that_is_a_path_or_a_built_in_one_is_refused_and_writes_nothing() {
    let desk = Desk::open("twf-ids");
    let outside = desk.h.root.join("data/outside.json");
    std::fs::create_dir_all(outside.parent().unwrap()).unwrap();
    std::fs::write(&outside, "keep").unwrap();
    for id in [
        "../outside",
        "/etc/passwd",
        "a/b",
        "..",
        "A",
        "wf-new-feature",
    ] {
        let named = with(graph(), "id", json!(id));
        for revision in [None, Some("r")] {
            assert_refused(&desk.save(&named, revision), 400, id);
        }
    }
    for id in ["../outside", "/etc/passwd", "a/b", ".."] {
        assert_refused(&desk.delete(id, "r"), 400, id);
        let got = get(desk.s.port, &format!("/api/workflows/{id}"));
        assert_refused(&got, 400, id);
    }
    assert_refused(&desk.delete("wf-new-feature", "r"), 403, "built-in");
    assert_refused(&desk.delete("not-there", "r"), 404, "not-there");
    assert_eq!(desk.files(), []);
    assert_eq!(std::fs::read_to_string(outside).unwrap(), "keep");
}

#[test]
fn a_graph_of_a_wrong_form_is_refused_with_its_reason() {
    let desk = Desk::open("twf-form");
    let circle = json!([{ "from": "n1", "to": "n2" }, { "from": "n2", "to": "n1" }]);
    let cases = [
        (with(graph(), "edges", circle), "wait for each other"),
        (with(graph(), "nodes", json!([])), "1 to 60 nodes"),
        (with(graph(), "name", json!(" ")), "name"),
        (with(graph(), "color", json!("red")), "color"),
        (with(graph(), "name", json!("a\u{1b}[2Jb")), "control"),
    ];
    for (graph, words) in cases {
        assert_refused(&desk.save(&graph, None), 400, words);
    }
    let got = post(&desk.s, SAVE, "not json");
    assert_refused(&got, 400, "invalid request body");
    assert_eq!(desk.files(), []);
}

#[test]
fn text_with_markup_quotes_and_long_words_comes_back_as_data() {
    let desk = Desk::open("twf-text");
    let name = r#"<script>alert("1")</script> & 'x' $(id)"#;
    let instructions = format!(
        "<img src=x onerror=\"a\">\n\t`rm -rf`\n{}",
        "w".repeat(3_000)
    );
    let mut odd = with(graph(), "name", json!(name));
    odd["description"] = json!(format!("</script>{}", "d".repeat(400)));
    odd["nodes"][0]["instructions"] = json!(instructions);
    let saved = desk.saved(&odd);
    let id = saved["id"].as_str().unwrap();
    let got = get(desk.s.port, &format!("/api/workflows/{id}"));
    assert!(!got.body.contains("\n\t"), "{}", got.body);
    assert_eq!(got.json()["graph"], with(odd, "id", json!(id)));
    let list = ok(&desk.s, "/api/workflows");
    assert_eq!(row(&list, id).unwrap()["name"], name);
}

#[test]
fn a_file_that_does_not_parse_is_listed_with_its_problem_and_can_be_deleted() {
    let desk = Desk::open("twf-broken");
    std::fs::create_dir_all(desk.folder()).unwrap();
    std::fs::write(desk.folder().join("broken.json"), "{").unwrap();
    let list = ok(&desk.s, "/api/workflows");
    assert_eq!(row(&list, "broken").unwrap()["problems"], 1);
    let got = ok(&desk.s, "/api/workflows/broken");
    assert_eq!(got["graph"], Value::Null);
    let revision = got["revision"].as_str().unwrap();
    assert_eq!(desk.delete("broken", revision).status, 200);
    assert_eq!(desk.files(), []);
}

#[test]
fn a_built_in_workflow_is_a_graph_without_positions() {
    let desk = Desk::open("twf-builtin");
    let list = ok(&desk.s, "/api/workflows");
    let feature = row(&list, "wf-new-feature").expect("wf-new-feature");
    assert_eq!(feature["source"], "built-in");
    assert_eq!(feature["problems"], 0);
    let got = ok(&desk.s, "/api/workflows/wf-new-feature");
    assert_eq!(got["revision"], feature["revision"]);
    let nodes = got["graph"]["nodes"].as_array().unwrap();
    assert_eq!(nodes.len(), feature["nodes"]);
    let ids: Vec<&Value> = nodes.iter().map(|node| &node["id"]).collect();
    for node in nodes {
        assert!(node["title"].is_string(), "{node}");
        assert_eq!(node["skills"][0], node["skill"]);
        assert!(node.get("x").is_none() && node.get("y").is_none(), "{node}");
    }
    let edges = got["graph"]["edges"].as_array().unwrap();
    assert!(!edges.is_empty());
    for edge in edges {
        assert!(ids.contains(&&edge["from"]) && ids.contains(&&edge["to"]));
    }
}

#[test]
fn the_parts_name_the_teammates_of_a_skill_and_each_makes_a_graph_without_a_problem() {
    let desk = Desk::open("twf-parts");
    let parts = ok(&desk.s, "/api/workflow-parts");
    let skills = parts["skills"].as_array().unwrap();
    let tdd = skills.iter().find(|s| s["id"] == "tdd").unwrap();
    assert!(!tdd["description"].as_str().unwrap().is_empty());
    assert!(tdd["category"].is_string());
    let users = tdd["teammates"].as_array().unwrap();
    assert!(users.contains(&json!("rust-developer")), "{users:?}");
    let known: Vec<&Value> = parts["teammates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| &t["id"])
        .collect();
    assert!(!known.contains(&&json!("orchestrator")));
    let review = skills
        .iter()
        .flat_map(|s| s["teammates"].as_array().unwrap());
    assert!(review.into_iter().all(|name| known.contains(&name)));
    for (n, some) in known.chunks(50).enumerate() {
        let nodes: Vec<Value> = some
            .iter()
            .enumerate()
            .map(|(at, name)| node(&format!("n{at}"), "tdd", name.as_str().unwrap()))
            .collect();
        let every = with(
            with(graph(), "nodes", json!(nodes)),
            "name",
            json!(format!("Team {n}")),
        );
        let saved = desk.saved(&with(every, "edges", json!([])));
        assert_eq!(saved["problems"], json!([]));
    }
}

fn searched_skills(desk: &Desk, words: &str, limit: usize) -> Vec<Value> {
    let limit = limit.to_string();
    let args = ["skills", "search", words, "--limit", &limit, "--json"];
    let out = desk.h.run(&args);
    let found: Value = serde_json::from_slice(&out.stdout).unwrap();
    let skills = found["skills"].as_array().unwrap();
    assert!(!skills.is_empty());
    skills.iter().map(|hit| hit["id"].clone()).collect()
}

#[test]
fn the_search_ranks_skills_and_teammates_and_says_why() {
    let desk = Desk::open("twf-search");
    let found = ok(
        &desk.s,
        "/api/workflow-parts/search?q=write+a+failing+test+first",
    );
    let hits = found["hits"].as_array().unwrap();
    assert!((1..=20).contains(&hits.len()), "{}", hits.len());
    let skills: Vec<&Value> = hits
        .iter()
        .take_while(|hit| hit["kind"] == "skill")
        .map(|hit| &hit["id"])
        .collect();
    let of_the_command = searched_skills(&desk, "write a failing test first", skills.len());
    assert_eq!(skills, of_the_command.iter().collect::<Vec<_>>());
    assert!(hits.iter().any(|hit| hit["kind"] == "teammate"));
    for hit in hits {
        for key in ["id", "description", "why"] {
            let text = hit[key].as_str().unwrap();
            assert!(!text.is_empty(), "{key} in {hit}");
        }
    }
    let nothing = ok(&desk.s, "/api/workflow-parts/search?q=");
    assert_eq!(nothing["hits"], json!([]));
    let missing = get(desk.s.port, "/api/workflow-parts/search");
    assert_refused(&missing, 400, "missing q");
    let bad = get(desk.s.port, "/api/workflow-parts/search?q=%zz");
    assert_refused(&bad, 400, "invalid q");
}

#[test]
fn the_skill_route_gives_the_type_the_target_and_the_reason_of_each_link() {
    let desk = Desk::open("twf-links");
    let skill = ok(&desk.s, "/api/skill-graph/skill/tdd");
    let links = skill["outgoing"].as_array().unwrap();
    assert!(!links.is_empty());
    for link in links {
        assert_eq!(link["from"], "tdd");
        assert!(link["to"].is_string() && link["type"].is_string(), "{link}");
        assert!(!link["reason"].as_str().unwrap().is_empty(), "{link}");
        assert!(link["when"].is_array(), "{link}");
    }
}

fn everything() -> Value {
    let step = json!({
        "id": "read", "skill": "evidence-investigation", "teammate": "researcher",
        "runs_on": { "effort": "high" },
        "fallback": { "teammate": "codex-sol", "runs_on": { "effort": "medium" } },
    });
    let decision = json!({ "id": "choose", "orchestrator": { "prompt": "Pick 1 design." } });
    let team = json!({ "id": "try", "team": {
        "goal": "Find what breaks it.",
        "members": [{ "teammate": "researcher", "count": 3 }],
        "way": "same",
        "planner": { "by": "nobody" },
    } });
    let links = json!([{ "from": "read", "to": "choose" }, { "from": "choose", "to": "try" }]);
    with(
        with(graph(), "nodes", json!([step, decision, team])),
        "edges",
        links,
    )
}

#[test]
fn a_choice_a_decision_and_a_team_are_saved_and_come_back() {
    let desk = Desk::open("twf-everything");
    let saved = desk.saved(&everything());
    let mut got = ok(&desk.s, "/api/workflows/ship-a-feature");
    let team = got["graph"]["nodes"][2].as_object_mut().unwrap();
    assert_eq!(team.remove("reports_only"), Some(json!(true)));
    assert_eq!(got["graph"]["nodes"], everything()["nodes"]);
    let list = ok(&desk.s, "/api/workflows");
    let row = row(&list, "ship-a-feature").unwrap();
    assert_eq!(row["teammates"], json!(["codex-sol", "researcher"]));
    let mut wrong = with(everything(), "id", saved["id"].clone());
    wrong["nodes"][1]["skill"] = json!("tdd");
    let refused = desk.save(&wrong, saved["revision"].as_str());
    assert_eq!(refused.status, 400, "{}", refused.body);
    let problem = &refused.json()["problems"][0];
    assert_eq!(problem["node"], "choose");
    let text = "it is an orchestrator step, so it has no skill: remove skill";
    assert_eq!(problem["text"], text);
}

#[test]
fn the_page_can_approve_a_model_and_a_copy_loses_the_approval() {
    let desk = Desk::open("twf-approve");
    let mut approved = graph();
    approved["nodes"][0]["runs_on"] =
        json!({ "effort": "high", "model": "fable", "approved": true });
    let saved = desk.saved(&approved);
    let file = desk.export(saved["id"].as_str().unwrap());
    assert!(file.body.contains("\"approved\": true"), "{}", file.body);
    let copy = desk.fork("ship-a-feature", "Copy");
    assert_eq!(copy.status, 200, "{}", copy.body);
    let hint = &copy.json()["hints"][0];
    assert_eq!(hint["node"], "n1");
    let said = hint["text"].as_str().unwrap();
    assert!(
        said.starts_with("the approval of the model fable"),
        "{said}"
    );
}

#[test]
fn the_choices_of_a_teammate_come_from_1_route() {
    let desk = Desk::open("twf-choices");
    let got = ok(&desk.s, "/api/workflow-parts/choices?teammate=opus");
    assert_eq!(got["teammate"], "opus");
    assert_eq!(got["default"]["harness"], "claude");
    let harnesses = got["harnesses"].as_array().unwrap();
    let keys = ["harness", "problem", "models", "unlisted", "falls_away"];
    assert!(harnesses
        .iter()
        .all(|h| keys.iter().all(|key| h.get(key).is_some())));
    let choices = |query: &str| get(desk.s.port, &format!("/api/workflow-parts/choices{query}"));
    assert_refused(&choices(""), 400, "missing teammate");
    assert_refused(&choices("?teammate=no-one"), 404, "not in the roster");
}
