use super::*;
use crate::taskledger::catch_up;
use crate::taskledger::orchestrator_heartbeat::{self, Lists};
use crate::taskledger::outbox::{self, Scope};
use crate::taskledger::runs::{self, NewRun};
use crate::taskledger::tasks::{NewTask, Wait};
use crate::taskledger::wakes::{self, Cause};
use crate::taskledger::{watchdog, Store};

const NOW: &str = "2031-01-01T10:00:00Z";
const DECIDE: &str = "**Orchestrator:** decide";
const PLAN: &str = "**Fan-out:** `x/MAP.md`\n**Orchestrator:** plan\n**Team:** `dev`";

struct World {
    dir: tempfile::TempDir,
    store: Store,
    run: Run,
}

fn ticket(fields: &str) -> String {
    format!("# 02: Pick\n\n<!-- horch-ticket: 1 -->\n{fields}\n\nPick 1 of the 3 designs.\n")
}

impl World {
    fn new(fields: &str) -> World {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let new = NewRun {
            slug: "r1".into(),
            ..Default::default()
        };
        let run = store
            .immediate(|tx| runs::create(tx, dir.path(), &new))
            .unwrap();
        let world = World { dir, store, run };
        world.add("research", &[], None);
        world.add("pick", &["T-1"], Some(ticket(fields)));
        world.add("build", &["T-2"], None);
        world
    }

    fn with_report(fields: &str) -> World {
        let world = World::new(fields);
        world.end_task("T-1");
        world.record("T-1", RunFileKind::Report, "/evidence/research.md");
        world
    }

    fn add(&self, title: &str, blocked_by: &[&str], snapshot: Option<String>) {
        let mut new = NewTask::work(title, &format!("{title}.md"), "dev");
        new.blocked_by = blocked_by.iter().map(|b| b.to_string()).collect();
        new.ticket_snapshot = snapshot;
        tasks::add(self.store.conn(), &self.run, &new, Actor::Orchestrator).unwrap();
    }

    fn task(&self, key: &str) -> Task {
        tasks::resolve(self.store.conn(), &self.run.run_id, key).unwrap()
    }

    fn end_task(&self, key: &str) {
        let sql = "UPDATE tasks SET status = 'done', finished_at = ?2 WHERE task_id = ?1";
        let id = self.task(key).task_id;
        self.store.conn().execute(sql, [&id, NOW]).unwrap();
    }

    fn record(&self, key: &str, kind: RunFileKind, path: &str) {
        let new = NewRunFile {
            run_id: &self.run.run_id,
            task_id: Some(&self.task(key).task_id),
            worker_id: None,
            kind,
            original_path: Path::new("/gone/worktree/file.md"),
            evidence_path: Some(Path::new(path)),
            sha256: "x",
        };
        evidence::record_run_file(self.store.conn(), &new).unwrap();
    }

    fn result(&self, text: &str) -> PathBuf {
        let path = self.dir.path().join("result.md");
        std::fs::write(&path, text).unwrap();
        path
    }

    fn end(&mut self, text: &str) -> Result<Ended> {
        let (task, result) = (self.task("T-2"), self.result(text));
        self.store.immediate(|tx| end(tx, &task, &result))
    }

    fn refused(&mut self, text: &str) -> String {
        let before = self.task("T-2");
        let refused = self.end(text).unwrap_err().to_string();
        assert_eq!(self.task("T-2"), before, "{refused}");
        refused
    }

    fn open_steps(&self) -> Vec<String> {
        let open = open(self.store.conn(), &self.run).unwrap();
        open.iter().map(Task::short).collect()
    }

    fn startable(&self) -> Vec<String> {
        let free = tasks::startable(self.store.conn(), &self.run.run_id).unwrap();
        free.iter().map(Task::short).collect()
    }

    fn lists(&self, now: &str) -> Lists {
        Lists::read(self.store.conn(), &self.run, now, &|_| None).unwrap()
    }
}

#[test]
fn a_step_opens_when_its_blockers_are_done_and_the_board_names_its_command() {
    let world = World::new(DECIDE);
    assert_eq!(world.open_steps(), Vec::<String>::new());
    world.end_task("T-1");
    assert_eq!(world.open_steps(), ["T-2"]);
    assert_eq!(world.startable(), Vec::<String>::new());
    let waits = tasks::waits(world.store.conn(), &world.run.run_id).unwrap();
    let Some((_, Wait::Orchestrator { next })) = waits.first() else {
        panic!("{waits:?}");
    };
    let command = "horch ledger orchestrator-step done T-2 --result <file>";
    assert!(next.contains(command), "{next}");
}

#[test]
fn an_open_step_wakes_the_orchestrator_1_time_with_the_reports_before_it() {
    let world = World::with_report(DECIDE);
    let wakes = super::wakes(world.store.conn(), &Git::new("git"), &world.run).unwrap();
    assert_eq!(wakes.len(), 1, "{wakes:?}");
    let text = &wakes[0].text;
    for part in [
        "T-2 is your own step: pick",
        "T-1 /evidence/research.md",
        "horch ledger orchestrator-step show T-2",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    let mut written = 0;
    for wake in wakes.iter().chain(&wakes) {
        let sent = outbox::write_now(&world.store, &world.run.run_id, |_| Ok(Some(wake.clone())));
        written += usize::from(matches!(sent.unwrap(), outbox::Written::New(_)));
    }
    assert_eq!(written, 1);
}

#[test]
fn a_result_ends_the_step_and_frees_the_next_task_with_a_copy_of_it() {
    let mut world = World::with_report(DECIDE);
    let ended = world.end("# Take design B\n\nIt is smaller.\n").unwrap();
    let Ended::Now { task, copy } = ended else {
        panic!("{ended:?}");
    };
    assert_eq!(task.status, "done");
    assert_eq!(task.summary.as_deref(), Some("Take design B"));
    let kept = std::fs::read_to_string(&copy).unwrap();
    assert_eq!(kept, "# Take design B\n\nIt is smaller.\n");
    assert_eq!(world.startable(), ["T-3"]);
    let next = world.task("T-3").task_id;
    let decided = decisions_before(world.store.conn(), &next).unwrap();
    let want = Report {
        task: "T-2".into(),
        title: "pick".into(),
        path: copy.to_string_lossy().into_owned(),
    };
    assert_eq!(decided, [want]);
    assert_eq!(world.open_steps(), Vec::<String>::new());
}

#[test]
fn a_second_end_accepts_the_same_result_and_refuses_another() {
    let mut world = World::with_report(DECIDE);
    world.end("Take B").unwrap();
    let task = world.task("T-2");
    assert_eq!(world.end("Take B").unwrap(), Ended::Before { task });
    let refused = world.refused("Take C");
    assert!(refused.contains("another result (Take B)"), "{refused}");
}

#[test]
fn an_end_is_refused_while_the_step_waits_or_is_held_or_the_result_is_empty() {
    let mut world = World::new(DECIDE);
    let refused = world.refused("Take B");
    assert!(refused.contains("waits for T-1 (queued)"), "{refused}");
    world.end_task("T-1");
    assert!(world.refused(" \n").contains("is empty"));
    let step = world.task("T-2");
    tasks::hold(world.store.conn(), &step, "ask legal").unwrap();
    let refused = world.refused("Take B");
    assert!(refused.contains("horch ledger requeue T-2"), "{refused}");
}

#[test]
fn a_plan_step_and_a_task_of_a_worker_take_no_result() {
    let mut world = World::with_report(PLAN);
    let refused = world.refused("Take B");
    let command = "horch ledger add-map x/MAP.md --into T-2";
    assert!(refused.contains(command), "{refused}");
    let mut world = World::with_report("**Kind:** feature");
    let refused = world.refused("Take B");
    assert!(refused.contains("is no orchestrator step"), "{refused}");
}

#[test]
fn show_gives_the_prompt_the_reports_and_the_next_command() {
    let world = World::with_report(DECIDE);
    let shown = show(world.store.conn(), &world.task("T-2")).unwrap();
    assert!(shown.prompt.contains("Pick 1 of the 3 designs."));
    assert_eq!(shown.reports[0].path, "/evidence/research.md");
    assert_eq!(shown.waits_for, []);
    assert!(shown.next.contains("orchestrator-step done T-2"));
}

#[test]
fn a_cancelled_step_that_is_queued_again_is_open_and_no_worker_can_start_it() {
    let mut world = World::with_report(DECIDE);
    let step = world.task("T-2");
    world
        .store
        .immediate(|tx| {
            let cancelled = tasks::cancel(tx, &step, "later")?;
            tasks::requeue_by_operator(tx, &cancelled, "now")
        })
        .unwrap();
    assert_eq!(world.open_steps(), ["T-2"]);
    assert_eq!(world.startable(), Vec::<String>::new());
}

#[test]
fn an_open_step_restarts_a_dead_watchdog_and_an_ended_one_does_not() {
    let mut world = World::with_report(DECIDE);
    world.add("other", &["T-3"], None);
    let needs = |w: &World| watchdog::needs_restart(w.store.conn(), &w.run).unwrap();
    assert!(needs(&world));
    world.end("Take B").unwrap();
    assert!(!needs(&world));
}

#[test]
fn the_heartbeat_names_an_open_step_every_30_minutes() {
    let mut world = World::with_report(DECIDE);
    let line = world.lists(NOW).line();
    assert_eq!(line, "[horch] NOTE: heartbeat: your own step T-2");
    let start = crate::clock::parse(NOW).unwrap();
    let mut sent_at = Vec::new();
    for minute in (0..=120).step_by(10) {
        let now = crate::clock::stamp(start + crate::clock::civil::TimeDelta::minutes(minute));
        let lists = world.lists(&now);
        let wake = orchestrator_heartbeat::decide(world.store.conn(), &world.run, &now, &lists);
        let Some(wake) = wake.unwrap() else { continue };
        let run_id = world.run.run_id.clone();
        let id = world
            .store
            .immediate(|tx| outbox::write(tx, &run_id, &wake));
        outbox::mark_delivered(world.store.conn(), &id.unwrap().unwrap()).unwrap();
        sent_at.push(minute);
    }
    assert_eq!(sent_at, [0, 30, 60, 90, 120]);
}

#[test]
fn a_digest_shows_an_open_step_and_leaves_out_an_ended_one() {
    let digest = |world: &mut World| {
        let (run, dir) = (world.run.clone(), world.dir.path().to_path_buf());
        let made = world
            .store
            .immediate(|tx| catch_up::collect(tx, &run, None, &dir));
        made.unwrap().unwrap();
        let left = outbox::undelivered(world.store.conn(), Scope::Run(&run.run_id)).unwrap();
        left[0].text.clone()
    };
    for (ends, holds) in [(false, "1 still hold"), (true, "0 still hold")] {
        let mut world = World::with_report(DECIDE);
        let wake = super::wakes(world.store.conn(), &Git::new("git"), &world.run)
            .unwrap()
            .remove(0);
        outbox::write_now(&world.store, &world.run.run_id, |_| Ok(Some(wake))).unwrap();
        if ends {
            world.end("Take B").unwrap();
        }
        let text = digest(&mut world);
        assert!(text.contains(holds), "{holds}: {text}");
    }
}

#[test]
fn a_run_with_an_open_step_is_not_stuck_and_a_held_step_is() {
    let mut world = World::with_report(DECIDE);
    let stuck = |w: &mut World| {
        let run = &w.run;
        w.store
            .immediate(|tx| wakes::decide(tx, run, &Cause::Stuck))
            .unwrap()
    };
    assert_eq!(stuck(&mut world), None);
    tasks::hold(world.store.conn(), &world.task("T-2"), "ask legal").unwrap();
    assert!(stuck(&mut world).is_some());
}

#[test]
fn a_step_that_changed_after_it_was_read_takes_no_result() {
    let mut world = World::with_report(DECIDE);
    let (read_before, result) = (world.task("T-2"), world.result("Take B."));
    tasks::cancel(world.store.conn(), &read_before, "not needed").unwrap();
    let ended = world
        .store
        .immediate(|tx| end(tx, &read_before, &result))
        .unwrap_err();
    assert!(ended.to_string().contains("T-2 is cancelled"), "{ended}");
    assert_eq!(world.task("T-2").status, "cancelled");
}
