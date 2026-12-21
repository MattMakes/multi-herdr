#![cfg(unix)]

use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use horch_e2e::harness::{copy_tree, fixtures, repo_root, Harness};
use serde_json::Value;

const RUN: &str = "ddd-gate1";
const RUN_BRANCH: &str = "fleet/ddd-gate1";
const DDD_SCRIPT: &str = "scripts/bin/ddd.mjs";
const FIXTURE: &str = "tests/skills/ddd/fixtures/mealkit";

struct Step {
    seq: usize,
    file: &'static str,
    dir: &'static str,
    name: &'static str,
    persona: &'static str,
    title: &'static str,
}

const STEPS: [Step; 4] = [
    Step {
        seq: 1,
        file: "01-understand",
        dir: "01-understand",
        name: "understand",
        persona: "ddd-understand",
        title: "Understand the project",
    },
    Step {
        seq: 2,
        file: "02-discover",
        dir: "02-discover",
        name: "discover",
        persona: "ddd-discover",
        title: "Discover the domain",
    },
    Step {
        seq: 3,
        file: "03-decompose",
        dir: "03-decompose",
        name: "decompose",
        persona: "ddd-decompose",
        title: "Decompose into subdomains",
    },
    Step {
        seq: 4,
        file: "04-strategize",
        dir: "04-strategize",
        name: "strategize",
        persona: "ddd-strategize",
        title: "Strategize the core domain",
    },
];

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

fn ok(h: &Harness, args: &[&str]) -> String {
    let o = h.run(args);
    assert!(o.status.success(), "horch {}: {}", args.join(" "), text(&o));
    out(&o)
}

fn ok_as(h: &Harness, worker: &str, args: &[&str]) -> String {
    let o = as_worker(h, worker, args);
    assert!(o.status.success(), "horch {}: {}", args.join(" "), text(&o));
    out(&o)
}

fn as_worker(h: &Harness, worker: &str, args: &[&str]) -> Output {
    let mut cmd = h.horch(args);
    cmd.env("HORCH_WORKER_ID", worker);
    cmd.output().unwrap()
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

fn find_on_path(name: &str) -> PathBuf {
    let paths = std::env::var_os("PATH").expect("PATH");
    std::env::split_paths(&paths)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("{name} is not on PATH"))
}

fn add_origin(h: &Harness) {
    let remote = h.root.join("remote.git");
    let root = h.root.clone();
    let project = h.project.clone();
    git_in(
        h,
        &root,
        &["init", "--quiet", "--bare", &remote.to_string_lossy()],
    );
    git_in(
        h,
        &project,
        &["remote", "add", "origin", &remote.to_string_lossy()],
    );
    git_in(h, &project, &["push", "--quiet", "origin", "main"]);
}

fn world() -> Harness {
    let mut h = Harness::new(RUN).with_git();
    let db = h.root.join("ledger.sqlite3");
    h.set("HORCH_LEDGER_DB", db.to_string_lossy());
    h.set("HORCH_NO_WAKE", "1");
    h.set("HORCH_NO_WATCHDOG", "1");
    let quota = fixtures().join("quota/all-ok.json");
    h.set("HORCH_QUOTA_FILE", quota.to_string_lossy());
    add_origin(&h);
    symlink(Harness::horch_bin(), h.bin.join("horch")).unwrap();
    symlink(find_on_path("node"), h.bin.join("node")).unwrap();
    h
}

fn ticket_body(step: &Step) -> String {
    format!(
        "# {:02}: {}\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `{}`\n**Kind:** feature\n**Check:** `node \"$(horch skills path ddd-orchestrate --script {DDD_SCRIPT})\" validate ddd --step {}`\n**Own:** `ddd/{}/` (step output folder)\n",
        step.seq, step.title, step.persona, step.name, step.dir
    )
}

fn map_body() -> String {
    let mut map = String::from("| # | Title | Blocked by |\n|---|---|---|\n");
    for step in &STEPS {
        let blocked = match step.seq {
            1 => "-".to_string(),
            n => (n - 1).to_string(),
        };
        map.push_str(&format!(
            "| [{}]({}.md) | {} | {} |\n",
            step.seq, step.file, step.title, blocked
        ));
    }
    map
}

fn write_map(h: &Harness) {
    let dir = h.project.join("tickets");
    std::fs::create_dir_all(&dir).unwrap();
    for step in &STEPS {
        std::fs::write(dir.join(format!("{}.md", step.file)), ticket_body(step)).unwrap();
    }
    std::fs::write(dir.join("MAP.md"), map_body()).unwrap();
}

fn queue_map(h: &Harness) {
    ok(
        h,
        &["ledger", "run", "new", RUN, "--steps", "check,land,cleanup"],
    );
    write_map(h);
    ok(h, &["ledger", "add-map", "--dry-run", "tickets/MAP.md"]);
    let before = json_of(h, &["ledger", "status", "--json"]);
    assert_eq!(before["tasks"].as_array().unwrap().len(), 0, "{before}");
    let queued = ok(h, &["ledger", "add-map", "tickets/MAP.md"]);
    assert!(queued.contains("4 tasks queued"), "{queued}");
}

fn claim_in_new_worktree(h: &Harness, step: &Step) -> (String, PathBuf) {
    let worker = ok(h, &["ledger", "worker", "new", "--persona", step.persona])
        .trim()
        .to_string();
    let claim = ok_as(h, &worker, &["ledger", "claim"]);
    assert!(
        claim.contains(&format!("Claimed T-{}", step.seq)),
        "{claim}"
    );
    let made = ok_as(h, &worker, &["ledger", "worktree", "new", step.name]);
    let path = made
        .lines()
        .find_map(|l| l.strip_prefix("path: "))
        .unwrap_or_else(|| panic!("no path line: {made}"));
    (worker, PathBuf::from(path))
}

fn ddd_cli(h: &Harness) -> PathBuf {
    let printed = ok(
        h,
        &["skills", "path", "ddd-orchestrate", "--script", DDD_SCRIPT],
    );
    PathBuf::from(printed.trim())
}

fn ddd_in(h: &Harness, dir: &Path, args: &[&str]) -> Output {
    Command::new(find_on_path("node"))
        .arg(ddd_cli(h))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
}

fn ddd_ok(h: &Harness, dir: &Path, args: &[&str]) {
    let o = ddd_in(h, dir, args);
    assert!(o.status.success(), "ddd {}: {}", args.join(" "), text(&o));
}

fn init_workspace(h: &Harness, wt: &Path) {
    ddd_ok(
        h,
        wt,
        &[
            "init",
            "--dir",
            "ddd",
            "--project",
            "mealkit",
            "--title",
            "Meal-kit subscription",
            "--mode",
            "auto",
            "--depth",
            "light",
        ],
    );
}

fn write_valid_step(h: &Harness, wt: &Path, step: &Step) {
    let fixture = repo_root().join(FIXTURE);
    if step.name == "discover" {
        std::fs::copy(fixture.join("glossary.md"), wt.join("ddd/glossary.md")).unwrap();
    }
    copy_tree(&fixture.join(step.dir), &wt.join("ddd").join(step.dir));
    ddd_ok(h, wt, &["mark", "--dir", "ddd", step.name, "done"]);
}

fn write_broken_understand(h: &Harness, wt: &Path) {
    init_workspace(h, wt);
    let dir = wt.join("ddd/01-understand");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("understand.json"), "{\"step\": \"understand\"}\n").unwrap();
    ddd_ok(h, wt, &["mark", "--dir", "ddd", "understand", "done"]);
}

fn commit_all(h: &Harness, wt: &Path, args: &[&str]) {
    git_in(h, wt, &["add", "-A"]);
    let mut commit = vec!["commit", "--quiet", "--no-gpg-sign"];
    commit.extend_from_slice(args);
    git_in(h, wt, &commit);
}

fn finish(h: &Harness, worker: &str) -> (Option<i32>, Value) {
    let o = as_worker(h, worker, &["ledger", "finish", "--wait", "--json"]);
    let v: Value =
        serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(&o)));
    (o.status.code(), v)
}

fn step_status(report: &Value, name: &str) -> String {
    let step = report["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == name)
        .unwrap_or_else(|| panic!("no step {name}: {report}"));
    step["status"].as_str().unwrap_or("").to_string()
}

fn run_branch_files(h: &Harness) -> String {
    git_in(h, &h.project, &["ls-tree", "-r", "--name-only", RUN_BRANCH])
}

fn task_status(h: &Harness, seq: usize) -> String {
    let st = json_of(h, &["ledger", "status", "--json"]);
    st["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["task"]["seq"] == seq)
        .unwrap_or_else(|| panic!("no T-{seq}: {st}"))["task"]["status"]
        .as_str()
        .unwrap()
        .to_string()
}

fn assert_no_task_for(h: &Harness, persona: &str) {
    let worker = ok(h, &["ledger", "worker", "new", "--persona", persona])
        .trim()
        .to_string();
    let claim: Value =
        serde_json::from_str(&ok_as(h, &worker, &["ledger", "claim", "--json"])).unwrap();
    assert_eq!(claim["outcome"], "no_task", "{persona}: {claim}");
}

fn assert_broken_step_blocks_landing(h: &Harness) -> (String, PathBuf) {
    let (worker, wt) = claim_in_new_worktree(h, &STEPS[0]);
    write_broken_understand(h, &wt);
    commit_all(h, &wt, &["-m", "understand"]);
    let (code, report) = finish(h, &worker);
    assert_eq!(code, Some(1), "{report}");
    assert_eq!(report["stopped_at"], "check", "{report}");
    assert_eq!(step_status(&report, "check"), "failed", "{report}");
    assert!(
        !run_branch_files(h).contains("ddd/01-understand"),
        "the broken step must not land"
    );
    assert_ne!(task_status(h, 1), "done");
    assert_no_task_for(h, STEPS[1].persona);
    (worker, wt)
}

fn land_step(h: &Harness, worker: &str, step: &Step) {
    let (code, report) = finish(h, worker);
    assert_eq!(code, Some(0), "{}: {report}", step.name);
    assert_eq!(step_status(&report, "check"), "passed", "{report}");
    assert_eq!(step_status(&report, "land"), "passed", "{report}");
    let landed = run_branch_files(h);
    let artifact = format!("ddd/{}/{}.json", step.dir, step.name);
    assert!(
        landed.contains(&artifact),
        "{artifact} not landed:\n{landed}"
    );
    ok_as(
        h,
        worker,
        &["ledger", "done", &format!("{} landed", step.name)],
    );
    assert_eq!(task_status(h, step.seq), "done");
}

fn fix_first_step_and_land(h: &Harness, worker: &str, wt: &Path) {
    write_valid_step(h, wt, &STEPS[0]);
    commit_all(h, wt, &["--amend", "--no-edit"]);
    land_step(h, worker, &STEPS[0]);
}

fn land_next_step(h: &Harness, step: &Step) {
    let (worker, wt) = claim_in_new_worktree(h, step);
    write_valid_step(h, &wt, step);
    commit_all(h, &wt, &["-m", step.name]);
    land_step(h, &worker, step);
}

fn assert_landed_in_order(h: &Harness) {
    let subjects = git_in(
        h,
        &h.project,
        &[
            "log",
            "--reverse",
            "--format=%s",
            &format!("main..{RUN_BRANCH}"),
        ],
    );
    let want: Vec<&str> = STEPS.iter().map(|s| s.name).collect();
    assert_eq!(subjects.lines().collect::<Vec<_>>(), want, "{subjects}");
}

fn assert_step_five_never_queued(h: &Harness) {
    let st = json_of(h, &["ledger", "status", "--json"]);
    let tasks = st["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 4, "{st}");
    assert!(tasks.iter().all(|t| t["task"]["status"] == "done"), "{st}");
    assert!(
        tasks
            .iter()
            .all(|t| t["task"]["claimable_by"] != "ddd-connect"),
        "{st}"
    );
    assert_no_task_for(h, "ddd-connect");
}

fn clone_run_branch(h: &Harness) -> PathBuf {
    let remote = h.root.join("remote.git");
    let landed = h.root.join("landed");
    let root = h.root.clone();
    git_in(
        h,
        &root,
        &[
            "clone",
            "--quiet",
            "--branch",
            RUN_BRANCH,
            &remote.to_string_lossy(),
            &landed.to_string_lossy(),
        ],
    );
    landed
}

fn assert_review_page_renders(h: &Harness) {
    let landed = clone_run_branch(h);
    let page = landed.join("ddd/review.html");
    std::fs::remove_file(&page).unwrap();
    ddd_ok(h, &landed, &["review", "ddd"]);
    let html = std::fs::read_to_string(&page).unwrap();
    assert!(!html.is_empty());
    assert!(html.contains("<html"), "not an HTML page");
    assert!(html.contains("Meal-kit subscription"), "title missing");
    for step in &STEPS {
        assert!(
            html.contains(step.name),
            "{} missing from the page",
            step.name
        );
    }
}

#[test]
fn the_ticket_map_queues_steps_one_to_four_in_a_chain_without_step_five() {
    let h = world();
    queue_map(&h);
    let st = json_of(&h, &["ledger", "status", "--json"]);
    let tasks = st["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), STEPS.len(), "{st}");
    for (task, step) in tasks.iter().zip(&STEPS) {
        assert_eq!(task["task"]["claimable_by"], step.persona, "{st}");
    }
    assert!(
        tasks[0]["waits"].is_null() || tasks[0]["waits"] == "",
        "{st}"
    );
    for (task, step) in tasks.iter().zip(&STEPS).skip(1) {
        let waits = task["waits"].as_str().unwrap();
        let upstream = step.seq - 1;
        assert!(
            waits.contains(&format!("blocked by T-{upstream}")),
            "{waits}"
        );
    }
}

#[test]
fn a_broken_step_blocks_landing_and_valid_steps_land_in_order_up_to_gate_one() {
    let h = world();
    queue_map(&h);
    let (worker, wt) = assert_broken_step_blocks_landing(&h);
    fix_first_step_and_land(&h, &worker, &wt);
    for step in &STEPS[1..] {
        land_next_step(&h, step);
    }
    assert_landed_in_order(&h);
    assert_step_five_never_queued(&h);
    assert_review_page_renders(&h);
}
