use crate::mail::{fake, open_id, worker_tell, world, Agent};
use crate::watchdog_waits::{pinned_check, pinned_worker};
use horch_core::messaging::mail::Mail;
use horch_e2e::harness::{Harness, DEADLINE};
use std::time::Duration;

#[test]
fn fu_a26_an_answer_closes_the_question_of_a_gone_worker() {
    let mut h = world("fu-a26-gone-asker");
    let db = h.root.join("ledger.sqlite3");
    h.set("HORCH_LEDGER_DB", db.to_string_lossy());
    ended_ledger_worker(&h, &db, "worker-1");
    let _ = worker_tell(&h, "QUESTION T-11: which option?");
    let id = open_id(&h.state);
    let mb = h.state.join("herdr-orchestration-w1");
    std::fs::create_dir_all(&mb).unwrap();

    let o = h.run(&[
        "tell",
        "worker-1",
        "--answers",
        &id,
        "Stop; the task is done",
    ]);

    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(
        String::from_utf8_lossy(&o.stderr).contains(&format!(
            "worker-1 is not registered; question #{id} is closed without delivery"
        )),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(Mail::under(&h.state, "w1")
        .open_questions()
        .unwrap()
        .is_empty());
}
fn ended_ledger_worker(h: &Harness, db: &std::path::Path, role: &str) {
    use horch_core::taskledger::{
        runs::{self, NewRun},
        workers::{self, NewWorker},
        Store,
    };
    let mut store = Store::open(db).unwrap();
    store
        .immediate(|tx| {
            let run = runs::create(
                tx,
                &h.project,
                &NewRun {
                    slug: "gone".into(),
                    workspace_id: Some("w1".into()),
                    ..Default::default()
                },
            )?;
            let id = workers::insert(
                tx,
                &NewWorker {
                    run_id: run.run_id,
                    persona: "opus".into(),
                    role: Some(role.into()),
                    workspace_id: Some("w1".into()),
                    ..Default::default()
                },
            )?;
            tx.execute(
                "UPDATE workers SET status = 'done' WHERE worker_id = ?1",
                [&id],
            )?;
            Ok(())
        })
        .unwrap();
}
#[test]
fn g70_question_survives_ack_without_a_task_run() {
    let h = world("g70-question");
    let _ = worker_tell(&h, "QUESTION: which option?");
    let mail = Mail::under(&h.state, "w1");
    let pending = mail.pending().unwrap();
    assert_eq!(
        pending.len(),
        1,
        "question is durable without a registered orchestrator"
    );
    let inbox = h.run(&["inbox"]);
    assert!(inbox.status.success());
    let inbox = h.run(&["inbox", "--roles"]);
    assert!(
        String::from_utf8_lossy(&inbox.stdout).contains("QUESTION: which option?"),
        "{}",
        String::from_utf8_lossy(&inbox.stdout)
    );
    fake(&h, &["workspace", "create", "--label", "answer"]);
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
    assert!(h
        .run(&["tell", "worker-1", "Choose option A"])
        .status
        .success());
    let inbox = h.run(&["inbox", "--roles"]);
    assert!(String::from_utf8_lossy(&inbox.stdout).contains("QUESTION: which option?"));
    let id = open_id(&h.state);
    assert!(h
        .run(&["tell", "worker-1", "--answers", &id, "Choose option A"])
        .status
        .success());
    let inbox = h.run(&["inbox", "--roles"]);
    assert!(!String::from_utf8_lossy(&inbox.stdout).contains("QUESTION: which option?"));
}

#[test]
fn g70_long_multiline_questions_and_blocked_survive_transport_ack_and_reply() {
    let (h, store, run, worker, _agent) = pinned_worker("g70-long-lines");
    fake(&h, &["workspace", "create", "--label", "long"]);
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
    for (keyword, start, check, reply) in [
        (
            "QUESTION:",
            "2030-01-01T00:00:00Z",
            "2030-01-01T00:10:00Z",
            "2030-01-01T00:11:00Z",
        ),
        (
            "BLOCKED:",
            "2030-01-01T01:00:00Z",
            "2030-01-01T01:10:00Z",
            "2030-01-01T01:11:00Z",
        ),
    ] {
        let body = format!("NOTE: {}\n{keyword} choose A or B?", "details ".repeat(100));
        let o = h
            .horch(&["tell", "orchestrator", &body])
            .env("HORCH_ROLE", "worker-1")
            .env("HORCH_NOW", start)
            .output()
            .unwrap();
        assert!(o.status.success());
        let inbox = h
            .horch(&["inbox"])
            .env("HORCH_NOW", check)
            .output()
            .unwrap();
        assert!(inbox.status.success());
        let normal = String::from_utf8_lossy(&inbox.stdout);
        assert!(
            normal.contains(&format!("{keyword} choose A or B?"))
                && normal.contains("open (600s ago)"),
            "{normal}"
        );
        let roles = h
            .horch(&["inbox", "--roles"])
            .env("HORCH_NOW", check)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&roles.stdout);
        assert!(
            text.contains(&format!("{keyword} choose A or B?")),
            "{text}"
        );
        assert!(text.contains("open (600s ago)"), "{text}");
        assert!(text.contains("waiting:"), "{text}");
        assert_eq!(pinned_check(&h, &run, check)["verdict"], "progress");
        let status = h
            .horch(&["inbox", "--roles"])
            .env("HORCH_NOW", check)
            .output()
            .unwrap();
        let status = String::from_utf8_lossy(&status.stdout);
        assert!(
            status.contains("watchdog=progress") && status.contains("waiting:"),
            "{status}"
        );
        let id = open_id(&h.state);
        let answered = h
            .horch(&["tell", "worker-1", "--answers", &id, "Use A"])
            .env("HORCH_NOW", reply)
            .output()
            .unwrap();
        assert!(answered.status.success());
        assert!(Mail::under(&h.state, "w1")
            .open_questions()
            .unwrap()
            .is_empty());
        assert!(
            horch_core::taskledger::workers::waiting(store.conn(), &worker)
                .unwrap()
                .is_empty()
        );
    }
}

#[test]
fn g70_delayed_older_reply_cannot_reopen_newer_answered_question() {
    let h = world("g70-monotonic-answer");
    fake(&h, &["workspace", "create", "--label", "reply"]);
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
    let q = h
        .horch(&["tell", "orchestrator", "QUESTION: later question"])
        .env("HORCH_ROLE", "worker-1")
        .env("HORCH_NOW", "2030-01-01T00:10:00Z")
        .output()
        .unwrap();
    assert!(q.status.success());
    let id = open_id(&h.state);
    let o = h
        .horch(&["tell", "worker-1", "--answers", &id, "answer"])
        .env("HORCH_NOW", "2030-01-01T00:20:00Z")
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    for (args, ok) in [
        (
            vec!["tell", "worker-1", "--answers", id.as_str(), "again"],
            false,
        ),
        (vec!["tell", "worker-1", "answer"], true),
    ] {
        let o = h
            .horch(&args)
            .env("HORCH_NOW", "2030-01-01T00:00:00Z")
            .output()
            .unwrap();
        assert_eq!(o.status.success(), ok, "{args:?}");
        assert!(
            Mail::under(&h.state, "w1")
                .open_questions()
                .unwrap()
                .is_empty(),
            "an older reply {args:?} reopened the question"
        );
    }
    let mut replies: Vec<_> = (0..8)
        .map(|minute| {
            Agent(
                h.horch(&["tell", "worker-1", "delayed answer"])
                    .env("HORCH_NOW", format!("2030-01-01T00:0{minute}:00Z"))
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::piped())
                    .spawn()
                    .unwrap(),
            )
        })
        .collect();
    let until = std::time::Instant::now() + DEADLINE;
    for reply in &mut replies {
        loop {
            if let Some(status) = reply.0.try_wait().unwrap() {
                let mut stderr = String::new();
                if let Some(mut pipe) = reply.0.stderr.take() {
                    std::io::Read::read_to_string(&mut pipe, &mut stderr).unwrap();
                }
                assert!(status.success(), "{status}: {stderr}");
                break;
            }
            assert!(
                std::time::Instant::now() < until,
                "overlapping replies exceeded bounded completion"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    assert!(Mail::under(&h.state, "w1")
        .open_questions()
        .unwrap()
        .is_empty());
}

#[test]
fn g70_question_retention_failed_reply_and_new_question_after_answer() {
    let h = world("g70-retention");
    let question = |at: &str, text: &str| {
        let o = h
            .horch(&["tell", "orchestrator", text])
            .env("HORCH_ROLE", "worker-1")
            .env("HORCH_NOW", at)
            .output()
            .unwrap();
        assert!(o.status.success());
    };
    question("2030-01-01T00:00:00Z", "QUESTION: first");
    assert!(h.run(&["inbox"]).status.success());
    let id = open_id(&h.state);
    let failed = h
        .horch(&["tell", "worker-1", "--answers", &id, "answer"])
        .env("HORCH_NOW", "2030-01-01T00:01:00Z")
        .output()
        .unwrap();
    assert!(!failed.status.success());
    assert_eq!(
        Mail::under(&h.state, "w1").open_questions().unwrap().len(),
        1
    );
    fake(&h, &["workspace", "create", "--label", "retention"]);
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
    assert!(h
        .horch(&["tell", "worker-1", "--answers", &id, "answer"])
        .env("HORCH_NOW", "2030-01-01T00:02:00Z")
        .output()
        .unwrap()
        .status
        .success());
    question("2030-01-01T00:03:00Z", "BLOCKED: new after answer");
    assert!(h.run(&["inbox"]).status.success());
    for (at, present) in [
        ("2030-01-08T00:03:00Z", true),
        ("2030-01-08T00:03:01Z", false),
    ] {
        let o = h
            .horch(&["inbox", "--roles"])
            .env("HORCH_NOW", at)
            .output()
            .unwrap();
        assert!(o.status.success());
        let text = String::from_utf8_lossy(&o.stdout);
        assert_eq!(
            text.contains("BLOCKED: new after answer"),
            present,
            "{text}"
        );
    }
}
