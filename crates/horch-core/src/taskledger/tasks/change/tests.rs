use std::process::{Child, Command};

use super::*;
use crate::taskledger::evidence;
use crate::taskledger::finish::detach;
use crate::taskledger::model::{StepName, StepStatus};
use crate::taskledger::runs::Run;
use crate::taskledger::tasks::tests::{
    claim_id, hire, queue, spawn_for, store_with_run, ticket_that_runs_on,
};
use crate::taskledger::tasks::{add, files, resolve, NewTask};
use crate::taskledger::Store;

fn running_task(store: &mut Store, run: &Run) -> (Task, String) {
    queue(store, run, "a", "dev", |n| {
        n.land_check = Some("just old".into())
    });
    let w = hire(store, run, "dev");
    claim_id(store, &w).expect("the worker claims T-1");
    (resolve(store.conn(), &run.run_id, "T-1").unwrap(), w)
}

fn step_row(store: &Store, task: &Task, w: &str, seq: i64, name: StepName, s: StepStatus) {
    store
        .conn()
        .execute(
            "INSERT INTO task_steps (task_id, worker_id, seq, name, status, judged_rev)
             VALUES (?1, ?2, ?3, ?4, ?5, 'tree-1')",
            params![task.task_id, w, seq, name.as_str(), s.as_str()],
        )
        .unwrap();
}

fn steps(store: &Store, task: &Task) -> Vec<(String, String, Option<String>)> {
    let mut stmt = store
        .conn()
        .prepare("SELECT name, status, judged_rev FROM task_steps WHERE task_id = ?1 ORDER BY seq")
        .unwrap();
    let rows = stmt
        .query_map([&task.task_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap();
    rows
}

fn last_note(store: &Store, task: &Task) -> (String, String) {
    store
        .conn()
        .query_row(
            "SELECT actor, text FROM events WHERE task_id = ?1 AND kind = ?2
             ORDER BY rowid DESC LIMIT 1",
            params![task.task_id, EventKind::Note.as_str()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
}

fn pending(name: &str) -> (String, String, Option<String>) {
    (name.into(), StepStatus::Pending.as_str().into(), None)
}

#[test]
fn fu_a11_set_check_replaces_the_check_resets_the_check_steps_and_records_why() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let (task, w) = running_task(&mut store, &run);
    step_row(&store, &task, &w, 1, StepName::Check, StepStatus::Passed);
    step_row(
        &store,
        &task,
        &w,
        2,
        StepName::CommentSweep,
        StepStatus::Passed,
    );
    step_row(&store, &task, &w, 3, StepName::Recheck, StepStatus::Failed);
    let t = store
        .immediate(|tx| {
            set_check(
                tx,
                &task,
                Some("just new"),
                "the old check names a gone test",
            )
        })
        .unwrap();
    assert_eq!(
        (t.land_check.as_deref(), t.check_none),
        (Some("just new"), false)
    );
    let passed = (
        "comment-sweep".into(),
        "passed".into(),
        Some("tree-1".into()),
    );
    assert_eq!(
        steps(&store, &task),
        vec![pending("check"), passed, pending("recheck")]
    );
    let (actor, text) = last_note(&store, &task);
    assert_eq!(actor, Actor::Orchestrator.as_str());
    for part in [
        "`just old`",
        "`just new`",
        "the old check names a gone test",
    ] {
        assert!(text.contains(part), "{text}");
    }
    let t = store
        .immediate(|tx| set_check(tx, &t, None, "a report"))
        .unwrap();
    assert_eq!((t.land_check, t.check_none), (None, true));
    assert!(
        last_note(&store, &task).1.contains("to none"),
        "{:?}",
        last_note(&store, &task)
    );
}

fn finish_process(store: &Store, task: &Task, w: &str) -> Child {
    let child = Command::new("sleep").arg("600").spawn().unwrap();
    let root = evidence::root_of(store.conn()).unwrap();
    detach::record(&detach::run_path(&root, &task.task_id, w), child.id()).unwrap();
    child
}

fn kill(mut finish: Child) {
    finish.kill().unwrap();
    finish.wait().unwrap();
}

fn refusal(store: &mut Store, task: &Task) -> String {
    let e = store
        .immediate(|tx| set_check(tx, task, Some("true"), "why"))
        .unwrap_err();
    format!("{e:#}")
}

#[test]
fn fu_a12_set_check_refuses_a_running_or_landed_step_and_a_closed_task() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let (task, w) = running_task(&mut store, &run);
    step_row(&store, &task, &w, 1, StepName::Check, StepStatus::Running);
    let finish = finish_process(&store, &task, &w);
    let e = refusal(&mut store, &task);
    kill(finish);
    assert!(
        e.contains("check step is running") && e.contains("finish"),
        "{e}"
    );
    store.conn().execute("DELETE FROM task_steps", []).unwrap();
    step_row(&store, &task, &w, 1, StepName::Land, StepStatus::Passed);
    let e = refusal(&mut store, &task);
    assert!(e.contains("already landed"), "{e}");
    let t = store.immediate(|tx| cancel(tx, &task, "gone")).unwrap();
    let e = refusal(&mut store, &t);
    assert!(e.contains("is cancelled") && e.contains("requeue"), "{e}");
    assert_eq!(
        get(store.conn(), &t.task_id).unwrap().land_check.as_deref(),
        Some("just old")
    );
}

#[test]
fn set_check_resets_a_running_step_whose_finish_was_killed() {
    for name in [StepName::Check, StepName::Recheck, StepName::Land] {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let (task, w) = running_task(&mut store, &run);
        step_row(&store, &task, &w, 1, name, StepStatus::Running);
        kill(finish_process(&store, &task, &w));

        let changed = store.immediate(|tx| set_check(tx, &task, Some("just new"), "why"));

        assert_eq!(changed.unwrap().land_check.as_deref(), Some("just new"));
        assert_eq!(steps(&store, &task), [pending(name.as_str())]);
    }
}

#[test]
fn set_check_resets_a_running_step_that_no_finish_runs() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let (task, w) = running_task(&mut store, &run);
    step_row(&store, &task, &w, 1, StepName::Check, StepStatus::Running);

    store
        .immediate(|tx| set_check(tx, &task, Some("just new"), "why"))
        .unwrap();

    assert_eq!(steps(&store, &task), [pending("check")]);
}

#[test]
fn the_steps_show_a_running_step_as_interrupted_only_when_its_finish_is_gone() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let (task, w) = running_task(&mut store, &run);
    step_row(&store, &task, &w, 1, StepName::Check, StepStatus::Running);
    step_row(&store, &task, &w, 2, StepName::Land, StepStatus::Pending);
    let verdicts = || -> Vec<Option<String>> {
        let steps = finish::steps_of(store.conn(), &task.task_id, &w).unwrap();
        steps.into_iter().map(|s| s.verdict).collect()
    };
    let finish = finish_process(&store, &task, &w);
    assert_eq!(verdicts(), [None, None]);

    kill(finish);

    assert_eq!(verdicts(), [Some("interrupted".into()), None]);
}

#[test]
fn the_steps_show_a_code_sweep_that_waits_for_its_reviews_as_waiting() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let (task, w) = running_task(&mut store, &run);
    step_row(
        &store,
        &task,
        &w,
        1,
        StepName::CodeSweep,
        StepStatus::Running,
    );
    store
        .conn()
        .execute("UPDATE task_steps SET verdict = 'waiting'", [])
        .unwrap();

    let steps = finish::steps_of(store.conn(), &task.task_id, &w).unwrap();

    assert_eq!(steps[0].verdict.as_deref(), Some("waiting"));
}

const OLD_TICKET: &str = "# 01: A\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `dev`\n**Kind:** feature\n**Check:** `just old`\n**Own:** `src/a.rs`\n";

const NEW_TICKET: &str = "# 01: Renamed\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `opus`, fallback `dev` · **Parallel:** no\n**Kind:** report\n**Review:** full\n**Check:** none\n**Skills:** `tdd`\n**Own:** `src/b.rs`\n**Do not touch:** `src/c.rs`\n";

fn ticketed(store: &mut Store, run: &Run, dir: &std::path::Path) -> Task {
    std::fs::create_dir_all(dir.join("tickets")).unwrap();
    std::fs::write(dir.join("tickets/a.md"), OLD_TICKET).unwrap();
    queue(store, run, "a", "dev", |n| {
        n.ticket_snapshot = Some(OLD_TICKET.into());
        n.land_check = Some("just old".into());
        n.own = vec!["src/a.rs".into()];
    })
}

fn do_refresh(store: &mut Store, task: &Task) -> Result<Task> {
    let catalog = SkillCatalog::bundled().unwrap();
    store.immediate(|tx| refresh(tx, task, &catalog))
}

fn assert_new_ticket_fields(store: &Store, t: &Task) {
    assert_eq!(t.title, "Renamed");
    assert_eq!(t.primary_persona.as_deref(), Some("opus"));
    assert_eq!(t.fallback_persona.as_deref(), Some("dev"));
    assert_eq!(t.claimable_by.as_deref(), Some("opus"));
    assert!(!t.parallel);
    assert_eq!(t.work_kind.as_deref(), Some("report"));
    assert_eq!(t.review_mode.as_deref(), Some("full"));
    assert_eq!((t.land_check.as_deref(), t.check_none), (None, true));
    assert_eq!(t.skills, vec!["tdd"]);
    assert_eq!(
        files(store.conn(), &t.task_id, FileMode::Own).unwrap(),
        vec!["src/b.rs"]
    );
    let no_touch = files(store.conn(), &t.task_id, FileMode::DoNotTouch).unwrap();
    assert_eq!(no_touch, vec!["src/c.rs"]);
    assert_eq!(t.ticket_snapshot.as_deref(), Some(NEW_TICKET));
    assert_eq!(t.ticket_sha, Some(ticket_sha(NEW_TICKET)));
}

#[test]
fn fu_a27_refresh_reads_the_edited_ticket_into_a_held_task_and_records_both_hashes() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let task = ticketed(&mut store, &run, dir.path());
    store
        .conn()
        .execute("UPDATE tasks SET held_reason = '3 attempts failed'", [])
        .unwrap();
    std::fs::write(dir.path().join("tickets/a.md"), NEW_TICKET).unwrap();
    let t = do_refresh(&mut store, &task).unwrap();
    assert_new_ticket_fields(&store, &t);
    assert_eq!(t.held_reason.as_deref(), Some("3 attempts failed"));
    let (actor, text) = last_note(&store, &task);
    assert_eq!(actor, Actor::Orchestrator.as_str());
    assert!(text.contains(&ticket_sha(OLD_TICKET)[..12]), "{text}");
    assert!(text.contains(&ticket_sha(NEW_TICKET)[..12]), "{text}");
}

#[test]
fn fu_a27_refresh_refuses_an_invalid_ticket_a_missing_file_and_a_running_task() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let task = ticketed(&mut store, &run, dir.path());
    let file = dir.path().join("tickets/a.md");
    std::fs::write(&file, OLD_TICKET.replace("feature", "bogus")).unwrap();
    let e = format!("{:#}", do_refresh(&mut store, &task).unwrap_err());
    assert!(e.contains("tickets/a.md:5: Kind 'bogus'"), "{e}");
    let kept = get(store.conn(), &task.task_id).unwrap();
    assert_eq!(kept.ticket_sha, Some(ticket_sha(OLD_TICKET)));
    std::fs::remove_file(&file).unwrap();
    let e = format!("{:#}", do_refresh(&mut store, &task).unwrap_err());
    assert!(e.contains("does not exist"), "{e}");
    std::fs::write(&file, NEW_TICKET).unwrap();
    let w = hire(&mut store, &run, "dev");
    claim_id(&mut store, &w).unwrap();
    let running = get(store.conn(), &task.task_id).unwrap();
    let e = format!("{:#}", do_refresh(&mut store, &running).unwrap_err());
    assert!(
        e.contains("is running") && e.contains("horch ledger stop"),
        "{e}"
    );
}

fn fail_attempt(store: &mut Store, run: &Run, task: &Task) {
    let worker = spawn_for(store, run, "dev", Some(&task.task_id));
    claim_id(store, &worker).unwrap();
    store
        .conn()
        .execute(
            "UPDATE workers SET status = 'incomplete', end_reason = 'died' WHERE worker_id = ?1",
            [&worker],
        )
        .unwrap();
    store
        .immediate(|tx| requeue(tx, &task.task_id, "it died"))
        .unwrap();
}

#[test]
fn a_retry_keeps_the_choice_and_the_fallback_can_be_the_same_teammate_on_another_model() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let task = queue(&mut store, &run, "a", "dev", |n| {
        n.fallback = Some("dev".into());
        n.ticket_snapshot =
            ticket_that_runs_on("primary harness `codex` model `sol`, fallback model `sonnet`");
    });
    let model = |store: &Store| {
        let task = get(store.conn(), &task.task_id).unwrap();
        task.run_choice().model.unwrap()
    };
    assert_eq!(model(&store), "sol");
    fail_attempt(&mut store, &run, &task);
    assert_eq!(model(&store), "sol");
    fail_attempt(&mut store, &run, &task);
    assert_eq!(model(&store), "sonnet");
    let moved = get(store.conn(), &task.task_id).unwrap();
    assert!(!moved.has_unused_fallback());
    assert_eq!(moved.held_reason, None);
}

#[test]
fn the_same_teammate_with_the_same_choice_is_no_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let mut new = NewTask::work("a", "tickets/a.md", "dev");
    new.fallback = Some("dev".into());
    for runs_on in [
        None,
        ticket_that_runs_on("primary model `sonnet`, fallback model `sonnet`"),
    ] {
        new.ticket_snapshot = runs_on;
        let refused = store
            .immediate(|tx| add(tx, &run, &new, Actor::Orchestrator))
            .unwrap_err();
        assert!(refused.to_string().contains("Runs on"), "{refused:#}");
    }
}

#[test]
fn a_held_task_that_moves_to_the_same_teammate_on_another_model_can_be_queued_again() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let task = queue(&mut store, &run, "a", "dev", |n| {
        n.fallback = Some("dev".into());
        n.ticket_snapshot = ticket_that_runs_on("fallback model `sonnet`");
    });
    fail_attempt(&mut store, &run, &task);
    store
        .conn()
        .execute("UPDATE tasks SET held_reason = '3 attempts failed'", [])
        .unwrap();
    let held = get(store.conn(), &task.task_id).unwrap();
    let release = |store: &mut Store, task: &Task| {
        store.immediate(|tx| requeue_by_operator(tx, task, "try again"))
    };
    let refused = format!("{:#}", release(&mut store, &held).unwrap_err());
    assert!(refused.contains("horch ledger fallback T-1"), "{refused}");
    let moved = store
        .immediate(|tx| fallback(tx, &held, "codex is empty"))
        .unwrap();
    release(&mut store, &moved).unwrap();
}

const TEAM: &str = "# 01: Parser\n\n<!-- horch-ticket: 1 -->\n**Kind:** feature\n**Fan-out:** `x/MAP.md`\n**Member:** 1 x `opus` · effort `high`\n";

#[test]
fn a_refresh_keeps_a_member_in_its_team_with_the_choice_of_its_member_line() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    queue(&mut store, &run, "team", "orchestrator", |n| {
        n.ticket_snapshot = Some(TEAM.into());
    });
    std::fs::create_dir_all(dir.path().join("tickets")).unwrap();
    std::fs::write(dir.path().join("tickets/b.md"), NEW_TICKET).unwrap();
    let member = queue(&mut store, &run, "b", "opus", |n| {
        n.ticket_snapshot = Some(OLD_TICKET.trim_end().to_string() + "\n**In team:** `T-1`\n");
    });
    let text = do_refresh(&mut store, &member)
        .unwrap()
        .ticket_snapshot
        .unwrap();
    assert!(text.contains("**In team:** `T-1`"), "{text}");
    assert!(
        text.contains("**Runs on:** primary effort `high`"),
        "{text}"
    );
    assert!(text.contains("**Own:** `src/b.rs`"), "{text}");
}

#[test]
fn a_step_of_the_orchestrator_refreshes_without_a_persona() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let step = "# 01: Pick\n\n<!-- horch-ticket: 1 -->\n**Orchestrator:** decide\n\nPick 1.\n";
    std::fs::create_dir_all(dir.path().join("tickets")).unwrap();
    std::fs::write(dir.path().join("tickets/a.md"), step.replace("1.", "2.")).unwrap();
    let task = queue(&mut store, &run, "a", "orchestrator", |n| {
        n.ticket_snapshot = Some(step.into());
    });
    let fresh = do_refresh(&mut store, &task).unwrap();
    assert_eq!(fresh.primary_persona.as_deref(), Some("orchestrator"));
    assert!(fresh.ticket_snapshot.unwrap().contains("Pick 2."));
}

#[test]
fn a_worker_on_its_way_keeps_the_choice_of_its_ticket_until_it_is_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let on = |model: &str| {
        format!(
            "# 01: A\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `dev`, fallback `dev`\n\
             **Runs on:** primary model `{model}`, fallback model `haiku`\n**Kind:** docs\n\
             **Own:** `src/a.rs`\n"
        )
    };
    let file = dir.path().join("tickets/a.md");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let task = queue(&mut store, &run, "a", "dev", |new| {
        new.fallback = Some("dev".into());
        new.ticket_snapshot = Some(on("sonnet"));
    });
    let worker = spawn_for(&mut store, &run, "dev", Some(&task.task_id));

    std::fs::write(&file, on("sonnet") + "\nMore text\n").unwrap();
    do_refresh(&mut store, &task).expect("the choice is the same");
    std::fs::write(&file, on("opus")).unwrap();
    let refused = [
        do_refresh(&mut store, &task),
        store.immediate(|tx| fallback(tx, &task, "sonnet is slow")),
    ];
    for refused in refused {
        let why = refused.unwrap_err().to_string();
        assert!(
            why.contains(&format!("horch ledger stop {worker}")),
            "{why}"
        );
    }
    let kept = get(store.conn(), &task.task_id).unwrap();
    assert_eq!(kept.run_choice().model.as_deref(), Some("sonnet"));

    store
        .conn()
        .execute("UPDATE workers SET status = 'stopped'", [])
        .unwrap();
    let changed = do_refresh(&mut store, &task).unwrap();
    assert_eq!(changed.run_choice().model.as_deref(), Some("opus"));
}

#[test]
fn a_worker_on_its_way_keeps_the_teammate_of_its_ticket_until_it_is_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let task = ticketed(&mut store, &run, dir.path());
    store
        .conn()
        .execute("UPDATE tasks SET fallback_persona = 'opus'", [])
        .unwrap();
    let task = get(store.conn(), &task.task_id).unwrap();
    let worker = spawn_for(&mut store, &run, "dev", Some(&task.task_id));
    let other = OLD_TICKET.replace("primary `dev`", "primary `opus`");
    std::fs::write(dir.path().join("tickets/a.md"), other).unwrap();
    for refused in [
        do_refresh(&mut store, &task),
        store.immediate(|tx| fallback(tx, &task, "dev is slow")),
    ] {
        let why = refused.unwrap_err().to_string();
        assert!(
            why.contains(&format!("horch ledger stop {worker}")),
            "{why}"
        );
    }
    let kept = get(store.conn(), &task.task_id).unwrap();
    assert_eq!(kept.claimable_by.as_deref(), Some("dev"));
}
