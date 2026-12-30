use std::path::Path;

use super::{json, World};

fn path_free(p: &Path) -> String {
    p.file_name().unwrap().to_string_lossy().into_owned()
}

#[test]
fn a_worker_claims_makes_a_worktree_and_finishes() {
    let w = World::new();
    std::fs::write(w.proj().join("t1.md"), "# Ticket One\n\n**Check:** none\n").unwrap();
    w.ok(&["ledger", "run", "new", "r1", "--verify", "full"]);
    w.ok(&["ledger", "add", "--file", "t1.md", "--primary", "dev"]);
    let id = w
        .ok(&[
            "ledger",
            "worker",
            "new",
            "--persona",
            "dev",
            "--role",
            "dev1",
        ])
        .trim()
        .to_string();
    let as_worker = |args: &[&str]| w.run_as(Some(&id), args);
    assert_claim_prints_the_ticket(&w, &id);
    make_and_drop_worktrees(&w, &id);
    assert_finish_steps(&w, &id);
    let done = as_worker(&["ledger", "done", "all", "good"]);
    assert_eq!(done.code, 0, "{}", done.err);
    assert_eq!(done.out, "T-1 done.\n");
    let shown = w.ok(&["ledger", "show", "dev1"]);
    assert!(shown.starts_with("dev1 done ("), "{shown}");
    assert!(shown.contains("persona dev.\n"), "{shown}");
    let worker_json = json(&w.ok(&["ledger", "show", "dev1", "--json"]));
    assert_eq!(worker_json["worker"]["role"], "dev1");
    assert!(worker_json["stops"].is_array());
}

fn assert_claim_prints_the_ticket(w: &World, id: &str) {
    let as_worker = |args: &[&str]| w.run_as(Some(id), args);
    let none = w.run(&["ledger", "claim"]);
    assert_eq!(none.code, 1);
    assert!(
        none.err.starts_with("horch: HORCH_WORKER_ID is not set"),
        "{}",
        none.err
    );
    let claim = as_worker(&["ledger", "claim"]);
    assert_eq!(claim.code, 0, "{}", claim.err);
    let lines: Vec<&str> = claim.out.lines().collect();
    assert_eq!(lines[0], "Claimed T-1 (attempt 1): Ticket One");
    assert_eq!(
        lines[1],
        "NOTE: the confident skill match failed: no teammate 'dev' in the roster. LOAD FIRST names only the skills of the ticket."
    );
    assert!(
        lines[2].starts_with("Ticket snapshot (sha256 "),
        "{}",
        claim.out
    );
    assert_eq!(
        lines[3..8],
        ["-----", "# Ticket One", "", "**Check:** none", "-----"]
    );
    assert!(
        lines[8].starts_with("Ticket: ")
            && lines[8].ends_with(
                "t1.md. The snapshot above is the ticket. Follow it exactly. The file can differ from it."
            ),
        "{}",
        claim.out
    );
    assert_eq!(
        lines[9..12],
        [
            "Make your worktree first: horch ledger worktree new ticket-one",
            "Record milestones with: horch ledger progress \"<text>\"",
            "When the work is complete, run: horch ledger finish",
        ]
    );
}

fn make_and_drop_worktrees(w: &World, id: &str) {
    let as_worker = |args: &[&str]| w.run_as(Some(id), args);
    assert_eq!(as_worker(&["ledger", "steps"]).out, "");
    assert_eq!(as_worker(&["ledger", "progress", "half way"]).code, 0);
    let early = as_worker(&["ledger", "finish", "--json"]);
    assert_eq!(early.code, 1);
    assert_eq!(
        early.err,
        "horch: T-1 has no worktree. Make it with horch ledger worktree new <name>, work and commit there, then run finish\n"
    );
    let wt = as_worker(&["ledger", "worktree", "new", "feat"]);
    let wt_lines: Vec<&str> = wt.out.lines().collect();
    assert_eq!(
        path_free(Path::new(wt_lines[0].strip_prefix("path: ").unwrap())),
        "T1-feat"
    );
    assert_eq!(wt_lines[1], "branch: fleet/r1-T1-feat");
    assert_eq!(wt_lines[2], "base: fleet/r1");
    assert!(wt_lines[3].ends_with(". When the work is complete, run: horch ledger finish"));
    let scratch = as_worker(&["ledger", "worktree", "scratch", "scr"]);
    assert!(scratch.out.contains("branch: fleet-scratch-r1-scr\nScratch worktree: drop it when it is no longer needed; it does not block completion.\n"), "{}", scratch.out);
    let dropped = as_worker(&["ledger", "worktree", "drop", "scr", "--reason", "r"]);
    assert!(
        dropped.out.starts_with("abandoned: ") && dropped.out.ends_with("/scr (r)\n"),
        "{}",
        dropped.out
    );
}

fn assert_finish_steps(w: &World, id: &str) {
    let as_worker = |args: &[&str]| w.run_as(Some(id), args);
    let report = json(&as_worker(&["ledger", "finish", "--json"]).out);
    assert_eq!(report["task"], "T-1");
    let steps: Vec<(&str, &str)> = report["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["name"].as_str().unwrap(), s["status"].as_str().unwrap()))
        .collect();
    assert_eq!(
        steps,
        [
            ("check", "not_applicable"),
            ("comment-sweep", "not_applicable"),
            ("code-sweep", "not_applicable"),
            ("complexity-sweep", "not_applicable"),
            ("recheck", "not_applicable"),
            ("land", "not_applicable"),
            ("pr", "not_applicable"),
            ("cleanup", "passed"),
        ]
    );
    let table = as_worker(&["ledger", "steps"]).out;
    let rows: Vec<Vec<&str>> = table
        .lines()
        .map(|l| l.split_whitespace().collect())
        .collect();
    assert_eq!(rows.len(), 8);
    assert_eq!(&rows[0][..4], ["1", "check", "not_applicable", "not"]);
    assert_eq!(&rows[5][..3], ["6", "land", "not_applicable"]);
    assert_eq!(rows[7][..3], ["8", "cleanup", "passed"]);
    let by_task = w.ok(&["ledger", "steps", "T-1", "--json"]);
    assert_eq!(json(&by_task).as_array().unwrap().len(), 8);
}

#[test]
fn the_unfinished_import_and_refusal_arms_print_their_pinned_text() {
    let w = World::new();
    assert!(w
        .ok(&["ledger", "path"])
        .ends_with("/home/.horch/ledger.sqlite3\n"));
    assert_eq!(w.ok(&["ledger", "unfinished"]), "No unfinished work.\n");
    assert_eq!(w.ok(&["ledger", "unfinished", "--json"]), "[]\n");
    assert_eq!(
        w.ok(&["ledger", "import", "--dry-run"]),
        "Dry run, nothing kept. 0 files: 0 records copied (0 already there); 0 workers, 0 tasks, 0 worktrees mapped; 0 could not be mapped.\n"
    );
    let dismiss = w.run(&["ledger", "dismiss", "5", "x"]);
    assert_eq!(dismiss.code, 1);
    assert_eq!(dismiss.err, "horch: no finding 5: Query returned no rows\n");
    w.ok(&["ledger", "run", "new", "r1"]);
    w.ok(&["ledger", "add", "--file", "t1.md", "--primary", "dev"]);
    let waive = w.run(&["ledger", "waive", "T-1", "F1", "reason"]);
    assert_eq!(waive.code, 1);
    assert_eq!(waive.err, "horch: T-1 has no code-sweep round\n");
    let stop = w.run(&["ledger", "stop", "nobody", "why"]);
    assert_eq!(stop.code, 1);
    assert!(stop.err.starts_with("horch: "), "{}", stop.err);
    let pid = w.run(&["ledger", "worker", "pid", "nobody", "--agent", "1"]);
    assert_eq!(pid.code, 1, "{}", pid.err);
    assert_eq!(pid.err, "horch: no worker nobody in the task ledger\n");
}

#[test]
fn claim_prints_the_line_to_send_the_ticket_and_the_project_facts() {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1"]);
    w.ok(&["ledger", "add", "--file", "t1.md", "--primary", "dev"]);
    let new_worker = |persona: &str| {
        w.ok(&["ledger", "worker", "new", "--persona", persona])
            .trim()
            .to_string()
    };

    let (text_id, json_id) = (new_worker("other"), new_worker("another"));
    let none = w.run_as(Some(&text_id), &["ledger", "claim"]);
    assert_eq!(none.code, 0, "{}", none.err);
    assert_eq!(
        none.out,
        "No task for other. Run this line to close your pane:\nhorch done 'No task for other.'\n"
    );
    let none = w.run_as(Some(&json_id), &["ledger", "claim", "--json"]);
    assert_eq!(none.code, 0, "{}", none.err);
    let none = json(&none.out);
    assert_eq!(none["outcome"], "no_task");
    assert_eq!(none["persona"], "another");
    assert_eq!(
        none["tell"],
        format!(
            "horch tell orchestrator '[{json_id}] NOTE: No task for another. I exit. PID unknown.'"
        )
    );

    let dev = new_worker("dev");
    let claimed = w.run_as(Some(&dev), &["ledger", "claim", "--json"]);
    assert_eq!(claimed.code, 0, "{}", claimed.err);
    let claimed = json(&claimed.out);
    assert_eq!(claimed["outcome"], "claimed");
    let ticket = claimed["task"]["task_file"].as_str().unwrap();
    assert!(
        Path::new(ticket).is_absolute() && ticket.ends_with("/t1.md"),
        "{claimed}"
    );
    let text = w.run_as(Some(&dev), &["ledger", "claim"]);
    assert_eq!(text.code, 0, "{}", text.err);
    let lines: Vec<&str> = text.out.lines().collect();
    assert_eq!(
        lines[1],
        "NOTE: the confident skill match failed: no teammate 'dev' in the roster. LOAD FIRST names only the skills of the ticket."
    );
    let ticket_line = format!(
        "Ticket: {ticket}. The snapshot above is the ticket. Follow it exactly. The file can differ from it."
    );
    assert!(lines.contains(&ticket_line.as_str()), "{}", text.out);
    assert_eq!(lines.last(), Some(&"(No project facts recorded.)"));

    assert_eq!(
        w.ok(&["note", "--fact", "the build needs X"]),
        "Project fact recorded.\n"
    );
    let text = w.run_as(Some(&dev), &["ledger", "claim"]);
    assert!(
        text.out.ends_with(
            "When the work is complete, run: horch ledger finish\n- the build needs X\n"
        ),
        "{}",
        text.out
    );
}
