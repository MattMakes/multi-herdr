use super::*;
use crate::taskledger::gates;
use crate::taskledger::map::ticket_facts;
use crate::taskledger::model::{Actor, FileMode, HeldReason, TaskStatus};
use crate::taskledger::runs::{self, NewRun};
use crate::taskledger::safeguard;
use crate::taskledger::tasks::{self, GateSpec, NewTask, Wait};
use crate::taskledger::teams;
use crate::taskledger::wakes::{self, Cause};
use crate::taskledger::watchdog;

const REPORTS: &str = "**Kind:** report\n**Check:** none\n**Member:** 2 x `researcher` · model `opus` · skills `tdd`\n**Member:** 1 x `sonnet`\n**Teamwork:** same";
const AT_LEAST: &str =
    "**Kind:** report\n**Check:** none\n**Member:** 3 x `dev`\n**Teamwork:** same · at least 2";
const ALL: &str = "**Kind:** report\n**Check:** none\n**Member:** 3 x `dev`\n**Teamwork:** same";

struct World {
    _dir: tempfile::TempDir,
    store: Store,
    run: Run,
}

impl World {
    fn new(team: &str) -> World {
        World::with_gate(team, None)
    }

    fn with_gate(team: &str, gate: Option<GateSpec>) -> World {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let new = NewRun {
            slug: "r1".into(),
            ..Default::default()
        };
        let run = store
            .immediate(|tx| runs::create(tx, dir.path(), &new))
            .unwrap();
        let world = World {
            _dir: dir,
            store,
            run,
        };
        world.add("before", &[], |_| {});
        world.add("answers", &["T-1"], |new| {
            new.primary = "orchestrator".into();
            new.own = vec!["docs/answer-{member}.md".into()];
            new.work_kind = Some(crate::taskledger::model::WorkKind::Report);
            new.check_none = true;
            new.gate.clone_from(&gate);
            new.ticket_snapshot = Some(format!(
                "# 02: Answers\n\n<!-- horch-ticket: 1 -->\n{team}\n\nWrite `docs/answer-{{member}}.md`.\n"
            ));
        });
        world.add("compare", &["T-2"], |_| {});
        world
    }

    fn made(team: &str) -> World {
        let world = World::new(team);
        world.set("T-1", TaskStatus::Done, None);
        make_ready(&world.store, &world.run).unwrap();
        world
    }

    fn add(&self, title: &str, blocked_by: &[&str], edit: impl Fn(&mut NewTask)) {
        let mut new = NewTask::work(title, &format!("{title}.md"), "dev");
        new.blocked_by = blocked_by.iter().map(|b| b.to_string()).collect();
        edit(&mut new);
        tasks::add(self.store.conn(), &self.run, &new, Actor::Orchestrator).unwrap();
    }

    fn set(&self, key: &str, status: TaskStatus, held: Option<&str>) {
        let sql = "UPDATE tasks SET status = ?2, held_reason = ?3 WHERE task_id = ?1";
        let values = rusqlite::params![self.task(key).task_id, status.as_str(), held];
        assert_eq!(self.store.conn().execute(sql, values).unwrap(), 1);
    }

    fn done(&self, keys: &[&str]) {
        for key in keys {
            self.set(key, TaskStatus::Done, None);
        }
    }

    fn task(&self, key: &str) -> Task {
        tasks::resolve(self.store.conn(), &self.run.run_id, key).unwrap()
    }

    fn cancelled(&self) -> Vec<String> {
        let cancelled = go_on(&self.store, &self.run).unwrap();
        cancelled.iter().map(Task::short).collect()
    }

    fn startable(&self) -> Vec<String> {
        let free = tasks::startable(self.store.conn(), &self.run.run_id).unwrap();
        free.iter().map(Task::short).collect()
    }
}

#[test]
fn horch_makes_1_ticket_for_each_member_when_the_blockers_are_done() {
    let world = World::new(REPORTS);
    assert_eq!(make_ready(&world.store, &world.run).unwrap(), []);
    world.set("T-1", TaskStatus::Done, None);
    assert_eq!(world.startable(), Vec::<String>::new());
    let made = make_ready(&world.store, &world.run).unwrap();
    assert_eq!(made.iter().map(Task::short).collect::<Vec<_>>(), ["T-2"]);
    assert_eq!(world.task("T-2").status, "done");
    assert_eq!(world.startable(), ["T-4", "T-5", "T-6"]);
    assert_eq!(make_ready(&world.store, &world.run).unwrap(), []);
}

#[test]
fn a_ticket_that_horch_makes_names_its_teammate_its_seat_and_its_own_report() {
    let world = World::made(REPORTS);
    for (key, persona, number) in [
        ("T-4", "researcher", "1"),
        ("T-5", "researcher", "2"),
        ("T-6", "sonnet", "3"),
    ] {
        let task = world.task(key);
        assert_eq!(task.claimable_by.as_deref(), Some(persona));
        assert_eq!(task.title, format!("answers ({number} of 3)"));
        let text = task.ticket_snapshot.unwrap();
        assert!(text.contains(&format!("answer-{number}.md")), "{text}");
        assert_eq!(teams::read(&text), Ok(None), "{text}");
        let facts = ticket_facts(&text);
        assert_eq!(facts.primary.as_deref(), Some(persona));
        let is_researcher = persona == "researcher";
        assert_eq!(facts.runs_on.primary.model.is_some(), is_researcher);
        assert_eq!(task.skills.contains(&"tdd".to_string()), is_researcher);
    }
}

#[test]
fn a_team_behind_a_gate_waits_for_the_answer_and_each_member_shows_it() {
    let mut world = World::with_gate(REPORTS, Some(GateSpec::from("Which topic?")));
    world.set("T-1", TaskStatus::Done, None);
    assert_eq!(make_ready(&world.store, &world.run).unwrap(), []);
    let gated = world.task("T-2");
    world
        .store
        .immediate(|tx| tasks::requeue_by_operator(tx, &gated, "only caches"))
        .unwrap();
    make_ready(&world.store, &world.run).unwrap();
    let id = world.task("T-6").task_id;
    let releases = gates::releases(world.store.conn(), &id).unwrap();
    assert_eq!(releases.len(), 1);
    assert_eq!(releases[0].answer, "only caches");
}

#[test]
fn the_next_step_waits_for_each_member_of_a_team() {
    let world = World::made(ALL);
    world.done(&["T-4", "T-5"]);
    world.set("T-6", TaskStatus::Queued, Some("3 attempts failed"));
    assert_eq!(world.cancelled(), Vec::<String>::new());
    assert_eq!(world.startable(), Vec::<String>::new());
    let said = members_done(world.store.conn(), &world.task("T-6")).unwrap();
    let want = "2 of the 3 members of its team T-2 are done, and the next step waits for all";
    assert_eq!(said.as_deref(), Some(want));
}

#[test]
fn a_team_goes_on_without_a_member_that_failed_and_names_it_to_the_next_step() {
    let world = World::made(AT_LEAST);
    world.done(&["T-4"]);
    world.set("T-6", TaskStatus::Queued, Some("3 attempts failed"));
    assert_eq!(world.cancelled(), Vec::<String>::new(), "1 of 2 is done");
    let said = members_done(world.store.conn(), &world.task("T-6")).unwrap();
    assert!(said.unwrap().ends_with("the next step needs 2"));
    world.done(&["T-5"]);
    assert_eq!(world.cancelled(), ["T-6"]);
    assert_eq!(world.startable(), ["T-3"]);
    let missing = missing_before(world.store.conn(), &world.task("T-3")).unwrap();
    assert_eq!(missing.len(), 1);
    assert_eq!(
        (missing[0].team.as_str(), missing[0].task.as_str()),
        ("T-2", "T-6")
    );
    assert!(missing[0].why.contains("3 attempts failed"), "{missing:?}");
    assert_eq!(world.cancelled(), Vec::<String>::new());
}

#[test]
fn a_team_never_goes_on_past_a_member_that_works_or_that_the_operator_holds() {
    let world = World::made(AT_LEAST);
    world.done(&["T-4", "T-5"]);
    assert_eq!(world.cancelled(), Vec::<String>::new(), "T-6 is queued");
    let operator = |why: &str| format!("{}{why}", HeldReason::OPERATOR_PREFIX);
    for held in [operator("wait for legal"), operator(safeguard::REASON)] {
        world.set("T-6", TaskStatus::Queued, Some(&held));
        assert_eq!(world.cancelled(), Vec::<String>::new(), "{held}");
    }
    assert_eq!(world.startable(), Vec::<String>::new());
}

#[test]
fn a_member_that_waits_for_a_failed_member_cannot_finish_either() {
    let world = World::made(&AT_LEAST.replace("at least 2", "at least 1"));
    world.done(&["T-4"]);
    world.set("T-5", TaskStatus::Queued, Some("3 attempts failed"));
    let sql = "INSERT INTO task_deps (task_id, blocked_by) VALUES (?1, ?2)";
    let ids = [world.task("T-6").task_id, world.task("T-5").task_id];
    world.store.conn().execute(sql, ids).unwrap();
    assert_eq!(world.cancelled(), ["T-5", "T-6"]);
    assert_eq!(world.startable(), ["T-3"]);
}

#[test]
fn a_member_that_somebody_cancelled_does_not_stop_a_team_that_goes_on() {
    for (team, want) in [(AT_LEAST, &["T-3"][..]), (ALL, &[])] {
        let world = World::made(team);
        world.done(&["T-4", "T-5"]);
        tasks::cancel(world.store.conn(), &world.task("T-6"), "not needed").unwrap();
        assert_eq!(world.cancelled(), Vec::<String>::new());
        assert_eq!(world.startable(), want, "{team}");
        let waits = tasks::waits(world.store.conn(), &world.run.run_id).unwrap();
        let is_blocked = matches!(waits.first(), Some((_, Wait::BlockerCancelled { .. })));
        assert_eq!(is_blocked, want.is_empty());
    }
}

#[test]
fn a_dead_watchdog_starts_again_for_a_team_that_waits_for_its_tickets() {
    let world = World::new(REPORTS);
    world.set("T-1", TaskStatus::Done, None);
    let needs = || watchdog::needs_restart(world.store.conn(), &world.run).unwrap();
    assert!(needs());
    make_ready(&world.store, &world.run).unwrap();
    for key in ["T-4", "T-5", "T-6"] {
        world.set(key, TaskStatus::Queued, Some("operator: wait"));
    }
    assert!(!needs());
}

#[test]
fn each_member_owns_its_own_report_so_all_of_them_start() {
    let world = World::made(ALL);
    for (key, number) in [("T-4", 1), ("T-5", 2), ("T-6", 3)] {
        let own = tasks::files(world.store.conn(), &world.task(key).task_id, FileMode::Own);
        assert_eq!(own.unwrap(), [format!("docs/answer-{number}.md")]);
    }
    world.set("T-4", TaskStatus::Running, None);
    assert_eq!(world.startable(), ["T-5", "T-6"]);
}

#[test]
fn a_task_that_is_added_after_the_team_waits_for_each_member() {
    let world = World::made(ALL);
    world.add("late", &["T-2"], |_| {});
    world.add("later", &["T-2", "T-4"], |_| {});
    let mut last = NewTask::work("last", "last.md", "dev");
    last.blocked_by = vec!["T-2".into()];
    let items = [("9".to_string(), last)];
    tasks::add_many(world.store.conn(), &world.run, &items, Actor::Orchestrator).unwrap();
    for key in ["T-7", "T-8", "T-9"] {
        let id = world.task(key).task_id;
        let blockers = tasks::blockers(world.store.conn(), &id).unwrap();
        let names: Vec<String> = blockers.iter().map(Task::short).collect();
        assert_eq!(names, ["T-2", "T-4", "T-5", "T-6"], "{key}");
    }
}

#[test]
fn a_broken_team_does_not_stop_the_other_teams() {
    let world = World::made(AT_LEAST);
    world.add("broken", &[], |new| {
        let wrong = AT_LEAST.replace("at least 2", "at least 5");
        new.ticket_snapshot = Some(format!("# 07: B\n\n<!-- horch-ticket: 1 -->\n{wrong}\n"));
    });
    world.add("after", &["T-7"], |_| {});
    world.done(&["T-4", "T-5", "T-7"]);
    world.set("T-6", TaskStatus::Queued, Some("3 attempts failed"));
    assert_eq!(world.cancelled(), ["T-6"]);
    let missing = missing_before(world.store.conn(), &world.task("T-8")).unwrap();
    assert_eq!(missing, []);
}

#[test]
fn the_question_of_a_held_member_names_only_repairs_that_work_for_it() {
    let mut world = World::made(ALL);
    world.set("T-6", TaskStatus::Queued, Some("3 attempts failed"));
    let id = world.task("T-6").task_id;
    let run = world.run.clone();
    let cause = Cause::HeldAfterAttempts { task_id: &id };
    let wake = world.store.immediate(|tx| wakes::decide(tx, &run, &cause));
    let text = wake.unwrap().unwrap().text;
    assert!(!text.contains("horch ledger refresh"), "{text}");
    assert!(text.contains("horch ledger requeue T-6 --same"), "{text}");
    let member = world.task("T-6");
    let repeat = |tx: &rusqlite::Transaction| tasks::repeat_by_operator(tx, &member, "again");
    world.store.immediate(repeat).unwrap();
    assert_eq!(world.startable(), ["T-4", "T-5", "T-6"]);
}
