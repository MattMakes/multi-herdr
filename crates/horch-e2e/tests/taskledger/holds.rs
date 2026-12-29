use horch_e2e::harness::Harness;

use super::support::*;

fn claim_and_reap(h: &Harness, persona: &str, why: &str) -> String {
    let w = worker_new(h, persona);
    let claim = ok_as(h, &w, &["ledger", "claim"]);
    assert!(claim.contains("Claimed T-1"), "{claim}");
    ok(h, &["ledger", "reap", &w, why]);
    w
}

#[test]
fn a_task_reaped_max_attempts_times_is_held_for_the_operator() {
    let h = world("tl-held");
    ok(&h, &["ledger", "run", "new", "a", "--max-attempts", "2"]);
    queue(&h, "01-a", "sonnet-x", &[]);

    claim_and_reap(&h, "sonnet-x", "hung in check");
    let t = json_of(&h, &["ledger", "show", "T-1", "--json"]);
    assert_eq!(t["task"]["status"], "queued", "{t}");
    assert!(t["task"]["held_reason"].is_null(), "{t}");
    assert!(
        plan_line(&h).starts_with("sonnet-x: spawn 1"),
        "{}",
        plan_line(&h)
    );
    let before = wakes(&h).len();

    claim_and_reap(&h, "sonnet-x", "overflowed at claim");
    let t = json_of(&h, &["ledger", "show", "T-1", "--json"]);
    assert_eq!(t["task"]["held_reason"], "2 attempts failed", "{t}");
    assert_eq!(plan_line(&h), "No task can start now. Spawn no worker.");
    let new = wakes(&h).split_off(before);
    let questions: Vec<&String> = new.iter().filter(|w| w.contains("QUESTION:")).collect();
    assert_eq!(questions.len(), 1, "{new:?}");
    assert!(questions[0].contains("dead: hung in check"), "{new:?}");
    assert!(
        questions[0].contains("dead: overflowed at claim"),
        "{new:?}"
    );
    assert!(!new.iter().any(|w| w.contains("--replaces")), "{new:?}");
    let st = out(&h.run(&["ledger", "status"]));
    assert!(st.contains("held: 2 attempts failed"), "{st}");
    assert!(
        st.contains("[2 attempts; ends: dead: hung in check; dead: overflowed at claim]"),
        "{st}"
    );
    let o = h.run(&["ledger", "run", "close"]);
    assert!(
        text(&o).contains("T-1 (held: 2 attempts failed)"),
        "{}",
        text(&o)
    );

    refused(
        &h.run(&["ledger", "requeue", "T-1", "ticket fixed"]),
        "a requeue repeats the same try",
    );
    ticket(&h, "01-a", &REPORT_TICKET.replace("opus", "sonnet-x"));
    ok(&h, &["ledger", "refresh", "T-1"]);
    ok(&h, &["ledger", "requeue", "T-1", "ticket fixed"]);
    let w = worker_new(&h, "sonnet-x");
    let claim = ok_as(&h, &w, &["ledger", "claim"]);
    assert!(claim.contains("Claimed T-1 (attempt 3)"), "{claim}");
    ok(&h, &["ledger", "reap", &w, "once more"]);
    let t = json_of(&h, &["ledger", "show", "T-1", "--json"]);
    assert!(t["task"]["held_reason"].is_null(), "{t}");
    assert_eq!(t["task"]["attempts"], 3, "{t}");
}

#[test]
fn a_task_reaped_twice_asks_for_a_worker_of_its_fallback() {
    let h = world("tl-auto-fallback");
    ok(&h, &["ledger", "run", "new", "a"]);
    ok(&h, &["ledger", "auto-spawn", "pause"]);
    queue(&h, "01-a", "sonnet-x", &["--fallback", "codex-terra"]);

    claim_and_reap(&h, "sonnet-x", "hung in check");
    assert!(
        plan_line(&h).starts_with("sonnet-x: spawn 1"),
        "{}",
        plan_line(&h)
    );
    let before = wakes(&h).len();

    let second = claim_and_reap(&h, "sonnet-x", "hung again");
    assert!(
        plan_line(&h).starts_with("codex-terra: spawn 1"),
        "{}",
        plan_line(&h)
    );
    let new = wakes(&h).split_off(before);
    assert!(
        new.iter()
            .any(|w| w.contains(&format!("horch spawn codex-terra --replaces {second}"))),
        "{new:?}"
    );
    claim_and_reap(&h, "codex-terra", "hung on the fallback");
    let t = json_of(&h, &["ledger", "show", "T-1", "--json"]);
    assert_eq!(t["task"]["held_reason"], "3 attempts failed", "{t}");
}

#[test]
fn a_hold_stops_the_running_task_and_keeps_it_from_workers_until_requeue() {
    let h = world("tl-hold");
    ok(&h, &["ledger", "run", "new", "a"]);
    queue(&h, "01-a", "sonnet-x", &[]);
    let w = worker_new(&h, "sonnet-x");
    assert!(ok_as(&h, &w, &["ledger", "claim"]).contains("Claimed T-1"));
    let before = wakes(&h).len();

    let mut cmd = h.horch(&["ledger", "hold", "T-1", "x"]);
    cmd.env("HORCH_WORKER_ID", &w);
    let refused = cmd.output().unwrap();
    assert!(!refused.status.success());
    assert!(
        text(&refused).contains("horch ledger hold is for the orchestrator"),
        "{}",
        text(&refused)
    );

    let o = ok(&h, &["ledger", "hold", "T-1", "wait for\nthe API"]);
    assert!(o.contains("T-1 is held."), "{o}");
    let t = json_of(&h, &["ledger", "show", "T-1", "--json"]);
    assert_eq!(t["task"]["status"], "queued", "{t}");
    assert_eq!(
        t["task"]["held_reason"], "operator: wait for the API",
        "{t}"
    );
    assert_eq!(worker_json(&h, &w)["status"], "stopped");
    assert_eq!(plan_line(&h), "No task can start now. Spawn no worker.");
    let st = h.run(&["ledger", "status"]);
    assert_eq!(st.status.code(), Some(1), "the run is not settled");
    assert!(
        out(&st).contains("held by the operator: wait for the API"),
        "{}",
        out(&st)
    );
    assert_eq!(wakes(&h).split_off(before), Vec::<String>::new());

    ok(&h, &["ledger", "requeue", "T-1", "the API is up"]);
    assert!(
        plan_line(&h).starts_with("sonnet-x: spawn 1"),
        "{}",
        plan_line(&h)
    );
}

#[test]
fn stopping_2_workers_in_1_call_sends_1_tasks_can_start_wake() {
    let h = world("tl-stop-many");
    ok(&h, &["ledger", "run", "new", "a"]);
    ok(&h, &["ledger", "auto-spawn", "pause"]);
    queue(&h, "01-a", "sonnet-x", &[]);
    queue(&h, "02-b", "sonnet-x", &[]);
    let ws: Vec<String> = (0..2).map(|_| worker_new(&h, "sonnet-x")).collect();
    for w in &ws {
        assert!(ok_as(&h, w, &["ledger", "claim"]).contains("Claimed"));
    }
    let before = wakes(&h).len();

    ok(
        &h,
        &["ledger", "stop", &ws[0], &ws[1], "the operator stops both"],
    );
    let new = wakes(&h).split_off(before);
    let can_start: Vec<&String> = new
        .iter()
        .filter(|w| w.contains("Tasks can start"))
        .collect();
    assert_eq!(can_start.len(), 1, "{new:?}");
    assert!(can_start[0].contains("T-1, T-2"), "{new:?}");
    for w in &ws {
        assert_eq!(worker_json(&h, w)["status"], "stopped");
    }
    let o = h.run(&["ledger", "stop", &ws[0]]);
    assert!(!o.status.success());
    assert!(
        text(&o).contains("needs a worker and a reason"),
        "{}",
        text(&o)
    );
}

#[test]
fn requeue_refuses_a_task_that_is_neither_held_nor_cancelled() {
    let h = world("tl-requeue-queued");
    ok(&h, &["ledger", "run", "new", "a"]);
    queue(&h, "01-a", "opus", &[]);
    let o = h.run(&["ledger", "requeue", "T-1", "why"]);
    assert!(!o.status.success());
    assert!(
        text(&o).contains("only a held or cancelled task is requeued"),
        "{}",
        text(&o)
    );
}

#[test]
fn a_cancel_names_the_tasks_that_wait_for_it() {
    let h = world("tl-cancel-deps");
    ok(&h, &["ledger", "run", "new", "a"]);
    queue(&h, "01-a", "opus-a", &[]);
    queue(&h, "02-b", "opus-b", &["--blocked-by", "T-1"]);
    queue(&h, "03-c", "opus-b", &["--blocked-by", "T-2"]);
    let o = ok(&h, &["ledger", "cancel", "T-1", "dropped"]);
    assert!(o.contains("Waiting for T-1: T-2, T-3."), "{o}");
    let st = out(&h.run(&["ledger", "status"]));
    assert!(
        st.contains("[T-1 was cancelled: requeue it, or drop the dependency]"),
        "{st}"
    );
    let w = wakes(&h);
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(
        w[0].contains("NOTE: T-1 was cancelled. T-2, T-3 wait for it. Run horch ledger unblock T-2 --from T-1"),
        "{w:?}"
    );

    assert_eq!(plan_line(&h), "No task can start now. Spawn no worker.");
    ok(&h, &["ledger", "unblock", "T-2", "--from", "T-1"]);
    assert_eq!(
        plan_line(&h),
        "opus-b: spawn 1 (1 can start, 0 on the way)."
    );
    let o = h.run(&["ledger", "unblock", "T-2", "--from", "T-1"]);
    assert!(
        text(&o).contains("T-2 does not wait for T-1"),
        "{}",
        text(&o)
    );
}

#[test]
fn an_unlanded_done_names_its_dependents_and_a_stuck_run_wakes_once() {
    let h = world("tl-unlanded-deps");
    ok(&h, &["ledger", "run", "new", "a"]);
    queue(&h, "01-a", "opus-a", &[]);
    queue(&h, "02-b", "opus-b", &["--blocked-by", "T-1"]);
    let w = worker_new(&h, "opus-a");
    ok_as(&h, &w, &["ledger", "claim"]);
    ok_as(
        &h,
        &w,
        &["ledger", "done", "--unlanded", "a red check", "parked"],
    );
    let all = wakes(&h);
    assert!(
        all.iter().any(|w| w.contains(
            "NOTE: T-2 waits: T-1 is parked unlanded. Run horch ledger requeue T-1 to resume it."
        )),
        "{all:?}"
    );
    let stuck = |h: &Harness| {
        wakes(h)
            .into_iter()
            .filter(|w| w.contains("the run is stuck:"))
            .collect::<Vec<_>>()
    };
    let s = stuck(&h);
    assert_eq!(s.len(), 1, "{all:?}");
    assert!(s[0].contains("T-1 is held (unlanded)"), "{s:?}");
    assert!(s[0].contains("T-2: T-1 is parked unlanded"), "{s:?}");
    ok(&h, &["ledger", "watch", "--once", "--force"]);
    ok(&h, &["ledger", "watch", "--once", "--force"]);
    assert_eq!(stuck(&h).len(), 1, "{:?}", wakes(&h));
}

#[test]
fn a_run_that_gets_stuck_again_after_new_work_wakes_again() {
    let h = world("tl-stuck-twice");
    ok(&h, &["ledger", "run", "new", "a"]);
    queue(&h, "01-a", "opus-a", &["--check", "true"]);
    queue(&h, "02-b", "opus-b", &[]);
    queue(&h, "03-c", "opus-c", &["--blocked-by", "T-2"]);
    ok(&h, &["ledger", "hold", "T-2", "wait for the operator"]);
    let stuck = |h: &Harness| {
        wakes(h)
            .into_iter()
            .filter(|w| w.contains("the run is stuck:"))
            .count()
    };
    let (first, _) = claim_and_commit(&h, "opus-a", "one", "one.txt");
    let (code, report) = finish_json(&h, &first);
    assert_eq!(code, Some(0), "{report}");
    ok_as(&h, &first, &["ledger", "done", "first work"]);
    assert_eq!(stuck(&h), 1, "{:?}", wakes(&h));

    queue(&h, "04-d", "opus-d", &["--check", "true"]);
    let (second, _) = claim_and_commit(&h, "opus-d", "two", "two.txt");
    let (code, report) = finish_json(&h, &second);
    assert_eq!(code, Some(0), "{report}");
    ok_as(&h, &second, &["ledger", "done", "revision work"]);
    ok(&h, &["ledger", "watch", "--once", "--force"]);
    assert_eq!(stuck(&h), 2, "{:?}", wakes(&h));
}

#[test]
fn a_stuck_run_wakes_from_the_watchdog_when_no_task_finishes() {
    let h = world("tl-stuck-watch");
    ok(&h, &["ledger", "run", "new", "a"]);
    queue(&h, "01-a", "opus-a", &[]);
    queue(&h, "02-b", "opus-b", &["--blocked-by", "T-1"]);
    let w = worker_new(&h, "opus-a");
    let stand = Stand::new();
    let me = stand.pid();
    ok(&h, &["ledger", "worker", "pid", &w, "--supervisor", &me]);
    ok(&h, &["ledger", "worker", "pid", &w, "--agent", &me]);
    ok_as(&h, &w, &["ledger", "claim"]);
    ok(&h, &["ledger", "watch", "--once", "--force"]);
    assert!(
        !wakes(&h).iter().any(|w| w.contains("stuck")),
        "{:?}",
        wakes(&h)
    );
    ok(&h, &["ledger", "cancel", "T-1", "dropped"]);
    ok(&h, &["ledger", "watch", "--once", "--force"]);
    ok(&h, &["ledger", "watch", "--once", "--force"]);
    let stuck: Vec<String> = wakes(&h)
        .into_iter()
        .filter(|w| w.contains("the run is stuck:"))
        .collect();
    assert_eq!(stuck.len(), 1, "{:?}", wakes(&h));
}
