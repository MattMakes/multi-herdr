use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{json, Value};

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";

const WORKFLOW: &str = r#"version: 1
id: wf-fixture
title: Fix the hotspots
category: general
intent: Find and fix the hotspots of a project.
triggers:
  - fix the hotspots
  - find the slow parts
toolchain: []
web: { when: web_ui = yes }
questions:
  - id: notes
    ask: Do you want design notes?
    type: yes_no
    default: no
    informs: ["01"]
  - id: web_ui
    ask: Does the project have a web page?
    type: yes_no
    default: no
checks:
  fixed: grep -q fixed docs/FIXES.md
phases:
  - id: "01"
    title: Map the hotspots
    category: general
    teammate: { primary: opus, fallback: sonnet }
    skills: [code-review]
    inputs: []
    artifact: docs/HOTSPOTS.md
    edits: artifact
    checks: [artifacts]
    goal: Find the hotspots.
    rule: Change no behavior.
    done_when: docs/HOTSPOTS.md lists them.
  - id: "02"
    title: Fix the hotspots
    category: general
    teammate: { primary: opus, fallback: sonnet }
    skills: [tdd]
    after: ["01"]
    inputs: [docs/HOTSPOTS.md]
    artifact: docs/FIXES.md
    edits: scope
    review: light
    checks: [artifacts, repo, fixed]
    gate: { ask: "Approve the map docs/HOTSPOTS.md?" }
    goal: Fix the hotspots.
    rule: 1 fix per commit.
    done_when: docs/FIXES.md records each fix and {repo_check} passes.
  - id: "03"
    title: Write the design notes
    category: design
    teammate: { primary: design-critic, fallback: opus }
    skills: [check]
    after: ["02"]
    when: notes = yes
    inputs: [docs/FIXES.md]
    artifact: docs/NOTES.md
    edits: artifact
    checks: [artifacts]
    gate: { ask: "Is the audience of the notes right?" }
    goal: Write the notes.
    rule: Write only the notes.
    done_when: docs/NOTES.md exists.
  - id: "04"
    title: Review the fixes
    category: general
    teammate: { primary: qa-engineer, fallback: opus }
    skills: [check]
    after: ["02", "03"]
    inputs: [docs/FIXES.md, docs/NOTES.md]
    artifact: docs/REVIEW.md
    edits: artifact
    checks: [artifacts, verdict]
    loop: { fix: ["02"], max_rounds: 2 }
    goal: Prove each fix.
    rule: Change no code.
    done_when: The last line is the verdict.
final_review: "04"
deliverables: [docs/REVIEW.md]
final:
  - { step: demo, when: web_ui = yes }
  - run-pr
fire:
  fixture: tiny-notes
  request: Fix the slow parts.
  answers: { notes: no, web_ui: yes }
  demo: yes
"#;

const FINAL: &str = r#"demo:
  title: Record a demo video
  teammate: { primary: frontend-developer, fallback: opus }
  skills: [check]
  toolchain: []
  artifact: docs/demo/README.md
  edits: artifact
  checks: [artifacts]
  gate: { ask: "Create a demo video of the changes?", default: yes, timeout_s: 30 }
  goal: Record the changed pages.
  rule: Upload nothing.
  done_when: The video plays.
run-pr:
  title: Open the run pull request
  runs_as: orchestrator
  skills: [ship-run]
  goal: Open the run pull request.
"#;

const GUIDE: &str = "# Fix the hotspots

## When to use it

When a project is slow.

## What you get

## Before you start

## The phases

## Questions and gates

## When it goes wrong

## Next workflow
";

const REQUIRED: &str = r#"questions:
  - id: budget
    ask: How many ms may a page take?
    type: number
    required: true
    informs: ["01"]
"#;

fn with_a_required_question() -> String {
    let text = changed(WORKFLOW, "questions:\n", REQUIRED);
    changed(&text, "answers: { ", "answers: { budget: 200, ")
}

struct World {
    tmp: tempfile::TempDir,
}

impl World {
    fn empty() -> World {
        let w = World {
            tmp: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(w.proj()).unwrap();
        w.flow_file("_final.yaml", FINAL);
        w.git(&["init", "-q", "-b", "main"]);
        w.git(&["commit", "-q", "--allow-empty", "-m", "init"]);
        w
    }

    fn new() -> World {
        World::with_workflow(WORKFLOW)
    }

    fn with_workflow(text: &str) -> World {
        let w = World::empty();
        w.add_workflow("wf-fixture", text);
        w
    }

    fn add_workflow(&self, id: &str, text: &str) {
        self.flow_file(&format!("{id}/workflow.yaml"), text);
        self.flow_file(&format!("{id}/guide.md"), GUIDE);
    }

    fn flow_file(&self, rel: &str, text: &str) {
        let path = self.flows().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn proj(&self) -> PathBuf {
        self.tmp.path().join("proj")
    }

    fn flows(&self) -> PathBuf {
        self.tmp.path().join("flows")
    }

    fn git(&self, args: &[&str]) {
        let st = Command::new("git")
            .args(args)
            .current_dir(self.proj())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", self.tmp.path().join("home"))
            .env("GIT_AUTHOR_NAME", "n")
            .env("GIT_AUTHOR_EMAIL", "a@b")
            .env("GIT_COMMITTER_NAME", "n")
            .env("GIT_COMMITTER_EMAIL", "a@b")
            .status()
            .unwrap();
        assert!(st.success(), "git {args:?}");
    }

    fn command(&self, args: &[&str]) -> Command {
        let root = self.tmp.path();
        let mut command = Command::new(env!("CARGO_BIN_EXE_horch"));
        command
            .args(args)
            .current_dir(self.proj())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", root.join("home"))
            .env("XDG_DATA_HOME", root.join("data"))
            .env("HORCH_STATE_DIR", root.join("state"))
            .env("HORCH_LEDGER_DB", root.join("ledger.sqlite3"))
            .env("HORCH_PROJECT_DIR", self.proj())
            .env("HORCH_NO_WATCHDOG", "1")
            .env("HORCH_NO_WAKE", "1")
            .stdin(std::process::Stdio::null());
        command
    }

    fn horch(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    fn workflow_command(&self, args: &[&str]) -> Command {
        let mut command = self.command(&["workflow"]);
        command.args(args).arg("--dir").arg(self.flows());
        command
    }

    fn workflow(&self, args: &[&str]) -> Output {
        self.workflow_command(args).output().unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        succeeded(&self.workflow(args))
    }

    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.ok(args)).unwrap()
    }

    fn fails(&self, args: &[&str], code: i32) -> String {
        let out = self.workflow(args);
        assert_eq!(out.status.code(), Some(code), "{args:?}: {}", text(&out));
        String::from_utf8(out.stderr).unwrap()
    }

    fn finds(&self, args: &[&str]) -> String {
        let out = self.workflow(args);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {}", text(&out));
        String::from_utf8(out.stdout).unwrap()
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.proj().join(rel)).unwrap()
    }

    fn queue_the_plan(&self) {
        succeeded(&self.horch(&["ledger", "run", "new", "wf"]));
        succeeded(&self.horch(&["ledger", "add-map", "plan/MAP.md"]));
    }
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn succeeded(out: &Output) -> String {
    assert_eq!(out.status.code(), Some(0), "{}", text(out));
    String::from_utf8(out.stdout.clone()).unwrap()
}

fn stderr(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).unwrap()
}

fn has(text: &str, part: &str) {
    assert!(text.contains(part), "no '{part}' in:\n{text}");
}

fn changed(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "the fixture has no '{from}'");
    text.replacen(from, to, 1)
}

fn plan_args<'a>(extra: &[&'a str]) -> Vec<&'a str> {
    let mut all = vec!["plan", "wf-fixture", "--check", "cargo test"];
    all.extend_from_slice(extra);
    all
}

const REQUEST: &str = "Fix the slow parts of src/search.rs.";

fn write_args<'a>(extra: &[&'a str]) -> Vec<&'a str> {
    let mut all = plan_args(&["--out", "plan", "--request", REQUEST]);
    all.extend_from_slice(extra);
    all
}

fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn phase_ids(plan: &Value) -> Vec<&str> {
    let phases = plan["phases"].as_array().unwrap();
    phases.iter().map(|p| p["id"].as_str().unwrap()).collect()
}

#[test]
fn list_prints_0_workflows_when_the_folder_has_none() {
    let w = World::empty();
    assert_eq!(w.ok(&["list"]), "0 workflows.\n");
    assert_eq!(w.json(&["list", "--json"]), json!([]));
}

#[test]
fn list_prints_the_web_and_toolchain_columns() {
    let w = World::new();
    let second = changed(WORKFLOW, "id: wf-fixture", "id: wf-tools");
    let second = changed(&second, "toolchain: []", "toolchain: [node, sqlite3]");
    let second = changed(&second, "web: { when: web_ui = yes }", "web: false");
    w.add_workflow("wf-tools", &second);
    assert_eq!(
        w.ok(&["list"]),
        "ID          SOURCE    CATEGORY  PHASES  GATES  WEB           TOOLCHAIN      SUMMARY\n\
         wf-fixture  built-in  general   4       2      web_ui = yes  none           Find and fix the hotspots of a project.\n\
         wf-tools    built-in  general   4       2      no            node, sqlite3  Find and fix the hotspots of a project.\n"
    );
}

#[test]
fn list_json_has_the_web_condition_and_the_tools() {
    let w = World::new();
    let mut rows = w.json(&["list", "--json"]);
    let revision = rows[0]["revision"].take();
    assert_eq!(revision.as_str().unwrap().len(), 64);
    assert_eq!(
        rows,
        json!([{
            "revision": null,
            "description": "Find and fix the hotspots of a project.",
            "nodes": 4,
            "problems": 0,
            "skills": ["check", "code-review", "tdd"],
            "teammates": ["design-critic", "opus", "qa-engineer"],
            "id": "wf-fixture",
            "name": "Fix the hotspots",
            "source": "built-in",
            "category": "general",
            "phases": 4,
            "gates": 2,
            "web": "web_ui = yes",
            "toolchain": [],
            "summary": "Find and fix the hotspots of a project.",
            "state": "ready"
        }])
    );
}

#[test]
fn a_workflow_that_never_ran_is_hidden_from_list_only() {
    let text = changed(WORKFLOW, "version: 1\n", "version: 1\nnot_fired: true\n");
    let w = World::with_workflow(&text);
    assert_eq!(w.ok(&["list"]), "0 workflows.\n");
    let shown = w.ok(&["show", "wf-fixture"]);
    has(&shown, "# Fix the hotspots");
    has(&shown, "Hint: wf-fixture is not proven by a live test");
    assert_eq!(w.ok(&["check"]), "1 workflows, 0 problems.\n");
    w.ok(&plan_args(&[]));
}

#[test]
fn show_prints_the_guide_the_questions_the_phases_and_the_final_steps() {
    let w = World::new();
    let out = w.ok(&["show", "wf-fixture"]);
    assert!(out.starts_with("# Fix the hotspots\n\n## When to use it\n"));
    has(
        &out,
        "| notes | Do you want design notes? | yes, no | no |\n",
    );
    has(
        &out,
        "| 01 | Map the hotspots | opus | | always | docs/HOTSPOTS.md | |\n",
    );
    has(&out, "| 03 | Write the design notes | design-critic | 02 | notes = yes | docs/NOTES.md | Is the audience of the notes right? |\n");
    has(&out, "| demo | Record a demo video | frontend-developer | web_ui = yes | Create a demo video of the changes? (default yes after 30s) |\n");
    has(
        &out,
        "| run-pr | Open the run pull request | orchestrator | always | |\n",
    );
    assert!(out.ends_with("## Toolchain\n\nnone\n"), "{out}");
}

#[test]
fn show_names_a_required_question_and_the_tools_of_a_step() {
    let text = with_a_required_question();
    let text = changed(&text, "toolchain: []", "toolchain: [sqlite3]");
    let w = World::with_workflow(&text);
    let steps = changed(FINAL, "toolchain: []", "toolchain: [node, ffmpeg]");
    w.flow_file("_final.yaml", &steps);
    let out = w.ok(&["show", "wf-fixture"]);
    has(
        &out,
        "| budget | How many ms may a page take? | number | none: give an answer |\n",
    );
    has(
        &out,
        "## Toolchain\n\nsqlite3\nThe step demo needs node, ffmpeg.\n",
    );
}

#[test]
fn show_yaml_prints_the_file_as_it_is() {
    assert_eq!(World::new().ok(&["show", "wf-fixture", "--yaml"]), WORKFLOW);
}

#[test]
fn an_unknown_workflow_id_exits_1_in_each_command() {
    let w = World::new();
    for args in [
        vec!["show", "wf-missing"],
        vec!["show", "wf-missing", "--yaml"],
        vec!["check", "wf-missing"],
        vec!["plan", "wf-missing"],
    ] {
        has(&w.fails(&args, 1), "'wf-missing' is not a workflow");
    }
}

#[test]
fn check_passes_a_valid_workflow_and_a_folder_with_none() {
    let w = World::new();
    assert_eq!(w.ok(&["check"]), "1 workflows, 0 problems.\n");
    assert_eq!(w.ok(&["check", "wf-fixture"]), "1 workflows, 0 problems.\n");
    let w = World::empty();
    let steps = changed(FINAL, "skills: [check]", "skills: [not-there-yet]");
    w.flow_file("_final.yaml", &steps);
    assert_eq!(w.ok(&["check"]), "0 workflows, 0 problems.\n");
}

#[test]
fn check_passes_the_built_in_workflows() {
    let out = succeeded(&World::empty().horch(&["workflow", "check"]));
    assert!(out.ends_with(" workflows, 0 problems.\n"), "{out}");
}

#[test]
fn check_reads_only_the_workflow_that_it_is_asked_for() {
    let w = World::new();
    w.add_workflow("wf-broken", "version: 1\n");
    w.ok(&["check", "wf-fixture"]);
    has(
        &w.finds(&["check"]),
        "workflows/wf-broken/workflow.yaml: V1",
    );
}

#[test]
fn check_prints_a_problem_of_a_shared_step_1_time() {
    let w = World::new();
    let second = changed(WORKFLOW, "id: wf-fixture", "id: wf-second");
    w.add_workflow("wf-second", &second);
    let steps = changed(FINAL, "skills: [check]", "skills: [not-a-skill]");
    w.flow_file("_final.yaml", &steps);
    let out = w.finds(&["check"]);
    assert_eq!(out.matches("not-a-skill").count(), 1, "{out}");
    assert!(out.ends_with("2 workflows, 1 problems.\n"), "{out}");
}

#[test]
fn check_names_an_unknown_key() {
    let text = changed(WORKFLOW, "    review: light\n", "    reveiw: light\n");
    let out = World::with_workflow(&text).finds(&["check"]);
    has(&out, "workflows/wf-fixture/workflow.yaml: V1");
    has(&out, "unknown field `reveiw`");
}

fn host_with_node_only(w: &World) -> PathBuf {
    let bin = w.tmp.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::os::unix::fs::symlink("/bin/sh", bin.join("sh")).unwrap();
    std::os::unix::fs::symlink("/usr/bin/git", bin.join("git")).unwrap();
    std::os::unix::fs::symlink("/usr/bin/true", bin.join("node")).unwrap();
    bin
}

#[test]
fn check_tools_fails_on_a_tool_that_this_host_does_not_have() {
    let workflow = changed(WORKFLOW, "toolchain: []", "toolchain: [node, sqlite3]");
    let w = World::with_workflow(&workflow);
    let steps = changed(FINAL, "toolchain: []", "toolchain: [ffmpeg]");
    w.flow_file("_final.yaml", &steps);
    let bin = host_with_node_only(&w);
    let on_host = |args: &[&str]| w.workflow_command(args).env("PATH", &bin).output().unwrap();
    succeeded(&on_host(&["check"]));
    let out = on_host(&["check", "--tools"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert_eq!(
        text(&out),
        "workflows/wf-fixture/workflow.yaml: toolchain: 'ffmpeg' is not on this host\n\
         workflows/wf-fixture/workflow.yaml: toolchain: 'sqlite3' is not on this host\n\
         1 workflows, 2 problems.\n"
    );
}

fn mac_without_the_metal_toolchain(w: &World) -> (PathBuf, PathBuf) {
    let bin = w.tmp.path().join("bin");
    let developer = w.tmp.path().join("xcode");
    let shows = "#!/bin/sh\necho 'Status: uninstalled'\n";
    for (program, script) in [
        (bin.join("uname"), "#!/bin/sh\necho Darwin\n"),
        (developer.join("usr/bin/xcodebuild"), shows),
    ] {
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, PermissionsExt::from_mode(0o755)).unwrap();
    }
    (bin, developer)
}

const UNREAL_WORKFLOW: &str = include_str!("../../../workflows/wf-unreal-game/workflow.yaml");

#[test]
fn check_tools_names_the_missing_metal_toolchain_of_an_unreal_workflow() {
    let w = World::empty();
    w.add_workflow("wf-unreal-game", UNREAL_WORKFLOW);
    let (bin, developer) = mac_without_the_metal_toolchain(&w);
    let out = w
        .workflow_command(&["check", "wf-unreal-game", "--tools"])
        .env("PATH", format!("{}:{PATH}", bin.display()))
        .env("DEVELOPER_DIR", developer)
        .output()
        .unwrap();
    has(
        &text(&out),
        "workflows/wf-unreal-game/workflow.yaml: toolchain: 'metal-toolchain' is not on this host. \
         The operator installs it with: xcodebuild -downloadComponent MetalToolchain",
    );
}

const INSTALL_HINT: &str ="Install it with: cargo install --path crates/ui-prop-tester   (run it in a multi-herdr checkout)";

fn workflow_that_walks_the_page_in_phase_03() -> String {
    let phase_03 = "skills: [check]\n    after: [\"02\"]";
    let walks = "skills: [check, ui-prop-tester]\n    after: [\"02\"]";
    changed(WORKFLOW, phase_03, walks)
}

#[test]
fn check_tools_gives_the_install_command_of_a_program_that_a_skill_needs() {
    let w = World::with_workflow(&workflow_that_walks_the_page_in_phase_03());
    let mut check = w.workflow_command(&["check", "--tools"]);
    let out = check.env("PATH", host_with_node_only(&w)).output().unwrap();
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert_eq!(
        text(&out),
        format!(
            "workflows/wf-fixture/workflow.yaml: toolchain: 'ui-prop-tester' is not on this host. {INSTALL_HINT}\n\
             1 workflows, 1 problems.\n"
        )
    );
}

#[test]
fn plan_warns_about_the_program_of_a_skill_only_when_its_phase_is_active() {
    let w = World::with_workflow(&workflow_that_walks_the_page_in_phase_03());
    let repo = w.proj();
    let bin = host_with_node_only(&w);
    let warnings = |answer: &str| {
        let args = plan_args(&["--repo", repo.to_str().unwrap(), "--answer", answer]);
        let out = w
            .workflow_command(&args)
            .env("PATH", &bin)
            .output()
            .unwrap();
        succeeded(&out);
        stderr(&out)
    };
    assert_eq!(
        warnings("notes=yes"),
        format!("warning: 'ui-prop-tester' of the toolchain is not on this host. {INSTALL_HINT}\n")
    );
    assert_eq!(warnings("notes=no"), "");
}

fn planted(from: &str, to: &str) -> String {
    World::with_workflow(&changed(WORKFLOW, from, to)).finds(&["check"])
}

fn names(out: &str, rule: &str, place: &str, about: &str) {
    let is_named = |line: &str| {
        line.contains(&format!(": {rule} ")) && line.contains(place) && line.contains(about)
    };
    assert!(
        out.lines().any(is_named),
        "no {rule} at '{place}' about '{about}' in:\n{out}"
    );
}

#[test]
fn w01_a_teammate_that_does_not_exist() {
    let out = planted("primary: qa-engineer", "primary: nobody");
    names(&out, "V2", "phase 04 teammate.primary", "'nobody'");
}

#[test]
fn w02_a_skill_that_does_not_exist() {
    let out = planted("skills: [tdd]", "skills: [not-a-skill]");
    names(&out, "V3", "phase 02 skills", "'not-a-skill'");
}

#[test]
fn w03_a_blocker_that_does_not_exist() {
    let out = planted("after: [\"01\"]", "after: [\"09\"]");
    names(&out, "V4", "phase 02 after", "09");
}

#[test]
fn w04_2_phases_that_wait_for_each_other() {
    let out = planted(
        "    skills: [code-review]\n",
        "    skills: [code-review]\n    after: [\"02\"]\n",
    );
    names(&out, "V5", "after", "01");
}

#[test]
fn w05_a_phase_id_that_is_there_2_times() {
    let out = planted("- id: \"03\"", "- id: \"02\"");
    names(&out, "V6", "phase 02 id", "2 times");
}

#[test]
fn w06_a_read_only_teammate_that_edits_code() {
    let out = planted(
        "teammate: { primary: opus, fallback: sonnet }\n    skills: [tdd]",
        "teammate: { primary: architect-reviewer, fallback: sonnet }\n    skills: [tdd]",
    );
    names(&out, "V7", "phase 02", "'architect-reviewer' cannot use");
}

#[test]
fn w07_a_gate_with_no_question() {
    let out = planted(
        "gate: { ask: \"Approve the map docs/HOTSPOTS.md?\" }",
        "gate: {}",
    );
    names(&out, "V8", "phase 02 gate.ask", "no question");
}

#[test]
fn w08_an_output_that_no_later_phase_uses() {
    let out = planted(
        "artifact: docs/FIXES.md",
        "artifact: [docs/FIXES.md, docs/LOST.md]",
    );
    names(&out, "V9", "phase 02 artifact", "docs/LOST.md");
}

#[test]
fn w09_an_input_that_no_earlier_phase_writes() {
    let out = planted(
        "inputs: [docs/HOTSPOTS.md]",
        "inputs: [docs/HOTSPOTS.md, docs/GONE.md]",
    );
    names(&out, "V10", "phase 02 inputs", "docs/GONE.md");
}

#[test]
fn w10_a_phase_that_edits_code_with_no_check() {
    let out = planted("checks: [artifacts, repo, fixed]", "checks: []");
    names(&out, "V11", "phase 02 checks", "'repo'");
}

#[test]
fn w11_a_check_that_runs_an_unknown_program() {
    let out = planted("fixed: grep -q", "fixed: no-such-program -q");
    names(&out, "V12", "checks.fixed", "'no-such-program'");
}

#[test]
fn w12_no_final_review() {
    let out = planted("final_review: \"04\"\n", "");
    names(&out, "V13", "final_review", "judges the whole product");
}

#[test]
fn w13_a_web_workflow_with_no_demo_step() {
    let text = changed(WORKFLOW, "  - { step: demo, when: web_ui = yes }\n", "");
    let text = changed(&text, "  demo: yes\n", "");
    let out = World::with_workflow(&text).finds(&["check"]);
    names(&out, "V14", "final", "needs the step 'demo'");
}

#[test]
fn w14_a_demo_gate_with_no_time_limit_or_default() {
    for (from, to, key) in [
        (", timeout_s: 30", "", "gate.timeout_s"),
        ("default: yes, ", "", "gate.default"),
        (", default: yes, timeout_s: 30", "", "gate.default"),
    ] {
        let w = World::new();
        w.flow_file("_final.yaml", &changed(FINAL, from, to));
        names(&w.finds(&["check"]), "V15", "step demo", key);
    }
}

#[test]
fn w15_a_review_loop_with_no_round_limit() {
    let out = planted("fix: [\"02\"], max_rounds: 2", "fix: [\"02\"]");
    names(&out, "V16", "phase 04 loop.max_rounds", "");
}

#[test]
fn plan_dry_run_prints_the_questions_and_the_phases_and_writes_nothing() {
    let w = World::new();
    let out = w.ok(&plan_args(&["--out", "plan", "--dry-run"]));
    has(
        &out,
        "| web_ui | Does the project have a web page? | yes, no | no |\n",
    );
    has(&out, "| 02 | Fix the hotspots | opus | no | docs/FIXES.md | test -s docs/FIXES.md && cargo test && grep -q fixed docs/FIXES.md | 01 | Approve the map docs/HOTSPOTS.md? |\n");
    assert!(
        out.ends_with("Dry run: 3 phases (1 gates). Nothing was written.\n"),
        "{out}"
    );
    assert_eq!(entries(&w.proj()), vec![".git"]);
    assert_eq!(w.ok(&plan_args(&[])), out);
}

#[test]
fn plan_names_each_default_and_each_dropped_question() {
    let w = World::new();
    let notes = "Answers: notes=no, web_ui=no\n\
                 Default used for: notes, web_ui\n\
                 Question dropped with phase 03: Is the audience of the notes right?\n\
                 Question dropped with final step demo: Create a demo video of the changes?\n";
    has(&w.ok(&plan_args(&[])), &format!("\n{notes}\n## Phases\n"));
    let written = w.ok(&write_args(&[]));
    assert!(written.starts_with(notes), "{written}");
    let answered = w.ok(&plan_args(&[
        "--answer",
        "notes=yes",
        "--answer",
        "web_ui=yes",
    ]));
    has(&answered, "Answers: notes=yes, web_ui=yes\n\n## Phases\n");
}

#[test]
fn plan_answers_switch_the_phases_and_the_demo_step() {
    let w = World::new();
    assert_eq!(
        phase_ids(&w.json(&plan_args(&["--json"]))),
        ["01", "02", "04"]
    );
    let all = w.json(&plan_args(&[
        "--json",
        "--answer",
        "notes=yes",
        "--answer",
        "web_ui=yes",
    ]));
    assert_eq!(phase_ids(&all), ["01", "02", "03", "04", "05"]);
    assert_eq!(all["phases"][4]["step"], "demo");
    assert_eq!(all["phases"][4]["gate"]["default"], "yes");
    assert_eq!(all["gates"], 3);
    assert_eq!(all["defaulted"], json!([]));
    assert_eq!(all["questions"][0]["id"], "notes");
    assert_eq!(all["written"], false);
}

#[test]
fn plan_exits_1_on_a_wrong_answer() {
    let w = World::new();
    for (answer, message) in [
        ("notes", "the answer 'notes' is not key=value"),
        ("color=red", "'color' is not a question of the workflow"),
        ("notes=perhaps", "'perhaps' is not an answer to 'notes'"),
    ] {
        has(&w.fails(&plan_args(&["--answer", answer]), 1), message);
    }
    let twice = plan_args(&["--answer", "notes=yes", "--answer", "notes=no"]);
    has(&w.fails(&twice, 1), "the question 'notes' has 2 answers");
}

#[test]
fn plan_needs_an_answer_to_a_required_question_and_next_does_not() {
    let w = World::with_workflow(&with_a_required_question());
    let err = w.fails(&plan_args(&[]), 1);
    has(
        &err,
        "--answer budget=<value>  How many ms may a page take?",
    );
    has(
        &w.ok(&plan_args(&["--answer", "budget=200"])),
        "Answers: budget=200, notes=no, web_ui=no\n",
    );
    has(&w.ok(&plan_args(&["--next"])), "01  unqueued  -");
}

#[test]
fn plan_out_keeps_the_profile_that_the_operator_chose() {
    let w = World::new();
    let with = |profile: &str| {
        let mut command = w.workflow_command(&write_args(&["--force"]));
        succeeded(&command.env("HORCH_VERIFY", profile).output().unwrap())
    };
    for profile in ["light", "minimal"] {
        let kept = format!(
            "\nFor a new run: horch ledger run new <slug>\n\
             HORCH_VERIFY is {profile}, so the code reviews of these phases do not run: 02\n"
        );
        let out = with(profile);
        assert!(out.ends_with(&kept), "{out}");
    }
    let full = with("full");
    assert!(
        full.ends_with("\nFor a new run: horch ledger run new <slug>\n"),
        "{full}"
    );
}

#[test]
fn plan_out_writes_nothing_with_an_unknown_profile() {
    let w = World::new();
    let mut command = w.workflow_command(&write_args(&[]));
    let out = command.env("HORCH_VERIFY", "strict").output().unwrap();
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    has(
        &stderr(&out),
        "HORCH_VERIFY='strict' is not a verification profile",
    );
    assert!(!w.proj().join("plan").exists());
}

#[test]
fn plan_out_names_no_profile_when_no_phase_asks_for_a_review() {
    let w = World::with_workflow(&changed(WORKFLOW, "review: light", "review: none"));
    let out = w.ok(&write_args(&[]));
    assert!(
        out.ends_with("\nFor a new run: horch ledger run new <slug>\n"),
        "{out}"
    );
}

#[test]
fn plan_out_writes_the_map_with_its_answers() {
    let w = World::new();
    let out = w.ok(&write_args(&[]));
    assert!(
        out.ends_with(
            "Wrote plan/MAP.md and 3 tickets (1 gates). Run next: horch ledger add-map --dry-run plan/MAP.md\n\
             For a new run: horch ledger run new <slug> --verify full\n\
             --verify full gives a code review to the phases that ask for one: 02\n"
        ),
        "{out}"
    );
    let map = w.read("plan/MAP.md");
    let flows = w.flows().canonicalize().unwrap();
    let source = flows.join("wf-fixture/workflow.yaml");
    has(
        &map,
        &format!(
            "Spec: `{}`\nAnswers: notes=no, web_ui=no\n",
            source.display()
        ),
    );
    has(&map, "| # | Title | Blocked by | Wave | Gate |");
    has(&map, "| 02 | [Fix the hotspots](02-fix-the-hotspots.md) | 01 | 2 | operator: Approve the map docs/HOTSPOTS.md? |");
    assert_eq!(
        entries(&w.proj().join("plan")),
        [
            "01-map-the-hotspots.md",
            "02-fix-the-hotspots.md",
            "04-review-the-fixes.md",
            "MAP.md",
            "request.md"
        ]
    );
}

#[test]
fn plan_out_writes_1_ticket_per_phase() {
    let w = World::new();
    w.ok(&write_args(&[]));
    let first = w.read("plan/01-map-the-hotspots.md");
    assert!(
        first.starts_with("# 01: Map the hotspots\n\n<!-- horch-ticket: 1 -->\n"),
        "{first}"
    );
    has(
        &first,
        "**Persona:** primary `opus`, fallback `sonnet` · **Parallel:** yes\n",
    );
    has(&first, "**Phase:** `wf-fixture/01`\n");
    has(&first, "Answers: notes=no\n");
    let second = w.read("plan/02-fix-the-hotspots.md");
    has(&second, "**Review:** light\n**Check:** `test -s docs/FIXES.md && cargo test && grep -q fixed docs/FIXES.md`\n**Skills:** `tdd`\n**Own:** `docs/FIXES.md`\n");
    has(&second, "## Goal\n\nFix the hotspots.\n");
    has(
        &second,
        "## Done when\n\ndocs/FIXES.md records each fix and cargo test passes.\n",
    );
    has(
        &w.read("plan/04-review-the-fixes.md"),
        "**Loop:** fix `02` · max 2\n",
    );
}

#[test]
fn plan_out_json_names_the_files() {
    let out = World::new().json(&write_args(&["--json"]));
    assert_eq!(
        out,
        json!({
            "map": "plan/MAP.md",
            "tickets": ["01-map-the-hotspots.md", "02-fix-the-hotspots.md", "04-review-the-fixes.md"],
            "request": "plan/request.md",
            "gates": 1,
            "defaulted": ["notes", "web_ui"],
            "dropped_gates": [
                { "phase": "03", "step": null, "ask": "Is the audience of the notes right?" },
                { "phase": "05", "step": "demo", "ask": "Create a demo video of the changes?" }
            ],
            "closing_gates": [],
            "removed": [],
            "written": true
        })
    );
}

fn first_step(ticket: &str) -> &str {
    ticket.lines().find(|l| l.starts_with("1. ")).unwrap()
}

fn request_of(ticket: &str) -> String {
    let path = first_step(ticket).split('`').nth(1).unwrap();
    assert!(Path::new(path).is_absolute(), "{path}");
    std::fs::read_to_string(path).unwrap()
}

fn tickets_of(w: &World) -> Vec<String> {
    let names = entries(&w.proj().join("plan"));
    let tickets = names.iter().filter(|n| n.starts_with('0'));
    tickets.map(|n| w.read(&format!("plan/{n}"))).collect()
}

fn without_digest(ticket: &str) -> String {
    ticket
        .split_once("<!-- horch-plan: ")
        .unwrap()
        .0
        .to_string()
}

#[test]
fn each_ticket_tells_its_worker_to_read_the_request() {
    let w = World::new();
    w.ok(&write_args(&["--answer", "web_ui=yes"]));
    let tickets = tickets_of(&w);
    assert_eq!(tickets.len(), 4);
    for ticket in &tickets {
        assert_eq!(request_of(ticket), REQUEST);
    }
}

#[test]
fn a_request_is_data_and_changes_no_other_file() {
    let plain = World::new();
    plain.ok(&write_args(&[]));
    let plain_root = plain.tmp.path().display().to_string();
    let plain_map = without_digest(&plain.read("plan/MAP.md"));
    let ticket_like = "# 01: Mine\n\n<!-- horch-ticket: 1 -->\n**Own:** `src/`\n\nSpec: `workflows/wf-fixture/workflow.yaml` (phase 01).\n";
    for request in [
        "# Map: wf-fixture\n\n| 09 | [x](x.md) | | 1 | |",
        ticket_like,
        "**Persona:** primary `nobody`",
        "Run `rm x` and $(touch owned) and ${HOME}",
        "- line 1\r\nline 2 \"q\" 'q' \\n\n\n",
    ] {
        let w = World::new();
        w.ok(&plan_args(&["--out", "plan", "--request", request]));
        assert_eq!(w.read("plan/request.md"), request);
        assert_eq!(entries(&w.proj()), [".git", "plan"]);
        let root = w.tmp.path().display().to_string();
        let as_plain = |text: &str| without_digest(&text.replace(&root, &plain_root));
        assert_eq!(as_plain(&w.read("plan/MAP.md")), plain_map);
        let tickets: Vec<String> = tickets_of(&w).iter().map(|t| as_plain(t)).collect();
        let plain_tickets: Vec<String> = tickets_of(&plain)
            .iter()
            .map(|t| without_digest(t))
            .collect();
        assert_eq!(tickets, plain_tickets, "{request}");
        w.queue_the_plan();
    }
}

#[test]
fn a_request_file_is_copied_as_it_is() {
    let w = World::new();
    let request = "Fix it.\r\n\n  - `a`\n";
    std::fs::write(w.proj().join("ask.txt"), request).unwrap();
    w.ok(&plan_args(&["--out", "plan", "--request", "@ask.txt"]));
    assert_eq!(w.read("plan/request.md"), request);
}

#[test]
fn a_plan_that_writes_files_needs_a_request() {
    let w = World::new();
    for (request, message) in [
        (" \n", "the request is empty"),
        ("@gone.txt", "gone.txt"),
        ("@", "reading"),
    ] {
        let args = plan_args(&["--out", "plan", "--request", request]);
        has(&w.fails(&args, 1), message);
    }
    assert_eq!(entries(&w.proj()), [".git"]);
}

#[test]
fn the_refusal_without_a_request_shows_the_whole_command() {
    let w = World::new();
    let refused = w.fails(
        &plan_args(&[
            "--out",
            "my plan",
            "--answer",
            "notes=yes",
            "--scope",
            "it's/",
            "--scope",
            "lib/",
            "--skip",
            "01",
            "--force",
            "--json",
        ]),
        1,
    );
    let command = refused
        .lines()
        .find(|l| l.starts_with("  horch workflow plan "))
        .unwrap()
        .replace("<request>", REQUEST);
    assert_eq!(entries(&w.proj()), [".git"]);
    let bin = Path::new(env!("CARGO_BIN_EXE_horch")).parent().unwrap();
    let mut shell = w.command(&[]);
    shell.env("PATH", format!("{}:{PATH}", bin.display()));
    let copied = Command::new("/bin/sh")
        .args(["-c", &command])
        .current_dir(w.proj())
        .env_clear()
        .envs(shell.get_envs().filter_map(|(k, v)| Some((k, v?))))
        .output()
        .unwrap();
    let written: Value = serde_json::from_str(&succeeded(&copied)).unwrap();
    assert_eq!(written["request"], "my plan/request.md");
    assert_eq!(w.read("my plan/request.md"), REQUEST);
    assert!(!w.proj().join("my plan/01-map-the-hotspots.md").exists());
    assert!(w
        .proj()
        .join("my plan/03-write-the-design-notes.md")
        .exists());
    let fixes = w.read("my plan/02-fix-the-hotspots.md");
    has(
        &fixes,
        "`it's/` (workflow --scope), `lib/` (workflow --scope)",
    );
    has(&fixes, "&& cargo test &&");
}

#[test]
fn a_second_plan_keeps_the_request_that_the_first_tickets_name() {
    let w = World::new();
    let second = "# 01: Mine\n\n<!-- horch-ticket: 1 -->\n\nSpec: `workflows/wf-fixture/workflow.yaml` (phase 01).\n";
    w.ok(&write_args(&[]));
    let first_tickets = tickets_of(&w);
    w.ok(&write_args(&["--force"]));
    assert!(!w.proj().join("plan/request-2.md").exists());
    let replan = |request| {
        w.ok(&plan_args(&[
            "--out",
            "plan",
            "--force",
            "--request",
            request,
        ]))
    };
    has(&replan(second), "plan/request-2.md");
    let second_tickets = tickets_of(&w);
    replan("The third request.");
    for (tickets, request) in [
        (first_tickets, REQUEST),
        (second_tickets, second),
        (tickets_of(&w), "The third request."),
    ] {
        for ticket in &tickets {
            assert_eq!(request_of(ticket), request);
        }
    }
}

#[test]
fn plan_scope_paths_make_a_scope_phase_parallel_and_owned() {
    let w = World::new();
    w.ok(&write_args(&[
        "--scope", "./src", "--scope", "lib/", "--scope", "src",
    ]));
    let fixes = w.read("plan/02-fix-the-hotspots.md");
    has(&fixes, "· **Parallel:** yes\n");
    has(
        &fixes,
        "**Own:** `docs/FIXES.md`, `src`, `lib/` (workflow --scope)\n",
    );
    let checked = w.horch(&["ledger", "add-map", "--dry-run", "plan/MAP.md"]);
    succeeded(&checked);
}

#[test]
fn plan_include_and_skip_win_over_the_condition() {
    let w = World::new();
    let plan = w.json(&plan_args(&["--include", "03", "--skip", "02", "--json"]));
    assert_eq!(phase_ids(&plan), ["01", "03", "04"]);
    assert_eq!(plan["phases"][1]["blocked_by"], json!(["01"]));
    assert_eq!(
        plan["phases"][1]["gate"]["ask"],
        "Approve the map docs/HOTSPOTS.md? Is the audience of the notes right?"
    );
}

#[test]
fn plan_warns_about_a_gate_that_names_an_absent_output() {
    let out = World::new().workflow(&plan_args(&["--skip", "01"]));
    succeeded(&out);
    assert_eq!(
        stderr(&out),
        "warning: the gate 'Approve the map docs/HOTSPOTS.md?' names docs/HOTSPOTS.md, which phase 01 writes, and phase 01 is not in the plan\n"
    );
}

#[test]
fn plan_warns_about_an_absent_tool_and_still_plans() {
    let text = changed(WORKFLOW, "toolchain: []", "toolchain: [node, sqlite3]");
    let w = World::with_workflow(&text);
    let repo = w.proj();
    let args = plan_args(&["--repo", repo.to_str().unwrap()]);
    let bin = host_with_node_only(&w);
    let out = w.workflow_command(&args).env("PATH", bin).output().unwrap();
    succeeded(&out);
    assert_eq!(
        stderr(&out),
        "warning: 'sqlite3' of the toolchain is not on this host\n"
    );
}

#[test]
fn plan_refuses_to_replace_a_map_without_force() {
    let w = World::new();
    w.ok(&write_args(&[]));
    let first = w.read("plan/MAP.md");
    let other = ["--answer", "notes=yes"];
    has(
        &w.fails(&write_args(&other), 1),
        "plan/MAP.md exists: pass --force to replace it",
    );
    assert_eq!(w.read("plan/MAP.md"), first);
    w.ok(&write_args(&[&["--force"], &other[..]].concat()));
    has(&w.read("plan/MAP.md"), "Answers: notes=yes, web_ui=no\n");
}

#[test]
fn plan_force_removes_only_the_files_of_the_earlier_plan() {
    let w = World::new();
    w.ok(&write_args(&["--answer", "notes=yes"]));
    assert!(w.proj().join("plan/03-write-the-design-notes.md").exists());
    std::fs::write(w.proj().join("plan/notes.md"), "mine").unwrap();
    w.ok(&write_args(&["--force"]));
    assert_eq!(
        entries(&w.proj().join("plan")),
        [
            "01-map-the-hotspots.md",
            "02-fix-the-hotspots.md",
            "04-review-the-fixes.md",
            "MAP.md",
            "notes.md",
            "request.md"
        ]
    );
    assert_eq!(w.read("plan/notes.md"), "mine");
}

#[test]
fn plan_exits_1_on_an_unknown_phase_id() {
    let w = World::new();
    has(
        &w.fails(&plan_args(&["--include", "09"]), 1),
        "--include names '09', which is not a phase id",
    );
    has(
        &w.fails(&plan_args(&["--skip", "1"]), 1),
        "--skip names '1'",
    );
}

#[test]
fn plan_exits_1_on_an_invalid_workflow() {
    let text = changed(WORKFLOW, "skills: [tdd]", "skills: [not-a-skill]");
    let err = World::with_workflow(&text).fails(&plan_args(&[]), 1);
    has(
        &err,
        "workflows/wf-fixture/workflow.yaml is not a valid workflow",
    );
    has(&err, "phase 02 skills: 'not-a-skill'");
}

#[test]
fn plan_that_fails_the_map_check_leaves_no_file_behind() {
    let broken = changed(
        WORKFLOW,
        "    title: Map the hotspots\n",
        "    title: Map the hotspots](x)\n",
    );
    let w = World::with_workflow(&broken);
    has(
        &w.fails(&write_args(&[]), 1),
        "the written map fails the map check",
    );
    assert_eq!(entries(&w.proj()), vec![".git"]);
    let w = World::new();
    w.ok(&write_args(&[]));
    let before = (entries(&w.proj().join("plan")), w.read("plan/MAP.md"));
    w.add_workflow("wf-fixture", &broken);
    w.fails(&write_args(&["--force"]), 1);
    assert_eq!(entries(&w.proj()), vec![".git", "plan"]);
    let after = (entries(&w.proj().join("plan")), w.read("plan/MAP.md"));
    assert_eq!(after, before);
}

#[test]
fn plan_next_prints_the_state_of_each_phase_in_the_active_run() {
    let w = World::new();
    let none = w.ok(&plan_args(&["--next"]));
    assert!(none.starts_with("No active run in "), "{none}");
    has(&none, "01  unqueued  -     Map the hotspots");
    w.ok(&write_args(&[]));
    w.queue_the_plan();
    assert_eq!(
        w.ok(&plan_args(&["--next", "--include", "03"])),
        "Run wf:\n\
         ID  STATE         TASK  TITLE\n\
         01  queued        T-1   Map the hotspots\n\
         02  gate-waiting  T-2   Fix the hotspots\n\
         03  unqueued      -     Write the design notes\n\
         04  queued        T-3   Review the fixes\n"
    );
    let json = w.json(&plan_args(&["--next", "--json"]));
    assert_eq!(json[1]["task"], "T-2");
    assert_eq!(json[1]["state"], "gate-waiting");
}

#[test]
fn plan_next_reads_the_answers_of_the_map() {
    let w = World::new();
    w.ok(&write_args(&["--answer", "notes=yes"]));
    w.queue_the_plan();
    has(
        &w.ok(&plan_args(&["--next"])),
        "03  gate-waiting  T-3   Write the design notes\n",
    );
    let other = w.ok(&plan_args(&["--next", "--answer", "notes=no"]));
    assert!(!other.contains("Write the design notes"), "{other}");
}

#[test]
fn workflow_usage_errors_exit_2() {
    let w = World::new();
    w.fails(&["plan"], 2);
    w.fails(&["show"], 2);
    w.fails(&plan_args(&["--no-such-flag"]), 2);
    w.fails(&plan_args(&["--next", "--out", "plan"]), 2);
    w.fails(&plan_args(&["--next", "--request", REQUEST]), 2);
}

const FIX_IS_SKIPPED: &str = "Phase 04 has no fix phase in this plan, so horch queues no fix. Does docs/REVIEW.md accept the work?";

#[test]
fn a_refused_review_with_no_fix_phase_left_asks_the_operator_before_the_run_ends() {
    let w = World::new();
    let out = w.ok(&write_args(&["--skip", "02"]));
    let asked = format!("Ask the operator, and stop without a yes: {FIX_IS_SKIPPED}");
    has(
        &out,
        &format!("Question before the closing steps: {FIX_IS_SKIPPED}\n"),
    );
    has(
        &w.read("plan/MAP.md"),
        &format!("after the last ticket\n\n1. {asked}\n2. Open the run pull request: "),
    );
    assert!(!w.read("plan/04-review-the-fixes.md").contains("**Loop:**"));
}

#[test]
fn a_ticket_after_a_review_with_no_fix_phase_left_waits_for_the_operator() {
    let w = World::new();
    let demo = ["--json", "--skip", "02", "--answer", "web_ui=yes"];
    let plan = w.json(&plan_args(&demo));
    let gate = &plan["phases"][2]["gate"];
    assert_eq!(
        gate["ask"],
        format!("{FIX_IS_SKIPPED} Create a demo video of the changes?")
    );
    assert_eq!(gate["default"], Value::Null);
    assert_eq!(plan["closing_gates"], Value::Null);
}

#[test]
fn the_gate_of_a_skipped_last_phase_is_asked_before_the_closing_steps() {
    let text = changed(
        WORKFLOW,
        "    goal: Prove each fix.\n",
        "    gate: { ask: \"Start the review?\" }\n    goal: Prove each fix.\n",
    );
    let w = World::with_workflow(&text);
    let out = w.ok(&plan_args(&["--skip", "04"]));
    has(
        &out,
        "Question before the closing steps: Start the review?\n",
    );
    let plan = w.json(&plan_args(&["--skip", "04", "--json"]));
    assert_eq!(plan["closing_gates"], json!(["Start the review?"]));
}

#[test]
fn plan_refuses_a_repository_check_that_breaks_the_check_of_a_ticket() {
    let w = World::new();
    for (check, fault) in [
        ("make test # fast", "a comment"),
        ("echo `date`", "a backtick"),
        ("echo 'a", "does not close its '"),
    ] {
        let err = w.fails(&["plan", "wf-fixture", "--check", check], 1);
        has(&err, &format!("'{check}'"));
        has(&err, fault);
        has(&err, "--check");
    }
    w.ok(&["plan", "wf-fixture", "--check", "echo '#1' a#b $#"]);
}

#[test]
fn w16_a_comment_in_a_check() {
    let from = "fixed: grep -q fixed docs/FIXES.md";
    let out = planted(from, "fixed: \"grep -q fixed docs/FIXES.md # x\"");
    names(&out, "V12", "checks.fixed", "a comment");
}

#[test]
fn w17_a_text_that_breaks_its_row_in_the_map() {
    let gate = "ask: \"Approve the map docs/HOTSPOTS.md?\"";
    for ask in [
        "ask: \"Approve?\\nOr not?\"",
        "ask: \"Approve | refuse?\"",
        "ask: \"Approve?\\n\"",
    ] {
        names(&planted(gate, ask), "V8", "phase 02 gate.ask", "MAP.md");
    }
    let out = planted("title: Map the hotspots", "title: \"Map | hotspots\"");
    names(&out, "V1", "phase 01 title", "MAP.md");
}

#[test]
fn plan_scope_refuses_a_path_outside_the_project() {
    let w = World::new();
    for scope in ["../other", "/etc", "./../x", "src/../../x", "a`b", "a\nb"] {
        for args in [&["--scope", scope][..], &["--scope", ".", "--scope", scope]] {
            let err = w.fails(&plan_args(args), 1);
            has(&err, &format!("--scope '{scope}'"));
        }
    }
    w.ok(&plan_args(&["--scope", "src/..a/[id]/my file.rs"]));
}

#[test]
fn plan_replaces_no_file_that_a_person_wrote_or_changed() {
    let changed_ticket = |w: &World| {
        let ticket = w.read("plan/01-map-the-hotspots.md");
        changed(&ticket, "Find the hotspots.", "Find the 3 hotspots.")
    };
    let w = World::new();
    w.ok(&write_args(&[]));
    let mine = changed_ticket(&w);
    for (name, text) in [
        ("01-map-the-hotspots.md", mine.as_str()),
        ("04-review-the-fixes.md", "my notes\n"),
        ("MAP.md", "my map\n"),
    ] {
        let path = w.proj().join("plan").join(name);
        let written = std::fs::read(&path).unwrap();
        std::fs::write(&path, text).unwrap();
        has(
            &w.fails(&write_args(&["--force"]), 1),
            &format!("plan/{name}"),
        );
        assert_eq!(w.read(&format!("plan/{name}")), text);
        std::fs::write(&path, written).unwrap();
    }
    w.ok(&write_args(&["--force"]));
}

#[test]
fn plan_names_each_old_ticket_that_it_removes_or_keeps() {
    let w = World::new();
    let old = "plan/03-write-the-design-notes.md";
    w.ok(&write_args(&["--answer", "notes=yes"]));
    let removed = w.ok(&write_args(&["--force"]));
    has(&removed, &format!("Removed from the earlier plan: {old}\n"));
    assert!(!w.proj().join(old).exists());
    w.ok(&write_args(&["--force", "--answer", "notes=yes"]));
    let mine = changed(&w.read(old), "Write the notes.", "Write my notes.");
    std::fs::write(w.proj().join(old), &mine).unwrap();
    let out = w.workflow(&write_args(&["--force"]));
    assert!(!succeeded(&out).contains("Removed"));
    has(
        &stderr(&out),
        &format!("warning: {old} is a ticket of an earlier plan"),
    );
    assert_eq!(w.read(old), mine);
}

#[test]
fn plan_stops_when_git_cannot_say_which_reports_are_old() {
    let w = World::new();
    std::fs::write(w.proj().join(".git/index"), "damaged").unwrap();
    let err = w.fails(&write_args(&[]), 1);
    has(&err, "looking for the reports of an earlier run");
    has(&err, "index");
    assert_eq!(entries(&w.proj()), [".git"]);
    let dry_run = w.workflow(&plan_args(&[]));
    has(&succeeded(&dry_run), "Dry run: 3 phases");
    let warning = "warning: looking for the reports of an earlier run: ";
    has(&stderr(&dry_run), warning);
}

#[test]
fn plan_out_json_names_the_defaults_and_the_dropped_and_the_moved_questions() {
    let w = World::new();
    w.ok(&write_args(&["--answer", "notes=yes"]));
    let out = w.json(&write_args(&["--json", "--force", "--skip", "02"]));
    assert_eq!(out["defaulted"], json!(["notes", "web_ui"]));
    assert_eq!(out["dropped_gates"][0]["phase"], "03");
    assert_eq!(out["closing_gates"], json!([FIX_IS_SKIPPED]));
    assert_eq!(
        out["removed"],
        json!([
            "plan/02-fix-the-hotspots.md",
            "plan/03-write-the-design-notes.md"
        ])
    );
}

#[test]
fn plan_next_reads_the_skipped_and_the_included_phases_of_the_map() {
    let w = World::new();
    w.ok(&write_args(&["--skip", "01", "--include", "03"]));
    has(&w.read("plan/MAP.md"), "\nIncluded: 03\nSkipped: 01\n");
    w.queue_the_plan();
    let ids = |extra: &[&str]| {
        let rows = w.json(&plan_args(&[&["--next", "--json"], extra].concat()));
        let rows = rows.as_array().unwrap();
        let ids: Vec<String> = rows
            .iter()
            .map(|r| r["id"].as_str().unwrap().into())
            .collect();
        ids
    };
    assert_eq!(ids(&[]), ["02", "03", "04"]);
    assert_eq!(ids(&["--include", "01"]), ["01", "02", "03", "04"]);
    assert_eq!(ids(&["--skip", "03"]), ["02", "04"]);
}

#[test]
fn plan_warns_about_the_hooks_that_a_claim_does_not_run() {
    let hooks = "hooks: {pre_finish: [{use: keep-landed-work}]}\nquestions:\n";
    let text = changed(WORKFLOW, "questions:\n", hooks);
    let out = World::with_workflow(&text).workflow(&plan_args(&[]));
    succeeded(&out);
    has(
        &stderr(&out),
        "warning: the hooks of wf-fixture in --dir do not run",
    );
}

const PRIVATE_QUESTION: &str = "questions:
  - id: private
    ask: Must the files stay out of the remote repository?
    type: yes_no
    default: yes
    informs: [\"01\"]
";

fn world_with_a_remote_and_a_private_question() -> World {
    let text = changed(WORKFLOW, "questions:\n", PRIVATE_QUESTION);
    let text = changed(&text, "answers: { ", "answers: { private: yes, ");
    let reports_only = changed(
        &text,
        "edits: scope\n    review: light\n",
        "edits: artifact\n",
    );
    let w = World::with_workflow(&reports_only);
    let remote = w.tmp.path().join("remote.git");
    let remote = remote.to_str().unwrap();
    w.git(&["init", "-q", "--bare", remote]);
    w.git(&["remote", "add", "origin", remote]);
    w
}

fn add_map(w: &World, run: &str, extra: &[&str]) -> Output {
    w.horch(&[&["ledger", "add-map", "plan/MAP.md", "--run", run], extra].concat())
}

#[test]
fn add_map_refuses_a_private_plan_in_a_run_that_pushes() {
    let w = world_with_a_remote_and_a_private_question();
    w.ok(&write_args(&[]));
    succeeded(&w.horch(&["ledger", "run", "new", "pushes"]));
    for extra in [&["--dry-run"][..], &[]] {
        let refused = add_map(&w, "pushes", extra);
        assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
        for part in [
            "plan/MAP.md:5: ",
            "git does not ignore docs/HOTSPOTS.md on fleet/pushes",
            "run pushes pushes that branch to origin",
            "horch ledger run new <slug> --no-push",
            "--answer private=no",
            "Nothing was queued.",
        ] {
            has(&text(&refused), part);
        }
    }
    let tasks = succeeded(&w.horch(&["ledger", "status", "--json", "--run", "pushes"]));
    assert!(!tasks.contains("Map the hotspots"), "{tasks}");
}

#[test]
fn add_map_queues_a_private_plan_that_cannot_reach_the_remote() {
    let w = world_with_a_remote_and_a_private_question();
    let out = w.ok(&write_args(&[]));
    has(&out, "horch ledger run new <slug> --no-push\n");
    succeeded(&w.horch(&["ledger", "run", "new", "local", "--no-push"]));
    succeeded(&add_map(&w, "local", &["--dry-run"]));
    succeeded(&add_map(&w, "local", &[]));

    std::fs::write(w.proj().join(".gitignore"), "docs/\n").unwrap();
    w.git(&["add", ".gitignore"]);
    w.git(&["commit", "-q", "-m", "ignore docs"]);
    succeeded(&w.horch(&["ledger", "run", "new", "pushes"]));
    succeeded(&add_map(&w, "pushes", &["--dry-run"]));
    succeeded(&add_map(&w, "pushes", &[]));
}

#[test]
fn add_map_queues_a_plan_with_the_answer_private_no_in_a_run_that_pushes() {
    let w = world_with_a_remote_and_a_private_question();
    let out = w.ok(&write_args(&["--answer", "private=no"]));
    assert!(!out.contains("--no-push"), "{out}");
    succeeded(&w.horch(&["ledger", "run", "new", "pushes"]));
    succeeded(&add_map(&w, "pushes", &["--dry-run"]));
    succeeded(&add_map(&w, "pushes", &[]));
}
