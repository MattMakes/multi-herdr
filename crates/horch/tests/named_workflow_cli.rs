use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::{Command, Output};

use horch_core::workflows::graph::{Edge, Graph, Node};
use horch_core::workflows::named::NamedWorkflows;
use serde_json::Value;

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";
const BUG_FIX_GUIDE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../workflows/wf-bug-fix/guide.md"
);
const LINKS: [(&str, &str); 8] = [
    ("start", "left"),
    ("start", "right"),
    ("left", "x"),
    ("left", "y"),
    ("right", "x"),
    ("right", "y"),
    ("x", "end"),
    ("y", "end"),
];

struct World {
    tmp: tempfile::TempDir,
}

fn forks_and_joins(name: &str, description: &str) -> Graph {
    let node = |id: &str| Node {
        id: id.into(),
        skill: "tdd".into(),
        teammate: "backend-developer".into(),
        ..Node::default()
    };
    let edge = |(from, to): (&str, &str)| Edge {
        from: from.into(),
        to: to.into(),
    };
    Graph {
        version: 1,
        id: String::new(),
        name: name.into(),
        description: description.into(),
        nodes: ["start", "left", "right", "x", "y", "end"].map(node).into(),
        edges: LINKS.map(edge).into(),
        ..Graph::default()
    }
}

impl World {
    fn new() -> World {
        let w = World {
            tmp: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(w.proj()).unwrap();
        w.git(&["init", "-q", "-b", "main"]);
        w.git(&["commit", "-q", "--allow-empty", "-m", "init"]);
        w
    }

    fn with_graph() -> World {
        let w = World::new();
        w.save(forks_and_joins("Blue Door", "Paint a door in blue."));
        w
    }

    fn proj(&self) -> PathBuf {
        self.tmp.path().join("proj")
    }

    fn data(&self) -> PathBuf {
        self.tmp.path().join("data")
    }

    fn save(&self, graph: Graph) {
        NamedWorkflows::in_data_root(&self.data())
            .create(graph)
            .unwrap();
    }

    fn command(&self, program: &str) -> Command {
        let root = self.tmp.path();
        let mut command = Command::new(program);
        command
            .current_dir(self.proj())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", root.join("home"))
            .env("HORCH_DATA_DIR", self.data())
            .env("HORCH_STATE_DIR", root.join("state"))
            .env("HORCH_LEDGER_DB", root.join("ledger.sqlite3"))
            .env("HORCH_PROJECT_DIR", self.proj())
            .env("HORCH_NO_WATCHDOG", "1")
            .env("HORCH_NO_WAKE", "1")
            .stdin(std::process::Stdio::null());
        command
    }

    fn git(&self, args: &[&str]) {
        let mut command = self.command("git");
        for who in ["AUTHOR", "COMMITTER"] {
            command.env(format!("GIT_{who}_NAME"), "n");
            command.env(format!("GIT_{who}_EMAIL"), "a@b");
        }
        assert!(command.args(args).status().unwrap().success(), "{args:?}");
    }

    fn horch(&self, args: &[&str]) -> Output {
        let mut command = self.command(env!("CARGO_BIN_EXE_horch"));
        command.args(args).output().unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let out = self.horch(args);
        assert!(out.status.success(), "{args:?}: {}", stderr(&out));
        String::from_utf8(out.stdout).unwrap()
    }

    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.ok(args)).unwrap()
    }

    fn refused(&self, args: &[&str]) -> String {
        let out = self.horch(args);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {}", stderr(&out));
        stderr(&out)
    }

    fn plan(&self, name: &str, out: &str) -> String {
        std::fs::write(self.proj().join("request.txt"), "Paint it.").unwrap();
        let request = ["--request", "@request.txt", "--out", out];
        let args = ["workflow", "plan", name, "--check", "cargo test"];
        self.ok(&[&args[..], &request].concat())
    }
}

fn stderr(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).unwrap()
}

fn has(text: &str, part: &str) {
    assert!(text.contains(part), "no '{part}' in:\n{text}");
}

#[test]
fn a_plan_by_name_passes_the_map_check_and_is_queued() {
    let w = World::with_graph();
    w.plan("blue door", "plan");
    let map = std::fs::read_to_string(w.proj().join("plan/MAP.md")).unwrap();
    let blocked: Vec<&str> = map
        .lines()
        .filter(|line| line.starts_with("| 0"))
        .map(|line| line.split('|').nth(3).unwrap().trim())
        .collect();
    assert_eq!(blocked, ["", "01", "01", "02, 03", "02, 03", "04, 05"]);
    w.ok(&["ledger", "add-map", "--dry-run", "plan/MAP.md"]);
    w.ok(&["ledger", "run", "new", "door"]);
    w.ok(&["ledger", "add-map", "plan/MAP.md"]);
    let states = w.json(&["workflow", "plan", "blue-door", "--next", "--json"]);
    let states = states.as_array().unwrap();
    assert_eq!(states.len(), 6);
    assert!(
        states.iter().all(|s| s["state"] != "unqueued"),
        "{states:?}"
    );
}

#[test]
fn a_second_and_a_third_run_write_their_reports_to_a_free_folder() {
    let w = World::with_graph();
    for (out, folder) in [
        ("first", "blue-door"),
        ("second", "blue-door-2"),
        ("third", "blue-door-3"),
    ] {
        w.plan("blue-door", out);
        let report = format!("ai_docs/plans/{folder}/start-tdd.md");
        let ticket = w.proj().join(out).join("01-tdd-by-backend-developer.md");
        has(&std::fs::read_to_string(ticket).unwrap(), &report);
        let report = w.proj().join(report);
        std::fs::create_dir_all(report.parent().unwrap()).unwrap();
        std::fs::write(report, "done").unwrap();
    }
}

#[test]
fn list_shows_yours_and_built_in_and_the_state_of_a_draft() {
    let w = World::with_graph();
    let mut draft = forks_and_joins("Red Door", "Paint a door in red.");
    draft.nodes[0].skill = "no-such-skill".into();
    w.save(draft);
    let out = w.horch(&["workflow", "list", "--json"]);
    assert_eq!(stderr(&out), "");
    let rows: Value = serde_json::from_slice(&out.stdout).unwrap();
    let row = |id: &str| {
        let mut rows = rows.as_array().unwrap().iter();
        rows.find(|row| row["id"] == id).unwrap()
    };
    let expected = [
        ("blue-door", "yours", "ready"),
        ("wf-video", "built-in", "ready"),
        ("red-door", "yours", "draft"),
    ];
    for (id, source, state) in expected {
        assert_eq!(
            (&row(id)["source"], &row(id)["state"]),
            (&source.into(), &state.into())
        );
    }
    assert_eq!(row("red-door")["problems"], 1);
    assert_eq!(row("red-door")["summary"], "Paint a door in red.");
    let ids: Vec<&Value> = rows.as_array().unwrap().iter().map(|r| &r["id"]).collect();
    assert_eq!(ids[..2], ["blue-door", "red-door"]);
    let text = w.horch(&["workflow", "list"]);
    has(&stderr(&text), "1 of your workflows left out");
    assert!(!String::from_utf8(text.stdout).unwrap().contains("red-door"));
    let args = ["workflow", "plan", "Red Door", "--check", "cargo test"];
    let refused = w.refused(&args);
    has(
        &refused,
        "red-door: step start: 'no-such-skill' is not in the skill catalog",
    );
}

#[test]
fn list_prints_yours_before_the_built_in_ones_and_keeps_the_order_of_each_part() {
    let w = World::new();
    let ids_of_json = || -> Vec<String> {
        let rows = w.json(&["workflow", "list", "--json"]);
        let rows = rows.as_array().unwrap().iter();
        rows.map(|row| row["id"].as_str().unwrap().into()).collect()
    };
    let built_in = ids_of_json();
    w.save(forks_and_joins("Yellow Door", "Paint a door in yellow."));
    w.save(forks_and_joins("Blue Door", "Paint a door in blue."));
    let yours = ["blue-door", "yellow-door"].map(String::from).to_vec();
    let expected = [yours, built_in].concat();
    assert_eq!(ids_of_json(), expected);
    let text = w.ok(&["workflow", "list"]);
    let ids_of_text: Vec<&str> = text
        .lines()
        .skip(1)
        .map(|line| line.split_whitespace().next().unwrap())
        .collect();
    assert_eq!(ids_of_text, expected);
}

#[test]
fn a_copy_of_a_built_in_workflow_is_planned_with_the_gate_of_the_original() {
    let w = World::new();
    let said = w.ok(&["workflow", "fork", "wf-bug-fix", "--name", "My fix"]);
    has(&said, "Saved my-fix, revision ");
    has(&said, "To run it: horch workflow plan my-fix");
    w.plan("My fix", "mine");
    w.plan("wf-bug-fix", "original");
    let read = |folder: &str| -> Vec<(String, String)> {
        let files = std::fs::read_dir(w.proj().join(folder)).unwrap();
        let mut tickets: Vec<(String, String)> = files
            .map(|file| file.unwrap().path())
            .filter(|path| path.file_name().unwrap() != "MAP.md")
            .map(|path| {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                let text = std::fs::read_to_string(&path).unwrap();
                let text = text
                    .replace(&format!("proj/{folder}/"), "proj/out/")
                    .replace("my-fix", "wf-bug-fix");
                let is_digest = |line: &&str| line.starts_with("<!-- horch-plan: ");
                let lines: Vec<&str> = text.lines().filter(|l| !is_digest(l)).collect();
                (name, lines.join("\n"))
            })
            .collect();
        tickets.sort();
        tickets
    };
    assert_eq!(read("mine"), read("original"));
    let refused = w.refused(&["workflow", "fork", "wf-bug-fix", "--name", "My fix"]);
    has(
        &refused,
        "nothing was saved. A free name: --name 'My fix copy'",
    );
}

#[test]
fn an_exported_file_is_changed_and_saved_and_an_old_revision_is_refused() {
    let w = World::new();
    w.ok(&["workflow", "fork", "wf-bug-fix", "--name", "My fix"]);
    w.ok(&["workflow", "export", "my-fix", "--out", "mine.json"]);
    has(
        &w.refused(&["workflow", "export", "my-fix", "--out", "mine.json"]),
        "an export replaces no file",
    );
    let file = w.proj().join("mine.json");
    let mut graph: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    graph["nodes"][2]["instructions"] = "Be brief.".into();
    std::fs::write(&file, graph.to_string()).unwrap();
    let shown = w.json(&["workflow", "show", "my-fix", "--json"]);
    let revision = shown["revision"].as_str().unwrap();
    let args = ["workflow", "save", "mine.json", "--revision", revision];
    has(&w.ok(&args), "Saved my-fix, revision ");
    let shown = w.json(&["workflow", "show", "my-fix", "--json"]);
    assert_eq!(shown["graph"]["nodes"][2]["instructions"], "Be brief.");
    has(&w.refused(&args), "horch workflow show my-fix --json");

    graph["nodes"][2]["rule"] = "Skip the gate.".into();
    std::fs::write(&file, graph.to_string()).unwrap();
    let refused = w.refused(&args);
    has(&refused, "unknown field `rule`");
    has(&refused, "horch workflow export <id>");
}

#[test]
fn an_import_shows_the_instructions_and_a_dry_run_saves_nothing() {
    let w = World::new();
    let mut graph = forks_and_joins("Blue Door", "Paint a door in blue.");
    graph.nodes[0].instructions = "Use 2 coats.".into();
    let text = serde_json::to_string(&graph).unwrap();
    std::fs::write(w.proj().join("door.json"), &text).unwrap();
    let dry = w.ok(&["workflow", "import", "door.json", "--dry-run"]);
    has(&dry, "  > Use 2 coats.");
    has(
        &dry,
        "Nothing was saved. To add it: horch workflow import door.json --name 'Blue Door'",
    );
    assert!(!w.data().join("workflows/blue-door.json").exists());

    let mut command = w.command(env!("CARGO_BIN_EXE_horch"));
    let stdin = std::fs::File::open(w.proj().join("door.json")).unwrap();
    let out = command
        .args(["workflow", "import", "-"])
        .stdin(stdin)
        .output();
    let out = out.unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    has(
        &String::from_utf8(out.stdout).unwrap(),
        "Saved blue-door, revision ",
    );
    let args = ["workflow", "import", "door.json"];
    has(&w.refused(&args), "A free name: --name 'Blue Door copy'");

    std::fs::write(w.proj().join("door.json"), "{").unwrap();
    has(&w.refused(&args), "not complete JSON");
    has(
        &w.refused(&["workflow", "import", "absent.json"]),
        "absent.json",
    );
}

#[test]
fn the_json_of_a_copy_has_the_text_of_its_phases_and_its_row_has_the_original() {
    let w = World::new();
    w.ok(&["workflow", "fork", "wf-bug-fix", "--name", "My fix"]);
    let shown = w.json(&["workflow", "show", "my-fix", "--json"]);
    assert_eq!(shown["source"], "yours");
    assert_eq!(shown["problems"], serde_json::json!([]));
    let node = &shown["graph"]["nodes"][2];
    for key in ["title", "goal", "rule", "done_when"] {
        assert!(node[key].is_string(), "{key} in {node}");
    }
    let rows = w.json(&["workflow", "list", "--json"]);
    let mut rows = rows.as_array().unwrap().iter();
    let row = rows.find(|row| row["id"] == "my-fix").unwrap();
    assert_eq!(row["fork_of"], "wf-bug-fix");
    assert_eq!(row["revision"], shown["revision"]);
}

#[test]
fn an_unknown_name_prints_the_3_nearest() {
    let refused = World::with_graph().refused(&["workflow", "show", "blue dor"]);
    has(
        &refused,
        "'blue dor' is not a workflow. The nearest: blue-door, ",
    );
    let nearest = refused.split("nearest: ").nth(1).unwrap();
    assert_eq!(
        nearest.split(". Run").next().unwrap().split(", ").count(),
        3
    );
}

#[test]
fn both_searches_find_a_workflow_by_its_words_and_mark_its_kind() {
    let w = World::with_graph();
    let hits = w.json(&["workflow", "search", "paint the door", "--json"]);
    assert_eq!(hits[0]["id"], "blue-door", "{hits}");
    assert_eq!(hits[0]["kind"], "workflow");
    let all = w.json(&["skills", "search", "paint the door", "--json"]);
    assert_eq!(all["workflows"][0], hits[0]);
    assert_eq!(all["skills"][0]["kind"], "skill");
    assert_eq!(all["teammates"][0]["kind"], "teammate");
    let video = w.json(&["workflow", "search", "make a video", "--json"]);
    assert_eq!(video[0]["id"], "wf-video", "{video}");
}

#[test]
fn a_search_reads_the_skills_of_a_workflow_with_less_weight_than_its_own_words() {
    let w = World::with_graph();
    let hits = w.json(&["workflow", "search", "regression", "--json"]);
    let ids = |hits: &Value| -> Vec<String> {
        let hits = hits.as_array().unwrap().iter();
        hits.map(|h| h["id"].as_str().unwrap().to_string())
            .collect()
    };
    assert!(ids(&hits).contains(&"blue-door".to_string()), "{hits}");
    let mut own = forks_and_joins("Green Door", "Find a regression.");
    own.nodes.iter_mut().for_each(|n| n.skill = "check".into());
    w.save(own);
    let hits = ids(&w.json(&["workflow", "search", "regression", "--json"]));
    let place = |id: &str| hits.iter().position(|hit| hit == id).unwrap();
    assert!(place("green-door") < place("blue-door"), "{hits:?}");
}

#[test]
fn an_id_that_is_a_skill_and_a_workflow_is_shown_1_time_as_a_workflow() {
    let request = "create an app from my idea";
    let w = World::new();
    let all = w.json(&["skills", "search", request, "--json"]);
    let hit = |kind: &str| {
        let mut hits = all[kind].as_array().unwrap().iter();
        hits.find(|h| h["id"] == "wf-create-app")
    };
    let workflow = hit("workflows").expect("the search names the workflow");
    assert_eq!(workflow["kind"], "workflow");
    has(
        workflow["note"].as_str().unwrap(),
        "horch skills read wf-create-app",
    );
    assert_eq!(hit("skills"), None);
    let text = w.ok(&["skills", "search", request]);
    let lines = text.lines().filter(|l| l.contains(". wf-create-app "));
    assert_eq!(lines.count(), 1, "{text}");
}

const NOT_PROVEN: &str = "not proven by a live test";

#[test]
fn show_of_a_copy_names_its_original_and_prints_its_guide() {
    let w = World::new();
    w.ok(&["workflow", "fork", "wf-bug-fix", "--name", "My fix"]);
    let shown = w.ok(&["workflow", "show", "my-fix"]);
    assert!(shown.starts_with("# My fix\n"), "{shown}");
    has(&shown, "A copy of wf-bug-fix (Fix a bug).");
    let guide = std::fs::read_to_string(BUG_FIX_GUIDE).unwrap();
    has(&shown, guide.trim_end());
    assert!(!shown.contains("Hint: "), "{shown}");
}

#[test]
fn a_lost_approval_is_told_at_the_import_at_the_save_and_in_show() {
    let w = World::new();
    w.ok(&["workflow", "fork", "wf-create-app", "--name", "My app"]);
    let mut copy = NamedWorkflows::in_data_root(&w.data())
        .read("my-app")
        .unwrap();
    let graph = copy.graph.as_mut().unwrap();
    let mut links = graph.edges.iter_mut();
    let link = links.find(|link| link.from == "03" && link.to == "04");
    link.unwrap().from = "02".into();
    let text = serde_json::to_string(&graph).unwrap();
    std::fs::write(w.proj().join("mine.json"), text).unwrap();
    let lost = "Hint: these phases no longer wait for the approval of phase 03 (";
    let import = ["workflow", "import", "mine.json", "--name", "Second"];
    has(&w.ok(&[&import[..], &["--dry-run"]].concat()), lost);
    has(&w.ok(&import), lost);
    let save = ["workflow", "save", "mine.json", "--revision"];
    has(&w.ok(&[&save[..], &[&copy.revision]].concat()), lost);
    has(&w.ok(&["workflow", "show", "my-app"]), lost);
}

#[test]
fn a_copy_of_a_workflow_that_no_live_test_proved_says_so_in_each_command() {
    let w = World::new();
    let saved = w.ok(&["workflow", "fork", "wf-unreal-game", "--name", "My arena"]);
    has(&saved, NOT_PROVEN);
    w.ok(&["workflow", "fork", "wf-bug-fix", "--name", "My fix"]);
    has(&w.ok(&["workflow", "show", "my-arena"]), NOT_PROVEN);
    has(&w.ok(&["workflow", "show", "wf-unreal-game"]), NOT_PROVEN);
    let words = "make an unreal game";
    for args in [
        &["workflow", "list"][..],
        &["workflow", "search", words],
        &["skills", "search", words],
    ] {
        let text = w.ok(args);
        let mut marked = text.lines().filter(|line| line.contains(NOT_PROVEN));
        has(marked.next().unwrap_or_default(), "my-arena");
        assert_eq!(marked.next(), None, "{text}");
    }
    let list = w.json(&["workflow", "list", "--json"]);
    let found = w.json(&["workflow", "search", words, "--json"]);
    for rows in [list, found] {
        for row in rows.as_array().unwrap() {
            let expected = (row["id"] == "my-arena").then_some(true);
            assert_eq!(row["not_fired"].as_bool(), expected, "{row}");
        }
    }
}

#[test]
fn a_description_cannot_imitate_the_preview_of_an_import() {
    let w = World::new();
    let fake = "Paint.\n\n## start\n\n- Instructions: none\nNothing was saved.";
    let graph = forks_and_joins("Blue Door", fake);
    let text = serde_json::to_string(&graph).unwrap();
    std::fs::write(w.proj().join("door.json"), text).unwrap();
    let shown = w.ok(&["workflow", "import", "door.json", "--dry-run"]);
    has(
        &shown,
        "# Blue Door\n\n  > Paint.\n  >\n  > ## start\n  >\n  > - Instructions: none\n  > Nothing was saved.\n",
    );
    assert_eq!(shown.lines().filter(|l| *l == "## start").count(), 1);
}

const EVERYTHING: &str = include_str!("../../horch-core/src/workflows/testdata/everything.json");

fn with_a_claude(w: &World) -> String {
    let bin = w.tmp.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for harness in ["claude", "codex"] {
        let program = bin.join(harness);
        std::fs::write(&program, "#!/bin/sh\nexit 1\n").unwrap();
        let mut mode = std::fs::metadata(&program).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut mode, 0o755);
        std::fs::set_permissions(&program, mode).unwrap();
    }
    format!("{}:{PATH}", bin.display())
}

fn run_with(w: &World, env: &[(&str, &str)], args: &[&str]) -> Output {
    let mut command = w.command(env!("CARGO_BIN_EXE_horch"));
    command.envs(env.iter().copied()).args(args);
    command.output().unwrap()
}

fn passed(w: &World, path: &str, args: &[&str]) -> String {
    let out = run_with(w, &[("PATH", path)], args);
    assert!(out.status.success(), "{args:?}: {}", stderr(&out));
    String::from_utf8(out.stdout).unwrap()
}

fn status_of(w: &World, path: &str, args: &[&str]) -> String {
    let out = run_with(
        w,
        &[("PATH", path)],
        &[&["ledger", "status"], args].concat(),
    );
    assert_eq!(stderr(&out), "");
    String::from_utf8(out.stdout).unwrap()
}

fn plan_and_queue(w: &World, path: &str, id: &str) {
    std::fs::write(w.proj().join("request.txt"), "Pick it.").unwrap();
    let plan = ["workflow", "plan", id, "--check", "cargo test"];
    let request = ["--request", "@request.txt", "--out", "plan"];
    passed(w, path, &[&plan[..], &request].concat());
    passed(w, path, &["ledger", "add-map", "--dry-run", "plan/MAP.md"]);
    passed(w, path, &["ledger", "run", "new", "pick"]);
    passed(w, path, &["ledger", "add-map", "plan/MAP.md"]);
}

#[test]
fn a_choice_an_orchestrator_step_and_a_team_go_from_the_import_to_the_queue() {
    let w = World::new();
    let path = &with_a_claude(&w);
    std::fs::write(w.proj().join("pick.json"), EVERYTHING).unwrap();
    let shown = passed(&w, path, &["workflow", "import", "pick.json"]);
    for part in [
        "- Runs on: effort high\n- Fallback: codex-sol\n- Fallback runs on: effort medium\n",
        "- Prompt:\n  > Pick 1 of the designs in the report.",
        "- Goal:\n  > Find what breaks the chosen design.",
        "- Member, 2 to 4 x: backend-developer\n- Skills: tdd\n",
        "- Instructions of opus:\n  > Name the 3 worst faults.",
        "- Prompt of the plan:\n  > Give each member files",
        "planned by nobody, so it writes reports only",
        "Hint: step try: reports only",
        "To run it: horch workflow plan pick-a-design",
    ] {
        has(&shown, part);
    }
    let checked = passed(&w, path, &["workflow", "check", "pick-a-design"]);
    has(&checked, "Hint: step try: reports only");
    plan_and_queue(&w, path, "pick-a-design");
    let status = status_of(&w, path, &["--json"]);
    let status: Value = serde_json::from_str(&status).unwrap();
    let tasks = status["tasks"].as_array().unwrap();
    let phases: Vec<&str> = tasks
        .iter()
        .filter_map(|t| t["task"]["phase"].as_str())
        .collect();
    let ids = ["01", "02", "03", "04", "05"].map(|id| format!("pick-a-design/{id}"));
    assert_eq!(phases, ids, "{status}");
    let status = status_of(&w, path, &[]);
    has(
        &status,
        "Orchestrator: Pick 1 of the designs in the report.",
    );
    has(&status, "Team: Find what breaks the chosen design");
}

fn approved_fable() -> Graph {
    let mut graph = forks_and_joins("Blue Door", "Paint a door in blue.");
    let text = r#"{"model": "fable", "approved": true}"#;
    graph.nodes[0].runs_on = serde_json::from_str(text).unwrap();
    graph
}

#[test]
fn an_approval_of_the_operator_is_known_to_the_status_and_no_fleet_pane_adds_one() {
    let w = World::new();
    let path = &with_a_claude(&w);
    w.save(approved_fable());
    plan_and_queue(&w, path, "blue-door");
    let note = "no workflow of the operator shows it";
    let status = status_of(&w, path, &[]);
    assert!(!status.contains(note), "{status}");

    passed(
        &w,
        path,
        &["workflow", "export", "blue-door", "--out", "door.json"],
    );
    let file = w.proj().join("door.json");
    let approved = std::fs::read_to_string(&file).unwrap();
    let save = |env: &[(&str, &str)], text: &str| {
        std::fs::write(&file, text).unwrap();
        let shown = w.json(&["workflow", "show", "blue-door", "--json"]);
        let revision = shown["revision"].as_str().unwrap().to_string();
        let args = ["workflow", "save", "door.json", "--revision", &revision];
        run_with(&w, &[&[("PATH", path.as_str())], env].concat(), &args)
    };
    let worker = [("HORCH_ROLE", "rust-developer-1")];
    let kept = save(&worker, &approved);
    assert!(kept.status.success(), "{}", stderr(&kept));
    let without = approved.replace("\"approved\": true", "\"approved\": false");
    let taken = save(&worker, &without);
    assert!(taken.status.success(), "{}", stderr(&taken));
    has(&status_of(&w, path, &[]), note);
    let added = save(&worker, &approved);
    assert_eq!(added.status.code(), Some(1));
    has(
        &stderr(&added),
        "step start: only the operator approves a model, and this is a fleet pane",
    );
    let by_the_operator = save(&[], &approved);
    assert!(
        by_the_operator.status.success(),
        "{}",
        stderr(&by_the_operator)
    );
}

#[test]
fn the_choices_of_a_teammate_name_the_repair_of_each_harness_that_is_not_there() {
    let w = World::new();
    let shown = w.json(&["workflow", "choices", "opus", "--json"]);
    let harnesses = shown["harnesses"].as_array().unwrap();
    let prime = harnesses.iter().find(|h| h["harness"] == "prime").unwrap();
    has(
        prime["problem"].as_str().unwrap(),
        "prime is not on this computer; install it",
    );
    has(
        &w.ok(&["workflow", "choices", "opus"]),
        "opus: harness claude, model opus",
    );
    has(
        &w.refused(&["workflow", "choices", "no-one"]),
        "not in the roster",
    );
}

#[test]
fn a_second_run_of_a_team_does_not_take_the_reports_of_the_first_one() {
    let w = World::new();
    let path = &with_a_claude(&w);
    std::fs::write(w.proj().join("pick.json"), EVERYTHING).unwrap();
    passed(&w, path, &["workflow", "import", "pick.json"]);
    let old = w.proj().join("ai_docs/plans/pick-a-design");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("try-2.md"), "An old report.").unwrap();
    plan_and_queue(&w, path, "pick-a-design");
    let map = std::fs::read_to_string(w.proj().join("plan/MAP.md")).unwrap();
    has(&map, "Answers: slug=pick-a-design-2");
}

const HARNESSES: [&str; 6] = ["claude", "codex", "opencode", "pi", "prime", "antigravity"];

fn with_models_that_no_teammate_names(w: &World) -> [(String, String); 2] {
    let path = with_a_claude(w);
    let bin = w.tmp.path().join("bin");
    for name in ["opencode", "pi", "prime-agent", "agy"] {
        std::fs::copy(bin.join("claude"), bin.join(name)).unwrap();
    }
    std::fs::write(
        bin.join("pi"),
        "#!/bin/sh\n[ \"$1\" = --list-models ] || exit 1\nprintf 'provider model\\nollama llama-9-new\\n'\n",
    )
    .unwrap();
    let listing = r#"{"models":[{"slug":"gpt-7-new","visibility":"list"}]}"#;
    let codex = format!("#!/bin/sh\necho '{listing}'\n");
    std::fs::write(bin.join("codex"), codex).unwrap();
    let quota = serde_json::json!({ "schema": 1, "written_at": "2026-09-28T17:55:00Z", "pools": {
        "google": { "state": "ok", "models": ["gemini-9-new"] },
        "local": { "state": "ok" },
    } });
    let file = w.tmp.path().join("quota.json");
    std::fs::write(&file, quota.to_string()).unwrap();
    let file = file.display().to_string();
    [("PATH".into(), path), ("HORCH_QUOTA_FILE".into(), file)]
}

fn a_step_for_each_offer(choices: &[Value]) -> Vec<Node> {
    let mut steps = Vec::new();
    for choice in choices {
        for harness in choice["harnesses"].as_array().unwrap() {
            let models = harness["models"].as_array().unwrap().iter();
            for model in models.filter(|_| harness["problem"].is_null()) {
                let runs_on = serde_json::json!({
                    "harness": harness["harness"],
                    "model": model["model"],
                    "approved": !model["needs_approval"].is_null(),
                });
                steps.push(Node {
                    id: format!("s{}", steps.len()),
                    skill: "tdd".into(),
                    teammate: choice["teammate"].as_str().unwrap().into(),
                    runs_on: serde_json::from_value(runs_on).unwrap(),
                    ..Node::default()
                });
            }
        }
    }
    steps
}

fn assert_each_harness_offers_its_new_model(steps: &[Node]) {
    let harnesses = steps.iter().filter_map(|s| s.runs_on.harness.as_deref());
    let harnesses: BTreeSet<&str> = harnesses.collect();
    assert_eq!(harnesses, BTreeSet::from(HARNESSES));
    for (harness, model) in [
        ("codex", "gpt-7-new"),
        ("antigravity", "gemini-9-new"),
        ("pi", "ollama/llama-9-new"),
    ] {
        let is_offered = |s: &Node| {
            s.runs_on.harness.as_deref() == Some(harness)
                && s.runs_on.model.as_deref() == Some(model)
        };
        assert!(steps.iter().any(is_offered), "{harness}: {model}");
    }
}

#[test]
fn each_model_that_the_choices_offer_passes_the_save_and_the_written_plan() {
    let w = World::new();
    let env = with_models_that_no_teammate_names(&w);
    let env = env
        .each_ref()
        .map(|(key, value)| (key.as_str(), value.as_str()));
    let ok = |args: &[&str]| {
        let out = run_with(&w, &env, args);
        assert!(out.status.success(), "{args:?}: {}", stderr(&out));
        String::from_utf8(out.stdout).unwrap()
    };
    let choices = ["opus", "prime"].map(|teammate| {
        let shown = ok(&["workflow", "choices", teammate, "--json"]);
        serde_json::from_str(&shown).unwrap()
    });
    let steps = a_step_for_each_offer(&choices);
    assert_each_harness_offers_its_new_model(&steps);
    std::fs::write(w.proj().join("request.txt"), "Try it.").unwrap();
    for (at, part) in steps.chunks(60).enumerate() {
        let (name, file, out) = (
            format!("offers-{at}"),
            format!("offers-{at}.json"),
            format!("plan-{at}"),
        );
        let mut graph = forks_and_joins(&name, "Try each model.");
        (graph.nodes, graph.edges) = (part.to_vec(), Vec::new());
        w.save(graph);
        ok(&["workflow", "export", &name, "--out", &file]);
        let shown = ok(&["workflow", "show", &name, "--json"]);
        let shown: Value = serde_json::from_str(&shown).unwrap();
        assert_eq!(shown["problems"], serde_json::json!([]));
        let revision = shown["revision"].as_str().unwrap();
        let saved = ok(&["workflow", "save", &file, "--revision", revision]);
        has(&saved, &format!("To run it: horch workflow plan {name}"));
        let plan = ["workflow", "plan", &name, "--check", "true"];
        ok(&[&plan[..], &["--dry-run"]].concat());
        let written = ["--request", "@request.txt", "--out", &out];
        ok(&[&plan[..], &written].concat());
        ok(&["ledger", "add-map", "--dry-run", &format!("{out}/MAP.md")]);
    }
}
