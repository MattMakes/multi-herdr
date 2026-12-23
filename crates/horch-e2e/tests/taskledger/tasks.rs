use std::path::Path;

use horch_e2e::harness::Harness;
use serde_json::Value;

use super::support::*;

#[test]
fn status_on_a_fresh_ledger_creates_it_and_says_no_runs() {
    let h = world("tl-fresh");
    let db = h.root.join("ledger.sqlite3");
    assert!(!db.exists());
    let o = h.run(&["ledger", "status"]);
    assert!(o.status.success(), "{}", text(&o));
    assert_eq!(out(&o).trim(), "No runs.");
    assert!(db.exists(), "status creates the ledger file");
    let o = h.run(&["ledger", "status", "--json"]);
    assert!(o.status.success());
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["runs"], Value::Array(vec![]));
}

#[test]
fn the_ledger_path_is_in_horch_home_by_default() {
    let mut h = Harness::new("tl-path");
    h.unset("HORCH_LEDGER_DB");
    let p = ok(&h, &["ledger", "path"]);
    assert_eq!(
        Path::new(p.trim()),
        h.home.join(".horch").join("ledger.sqlite3")
    );
}

#[test]
fn legacy_plumbing_lives_under_ledger_legacy() {
    let h = world("tl-legacy");
    let p = ok(&h, &["ledger", "legacy", "path"]);
    assert_eq!(p.lines().count(), 1, "{p}");
    assert_eq!(Path::new(p.trim()), h.state.join("ledger.sqlite3"), "{p}");
}

#[test]
fn queue_claim_and_status_through_the_cli() {
    let h = world("tl-queue");
    ok(&h, &["ledger", "run", "new", "alpha"]);
    let mut git = h.git_cmd(&["branch", "--list", "fleet/alpha"]);
    git.current_dir(&h.project);
    let branches = git.output().unwrap();
    assert!(
        out(&branches).contains("fleet/alpha"),
        "{}",
        text(&branches)
    );

    let a = ticket(&h, "01-a", "# 01: Parser\n**Check:** `true`\n");
    let b = ticket(&h, "02-b", "# 02: Printer\n");
    let a = a.to_string_lossy().into_owned();
    let b = b.to_string_lossy().into_owned();
    let added = ok(
        &h,
        &[
            "ledger",
            "add",
            "--file",
            &a,
            "--primary",
            "opus",
            "--own",
            "src/parse",
        ],
    );
    assert!(added.contains("T-1 queued for opus: Parser."), "{added}");
    ok(
        &h,
        &[
            "ledger",
            "add",
            "--file",
            &b,
            "--primary",
            "opus",
            "--blocked-by",
            "T-1",
        ],
    );

    let plan = json_of(&h, &["ledger", "plan-workers", "--json"]);
    assert_eq!(plan[0]["persona"], "opus");
    assert_eq!(plan[0]["spawn"], 1, "{plan}");

    let o = h.run(&["ledger", "status"]);
    assert_eq!(o.status.code(), Some(1), "work remains: {}", text(&o));
    assert!(out(&o).contains("blocked by T-1 (queued)"), "{}", out(&o));

    let w1 = worker_new(&h, "opus");
    let claim = ok_as(&h, &w1, &["ledger", "claim"]);
    assert!(claim.contains("Claimed T-1 (attempt 1): Parser"), "{claim}");
    let ticket = ticket_line(&claim);
    assert!(Path::new(&ticket).is_absolute(), "{claim}");
    assert!(ticket.ends_with("tickets/01-a.md"), "{claim}");
    assert!(claim.contains("Own: src/parse"), "{claim}");
    assert!(
        claim.contains("horch ledger worktree new parser"),
        "{claim}"
    );

    let w2 = worker_new(&h, "opus");
    let none = ok_as(&h, &w2, &["ledger", "claim"]);
    assert!(
        none.contains(
            "No task for opus. Run this line to close your pane:\nhorch done \"No task for opus.\""
        ),
        "{none}"
    );

    ok_as(&h, &w1, &["ledger", "progress", "parser compiles"]);
    let shown = json_of(&h, &["ledger", "show", "T-1", "--json"]);
    let kinds: Vec<&str> = shown["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, vec!["added", "claimed", "progress"]);

    ok(&h, &["ledger", "cancel", "T-2", "not needed"]);
    let st = json_of(&h, &["ledger", "status", "--json"]);
    assert_eq!(st["counts"]["cancelled"], 1);
    assert_eq!(st["complete"], false);
}

#[test]
fn a_claim_names_an_ignored_ticket_by_an_absolute_path_that_opens_from_the_worktree() {
    let h = world("tl-ignored");
    project_file(&h, ".gitignore", "ai_docs/\n");
    git_commit_all(&h, "ignore ai_docs");
    ok(&h, &["ledger", "run", "new", "gamma"]);
    project_file(&h, "ai_docs/tickets/01-x.md", "# 01: Ignored\n");
    ok(
        &h,
        &[
            "ledger",
            "add",
            "--file",
            "ai_docs/tickets/01-x.md",
            "--primary",
            "opus",
        ],
    );
    let w = worker_new(&h, "opus");
    let claim = ok_as(&h, &w, &["ledger", "claim"]);
    let ticket = ticket_line(&claim);
    let made = ok_as(&h, &w, &["ledger", "worktree", "new", "ignored"]);
    let worktree = made
        .lines()
        .find_map(|l| l.strip_prefix("path: "))
        .unwrap_or_else(|| panic!("no worktree path: {made}"));
    let worktree = Path::new(worktree.trim());
    assert!(
        !worktree.join("ai_docs/tickets/01-x.md").exists(),
        "the ignored ticket is not in the worktree"
    );
    let opened = worktree.join(&ticket);
    assert!(
        opened.is_file(),
        "Ticket {ticket} from {}: {claim}",
        worktree.display()
    );
}

#[test]
fn a_claim_names_a_tracked_ticket_by_its_relative_path() {
    let h = world("tl-tracked");
    project_file(&h, "tickets/01-t.md", "# 01: Tracked\n");
    git_commit_all(&h, "add a ticket");
    ok(&h, &["ledger", "run", "new", "delta"]);
    ok(
        &h,
        &[
            "ledger",
            "add",
            "--file",
            "tickets/01-t.md",
            "--primary",
            "opus",
        ],
    );
    let w = worker_new(&h, "opus");
    let claim = ok_as(&h, &w, &["ledger", "claim"]);
    assert_eq!(ticket_line(&claim), "tickets/01-t.md", "{claim}");
}

#[test]
fn add_map_queues_a_ticket_map_in_one_step() {
    let h = world("tl-map");
    ok(&h, &["ledger", "run", "new", "beta"]);
    ticket(
        &h,
        "01-a",
        "# 01: Store\n\n**Persona:** primary `backend-developer`, fallback `opus` · **Parallel:** yes\n",
    );
    ticket(
        &h,
        "02-b",
        "# 02: Claim\n\n**Persona:** primary `opus` · **Parallel:** no\n",
    );
    std::fs::write(
        h.project.join("tickets/MAP.md"),
        "# Map: x\nSpec: [#28](https://example/28)\n\n| # | Issue | Title | Blocked by | Wave |\n|---|---|---|---|---|\n\
         | [01](01-a.md) | [#29](https://example/29) | Store | - | 1 |\n\
         | [02](02-b.md) | [#30](https://example/30) | Claim | #29 | 2 |\n",
    )
    .unwrap();
    let o = ok(&h, &["ledger", "add-map", "tickets/MAP.md"]);
    assert!(o.contains("2 tasks queued"), "{o}");
    let st = json_of(&h, &["ledger", "status", "--json"]);
    let tasks = st["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 2);
    let claim = &tasks[1]["task"];
    assert_eq!(claim["claimable_by"], "opus");
    assert_eq!(claim["parallel"], false);
    assert_eq!(claim["issue_url"], "https://example/30");
    assert_eq!(claim["spec_ref"], "https://example/28");
    assert!(tasks[1]["waits"]
        .as_str()
        .unwrap()
        .contains("blocked by T-1"));

    ticket(&h, "03-c", "# 03: No persona\n");
    std::fs::write(
        h.project.join("tickets/BAD.md"),
        "| # | Title | Blocked by |\n|---|---|---|\n| [03](03-c.md) | C | - |\n",
    )
    .unwrap();
    let o = h.run(&["ledger", "add-map", "tickets/BAD.md"]);
    assert!(!o.status.success());
    assert!(
        text(&o).contains("names no primary persona"),
        "{}",
        text(&o)
    );
}

#[test]
fn eight_parallel_claim_processes_take_exactly_three_tasks() {
    let h = world("tl-race");
    ok(&h, &["ledger", "run", "new", "race"]);
    for n in 0..3 {
        let p = ticket(&h, &format!("t{n}"), &format!("# T{n}\n"));
        ok(
            &h,
            &[
                "ledger",
                "add",
                "--file",
                &p.to_string_lossy(),
                "--primary",
                "opus",
            ],
        );
    }
    let ids: Vec<String> = (0..8).map(|_| worker_new(&h, "opus")).collect();
    let children: Vec<_> = ids
        .iter()
        .map(|id| {
            let mut cmd = h.horch(&["ledger", "claim", "--json"]);
            cmd.env("HORCH_WORKER_ID", id);
            cmd.stdout(std::process::Stdio::piped());
            cmd.spawn().unwrap()
        })
        .collect();
    let mut claimed = 0;
    for c in children {
        let o = c.wait_with_output().unwrap();
        assert!(o.status.success(), "{}", text(&o));
        let v: Value = serde_json::from_slice(&o.stdout).unwrap();
        if v["outcome"] == "claimed" {
            claimed += 1;
        }
    }
    assert_eq!(claimed, 3);
    let st = json_of(&h, &["ledger", "status", "--json"]);
    assert_eq!(st["counts"]["running"], 3);
}

#[test]
fn trf_43_assign_is_gone() {
    let mut h = fleet("tl-assign", "default");
    h.set("HORCH_NO_WATCHDOG", "1");
    ok(&h, &["ledger", "run", "new", "eta"]);
    let o = h.run(&["assign", "opus-1", "do it"]);
    assert!(!o.status.success());
    assert!(
        text(&o).contains("unrecognized subcommand 'assign'"),
        "{}",
        text(&o)
    );
}

fn mapped(name: &str, body: &str) -> Harness {
    let h = world(name);
    ok(&h, &["ledger", "run", "new", "a"]);
    ticket(&h, "01-a", body);
    std::fs::write(
        h.project.join("tickets/MAP.md"),
        "| # | Title | Blocked by |\n|---|---|---|\n| [01](01-a.md) | A | - |\n",
    )
    .unwrap();
    ok(&h, &["ledger", "add-map", "tickets/MAP.md"]);
    h
}

fn orchestrator_notes(h: &Harness) -> Vec<String> {
    let shown = json_of(h, &["ledger", "show", "T-1", "--json"]);
    shown["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "note" && e["actor"] == "orchestrator")
        .map(|e| e["text"].as_str().unwrap().to_string())
        .collect()
}

fn task_check(h: &Harness) -> (Value, Value) {
    let t = json_of(h, &["ledger", "show", "T-1", "--json"]);
    (
        t["task"]["land_check"].clone(),
        t["task"]["check_none"].clone(),
    )
}

#[test]
fn set_check_changes_the_check_records_why_and_shows_it_at_the_claim() {
    let h = mapped("tl-set-check", REPORT_TICKET);
    let w = worker_new(&h, "opus");
    let args = ["ledger", "set-check", "T-1", "none", "--reason", "a report"];
    refused(&as_worker(&h, &w, &args), "is for the orchestrator");
    let o = ok(&h, &[&args[..], &["--timeout", "90"]].concat());
    assert!(
        o.contains("T-1 check is now none.") && !o.contains("Run next"),
        "{o}"
    );
    let bad = [
        "ledger",
        "set-check",
        "T-1",
        "just new",
        "--reason",
        "x",
        "--timeout",
        "0",
    ];
    refused(&h.run(&bad), "a check timeout is 1 to");
    assert_eq!(task_check(&h), (Value::Null, Value::Bool(true)));
    let notes = orchestrator_notes(&h);
    assert!(
        notes
            .iter()
            .any(|n| n.contains("from `just old` to none: a report")),
        "{notes:?}"
    );
    let claim = ok_as(&h, &w, &["ledger", "claim"]);
    assert!(claim.contains("**Check:** `just old`"), "{claim}");
    assert!(
        claim.contains("Check (changed by horch ledger set-check): none\n"),
        "{claim}"
    );
    assert!(claim.contains("A worktree is optional."), "{claim}");
    let o = ok(&h, &["ledger", "set-check", "T-1", "true", "--reason", "y"]);
    assert!(
        o.contains("Run next: horch tell ") && o.contains("finish again"),
        "{o}"
    );
}

#[test]
fn a_claim_with_the_ticket_check_shows_no_changed_check_line() {
    let h = mapped("tl-set-check-same", REPORT_TICKET);
    let w = worker_new(&h, "opus");
    let claim = ok_as(&h, &w, &["ledger", "claim"]);
    assert!(
        !claim.contains("changed by horch ledger set-check"),
        "{claim}"
    );
    assert!(claim.contains("Make your worktree first"), "{claim}");
}

#[test]
fn refresh_reads_the_edited_ticket_and_refuses_a_worker_and_a_running_task() {
    let h = mapped("tl-refresh", REPORT_TICKET);
    let w = worker_new(&h, "opus");
    refused(
        &as_worker(&h, &w, &["ledger", "refresh", "T-1"]),
        "is for the orchestrator",
    );
    ticket(
        &h,
        "01-a",
        &REPORT_TICKET
            .replace("Survey", "Census")
            .replace("`just old`", "none"),
    );
    let o = ok(&h, &["ledger", "refresh", "T-1"]);
    assert!(
        o.contains("T-1 reads its ticket again") && o.contains("Census"),
        "{o}"
    );
    assert_eq!(task_check(&h), (Value::Null, Value::Bool(true)));
    assert!(orchestrator_notes(&h)
        .iter()
        .any(|n| n.contains("refreshed")));
    ticket(&h, "01-a", &REPORT_TICKET.replace("report", "bogus"));
    refused(&h.run(&["ledger", "refresh", "T-1"]), "Kind 'bogus'");
    ok_as(&h, &w, &["ledger", "claim"]);
    refused(&h.run(&["ledger", "refresh", "T-1"]), "horch ledger stop");
}
