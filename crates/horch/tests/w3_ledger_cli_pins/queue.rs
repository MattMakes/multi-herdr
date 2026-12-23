use std::path::PathBuf;

use super::{json, World};

pub(super) fn assert_queued_board(w: &World) {
    assert_eq!(
        w.ok(&[
            "ledger",
            "add",
            "--file",
            "t1.md",
            "--primary",
            "dev",
            "--fallback",
            "dev2"
        ]),
        "T-1 queued for dev: Ticket One.\n"
    );
    assert_eq!(
        w.ok(&[
            "ledger",
            "add",
            "--file",
            "t2.md",
            "--primary",
            "dev",
            "--blocked-by",
            "T-1",
            "--exclusive"
        ]),
        "T-2 queued for dev: Ticket Two.\n"
    );
    let status = w.run(&["ledger", "status"]);
    assert_eq!(status.code, 1);
    assert!(
        status.out.ends_with(
            "2 tasks: 0 done, 0 running, 0 landing, 2 queued, 0 cancelled. Not complete.\n"
        ),
        "{}",
        status.out
    );
    assert_eq!(
        w.ok(&["ledger", "plan-workers"]),
        "dev: spawn 1 (1 can start, 0 on the way).\n"
    );
    let plan = json(&w.ok(&["ledger", "plan-workers", "--json"]));
    assert_eq!(
        plan,
        serde_json::json!([{
            "persona": "dev", "startable": 1, "on_the_way": 0, "spawn": 1, "replaces": []
        }])
    );
}

pub(super) fn assert_control_commands(w: &World) {
    assert_eq!(
        w.ok(&["ledger", "fallback", "T-1", "because"]),
        "T-1 can now be claimed by dev2.\n"
    );
    let unblock = w.run(&["ledger", "unblock", "T-2", "--from", "T-1"]);
    assert_eq!(
        (unblock.code, unblock.out.as_str(), unblock.err.as_str()),
        (0, "T-2 no longer waits for T-1.\n", "")
    );
    assert_eq!(
        w.ok(&["ledger", "cancel", "T-2", "nope"]),
        "T-2 cancelled.\n"
    );
    let requeue = w.run(&["ledger", "requeue", "T-2", "again"]);
    assert_eq!(
        (requeue.code, requeue.out.as_str()),
        (0, "T-2 is queued again.\n")
    );
    let refused = w.run(&["ledger", "requeue", "T-1", "again"]);
    assert_eq!(refused.code, 1);
    assert_eq!(
        refused.err,
        "horch: T-1 is queued; only a held or cancelled task is requeued\n"
    );
}

const TICKET_WITH_FACTS: &str =
    "# 03: From the ticket\n**Check:** `true`\n**Own:** `src/a`, `src/b`\n**Do not touch:** `src/c`\n";

#[test]
fn add_takes_the_title_check_and_files_from_the_ticket_unless_a_flag_names_them() {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1"]);
    std::fs::write(w.proj().join("facts.md"), TICKET_WITH_FACTS).unwrap();
    let claim = |worker: &str| {
        let o = w.run_as(Some(worker), &["ledger", "claim", "--json"]);
        assert_eq!(o.code, 0, "{}", o.err);
        json(&o.out)
    };
    let new_worker = || {
        w.ok(&["ledger", "worker", "new", "--persona", "dev"])
            .trim()
            .to_string()
    };

    assert_eq!(
        w.ok(&["ledger", "add", "--file", "facts.md", "--primary", "dev"]),
        "T-1 queued for dev: From the ticket.\n"
    );
    let first = claim(&new_worker());
    let task = &first["task"];
    assert_eq!(task["title"], "From the ticket");
    assert_eq!(task["land_check"], "true");
    assert_eq!(first["own"], serde_json::json!(["src/a", "src/b"]));
    assert_eq!(first["do_not_touch"], serde_json::json!(["src/c"]));
    assert_eq!(task["fallback_persona"], serde_json::Value::Null);
    assert_eq!(task["priority"], 100);
    assert_eq!(task["parallel"], true);
    assert_eq!(task["worktree_mode"], "worktree");

    let flags = [
        "ledger",
        "add",
        "--file",
        "facts.md",
        "--primary",
        "dev",
        "--fallback",
        "dev2",
        "--title",
        "Named",
        "--phase",
        "p1",
        "--issue",
        "http://i/1",
        "--spec",
        "http://s/1",
        "--priority",
        "7",
        "--check",
        "echo hi",
        "--own",
        "x/1,x/2",
        "--no-touch",
        "y/1",
        "--check-timeout",
        "33",
    ];
    assert_eq!(w.ok(&flags), "T-2 queued for dev: Named.\n");
    let second = claim(&new_worker());
    let task = &second["task"];
    assert_eq!(task["title"], "Named");
    assert_eq!(task["land_check"], "echo hi");
    assert_eq!(second["own"], serde_json::json!(["x/1", "x/2"]));
    assert_eq!(second["do_not_touch"], serde_json::json!(["y/1"]));
    assert_eq!(task["fallback_persona"], "dev2");
    assert_eq!(task["phase"], "p1");
    assert_eq!(task["issue_url"], "http://i/1");
    assert_eq!(task["spec_ref"], "http://s/1");
    assert_eq!(task["priority"], 7);
    let task_id = task["task_id"].as_str().unwrap();
    let timeout = w
        .tmp
        .path()
        .join("home/.horch/evidence")
        .join(task_id)
        .join("check-timeout-s");
    assert_eq!(std::fs::read_to_string(timeout).unwrap(), "33\n");

    let flags = ["ledger", "add", "--file", "facts.md", "--primary", "dev"];
    let both = [flags.as_slice(), &["--shared", "--exclusive"]].concat();
    assert_eq!(w.ok(&both), "T-3 queued for dev: From the ticket.\n");
    let shown = json(&w.ok(&["ledger", "show", "T-3", "--json"]));
    assert_eq!(shown["task"]["worktree_mode"], "shared");
    assert_eq!(shown["task"]["parallel"], false);
    assert_eq!(shown["own"], serde_json::json!(["src/a", "src/b"]));
}

#[test]
fn add_refuses_a_check_timeout_of_zero_after_it_queued_the_task() {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1"]);
    let o = w.run(&[
        "ledger",
        "add",
        "--file",
        "t1.md",
        "--primary",
        "dev",
        "--check-timeout",
        "0",
    ]);
    assert_eq!(o.code, 1);
    assert_eq!(o.out, "");
    assert_eq!(o.err, "horch: a check timeout is 1 to 86400 s, not 0 s\n");
    assert!(w
        .ok(&["ledger", "show", "T-1"])
        .starts_with("T-1 queued: Ticket One\n"));
}

#[test]
fn add_map_prints_each_task_and_the_path_of_the_map_it_read() {
    let map = "# Map: x\nSpec: [#28](https://example/28)\n\n| # | Issue | Title | Blocked by | Wave |\n|---|---|---|---|---|\n\
               | [01](m1.md) | [#29](https://example/29) | Store | - | 1 |\n\
               | [02](m2.md) | [#30](https://example/30) | Claim | #29 | 2 |\n";
    let queue = |as_given: &dyn Fn(&World) -> PathBuf| {
        let w = World::new();
        w.ok(&["ledger", "run", "new", "r1"]);
        let tickets = [
            (
                "m1.md",
                "# 01: Store\n\n**Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes\n",
            ),
            (
                "m2.md",
                "# 02: Claim\n\n**Persona:** primary `rust-developer` · **Parallel:** no\n",
            ),
        ];
        for (name, body) in tickets {
            std::fs::write(w.proj().join(name), body).unwrap();
        }
        std::fs::write(w.proj().join("MAP.md"), map).unwrap();
        let given = as_given(&w);
        let out = w.ok(&["ledger", "add-map", &given.to_string_lossy()]);
        let status = json(&w.run(&["ledger", "status", "--json"]).out);
        assert_eq!(status["tasks"].as_array().unwrap().len(), 2, "{status}");
        (out, std::fs::canonicalize(w.proj()).unwrap())
    };

    let (out, cwd) = queue(&|_| PathBuf::from("MAP.md"));
    assert_eq!(
        out,
        format!(
            "T-1 queued for rust-developer: Store.\nT-2 queued for rust-developer: Claim.\n\
             God-file evidence (judgement for ticket-writer, orchestrator, operator):\n  none\n\
             Worktree groups (more workers on fewer worktrees):\n  none\n\
             2 tasks queued from {}.\n",
            cwd.join("MAP.md").display()
        )
    );
    let (out, _) = queue(&|w| w.proj().join("MAP.md"));
    let given = out.lines().last().unwrap().to_string();
    assert!(
        given.starts_with("2 tasks queued from ") && given.ends_with("/proj/MAP.md."),
        "{out}"
    );
}
