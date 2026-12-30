use crate::mail::{fake, open_id, world, Agent};
use horch_core::clock::civil::{DateTime, TimeDelta, Utc};
use horch_core::messaging::mail::Mail;
use horch_e2e::harness::{assert_1_of_5_runs_ends_under, Harness};
use std::time::Duration;

type PinnedWorker = (
    Harness,
    horch_core::taskledger::Store,
    horch_core::taskledger::runs::Run,
    String,
    Agent,
);

pub(crate) fn pinned_worker(name: &str) -> PinnedWorker {
    pinned_worker_whose_agent(name, "stay")
}

fn pinned_worker_whose_agent(name: &str, scenario: &str) -> PinnedWorker {
    use horch_core::taskledger::{
        model::Actor,
        runs::{self, NewRun},
        tasks::{self, NewTask},
        workers::{self, NewWorker},
        Store,
    };
    let mut h = world(name);
    h.set("HORCH_NO_WATCHDOG", "1");
    h.set("HORCH_NO_WAKE", "1");
    h.set("HORCH_FAKE_SCENARIO", scenario);
    let db = h.root.join("ledger.sqlite3");
    h.set("HORCH_LEDGER_DB", db.to_string_lossy());
    let mut cmd = std::process::Command::new(h.bin.join("codex"));
    h.seal(&mut cmd);
    let child = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    let agent = Agent(child);
    let started = horch_e2e::harness::wait_for("fixture agent identity", || {
        horch_core::procid::start_time(pid)
    });
    let mut store = Store::open(&db).unwrap();
    let (run, worker) = store
        .immediate(|tx| {
            let run = runs::create(
                tx,
                &h.project,
                &NewRun {
                    slug: "pinned".into(),
                    workspace_id: Some("w1".into()),
                    ..Default::default()
                },
            )?;
            tasks::add(
                tx,
                &run,
                &NewTask::work("author", "author.md", "codex-terra"),
                Actor::Orchestrator,
            )?;
            let w = workers::insert(
                tx,
                &NewWorker {
                    run_id: run.run_id.clone(),
                    persona: "codex-terra".into(),
                    role: Some("worker-1".into()),
                    workspace_id: Some("w1".into()),
                    ..Default::default()
                },
            )?;
            workers::supervisor_started(tx, &w, 1, Some(1))?;
            workers::agent_started(tx, &w, pid, Some(started))?;
            tasks::claim(tx, &w)?;
            Ok((run, w))
        })
        .unwrap();
    store.conn().execute("UPDATE workers SET claimed_at='2030-01-01T00:00:00Z', last_progress_at='2030-01-01T00:00:00Z' WHERE worker_id=?1",[&worker]).unwrap();
    (h, store, run, worker, agent)
}
pub(crate) fn pinned_check(
    h: &Harness,
    run: &horch_core::taskledger::runs::Run,
    at: &str,
) -> serde_json::Value {
    let o = h
        .horch(&[
            "ledger",
            "watch",
            "--run",
            &run.run_id,
            "--once",
            "--force",
            "--json",
        ])
        .env("HORCH_NOW", at)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    serde_json::from_slice::<serde_json::Value>(&o.stdout).unwrap()[0].clone()
}
fn pin_wait(store: &horch_core::taskledger::Store, worker: &str, kind: &str, deadline: &str) {
    store.conn().execute("UPDATE worker_waits SET started_at='2030-01-01T00:00:00Z',deadline=?3 WHERE worker_id=?1 AND kind=?2",[worker,kind,deadline]).unwrap();
}
#[test]
fn g70_pinned_cli_sixty_minute_review_wait_and_normal_reap_after_completion() {
    use horch_core::taskledger::{
        model::{Actor, TaskKind},
        tasks::{self, NewTask},
        workers,
    };
    let (h, mut store, run, worker, _agent) = pinned_worker("g70-pinned-review");
    let review = store
        .immediate(|tx| {
            let mut t = NewTask::work("review", "review.md", "codex-terra");
            t.kind = TaskKind::Review;
            tasks::add(tx, &run, &t, Actor::Orchestrator)
        })
        .unwrap();
    workers::set_wait(
        store.conn(),
        &worker,
        "reviewers",
        "slow code reviewers",
        std::slice::from_ref(&review.task_id),
        7 * 86400,
    )
    .unwrap();
    pin_wait(&store, &worker, "reviewers", "2030-01-08T00:00:00Z");
    for at in [
        "2030-01-01T00:10:00Z",
        "2030-01-01T00:20:00Z",
        "2030-01-01T00:30:00Z",
        "2030-01-01T00:40:00Z",
        "2030-01-01T00:50:00Z",
        "2030-01-01T01:00:00Z",
    ] {
        let c = pinned_check(&h, &run, at);
        assert_eq!(c["verdict"], "progress", "{c}");
        assert_eq!(
            workers::get(store.conn(), &worker).unwrap().status,
            "working"
        );
    }
    let status = h
        .horch(&["ledger", "status", "--run", &run.run_id])
        .env("HORCH_NOW", "2030-01-01T01:00:00Z")
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&status.stdout).contains("slow code reviewers (1h0m ago"));
    store
        .conn()
        .execute(
            "UPDATE tasks SET status='done' WHERE task_id=?1",
            [&review.task_id],
        )
        .unwrap();
    for (at, want) in [
        ("2030-01-01T01:10:00Z", "no_progress"),
        ("2030-01-01T01:20:00Z", "no_progress"),
        ("2030-01-01T01:30:00Z", "dead"),
    ] {
        assert_eq!(pinned_check(&h, &run, at)["verdict"], want);
    }
    assert_eq!(
        workers::get(store.conn(), &worker).unwrap().status,
        "incomplete"
    );
}
#[test]
fn g70_pinned_cli_question_reply_resets_stalls() {
    use horch_core::taskledger::workers;
    let (h, store, run, worker, _agent) = pinned_worker("g70-pinned-question");
    fake(&h, &["workspace", "create", "--label", "question"]);
    fake(
        &h,
        &[
            "pane",
            "test-state",
            "w1:p1",
            "--text",
            "Ready",
            "--status",
            "idle",
            "--agent",
            "claude",
        ],
    );
    let mb = h.state.join("herdr-orchestration-w1");
    std::fs::create_dir_all(&mb).unwrap();
    std::fs::write(mb.join("worker-1.id"), "w1:p1").unwrap();
    let o = h
        .horch(&["tell", "orchestrator", "QUESTION: choose?"])
        .env("HORCH_ROLE", "worker-1")
        .env("HORCH_NOW", "2030-01-01T00:00:00Z")
        .output()
        .unwrap();
    assert!(o.status.success());
    for at in [
        "2030-01-01T00:10:00Z",
        "2030-01-01T01:00:00Z",
        "2030-01-07T00:00:00Z",
    ] {
        assert_eq!(pinned_check(&h, &run, at)["verdict"], "progress");
    }
    let id = open_id(&h.state);
    let reply = h
        .horch(&["tell", "worker-1", "--answers", &id, "Use A"])
        .env("HORCH_NOW", "2030-01-07T00:01:00Z")
        .output()
        .unwrap();
    assert!(
        reply.status.success(),
        "{}",
        String::from_utf8_lossy(&reply.stderr)
    );
    for (at, want) in [
        ("2030-01-07T00:10:00Z", "no_progress"),
        ("2030-01-07T00:20:00Z", "no_progress"),
        ("2030-01-07T00:30:00Z", "dead"),
    ] {
        assert_eq!(pinned_check(&h, &run, at)["verdict"], want);
    }
    assert_eq!(
        workers::get(store.conn(), &worker).unwrap().status,
        "incomplete"
    );
}
#[test]
fn g70_pinned_cli_wait_expires_and_dead_agent_is_immediate() {
    use horch_core::taskledger::workers;
    let (h, store, run, worker, mut agent) = pinned_worker("g70-pinned-expiry");
    workers::set_wait(store.conn(), &worker, "background", "build", &[], 86400).unwrap();
    pin_wait(&store, &worker, "background", "2030-01-01T00:30:00Z");
    assert_eq!(
        pinned_check(&h, &run, "2030-01-01T00:10:00Z")["verdict"],
        "progress"
    );
    assert_eq!(
        pinned_check(&h, &run, "2030-01-01T00:40:00Z")["verdict"],
        "no_progress"
    );
    workers::set_wait(
        store.conn(),
        &worker,
        "background",
        "another build",
        &[],
        86400,
    )
    .unwrap();
    pin_wait(&store, &worker, "background", "2030-01-02T00:00:00Z");
    agent.0.kill().unwrap();
    agent.0.wait().unwrap();
    assert_eq!(
        pinned_check(&h, &run, "2030-01-01T00:50:00Z")["verdict"],
        "dead"
    );
    assert_eq!(
        workers::get(store.conn(), &worker).unwrap().status,
        "incomplete"
    );
}

#[test]
fn g70_finish_cli_creates_reviewer_wait_and_background_progress_cli_sets_deadline() {
    use horch_core::taskledger::workers;
    let (h, store, run, worker, _agent) = pinned_worker("g70-finish-cli");
    let mut h = h.with_git();
    commit_a_feature(&h);
    store
        .conn()
        .execute(
            "UPDATE runs SET base_branch='main',finish_steps='[\"code-sweep\"]' WHERE run_id=?1",
            [&run.run_id],
        )
        .unwrap();
    store
        .conn()
        .execute(
            "UPDATE tasks SET worktree_mode='shared' WHERE current_worker_id=?1",
            [&worker],
        )
        .unwrap();
    write_reviewer_briefs(&mut h);
    let finish = h
        .horch(&["ledger", "finish", "--json"])
        .env("HORCH_WORKER_ID", &worker)
        .env("HORCH_NOW", "2030-01-01T00:00:00Z")
        .output()
        .unwrap();
    assert_eq!(
        finish.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&finish.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&finish.stdout).unwrap();
    assert_eq!(report["stopped_at"], "code-sweep", "{report}");
    let reviews = report["queued_reviews"].as_array().unwrap();
    assert!(reviews.len() >= 2);
    let waits = workers::waiting(store.conn(), &worker).unwrap();
    assert_eq!(waits.len(), 1);
    assert_eq!(waits[0].kind, "reviewers");
    assert_eq!(waits[0].task_ids.len(), reviews.len());
    assert_eq!(waits[0].deadline, "2030-01-08T00:00:00Z");
    for at in [
        "2030-01-01T00:10:00Z",
        "2030-01-01T00:20:00Z",
        "2030-01-01T00:30:00Z",
        "2030-01-01T00:40:00Z",
        "2030-01-01T00:50:00Z",
        "2030-01-01T01:00:00Z",
    ] {
        assert_eq!(pinned_check(&h, &run, at)["verdict"], "progress");
    }
    for id in reviews {
        complete_review(&h, &store, id.as_str().unwrap());
    }
    let waits = workers::waiting(store.conn(), &worker).unwrap();
    assert_eq!(waits.len(), 1, "{waits:?}");
    assert_eq!(waits[0].kind, "reviewers");
    assert!(waits[0].task_ids.is_empty(), "{waits:?}");
    assert_eq!(waits[0].deadline, "2030-01-08T00:00:00Z");
    for at in [
        "2030-01-01T01:10:00Z",
        "2030-01-01T01:20:00Z",
        "2030-01-01T01:30:00Z",
        "2030-01-07T23:50:00Z",
    ] {
        assert_eq!(pinned_check(&h, &run, at)["verdict"], "progress");
    }
    for (at, want) in [
        ("2030-01-08T00:10:00Z", "no_progress"),
        ("2030-01-08T00:20:00Z", "no_progress"),
        ("2030-01-08T00:30:00Z", "dead"),
    ] {
        assert_eq!(pinned_check(&h, &run, at)["verdict"], want);
    }
    assert_eq!(
        workers::get(store.conn(), &worker).unwrap().status,
        "incomplete"
    );

    assert_progress_cli_sets_a_background_deadline();
}

fn commit_a_feature(h: &Harness) {
    let git = |args: &[&str]| {
        let o = h.git_cmd(args).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    };
    git(&["checkout", "-b", "feature"]);
    std::fs::write(
        h.project.join("feature.rs"),
        "pub fn answer() -> u8 { 42 }\n",
    )
    .unwrap();
    git(&["add", "feature.rs"]);
    git(&["commit", "--quiet", "--no-gpg-sign", "-m", "feature"]);
}

fn write_reviewer_briefs(h: &mut Harness) {
    use horch_core::taskledger::finish::codesweep::REVIEWERS;
    let sweep = h.root.join("code-sweep");
    std::fs::create_dir_all(sweep.join("reviewers")).unwrap();
    for (_, name, _) in REVIEWERS {
        std::fs::write(
            sweep.join("reviewers").join(format!("{name}.md")),
            format!("Review {name}.\n"),
        )
        .unwrap();
    }
    h.set("HORCH_CODE_SWEEP_DIR", sweep.to_string_lossy());
}

fn complete_review(h: &Harness, store: &horch_core::taskledger::Store, id: &str) {
    use horch_core::taskledger::tasks;
    let review = tasks::get(store.conn(), id).unwrap();
    let created = h.run(&[
        "ledger",
        "worker",
        "new",
        "--persona",
        review.claimable_by.as_deref().unwrap(),
    ]);
    assert!(created.status.success());
    let reviewer = String::from_utf8_lossy(&created.stdout).trim().to_string();
    let claim = h
        .horch(&["ledger", "claim"])
        .env("HORCH_WORKER_ID", &reviewer)
        .output()
        .unwrap();
    assert!(claim.status.success());
    std::fs::write(
        review.spec_ref.as_deref().unwrap(),
        "## Critical\n- none\n## Important\n- none\n## Minor\n- none\n",
    )
    .unwrap();
    let done = h
        .horch(&["ledger", "done", "review complete"])
        .env("HORCH_WORKER_ID", &reviewer)
        .env("HORCH_NOW", "2030-01-01T01:01:00Z")
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
}

fn assert_progress_cli_sets_a_background_deadline() {
    use horch_core::taskledger::workers;
    let (h, store, run, worker, _agent) = pinned_worker("g70-progress-cli");
    let progress = h
        .horch(&["ledger", "progress", "waiting: background command"])
        .env("HORCH_WORKER_ID", &worker)
        .env("HORCH_NOW", "2030-01-01T00:00:00Z")
        .output()
        .unwrap();
    assert!(progress.status.success());
    let waits = workers::waiting(store.conn(), &worker).unwrap();
    assert_eq!(waits[0].reason, "background command");
    assert_eq!(waits[0].deadline, "2030-01-02T00:00:00Z");
    assert_eq!(
        pinned_check(&h, &run, "2030-01-01T23:59:59Z")["verdict"],
        "progress"
    );
    assert_eq!(
        pinned_check(&h, &run, "2030-01-02T00:00:01Z")["verdict"],
        "no_progress"
    );
}

#[test]
fn a_worker_that_names_its_wait_after_a_sentence_is_not_stopped_as_idle() {
    let (h, _store, run, worker, _agent) = pinned_worker("t915-late-wait");
    let text = "so 8 pairs are needed. waiting: 12 more web-qa runs in the background";
    let progress = h
        .horch(&["ledger", "progress", text])
        .env("HORCH_WORKER_ID", &worker)
        .env("HORCH_NOW", "2030-01-01T00:00:00Z")
        .output()
        .unwrap();
    assert!(progress.status.success());

    for at in [
        "2030-01-01T00:20:00Z",
        "2030-01-01T00:30:00Z",
        "2030-01-01T00:40:00Z",
        "2030-01-01T00:50:00Z",
    ] {
        assert_eq!(pinned_check(&h, &run, at)["verdict"], "progress", "{at}");
    }
}

#[test]
fn a_progress_text_that_only_says_it_waits_prints_the_form_that_records_a_wait() {
    let (h, _store, _run, worker, _agent) = pinned_worker("t915-wait-hint");
    let printed = |text: &str| {
        let out = h
            .horch(&["ledger", "progress", text])
            .env("HORCH_WORKER_ID", &worker)
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap()
    };

    assert_eq!(
        printed("Ready to finish, waits for the merge pause"),
        "NOTE: horch recorded no wait. If you wait, run: horch ledger progress \"waiting: <what>\"\n"
    );
    assert_eq!(printed("Tests pass. waiting: the merge pause"), "");
    assert_eq!(printed("The waiter test passes"), "");
}

struct QuietWorker {
    h: Harness,
    store: horch_core::taskledger::Store,
    run: horch_core::taskledger::runs::Run,
    id: String,
    claimed: DateTime<Utc>,
    _agent: Agent,
}

impl QuietWorker {
    fn start(name: &str, scenario: &str) -> QuietWorker {
        let (h, store, run, id, _agent) = pinned_worker_whose_agent(name, scenario);
        let claimed = horch_core::clock::now() - TimeDelta::seconds(60);
        store
            .conn()
            .execute(
                "UPDATE workers SET claimed_at = ?1, last_progress_at = ?1 WHERE worker_id = ?2",
                [&horch_core::clock::stamp(claimed), &id],
            )
            .unwrap();
        QuietWorker {
            h,
            store,
            run,
            id,
            claimed,
            _agent,
        }
    }

    fn verdict_after(&self, minutes: i64) -> String {
        let at = horch_core::clock::stamp(self.claimed + TimeDelta::seconds(60 * minutes));
        let check = pinned_check(&self.h, &self.run, &at);
        check["verdict"].as_str().unwrap().to_string()
    }

    fn status(&self) -> String {
        horch_core::taskledger::workers::get(self.store.conn(), &self.id)
            .unwrap()
            .status
    }

    fn held_wakes(&self) -> Vec<String> {
        let mut rows = self
            .store
            .conn()
            .prepare("SELECT text FROM outbox WHERE event = 'held' ORDER BY rowid")
            .unwrap();
        rows.query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }
}

#[cfg(unix)]
#[test]
fn a_quiet_worker_whose_background_program_runs_is_kept_for_6_hours() {
    let worker = QuietWorker::start("t1393-program", "stay,background_program");
    std::os::unix::fs::symlink("/bin/ps", worker.h.bin.join("ps")).unwrap();
    for minutes in [10, 20, 30, 40, 359] {
        assert_eq!(worker.verdict_after(minutes), "no_progress", "{minutes}");
        assert_eq!(worker.status(), "working", "{minutes}");
    }
    let mut wakes = worker.held_wakes();
    wakes.retain(|wake| wake.contains("is quiet since"));
    assert_eq!(wakes.len(), 1, "{wakes:?}");
    assert!(wakes[0].contains("cat (PID "), "{wakes:?}");

    let after_the_limit = [370, 380, 390].map(|minutes| worker.verdict_after(minutes));
    assert_eq!(after_the_limit, ["no_progress", "no_progress", "dead"]);
    assert_eq!(worker.status(), "incomplete");
}

#[test]
fn a_quiet_worker_without_a_background_program_is_reaped_at_the_third_check() {
    let worker = QuietWorker::start("t1393-no-program", "stay");
    let verdicts = [10, 20, 30].map(|minutes| worker.verdict_after(minutes));
    assert_eq!(verdicts, ["no_progress", "no_progress", "dead"]);
    assert_eq!(worker.status(), "incomplete");
}

#[test]
fn a_pass_with_an_unknown_orchestrator_ends_by_the_push_budget_in_1_of_5_runs() {
    assert_1_of_5_runs_ends_under(
        Duration::from_secs(20),
        "the pass",
        pass_with_an_unknown_orchestrator,
    );
}

fn pass_with_an_unknown_orchestrator(attempt: u32) -> Duration {
    let name = format!("t177-unknown-orchestrator-{attempt}");
    let (mut h, _store, run, _worker, _agent) = pinned_worker(&name);
    h.set("HORCH_NO_WAKE", "0");
    h.set("HORCH_FAULT", "done-push-budget-ms:2000");
    fake(&h, &["workspace", "create", "--label", "orchestrator"]);
    fake(
        &h,
        &[
            "pane",
            "test-state",
            "w1:p1",
            "--status",
            "unknown",
            "--agent",
            "claude",
        ],
    );
    let mb = h.state.join("herdr-orchestration-w1");
    std::fs::create_dir_all(&mb).unwrap();
    std::fs::write(mb.join("orchestrator.id"), "w1:p1").unwrap();
    assert!(h.run(&["--version"]).status.success());

    let began = std::time::Instant::now();
    let c = pinned_check(&h, &run, "2030-01-01T00:10:00Z");
    let took = began.elapsed();

    assert_eq!(c["verdict"], "no_progress", "{c}");
    assert!(
        took >= Duration::from_secs(2),
        "the pass took {took:?}, so it did not wait out the budget"
    );
    let pending = Mail::under(&h.state, "w1").pending().unwrap();
    assert_eq!(pending.len(), 1, "{pending:?}");
    assert!(
        pending[0].text.contains("worker-1 on") && pending[0].text.contains("shows no progress"),
        "{pending:?}"
    );
    assert!(h.run(&["inbox"]).status.success());
    took
}

struct RunningFinish(std::process::Child, std::path::PathBuf);

impl RunningFinish {
    fn start(h: &Harness, store: &horch_core::taskledger::Store, worker: &str) -> RunningFinish {
        let [started, go] = ["check-started", "check-may-end"].map(|f| h.project.join(f));
        let check = format!(
            ": > '{}'; while [ ! -e '{}' ]; do /bin/sleep 0.1; done",
            started.display(),
            go.display()
        );
        let conn = store.conn();
        conn.execute(
            "UPDATE runs SET base_branch='main', finish_steps='[\"check\"]'",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE tasks SET worktree_mode='shared', land_check=?1 WHERE current_worker_id=?2",
            [check.as_str(), worker],
        )
        .unwrap();
        let child = h
            .horch(&["ledger", "finish", "--wait"])
            .env("HORCH_WORKER_ID", worker)
            .spawn()
            .unwrap();
        let finish = RunningFinish(child, go);
        horch_e2e::harness::wait_for("the check of the finish", || started.exists().then_some(()));
        finish
    }

    fn kill(&mut self) {
        self.0.kill().unwrap();
        self.0.wait().unwrap();
    }
}

impl Drop for RunningFinish {
    fn drop(&mut self) {
        let _ = std::fs::write(&self.1, "");
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn a_worker_whose_finish_runs_is_not_stopped_until_that_finish_is_gone() {
    let (h, store, run, worker, _agent) = pinned_worker("t1206-finish-runs");
    let h = h.with_git();
    commit_a_feature(&h);
    let mut finish = RunningFinish::start(&h, &store, &worker);
    let progress = h
        .horch(&["ledger", "progress", "All is committed. finish runs."])
        .env("HORCH_WORKER_ID", &worker)
        .env("HORCH_NOW", "2030-01-01T00:00:00Z")
        .output()
        .unwrap();
    assert!(progress.status.success());

    for at in [
        "2030-01-01T00:10:00Z",
        "2030-01-01T00:20:00Z",
        "2030-01-01T00:30:00Z",
        "2030-01-01T00:40:00Z",
    ] {
        let c = pinned_check(&h, &run, at);
        assert_eq!(c["verdict"], "progress", "{at}: {c}");
    }

    finish.kill();
    for (at, want) in [
        ("2030-01-01T00:50:00Z", "no_progress"),
        ("2030-01-01T01:00:00Z", "no_progress"),
        ("2030-01-01T01:10:00Z", "dead"),
    ] {
        let c = pinned_check(&h, &run, at);
        assert_eq!(c["verdict"], want, "{at}: {c}");
    }
}
