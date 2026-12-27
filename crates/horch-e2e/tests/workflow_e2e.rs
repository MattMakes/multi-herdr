#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Output;

use horch_core::messaging::mail::Mail;
use horch_core::taskledger::orchestrator;
use horch_e2e::harness::Harness;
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

fn land_phase(h: &Harness, persona: &str, task: &str, name: &str) {
    let w = ok(h, &["ledger", "worker", "new", "--persona", persona])
        .trim()
        .to_string();
    let claim = ok_as(h, &w, &["ledger", "claim"]);
    assert!(claim.contains(&format!("Claimed {task}")), "{claim}");
    let wt = ok_as(h, &w, &["ledger", "worktree", "new", name]);
    let path = PathBuf::from(wt.lines().find_map(|l| l.strip_prefix("path: ")).unwrap());
    std::fs::write(path.join(format!("{name}.txt")), "artifact\n").unwrap();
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
    ok_as(h, &w, &["ledger", "pr-note", &note.to_string_lossy()]);
    let mut finish = h.horch(&["ledger", "finish", "--json"]);
    finish.env("HORCH_WORKER_ID", &w);
    let o = finish.output().unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(!path.exists(), "{name}: cleanup removed the worktree");
    ok_as(h, &w, &["ledger", "done", &format!("{name} landed.")]);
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
