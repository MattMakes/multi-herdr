#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Child, Output, Stdio};
use std::sync::Mutex;

use horch_core::messaging::mail::Mail;
use horch_core::skills::SkillCatalog;
use horch_core::taskledger::util::{now, seconds_between};
use horch_core::taskledger::{orchestrator, Store};
use horch_core::workflows::catalog::WorkflowCatalog;
use horch_core::workflows::schema::{FinalStep, Workflow};
use horch_e2e::harness::{fixtures, repo_root, wait_for, Harness};
use serde_json::Value;

const GATE_QUESTION: &str = "Approve phase 1 artifact before phase 2?";

fn text(o: &Output) -> String {
    format!(
        "status: {}\nstdout: {}\nstderr: {}",
        o.status,
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn world(name: &str) -> Harness {
    let mut h = Harness::new(name).with_git();
    let db = h.root.join("ledger.sqlite3");
    h.set("HORCH_LEDGER_DB", db.to_string_lossy());
    h.set("HORCH_NO_WAKE", "1");
    h.set("HORCH_NO_WATCHDOG", "1");
    h
}

fn ok(h: &Harness, args: &[&str]) -> String {
    let o = h.run(args);
    assert!(o.status.success(), "horch {}: {}", args.join(" "), text(&o));
    out(&o)
}

fn ok_as(h: &Harness, worker: &str, args: &[&str]) -> String {
    let mut cmd = h.horch(args);
    cmd.env("HORCH_WORKER_ID", worker);
    let o = cmd.output().unwrap();
    assert!(o.status.success(), "horch {}: {}", args.join(" "), text(&o));
    out(&o)
}

fn json_of(h: &Harness, args: &[&str]) -> Value {
    let o = h.run(args);
    serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(&o)))
}

fn git_in(h: &Harness, dir: &Path, args: &[&str]) -> String {
    let mut c = h.git_cmd(args);
    c.current_dir(dir);
    let o = c.output().unwrap();
    assert!(o.status.success(), "git {}: {}", args.join(" "), text(&o));
    out(&o).trim().to_string()
}

fn ticket_files(dir: &Path) -> Vec<String> {
    let mut files: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|f| f.ends_with(".md") && f != "MAP.md" && f != "request.md")
        .collect();
    files.sort();
    files
}

fn map_rows(map: &str) -> usize {
    map.lines()
        .filter(|l| l.starts_with("| ") && !l.starts_with("| # "))
        .count()
}

#[test]
fn fu_c13_the_remove_technical_debt_plan_passes_add_map_dry_run() {
    let h = world("wf-plan-dry");
    ok(&h, &["ledger", "run", "new", "debt"]);
    let dir = h.root.join("plan");
    let dir_arg = dir.to_string_lossy().into_owned();
    let wrote = ok(
        &h,
        &[
            "workflow",
            "plan",
            "wf-remove-technical-debt",
            "--answer",
            "recent_failure=known",
            "--answer",
            "churn=known",
            "--answer",
            "test_suite=known",
            "--answer",
            "stack=known",
            "--answer",
            "external_services=known",
            "--answer",
            "rewrite_or_split=known",
            "--answer",
            "modules=known",
            "--check",
            "true",
            "--request",
            "Remove the debt of the parser.",
            "--out",
            &dir_arg,
        ],
    );
    let map_path = dir.join("MAP.md");
    assert!(
        wrote.contains(&map_path.to_string_lossy().into_owned()),
        "{wrote}"
    );
    let map = std::fs::read_to_string(&map_path).unwrap();
    let tickets = ticket_files(&dir);
    assert!(tickets.len() >= 2, "{tickets:?}");
    assert_eq!(map_rows(&map), tickets.len(), "{map}");
    for t in &tickets {
        assert!(
            map.contains(&format!("({t})")),
            "{t} is not in the map: {map}"
        );
    }

    let dry = h.run(&[
        "ledger",
        "add-map",
        "--dry-run",
        &map_path.to_string_lossy(),
    ]);
    assert_eq!(dry.status.code(), Some(0), "{}", text(&dry));
    let st = json_of(&h, &["ledger", "status", "--json"]);
    assert_eq!(st["tasks"].as_array().unwrap().len(), 0, "{st}");
}

fn plan_to_a_folder(h: &Harness, plan_args: &[&str]) -> PathBuf {
    let dir = h.root.join("plan");
    let out_dir = dir.to_string_lossy();
    let mut args = vec!["workflow", "plan"];
    args.extend(plan_args);
    args.extend(["--check", "true", "--request", "Split the parser."]);
    args.extend(["--out", &out_dir]);
    ok(h, &args);
    dir
}

fn spec_source(file: &Path) -> String {
    let planned = std::fs::read_to_string(file).unwrap();
    let spec = planned.lines().find_map(|l| l.strip_prefix("Spec: `"));
    let (source, _) = spec.unwrap().split_once('`').unwrap();
    source.to_string()
}

fn text_behind(h: &Harness, source: &str) -> String {
    match source.strip_prefix("horch ") {
        Some(args) => ok(h, &args.split(' ').collect::<Vec<_>>()),
        None => std::fs::read_to_string(h.project.join(source))
            .unwrap_or_else(|e| panic!("the Spec line names {source}: {e}")),
    }
}

fn assert_each_spec_line(h: &Harness, plan: &Path, source: &str, yaml: &str) {
    let tickets = ticket_files(plan);
    assert!(!tickets.is_empty());
    for file in tickets.iter().map(String::as_str).chain(["MAP.md"]) {
        let named = spec_source(&plan.join(file));
        assert_eq!(text_behind(h, &named), yaml, "{file}");
        assert_eq!(named, source, "{file}");
    }
}

#[test]
fn the_spec_line_of_a_built_in_workflow_leads_to_its_text_in_another_project() {
    let h = world("wf-spec-built-in");
    let id = "wf-refactor";
    assert!(!h.project.join("workflows").exists());
    let plan = plan_to_a_folder(&h, &[id]);
    let catalog = WorkflowCatalog::bundled();
    let command = format!("horch workflow show {id} --yaml");
    assert_each_spec_line(&h, &plan, &command, catalog.yaml(id).unwrap());
}

#[test]
fn the_spec_line_of_a_workflow_from_a_folder_leads_to_its_file() {
    let h = world("wf-spec-dir");
    let project = h.project.canonicalize().unwrap();
    let file = format!("{}/workflow.yaml", LOOP_FLOW.id);
    for (folder, is_in_the_project) in [
        (h.project.join("team/flows"), true),
        (h.root.join("flows"), false),
    ] {
        LOOP_FLOW.write_in(&folder);
        let dir = folder.to_string_lossy();
        let plan = plan_to_a_folder(&h, &[LOOP_FLOW.id, "--dir", &dir, "--force"]);
        let absolute = folder.join(&file).canonicalize().unwrap();
        let source = match is_in_the_project {
            true => absolute.strip_prefix(&project).unwrap(),
            false => &absolute,
        };
        let source = source.display().to_string();
        assert_each_spec_line(&h, &plan, &source, &LOOP_FLOW.yaml());
    }
}

fn bare_origin(h: &Harness) -> PathBuf {
    let bare = h.root.join("origin.git");
    git_in(
        h,
        &h.root,
        &["init", "--quiet", "--bare", &bare.to_string_lossy()],
    );
    git_in(
        h,
        &h.project,
        &["remote", "add", "origin", &bare.to_string_lossy()],
    );
    bare
}

fn write_gated_map(h: &Harness) {
    let dir = h.project.join("tickets");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("01-a.md"),
        "# 01: Phase 1\n\n**Persona:** primary `opus` · **Parallel:** no\n**Check:** `true`\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("02-b.md"),
        "# 02: Phase 2\n\n**Persona:** primary `backend-developer` · **Parallel:** no\n**Check:** `true`\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("MAP.md"),
        format!(
            "# Map: gated\n\n| # | Title | Blocked by | Wave | Gate |\n|---|---|---|---|---|\n\
             | [01](01-a.md) | Phase 1 | - | 1 |  |\n\
             | [02](02-b.md) | Phase 2 | 01 | 2 | operator: {GATE_QUESTION} |\n"
        ),
    )
    .unwrap();
}

fn startable_personas(h: &Harness) -> Vec<String> {
    json_of(h, &["ledger", "plan-workers", "--json"])
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["startable"].as_u64().unwrap_or(0) > 0)
        .map(|p| p["persona"].as_str().unwrap().to_string())
        .collect()
}

fn held_reason(h: &Harness, task: &str) -> Value {
    json_of(h, &["ledger", "show", task, "--json"])["task"]["held_reason"].clone()
}

fn gate_questions(h: &Harness) -> Vec<String> {
    json_of(h, &["ledger", "events", "--json"])
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "woke")
        .map(|e| e["text"].as_str().unwrap().to_string())
        .filter(|t| t.contains("QUESTION:") && t.contains("operator gate"))
        .collect()
}

fn open_questions(h: &Harness) -> Vec<String> {
    let mail = Mail::for_role(&h.state, "w1", "orchestrator");
    let open = mail.open_questions().unwrap();
    open.into_iter().map(|q| q.text).collect()
}

fn new_worker(h: &Harness, persona: &str) -> String {
    ok(h, &["ledger", "worker", "new", "--persona", persona])
        .trim()
        .to_string()
}

fn claim(h: &Harness, worker: &str, task: &str) -> String {
    let claimed = ok_as(h, worker, &["ledger", "claim"]);
    assert!(claimed.contains(&format!("Claimed {task}")), "{claimed}");
    claimed
}

fn finish(h: &Harness, worker: &str) {
    let mut finish = h.horch(&["ledger", "finish", "--json"]);
    finish.env("HORCH_WORKER_ID", worker);
    let o = finish.output().unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
}

fn write_files(root: &Path, files: &[(&str, &str)]) {
    for (path, content) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
}

fn land_phase(h: &Harness, persona: &str, task: &str, name: &str) {
    let file = format!("{name}.txt");
    land(h, persona, task, name, &[(&file, "artifact\n")]);
}

fn land(h: &Harness, persona: &str, task: &str, name: &str, files: &[(&str, &str)]) {
    let path = deliver(h, persona, task, name, files);
    assert!(!path.exists(), "{name}: cleanup removed the worktree");
}

fn deliver(h: &Harness, persona: &str, task: &str, name: &str, files: &[(&str, &str)]) -> PathBuf {
    let w = new_worker(h, persona);
    claim(h, &w, task);
    deliver_as(h, &w, name, files)
}

fn deliver_as(h: &Harness, w: &str, name: &str, files: &[(&str, &str)]) -> PathBuf {
    let wt = ok_as(h, w, &["ledger", "worktree", "new", name]);
    let path = PathBuf::from(wt.lines().find_map(|l| l.strip_prefix("path: ")).unwrap());
    write_files(&path, files);
    git_in(h, &path, &["add", "."]);
    git_in(
        h,
        &path,
        &["commit", "--quiet", "--no-gpg-sign", "-m", name],
    );
    let note = h.root.join(format!("{name}-note.md"));
    std::fs::write(
        &note,
        "## What changes\nA phase.\n## Why\nThe workflow asks.\n## Gotchas\nnone\n",
    )
    .unwrap();
    ok_as(h, w, &["ledger", "pr-note", &note.to_string_lossy()]);
    finish(h, w);
    ok_as(h, w, &["ledger", "done", &format!("{name} landed.")]);
    path
}

fn queue_gated_run(h: &Harness) {
    ok(
        h,
        &[
            "ledger",
            "run",
            "new",
            "gated",
            "--no-push",
            "--steps",
            "check,land,cleanup",
        ],
    );
    write_gated_map(h);
    let queued = ok(h, &["ledger", "add-map", "tickets/MAP.md"]);
    assert!(queued.contains("2 tasks queued"), "{queued}");
}

fn assert_phase_2_waits_at_the_gate(h: &Harness) {
    assert_eq!(
        held_reason(h, "T-2"),
        Value::String(format!("gate: {GATE_QUESTION}"))
    );
    assert_eq!(held_reason(h, "T-1"), Value::Null);
    assert_eq!(startable_personas(h), ["opus"]);
}

fn assert_one_gate_wake(h: &Harness) {
    let questions = gate_questions(h);
    assert_eq!(questions.len(), 1, "{questions:?}");
    assert!(questions[0].contains(GATE_QUESTION), "{questions:?}");
    assert!(
        questions[0].contains("horch ledger requeue T-2 \"<reason>\""),
        "{questions:?}"
    );
}

fn assert_closed_without_a_push(h: &Harness, bare: &Path) {
    let tip = git_in(h, &h.project, &["rev-parse", "fleet/gated"]);
    ok(h, &["ledger", "run", "gate", "--check", "true"]);
    let closed = ok(h, &["ledger", "run", "close"]);
    assert!(
        closed.contains(&format!(
            "NOTE: run gated is local only and pushed nothing. Its result is the local branch fleet/gated at {tip}."
        )),
        "{closed}"
    );
    assert!(closed.contains("Run gated closed as done."), "{closed}");
    assert_eq!(git_in(h, bare, &["for-each-ref"]), "");
}

#[test]
fn fu_c15_a_gated_2_phase_workflow_runs_in_a_no_push_run() {
    let mut h = world("wf-gated");
    h.unset("HORCH_NO_WAKE");
    h.set("HORCH_WORKSPACE_ID", "w1");
    let locks = orchestrator::lock_dir(&h.root.join("ledger.sqlite3"));
    let _orchestrator_lives = orchestrator::lock(&locks, "w1").unwrap().unwrap();
    let bare = bare_origin(&h);
    queue_gated_run(&h);
    assert_phase_2_waits_at_the_gate(&h);
    assert_eq!(gate_questions(&h), Vec::<String>::new());
    assert_eq!(open_questions(&h), Vec::<String>::new());

    land_phase(&h, "opus", "T-1", "phase-1");
    assert_one_gate_wake(&h);
    let asked = open_questions(&h);
    assert_eq!(asked.len(), 1, "{asked:#?}");
    assert!(asked[0].contains(GATE_QUESTION), "{asked:#?}");
    assert!(startable_personas(&h).is_empty());

    ok(&h, &["ledger", "requeue", "T-2", "approved"]);
    ok(&h, &["inbox", "--roles"]);
    assert_eq!(open_questions(&h), Vec::<String>::new());
    assert_eq!(held_reason(&h, "T-2"), Value::Null);
    assert_eq!(startable_personas(&h), ["backend-developer"]);
    land_phase(&h, "backend-developer", "T-2", "phase-2");
    assert_one_gate_wake(&h);

    assert_eq!(git_in(&h, &bare, &["for-each-ref"]), "");
    assert_closed_without_a_push(&h, &bare);
}

const DEMO_QUESTION: &str = "Create a demo video of the changes?";
const DEMO_SECONDS: i64 = 5;

const GUIDE_SECTIONS: [&str; 7] = [
    "When to use it",
    "What you get",
    "Before you start",
    "The phases",
    "Questions and gates",
    "When it goes wrong",
    "Next workflow",
];

const WORKFLOW_HEAD: &str = r#"version: 1
title: Change a page
category: general
intent: Change 1 page and show it.
triggers: [change this page, update the web page]
toolchain: []
questions: []
fire:
  fixture: tiny-notes
  request: Change the page.
  answers: {}
"#;

const PAGE_PHASE: &str = r#"  - id: "01"
    title: Change the page
    category: general
    teammate: { primary: opus, fallback: sonnet-feature }
    skills: [tdd]
    inputs: []
    artifact: docs/page/01-change.md
    edits: artifact
    checks: [artifacts, verdict]
    goal: Change the page.
    rule: Change only the page.
    done_when: The file says what changed.
"#;

const REVIEW_PHASE: &str = r#"  - id: "02"
    title: Review the page
    category: general
    teammate: { primary: qa-engineer, fallback: opus }
    skills: [check]
    after: ["01"]
    inputs: [docs/page/01-change.md]
    artifact: docs/page/02-review.md
    edits: artifact
    checks: [artifacts, verdict]
    loop: { fix: ["01"], max_rounds: 5 }
    goal: Review the page.
    rule: Change no code.
    done_when: The last line is the verdict.
"#;

const RELEASE_PHASE: &str = r#"  - id: "03"
    title: Release the page
    category: general
    teammate: { primary: staff-engineer, fallback: opus }
    skills: [check]
    after: ["02"]
    inputs: [docs/page/02-review.md]
    artifact: docs/page/03-release.md
    edits: artifact
    checks: [artifacts, verdict]
    goal: Say whether the page can ship.
    rule: Change no code.
    done_when: The last line is the verdict.
"#;

const FAN_PHASES: &str = r#"  - id: "01"
    title: Write the tickets
    category: general
    teammate: { primary: opus, fallback: sonnet-feature }
    skills: [create-plan]
    inputs: []
    artifact: docs/fan/tickets/
    edits: artifact
    checks: [artifacts, tickets]
    goal: Write 1 ticket for each slice.
    rule: 2 tickets own no common file.
    done_when: The map check passes.
  - id: "02"
    title: Build the slices
    category: general
    teammate: { primary: opus, fallback: sonnet-feature }
    skills: [tdd]
    after: ["01"]
    inputs: [docs/fan/tickets/]
    edits: map
    fan_out:
      map: docs/fan/tickets/MAP.md
      team: [backend-developer, frontend-developer]
    gate: { ask: "Approve the tickets in docs/fan/tickets/?" }
    review: none
    checks: [repo]
    goal: Build each ticket of the map.
    rule: Start each ticket with a failing test.
    done_when: Each ticket of the map is done.
  - id: "03"
    title: Check the slices
    category: general
    teammate: { primary: qa-engineer, fallback: opus }
    skills: [check]
    after: ["02"]
    inputs: [landed/02]
    artifact: docs/fan/03-check.md
    edits: artifact
    checks: [artifacts, verdict]
    goal: Check the slices together.
    rule: Change no code.
    done_when: The last line is the verdict.
"#;

struct TestFlow {
    id: &'static str,
    phases: &'static [&'static str],
    final_review: &'static str,
    deliverable: &'static str,
    has_demo: bool,
}

const DEMO_FLOW: TestFlow = TestFlow {
    id: "wf-demo-web",
    phases: &[PAGE_PHASE],
    final_review: "01",
    deliverable: "docs/page/01-change.md",
    has_demo: true,
};

const LOOP_FLOW: TestFlow = TestFlow {
    id: "wf-loop",
    phases: &[PAGE_PHASE, REVIEW_PHASE, RELEASE_PHASE],
    final_review: "03",
    deliverable: "docs/page/03-release.md",
    has_demo: false,
};

const LOOP_DEMO_FLOW: TestFlow = TestFlow {
    id: "wf-loop-web",
    phases: &[PAGE_PHASE, REVIEW_PHASE],
    final_review: "02",
    deliverable: "docs/page/02-review.md",
    has_demo: true,
};

const FAN_FLOW: TestFlow = TestFlow {
    id: "wf-fan",
    phases: &[FAN_PHASES],
    final_review: "03",
    deliverable: "docs/fan/03-check.md",
    has_demo: false,
};

impl TestFlow {
    fn yaml(&self) -> String {
        let (web, last_steps, demo_answer) = match self.has_demo {
            true => (true, "[docs, demo]", "  demo: yes\n"),
            false => (false, "[]", ""),
        };
        format!(
            "{WORKFLOW_HEAD}{demo_answer}id: {}\nweb: {web}\nphases:\n{}final_review: \"{}\"\ndeliverables: [{}]\nfinal: {last_steps}\n",
            self.id,
            self.phases.concat(),
            self.final_review,
            self.deliverable,
        )
    }

    fn write(&self, h: &Harness) -> PathBuf {
        let dir = h.root.join("flows");
        self.write_in(&dir);
        dir
    }

    fn write_in(&self, dir: &Path) {
        let guide: String = GUIDE_SECTIONS
            .iter()
            .map(|section| format!("## {section}\n\nA test workflow.\n\n"))
            .collect();
        write_files(
            dir,
            &[
                ("_final.yaml", &final_steps_with_a_short_demo_gate()),
                (&format!("{}/workflow.yaml", self.id), &self.yaml()),
                (&format!("{}/guide.md", self.id), &guide),
            ],
        );
    }
}

fn final_steps_with_a_short_demo_gate() -> String {
    let real = std::fs::read_to_string(repo_root().join("workflows/_final.yaml")).unwrap();
    assert!(real.contains("timeout_s: 30 }"), "{real}");
    real.replace("timeout_s: 30 }", &format!("timeout_s: {DEMO_SECONDS} }}"))
}

fn demo_skills() -> Vec<String> {
    let steps = WorkflowCatalog::bundled().final_steps().unwrap();
    let Some(FinalStep::Ticket(demo)) = steps.get("demo") else {
        panic!("_final.yaml has no demo ticket");
    };
    demo.phase.skills.clone()
}

fn install_the_demo_skills(h: &Harness) {
    let bundled = SkillCatalog::bundled().unwrap();
    for skill in demo_skills() {
        if !bundled.entries().any(|e| e.id.as_str() == skill) {
            install_test_skill(h, &skill);
        }
    }
}

fn install_test_skill(h: &Harness, skill: &str) {
    let bare = h.root.join(format!("{skill}.git"));
    let work = h.root.join(format!("{skill}-work"));
    let file = format!("skills/{skill}/SKILL.md");
    let text = format!(
        "---\nname: {skill}\ndescription: A test skill that records a demo.\n---\n# Demo\n"
    );
    write_files(&work, &[(&file, &text)]);
    let bare_arg = bare.to_string_lossy().into_owned();
    git_in(h, &h.root, &["init", "--quiet", "--bare", &bare_arg]);
    git_in(h, &bare, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    git_in(h, &work, &["init", "--quiet"]);
    git_in(h, &work, &["add", "-A"]);
    git_in(
        h,
        &work,
        &["commit", "--quiet", "--no-gpg-sign", "-m", "skill"],
    );
    git_in(
        h,
        &work,
        &["push", "--quiet", &bare_arg, "HEAD:refs/heads/main"],
    );
    let source = format!("file://{bare_arg}@main");
    let path = format!("skills/{skill}");
    ok(h, &["skills", "install", &source, "--path", &path]);
}

fn link_the_programs_of_the_checks(h: &Harness) {
    let programs = [
        ("grep", PathBuf::from("/usr/bin/grep")),
        ("tail", PathBuf::from("/usr/bin/tail")),
        ("ls", PathBuf::from("/bin/ls")),
        ("horch", Harness::horch_bin()),
        ("git", h.git_bin().expect("git is on PATH").to_path_buf()),
    ];
    for (name, program) in programs {
        std::os::unix::fs::symlink(program, h.bin.join(name)).unwrap();
    }
}

fn flow_world(name: &str) -> Harness {
    let h = world(name);
    link_the_programs_of_the_checks(&h);
    install_the_demo_skills(&h);
    h
}

fn new_run(h: &Harness, steps: &str, extra: &[&str]) {
    let mut args = vec![
        "ledger",
        "run",
        "new",
        "flow",
        "--no-push",
        "--steps",
        steps,
    ];
    args.extend(extra);
    ok(h, &args);
    pause_auto_spawn(h, "the test is each worker");
}

fn pause_auto_spawn(h: &Harness, reason: &str) -> Output {
    let o = h.run(&["ledger", "auto-spawn", "pause", "--reason", reason]);
    assert!(o.status.success(), "{}", text(&o));
    o
}

fn queue_plan(h: &Harness, plan_args: &[&str]) -> String {
    let out_dir = h.root.join("plan").to_string_lossy().into_owned();
    let mut args = vec!["workflow", "plan"];
    args.extend(plan_args);
    args.extend(["--check", "true", "--out", &out_dir]);
    ok(h, &args);
    let map = h.root.join("plan/MAP.md");
    ok(h, &["ledger", "add-map", &map.to_string_lossy()]);
    std::fs::read_to_string(map).unwrap()
}

fn queue_flow(h: &Harness, flow: &TestFlow, run_args: &[&str]) -> String {
    let dir = flow.write(h).to_string_lossy().into_owned();
    new_run(h, "check,land,cleanup", run_args);
    queue_plan(
        h,
        &[flow.id, "--dir", &dir, "--request", "Change the page."],
    )
}

fn assert_the_demo_is_last(map: &str) {
    let last = map.lines().rfind(|l| l.contains(".md) |")).unwrap();
    let gate = format!("operator (default yes after {DEMO_SECONDS}s): {DEMO_QUESTION}");
    assert!(last.contains("record-a-demo-video"), "{map}");
    assert!(last.contains(&gate), "{map}");
}

fn task(h: &Harness, short: &str) -> Value {
    json_of(h, &["ledger", "show", short, "--json"])["task"].clone()
}

fn status_of(h: &Harness, short: &str) -> String {
    task(h, short)["status"].as_str().unwrap().to_string()
}

fn text_of(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

fn ledger(h: &Harness) -> Store {
    Store::open(&h.root.join("ledger.sqlite3")).unwrap()
}

#[derive(Debug)]
struct GateRow {
    ready_at: Option<String>,
    deadline_at: Option<String>,
    answer: Option<String>,
    answered_by: Option<String>,
    answered_at: Option<String>,
}

impl GateRow {
    fn given(&self) -> (Option<&str>, Option<&str>) {
        (self.answer.as_deref(), self.answered_by.as_deref())
    }
}

fn demo_gate(h: &Harness) -> GateRow {
    let sql = "SELECT ready_at, deadline_at, answer, answered_by, answered_at FROM task_gates
               WHERE default_ans IS NOT NULL";
    ledger(h)
        .conn()
        .query_row(sql, [], |r| {
            Ok(GateRow {
                ready_at: r.get(0)?,
                deadline_at: r.get(1)?,
                answer: r.get(2)?,
                answered_by: r.get(3)?,
                answered_at: r.get(4)?,
            })
        })
        .unwrap()
}

fn assert_no_answer_and_no_timer(h: &Harness) {
    let gate = demo_gate(h);
    assert_eq!(gate.given(), (None, None), "{gate:?}");
    assert_eq!((gate.ready_at, gate.deadline_at), (None, None));
}

fn assert_the_demo_gate_is_open(h: &Harness, demo: &str) {
    let held = Value::String(format!("gate: {DEMO_QUESTION}"));
    assert_eq!(held_reason(h, demo), held);
    let gate = demo_gate(h);
    let ready = gate.ready_at.as_deref().expect("the gate is open");
    let deadline = gate.deadline_at.as_deref().expect("the gate has a time");
    assert_eq!(seconds_between(ready, deadline), Some(DEMO_SECONDS));
}

fn open_demo_gate(h: &Harness) {
    let page = ("docs/page/01-change.md", "Changed.\nVerdict: accept\n");
    land(h, "opus", "T-1", "page", &[page]);
    assert_no_answer_and_no_timer(h);
    let docs = ("docs/docs-changes.md", "No document changes.\n");
    land(h, "technical-writer", "T-2", "docs", &[docs]);
    assert_the_demo_gate_is_open(h, "T-3");
}

fn queue_demo_run(h: &Harness) {
    let map = queue_flow(h, &DEMO_FLOW, &[]);
    assert_the_demo_is_last(&map);
    assert_eq!(map_rows(&map), 3, "{map}");
}

fn assert_released(h: &Harness, demo: &str) {
    assert_eq!(held_reason(h, demo), Value::Null);
    assert_eq!(status_of(h, demo), "queued");
    assert_eq!(startable_personas(h), ["frontend-developer"]);
}

fn record_the_demo(h: &Harness, demo: &str) {
    let video = ("docs/demo/README.md", "demo.mp4, 12 s\n");
    land(h, "frontend-developer", demo, "demo", &[video]);
    assert_eq!(status_of(h, demo), "done");
}

fn close_the_run(h: &Harness) {
    ok(h, &["ledger", "run", "gate", "--check", "true"]);
    let closed = ok(h, &["ledger", "run", "close"]);
    assert!(closed.contains("Run flow closed as done."), "{closed}");
}

fn wait_for_the_answer(h: &Harness) -> GateRow {
    wait_for("an answer to the demo gate", || {
        Some(demo_gate(h)).filter(|gate| gate.answer.is_some())
    })
}

fn assert_the_default_yes(gate: &GateRow) {
    assert_eq!(gate.given(), (Some("yes"), Some("default")), "{gate:?}");
    let deadline = gate.deadline_at.as_deref().unwrap();
    let answered = gate.answered_at.as_deref().unwrap();
    assert!(seconds_between(deadline, answered) >= Some(0), "{gate:?}");
}

fn gate_answer(h: &Harness, demo: &str, word: &str) -> String {
    ok(h, &["ledger", "gate", "answer", demo, word])
}

#[test]
fn demo_yes() {
    let h = flow_world("demo-yes");
    queue_demo_run(&h);
    open_demo_gate(&h);

    let said = gate_answer(&h, "T-3", "yes");

    assert!(
        said.contains("T-3 is queued: the operator said yes."),
        "{said}"
    );
    let gate = demo_gate(&h);
    assert_eq!(gate.given(), (Some("yes"), Some("operator")), "{gate:?}");
    assert_released(&h, "T-3");
    record_the_demo(&h, "T-3");
    close_the_run(&h);
}

#[test]
fn demo_no() {
    let h = flow_world("demo-no");
    queue_demo_run(&h);
    open_demo_gate(&h);

    let said = gate_answer(&h, "T-3", "no");

    assert!(
        said.contains("T-3 is cancelled: the operator said no."),
        "{said}"
    );
    let gate = demo_gate(&h);
    assert_eq!(gate.given(), (Some("no"), Some("operator")), "{gate:?}");
    let demo = task(&h, "T-3");
    assert_eq!(demo["status"], "cancelled", "{demo}");
    assert_eq!(demo["summary"], "cancelled: operator: no", "{demo}");
    assert_eq!(startable_personas(&h), Vec::<String>::new());
    close_the_run(&h);
    let made = git_in(
        &h,
        &h.project,
        &["ls-tree", "-r", "--name-only", "fleet/flow"],
    );
    assert!(!made.contains("docs/demo/"), "{made}");
}

#[test]
fn demo_default_after_timeout() {
    let mut h = flow_world("demo-default");
    h.unset("HORCH_NO_WATCHDOG");
    queue_demo_run(&h);
    open_demo_gate(&h);

    let gate = wait_for_the_answer(&h);

    assert_the_default_yes(&gate);
    assert_released(&h, "T-3");
    record_the_demo(&h, "T-3");
    close_the_run(&h);
}

fn run_id(h: &Harness) -> String {
    ledger(h)
        .conn()
        .query_row("SELECT run_id FROM runs", [], |r| r.get(0))
        .unwrap()
}

fn last_checkin(h: &Harness) -> Option<String> {
    ledger(h)
        .conn()
        .query_row("SELECT watchdog_checkin_at FROM runs", [], |r| r.get(0))
        .unwrap()
}

struct FrozenWatchdog(Child);

impl FrozenWatchdog {
    fn start(h: &Harness, clock: &str) -> FrozenWatchdog {
        let mut cmd = h.horch(&["ledger", "watch", "--run", &run_id(h)]);
        cmd.env("HORCH_NOW", clock)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let watchdog = FrozenWatchdog(cmd.spawn().unwrap());
        wait_for("a pass of the watchdog", || last_checkin(h));
        watchdog
    }

    fn kill(&mut self) {
        self.0.kill().unwrap();
        self.0.wait().unwrap();
    }
}

impl Drop for FrozenWatchdog {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn wait_until_after(time: &str) {
    wait_for("the clock to pass a time", || {
        (seconds_between(time, &now()) >= Some(1)).then_some(())
    });
}

fn restart_by_the_next_command(h: &Harness) {
    let o = pause_auto_spawn(h, "the next command");
    let said = String::from_utf8_lossy(&o.stderr);
    assert!(said.contains("was not running; started it"), "{}", text(&o));
}

#[test]
fn watchdog_restart() {
    let mut h = flow_world("demo-restart");
    queue_demo_run(&h);
    open_demo_gate(&h);
    let opened = demo_gate(&h);
    let mut watchdog = FrozenWatchdog::start(&h, &opened.ready_at.unwrap());
    watchdog.kill();
    wait_until_after(&opened.deadline_at.unwrap());
    let unsettled = demo_gate(&h);
    assert_eq!(unsettled.given(), (None, None), "{unsettled:?}");

    h.unset("HORCH_NO_WATCHDOG");
    restart_by_the_next_command(&h);

    assert_the_default_yes(&wait_for_the_answer(&h));
    assert_released(&h, "T-3");
    record_the_demo(&h, "T-3");
    close_the_run(&h);
}

const STAYING_CLAUDE: &[u8] = b"#!/bin/sh
case \"$1\" in
  --version) echo '2.1.284 (Claude Code)' ;;
  warm) ;;
  *) exec /bin/sleep 600 ;;
esac
";

fn give_the_run_a_pane_host(h: &mut Harness) {
    let quota = fixtures().join("quota/all-ok.json");
    h.set("HORCH_QUOTA_FILE", quota.to_string_lossy());
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.set("HORCH_FAKE_SCENARIO", "exec");
    h.write_bin("claude", STAYING_CLAUDE);
    std::fs::create_dir_all(h.state.join("herdr-orchestration-w1")).unwrap();
    let mut create = std::process::Command::new(h.bin.join("herdr"));
    h.seal(&mut create);
    let o = create
        .args(["workspace", "create", "--label", "demo"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", text(&o));
}

struct LiveWorker {
    id: String,
    agent: (u32, u64),
}

impl LiveWorker {
    fn spawn(h: &Harness, persona: &str) -> LiveWorker {
        let args = [
            "spawn",
            persona,
            "--from-pane",
            "w1:p1",
            "--no-tile",
            "--force",
        ];
        ok(h, &args);
        let sql = "SELECT worker_id, agent_pid, agent_started FROM workers
                   WHERE persona = ?1 AND agent_pid IS NOT NULL AND agent_started IS NOT NULL";
        wait_for("the agent of the spawned worker", || {
            let read = ledger(h).conn().query_row(sql, [persona], |r| {
                Ok(LiveWorker {
                    id: r.get(0)?,
                    agent: (r.get(1)?, r.get(2)?),
                })
            });
            read.ok()
        })
    }

    fn agent_runs(&self) -> bool {
        horch_core::procid::is_same(self.agent.0, self.agent.1)
    }

    fn status(&self, h: &Harness) -> String {
        let sql = "SELECT status FROM workers WHERE worker_id = ?1";
        ledger(h)
            .conn()
            .query_row(sql, [&self.id], |r| r.get(0))
            .unwrap()
    }
}

#[test]
fn late_no() {
    let mut h = flow_world("demo-late-no");
    give_the_run_a_pane_host(&mut h);
    h.unset("HORCH_NO_WATCHDOG");
    queue_demo_run(&h);
    open_demo_gate(&h);
    assert_the_default_yes(&wait_for_the_answer(&h));
    let worker = LiveWorker::spawn(&h, "frontend-developer");
    claim(&h, &worker.id, "T-3");
    assert_eq!(status_of(&h, "T-3"), "running");
    assert!(worker.agent_runs());

    let said = gate_answer(&h, "T-3", "no");

    assert!(
        said.contains("T-3 is cancelled: the operator said no."),
        "{said}"
    );
    let earlier = "The earlier answer was yes, from the default, after no answer.";
    assert!(said.contains(earlier), "{said}");
    wait_for("the agent to stop", || (!worker.agent_runs()).then_some(()));
    assert_eq!(worker.status(&h), "stopped");
    assert_eq!(status_of(&h, "T-3"), "cancelled");
    let gate = demo_gate(&h);
    assert_eq!(gate.given(), (Some("no"), Some("operator")), "{gate:?}");
}

fn inner_ticket(number: u8, persona: &str) -> String {
    format!(
        "# 0{number}: Slice {number}\n\n<!-- horch-ticket: 1 -->\n\
         **Persona:** primary `{persona}` · **Parallel:** yes\n\
         **Kind:** feature\n**Check:** `true`\n**Own:** `src/slice-{number}.txt`\n"
    )
}

fn inner_map() -> [(&'static str, String); 3] {
    let map = "# Map: slices\n\n| # | Title | Blocked by | Wave | Gate |\n|---|---|---|---|---|\n\
               | [01](01-a.md) | Slice 1 | - | 1 |  |\n\
               | [02](02-b.md) | Slice 2 | - | 1 |  |\n";
    [
        ("docs/fan/tickets/MAP.md", map.to_string()),
        (
            "docs/fan/tickets/01-a.md",
            inner_ticket(1, "backend-developer"),
        ),
        (
            "docs/fan/tickets/02-b.md",
            inner_ticket(2, "frontend-developer"),
        ),
    ]
}

fn land_the_tickets_of_the_fan_out(h: &Harness) {
    let files = inner_map();
    let files: Vec<(&str, &str)> = files.iter().map(|(p, c)| (*p, c.as_str())).collect();
    land(h, "opus", "T-1", "tickets", &files);
}

const FAN_ANSWER: &str = "Yes, build both slices, and keep each slice in its own file.";

fn expand(h: &Harness, answer: &[&str]) -> Output {
    let map = "docs/fan/tickets/MAP.md";
    git_in(h, &h.project, &["checkout", "fleet/flow", "--", "docs/fan"]);
    h.run(&[&["ledger", "add-map", map, "--into", "T-2"], answer].concat())
}

fn assert_no_expansion_without_an_answer(h: &Harness) {
    let recorded = || {
        let events = json_of(h, &["ledger", "events", "--json"]);
        (task_count(h), task(h, "T-2"), events)
    };
    let before = recorded();
    let refused = expand(h, &[]);
    let said = text(&refused);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(
        said.contains("T-2 waits at an operator gate: Approve the tickets in docs/fan/tickets/?"),
        "{said}"
    );
    assert_eq!(recorded(), before);
}

#[test]
fn fan_out_into() {
    let h = flow_world("fan-out");
    queue_flow(&h, &FAN_FLOW, &[]);
    land_the_tickets_of_the_fan_out(&h);
    assert_eq!(startable_personas(&h), Vec::<String>::new());

    assert_no_expansion_without_an_answer(&h);
    let expanded = expand(&h, &["--answer", FAN_ANSWER]);

    let said = out(&expanded);
    assert!(expanded.status.success(), "{}", text(&expanded));
    assert!(
        said.contains("T-2 is done: expanded into T-4 to T-5."),
        "{said}"
    );
    assert_eq!(status_of(&h, "T-2"), "done");
    let again = expand(&h, &["--answer", FAN_ANSWER]);
    assert!(!again.status.success(), "{}", text(&again));
    let worker = new_worker(&h, "backend-developer");
    let claimed = claim(&h, &worker, "T-4");
    let answer = format!("  Answer: {FAN_ANSWER}\n");
    assert!(claimed.contains(&answer), "{claimed}");
    let first = ("src/slice-1.txt", "1\n");
    let shared = deliver_as(&h, &worker, "slice-1", &[first]);
    assert!(shared.exists(), "the group waits for its last slice");
    assert_eq!(startable_personas(&h), ["frontend-developer"]);
    let second = ("src/slice-2.txt", "2\n");
    land(&h, "frontend-developer", "T-5", "slice-2", &[second]);
    assert_eq!(startable_personas(&h), ["qa-engineer"]);
    let check = ("docs/fan/03-check.md", "Checked.\nVerdict: accept\n");
    land(&h, "qa-engineer", "T-3", "check", &[check]);
    close_the_run(&h);
}

fn review_report(round: u8, findings: &[&str]) -> String {
    let lines: String = findings.iter().map(|f| format!("- [ ] {f}\n")).collect();
    let verdict = match findings {
        [] => "accept",
        _ => "changes",
    };
    format!("Round {round}.\n{lines}Verdict: {verdict}\n")
}

fn land_the_page(h: &Harness, task: &str, name: &str, content: &str) {
    let page = format!("{content}\nVerdict: accept\n");
    land(h, "opus", task, name, &[("docs/page/01-change.md", &page)]);
}

fn land_review(h: &Harness, task: &str, round: u8, findings: &[&str]) {
    let report = review_report(round, findings);
    let name = format!("review-{round}");
    land(
        h,
        "qa-engineer",
        task,
        &name,
        &[("docs/page/02-review.md", &report)],
    );
}

fn task_count(h: &Harness) -> usize {
    let status = json_of(h, &["ledger", "status", "--json"]);
    status["tasks"].as_array().unwrap().len()
}

#[test]
fn review_loop() {
    let h = flow_world("review-loop");
    queue_flow(&h, &LOOP_FLOW, &[]);
    land_the_page(&h, "T-1", "page", "First.");
    land_review(&h, "T-2", 1, &["a", "b"]);
    assert_eq!(task_count(&h), 5, "round 1 adds a fix and a review");
    assert_eq!(startable_personas(&h), ["opus"]);
    land_the_page(&h, "T-4", "fix-1", "Second.");

    land_review(&h, "T-5", 2, &["a"]);
    assert_eq!(task_count(&h), 7, "fewer findings, so round 3 follows");
    assert_eq!(held_reason(&h, "T-3"), Value::Null);
    land_the_page(&h, "T-6", "fix-2", "Third.");
    land_review(&h, "T-7", 3, &["a"]);

    assert_eq!(task_count(&h), 7, "no fewer findings, so the loop stops");
    let question = "gate: Phase 02 still asks for changes after 3 rounds. Continue?";
    assert_eq!(held_reason(&h, "T-3"), question);
    assert_eq!(startable_personas(&h), Vec::<String>::new());
}

fn wait_for_a_pass_after(h: &Harness, time: &str, seconds: i64) {
    wait_for("a pass of the live watchdog", || {
        let checkin = last_checkin(h)?;
        (seconds_between(time, &checkin) >= Some(seconds)).then_some(())
    });
}

fn assert_the_gate_waits_past_the_time_of(h: &Harness, review: &str) {
    let reviewed = text_of(&task(h, review)["finished_at"]);
    wait_for_a_pass_after(h, &reviewed, DEMO_SECONDS + 1);
    assert_no_answer_and_no_timer(h);
    assert_eq!(held_reason(h, "T-4"), format!("gate: {DEMO_QUESTION}"));
}

#[test]
fn loop_reopens_timed_gate_waits_for_the_new_review() {
    let mut h = flow_world("loop-gate");
    h.unset("HORCH_NO_WATCHDOG");
    let map = queue_flow(&h, &LOOP_DEMO_FLOW, &["--check-every", "100"]);
    assert_the_demo_is_last(&map);
    land_the_page(&h, "T-1", "page", "First.");
    land_review(&h, "T-2", 1, &["a"]);
    let docs = ("docs/docs-changes.md", "No document changes.\n");
    assert_no_answer_and_no_timer(&h);

    assert_the_gate_waits_past_the_time_of(&h, "T-2");

    land_the_page(&h, "T-5", "fix-1", "Second.");
    land_review(&h, "T-6", 2, &[]);
    land(&h, "technical-writer", "T-3", "docs", &[docs]);
    let gate = wait_for_the_answer(&h);
    assert_the_default_yes(&gate);
    let accepted = text_of(&task(&h, "T-6")["finished_at"]);
    let ready = gate.ready_at.unwrap();
    assert!(
        seconds_between(&accepted, &ready) >= Some(0),
        "{accepted} {ready}"
    );
    record_the_demo(&h, "T-4");
    close_the_run(&h);
}

fn selected_workflows(catalog: &WorkflowCatalog) -> Vec<String> {
    let all = catalog.ids();
    let Ok(wanted) = std::env::var("HORCH_WORKFLOW_E2E") else {
        return all;
    };
    assert!(
        all.contains(&wanted),
        "HORCH_WORKFLOW_E2E={wanted} is not 1 of {all:?}"
    );
    vec![wanted]
}

fn open_tasks(h: &Harness) -> usize {
    let sql = "SELECT count(*) FROM tasks WHERE status NOT IN ('done', 'cancelled')";
    ledger(h)
        .conn()
        .query_row(sql, [], |r| r.get::<_, i64>(0))
        .unwrap() as usize
}

struct ReadyGate {
    task: String,
    fan_out: Option<String>,
    has_default: bool,
}

fn ready_gate(h: &Harness) -> Option<ReadyGate> {
    let sql = "SELECT t.seq, t.ticket_snapshot,
                  EXISTS (SELECT 1 FROM task_gates g WHERE g.task_id = t.task_id)
               FROM tasks t
               WHERE t.status = 'queued' AND t.held_reason LIKE 'gate:%' AND NOT EXISTS (
                  SELECT 1 FROM task_deps d JOIN tasks b ON b.task_id = d.blocked_by
                  WHERE d.task_id = t.task_id AND b.status <> 'done')
               ORDER BY t.seq";
    let read = ledger(h).conn().query_row(sql, [], |r| {
        let ticket: String = r.get(1)?;
        let fan_out = ticket
            .lines()
            .find_map(|l| l.strip_prefix("**Fan-out:** `"))
            .and_then(|l| l.split('`').next())
            .map(String::from);
        Ok(ReadyGate {
            task: format!("T-{}", r.get::<_, i64>(0)?),
            fan_out,
            has_default: r.get(2)?,
        })
    });
    read.ok()
}

fn expand_with_1_ticket(h: &Harness, task: &str, map: &str, team: &[String]) {
    let folder = Path::new(map).parent().unwrap();
    let ticket = folder.join("01-slice.md").to_string_lossy().into_owned();
    let rows = "# Map: slices\n\n| # | Title | Blocked by | Wave | Gate |\n|---|---|---|---|---|\n\
                | [01](01-slice.md) | Slice 1 | - | 1 |  |\n";
    write_files(
        &h.project,
        &[(map, rows), (&ticket, &inner_ticket(1, &team[0]))],
    );
    ok(
        h,
        &[
            "ledger",
            "add-map",
            map,
            "--into",
            task,
            "--answer",
            "Yes, build the slice.",
        ],
    );
}

fn pass_a_gate(h: &Harness, workflow: &Workflow) {
    let gate = ready_gate(h).unwrap_or_else(|| {
        let status = ok(h, &["ledger", "status"]);
        panic!(
            "{}: no task can start and no gate can be passed\n{status}",
            workflow.id
        )
    });
    match &gate.fan_out {
        Some(map) => {
            let phase = workflow
                .phases
                .iter()
                .find_map(|p| p.fan_out.as_ref().filter(|f| f.map == *map));
            expand_with_1_ticket(h, &gate.task, map, &phase.unwrap().team);
        }
        None if gate.has_default => {
            gate_answer(h, &gate.task, "yes");
        }
        None => {
            ok(h, &["ledger", "requeue", &gate.task, "approved"]);
        }
    }
}

fn work(h: &Harness, persona: &str, step: usize) {
    let worker = new_worker(h, persona);
    claim(h, &worker, "T-");
    let name = format!("walk-{step}");
    ok_as(h, &worker, &["ledger", "worktree", "new", &name]);
    finish(h, &worker);
    ok_as(h, &worker, &["ledger", "done", "Done by the walk."]);
}

fn walk_to_the_last_ticket(h: &Harness, workflow: &Workflow) {
    for step in 0..100 {
        if open_tasks(h) == 0 {
            return;
        }
        match startable_personas(h).first() {
            Some(persona) => work(h, persona, step),
            None => pass_a_gate(h, workflow),
        }
    }
    panic!("{}: the run did not end in 100 steps", workflow.id);
}

fn write_the_accepting_reports(h: &Harness, workflow: &Workflow) {
    let reviews = workflow.phases.iter().filter(|p| p.review_loop.is_some());
    for report in reviews.flat_map(|p| p.artifact.iter()) {
        let report = (workflow.fire.answers.iter())
            .fold(report.clone(), |path, (question, answer)| {
                path.replace(&format!("{{{question}}}"), &answer.0)
            });
        write_files(&h.project, &[(&report, "Verdict: accept\n")]);
    }
}

fn walk(catalog: &WorkflowCatalog, id: &str) {
    walk_as(&flow_world(id), &catalog.load(id).unwrap(), id);
}

fn walk_as(h: &Harness, workflow: &Workflow, id: &str) {
    new_run(h, "land,cleanup", &[]);
    let mut args = vec![id, "--request", &workflow.fire.request];
    let answers: Vec<String> = workflow
        .fire
        .answers
        .iter()
        .map(|(question, answer)| format!("{question}={}", answer.0))
        .collect();
    args.extend(answers.iter().flat_map(|a| ["--answer", a.as_str()]));
    let map = queue_plan(h, &args);
    assert!(map_rows(&map) >= 1, "{id}: {map}");
    write_the_accepting_reports(h, workflow);
    walk_to_the_last_ticket(h, workflow);
    close_the_run(h);
}

#[test]
fn a_copy_of_a_workflow_runs_from_claim_to_finish() {
    let h = flow_world("copy-walk");
    let original = WorkflowCatalog::bundled().load("wf-new-feature").unwrap();
    ok(&h, &["workflow", "fork", &original.id, "--name", "Mine"]);
    walk_as(&h, &original, "mine");
    let sql = "SELECT count(*) FROM tasks WHERE status = 'done' AND phase LIKE 'mine/%'";
    let done: i64 = ledger(&h).conn().query_row(sql, [], |r| r.get(0)).unwrap();
    assert!(done > 1, "{done} tasks of the copy are done");
}

#[test]
fn bundled_workflows() {
    let catalog = WorkflowCatalog::bundled();
    let waiting = Mutex::new(selected_workflows(&catalog).into_iter());
    let next = || waiting.lock().unwrap().next();
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while let Some(id) = next() {
                    walk(&catalog, &id);
                }
            });
        }
    });
}
