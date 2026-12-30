use super::*;
use crate::taskledger::runs::{self, NewRun};
use crate::taskledger::workers::NewWorker;
use crate::taskledger::Store;

pub(super) fn store_with_run(dir: &std::path::Path) -> (Store, Run) {
    let mut store = Store::open(&dir.join("ledger.sqlite3")).unwrap();
    let new_run = NewRun {
        slug: "r1".into(),
        ..Default::default()
    };
    let run = store
        .immediate(|tx| runs::create(tx, dir, &new_run))
        .unwrap();
    (store, run)
}

const TEXT: &str = "# 01: A\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `dev`\n";

pub(super) fn spawn_for(
    store: &mut Store,
    run: &Run,
    persona: &str,
    target: Option<&str>,
) -> String {
    let new = NewWorker {
        run_id: run.run_id.clone(),
        persona: persona.into(),
        target_task_id: target.map(str::to_string),
        ..Default::default()
    };
    store.immediate(|tx| workers::insert(tx, &new)).unwrap()
}

pub(super) fn claim_id(store: &mut Store, worker: &str) -> Option<String> {
    match store.immediate(|tx| claim(tx, worker)).unwrap() {
        ClaimOutcome::Claimed(c) => Some(c.task.task_id),
        ClaimOutcome::NoTask { .. } => None,
    }
}

#[test]
fn fu_b04_a_task_stores_its_category() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let mut new = NewTask::work("a", "tickets/a.md", "dev");
    new.category = Some(crate::skill_graph::Category::GameDesign);
    let with = store
        .immediate(|tx| add(tx, &run, &new, Actor::Orchestrator))
        .unwrap();
    assert_eq!(with.category.as_deref(), Some("game-design"));
    let json = serde_json::to_value(&with).unwrap();
    assert_eq!(json["category"], "game-design");
    let without = store
        .immediate(|tx| {
            add(
                tx,
                &run,
                &NewTask::work("b", "tickets/b.md", "dev"),
                Actor::Orchestrator,
            )
        })
        .unwrap();
    assert_eq!(without.category, None);
}

#[test]
fn a_task_names_at_most_3_skills() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let mut new = NewTask::work("a", "tickets/a.md", "dev");
    new.skills = ["a", "b", "c", "d"].map(String::from).to_vec();
    let err = store
        .immediate(|tx| add(tx, &run, &new, Actor::Orchestrator))
        .unwrap_err();
    assert!(err.to_string().contains("at most 3"), "{err}");
}

#[test]
fn trf_12_add_stores_the_snapshot_and_its_sha_and_a_claim_gives_it_back() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let mut new = NewTask::work("A", "tickets/a.md", "dev");
    new.ticket_snapshot = Some(TEXT.to_string());
    let t = store
        .immediate(|tx| add(tx, &run, &new, Actor::Orchestrator))
        .unwrap();
    assert_eq!(t.ticket_snapshot.as_deref(), Some(TEXT));
    assert_eq!(t.ticket_sha, Some(ticket_sha(TEXT)));
    assert_eq!(
        ticket_sha("abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let worker = NewWorker {
        run_id: run.run_id.clone(),
        persona: "dev".into(),
        ..Default::default()
    };
    let wid = store.immediate(|tx| workers::insert(tx, &worker)).unwrap();
    let ClaimOutcome::Claimed(c) = store.immediate(|tx| claim(tx, &wid)).unwrap() else {
        panic!("the worker claims the task");
    };
    assert_eq!(c.ticket_snapshot.as_deref(), Some(TEXT));
    let task_json = serde_json::to_value(&c.task).unwrap();
    assert!(task_json.get("ticket_snapshot").is_none(), "{task_json}");
    assert_eq!(serde_json::to_value(&*c).unwrap()["ticket_snapshot"], TEXT);
}

#[test]
fn trf_12_a_task_without_a_snapshot_stores_none() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let new = NewTask::work("A", "tickets/a.md", "dev");
    let t = store
        .immediate(|tx| add(tx, &run, &new, Actor::Orchestrator))
        .unwrap();
    assert_eq!((t.ticket_snapshot, t.ticket_sha), (None, None));
}

#[test]
fn trf_13_a_ticket_already_queued_is_refused_and_a_cancelled_one_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let items = vec![
        ("1".to_string(), NewTask::work("A", "tickets/a.md", "dev")),
        ("2".to_string(), NewTask::work("B", "tickets/b.md", "dev")),
    ];
    store
        .immediate(|tx| refuse_queued(tx, &run.run_id, &items))
        .unwrap();
    let added = store
        .immediate(|tx| add_many(tx, &run, &items, Actor::Orchestrator))
        .unwrap();
    let e = store
        .immediate(|tx| refuse_queued(tx, &run.run_id, &items))
        .unwrap_err()
        .to_string();
    assert_eq!(
        e,
        "tickets/a.md is already T-1 (queued) in this run.\n\
         tickets/b.md is already T-2 (queued) in this run.\n\
         Nothing was queued. To queue these tickets again, add --again."
    );
    store.immediate(|tx| cancel(tx, &added[0], "test")).unwrap();
    let queued = store
        .immediate(|tx| already_queued(tx, &run.run_id, &["tickets/a.md", "tickets/b.md"]))
        .unwrap();
    assert_eq!(
        queued.iter().map(Task::short).collect::<Vec<_>>(),
        vec!["T-2"]
    );
}

#[test]
fn trf_14_add_stores_kind_review_and_check_none() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let mut new = NewTask::work("A", "tickets/a.md", "dev");
    new.work_kind = Some(WorkKind::Refactor);
    new.review_mode = Some(ReviewMode::Full);
    new.check_none = true;
    let t = store
        .immediate(|tx| add(tx, &run, &new, Actor::Orchestrator))
        .unwrap();
    assert_eq!(t.work_kind.as_deref(), Some("refactor"));
    assert_eq!(t.review_mode.as_deref(), Some("full"));
    assert!(t.check_none);
    assert_eq!(t.land_check, None);
}

pub(super) fn queue(
    store: &mut Store,
    run: &Run,
    title: &str,
    persona: &str,
    edit: impl Fn(&mut NewTask),
) -> Task {
    let mut new = NewTask::work(title, &format!("tickets/{title}.md"), persona);
    edit(&mut new);
    store
        .immediate(|tx| add(tx, run, &new, Actor::Orchestrator))
        .unwrap()
}

pub(in crate::taskledger) fn ticket_that_runs_on(runs_on: &str) -> Option<String> {
    Some(format!(
        "# 01: A\n\n<!-- horch-ticket: 1 -->\n\
         **Persona:** primary `dev`, fallback `dev` · **Parallel:** yes\n\
         **Runs on:** {runs_on}\n**Kind:** docs\n**Own:** `docs/a.md`\n"
    ))
}

pub(super) fn hire(store: &mut Store, run: &Run, persona: &str) -> String {
    let new = NewWorker {
        run_id: run.run_id.clone(),
        persona: persona.into(),
        ..Default::default()
    };
    store.immediate(|tx| workers::insert(tx, &new)).unwrap()
}

fn task_of(edit: impl FnOnce(&mut Task)) -> Task {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let mut t = queue(&mut store, &run, "a", "dev", |_| {});
    edit(&mut t);
    t
}

#[test]
fn fu_a15_only_a_report_with_check_none_or_a_one_off_may_skip_its_worktree() {
    let report = |t: &mut Task| {
        t.check_none = true;
        t.work_kind = Some(WorkKind::Report.as_str().into());
    };
    assert!(task_of(report).allows_no_worktree());
    assert!(!task_of(|t| t.check_none = true).allows_no_worktree());
    assert!(!task_of(|t| t.work_kind = Some("report".into())).allows_no_worktree());
    assert!(task_of(|t| {
        t.check_none = true;
        t.task_file = Some(ONE_OFF_TICKET.into());
    })
    .allows_no_worktree());
}

#[test]
fn only_a_work_task_of_a_solo_run_with_check_none_and_no_kind_may_skip_its_worktree() {
    let brief = |t: &mut Task| {
        t.in_solo_run = true;
        t.check_none = true;
    };
    assert!(task_of(brief).allows_no_worktree());
    for spoil in [
        (|t| t.in_solo_run = false) as fn(&mut Task),
        |t| t.check_none = false,
        |t| t.work_kind = Some(WorkKind::Feature.as_str().into()),
        |t| t.kind = TaskKind::Review.as_str().into(),
    ] {
        let t = task_of(|t| {
            brief(t);
            spoil(t);
        });
        assert!(!t.allows_no_worktree(), "{t:?}");
    }
}

fn queue_superseding(store: &mut Store, run: &Run, old: &str) -> Result<Task> {
    let new = NewTask {
        supersedes_task_id: Some(old.to_string()),
        ..NewTask::work("new", "new.md", "dev")
    };
    store.immediate(|tx| add(tx, run, &new, Actor::Orchestrator))
}

#[test]
fn a_new_task_records_the_task_that_it_supersedes() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let old = NewTask::work("old", "old.md", "dev");
    let old = store
        .immediate(|tx| add(tx, &run, &old, Actor::Orchestrator))
        .unwrap();
    for key in [old.task_id.as_str(), "T-1"] {
        let new = queue_superseding(&mut store, &run, key).unwrap();
        assert_eq!(new.supersedes_task_id.as_ref(), Some(&old.task_id), "{key}");
    }
}

#[test]
fn a_task_cannot_supersede_itself_or_a_task_of_another_run() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let other = NewRun {
        slug: "r2".into(),
        ..Default::default()
    };
    let foreign = store
        .immediate(|tx| {
            let other = runs::create(tx, dir.path(), &other)?;
            let task = NewTask::work("far", "far.md", "dev");
            add(tx, &other, &task, Actor::Orchestrator)
        })
        .unwrap();
    for key in ["T-1", foreign.task_id.as_str()] {
        assert!(queue_superseding(&mut store, &run, key).is_err(), "{key}");
    }
    assert!(of_run(store.conn(), &run.run_id).unwrap().is_empty());
}

#[test]
fn a_task_names_what_each_teammate_loses_on_the_harness_of_the_ticket() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, run) = store_with_run(dir.path());
    let roster = Roster::builtin().unwrap();
    let mut losses_on = |title: &str, runs_on: &str| {
        let task = queue(&mut store, &run, title, "rust-developer", |new| {
            new.fallback = Some("opus".into());
            new.ticket_snapshot = ticket_that_runs_on(runs_on);
        });
        task.losses(&roster)
    };
    let losses = losses_on("a", "primary harness `codex` model `sol`");
    assert_eq!(losses.len(), 1, "{losses:?}");
    assert!(
        losses[0].starts_with(
            "NOTE: T-1 runs its primary rust-developer on codex without: tool permissions: "
        ),
        "{losses:?}"
    );
    assert_eq!(losses_on("b", "primary model `sonnet`"), [""; 0]);
}
