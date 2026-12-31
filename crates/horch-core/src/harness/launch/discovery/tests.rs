use super::*;
use crate::execution::store::STATE_DB;
use crate::taskledger::{workers, Store};

#[test]
fn record_worker_session_updates_workers_row_by_record_id() {
    let dir = tempfile::tempdir().unwrap();
    let (ctx, store) = orchestrator_with_record(dir.path());
    record_worker_session(&ctx, HarnessKind::Codex, "rec-9", "codex-sid-1");
    let row = workers::find_by_record(store.conn(), "rec-9")
        .unwrap()
        .unwrap();
    assert_eq!(row.session_id.as_deref(), Some("codex-sid-1"));
}

#[test]
fn record_worker_session_records_transcript_when_present() {
    let dir = tempfile::tempdir().unwrap();
    let (ctx, store) = orchestrator_with_record(dir.path());
    let sessions = crate::usage::Locations::from_context(&ctx).codex_sessions;
    let rollout = sessions.join("rollout-2026-12-31-codex-sid-2.jsonl");
    std::fs::create_dir_all(&sessions).unwrap();
    std::fs::write(&rollout, "").unwrap();

    record_worker_session(&ctx, HarnessKind::Codex, "rec-9", "codex-sid-2");

    let row = workers::find_by_record(store.conn(), "rec-9")
        .unwrap()
        .unwrap();
    assert_eq!(row.session_id.as_deref(), Some("codex-sid-2"));
    assert_eq!(row.transcript_path.as_deref(), rollout.to_str());
}

fn orchestrator_with_record(root: &Path) -> (RuntimeContext, Store) {
    let ctx = RuntimeContext::from_env(
        &crate::runtime::MapEnv::new(root)
            .with("CODEX_HOME", root.join("codex").to_str().unwrap())
            .with(
                "HORCH_LEDGER_DB",
                root.join("ledger.sqlite3").to_str().unwrap(),
            ),
    )
    .unwrap();
    let store = Store::open(&ctx.paths.ledger_db).unwrap();
    workers::insert_orchestrator(
        store.conn(),
        &workers::NewOrchestrator {
            project_root: root.display().to_string(),
            persona: "orchestrator".into(),
            harness: Some("codex".into()),
            model: None,
            effort: None,
            workspace_id: Some("ws-9".into()),
            pane_id: Some("p9".into()),
            legacy_record_id: Some("rec-9".into()),
            session_id: None,
            transcript_path: None,
            resumed_from_session: None,
            previous_worker_id: None,
            backend: ctx.herdr.backend,
        },
    )
    .unwrap();
    (ctx, store)
}

fn fast_timing() -> crate::messaging::delivery::Timing {
    crate::messaging::delivery::Timing {
        tail_timeout: Duration::from_millis(5),
        poll_start: Duration::from_millis(1),
        poll_max: Duration::from_millis(1),
        settle_short: Duration::from_millis(1),
        settle_long: Duration::from_millis(1),
        second_enter: Duration::from_millis(1),
    }
}

fn opencode_pane(state: &str) -> (crate::workspace::testing::FakeWorkspace, String) {
    let ws = crate::workspace::testing::FakeWorkspace::new();
    let worker = ws
        .workspace_create("fleet", None, false)
        .unwrap()
        .root_pane_id;
    ws.set_agent_states(&worker, &[(Some("opencode"), Some(state))]);
    (ws, worker)
}

#[test]
fn an_undelivered_resume_prompt_opens_a_question_of_the_worker() {
    let state = tempfile::tempdir().unwrap();
    let ctx = RuntimeContext::from_env(
        &crate::runtime::MapEnv::new("/")
            .with("HORCH_STATE_DIR", &state.path().to_string_lossy())
            .with("HORCH_HERDR_BIN", "/nonexistent/herdr"),
    )
    .unwrap();
    let mailbox = Mailbox::under(state.path(), "w9");
    let target = DiscoveryTarget {
        mailbox: &mailbox,
        record_id: "rec-1",
        workdir: "/w",
    };

    start_typed_prompt(&ctx, "pickle-1", "TASK", Some(&target));

    let mail = crate::messaging::mail::Mail::under(state.path(), "w9");
    let deadline = std::time::Instant::now() + Duration::from_secs(120);
    while mail.pending().unwrap().is_empty() {
        assert!(std::time::Instant::now() < deadline, "no mail");
        std::thread::sleep(Duration::from_millis(10));
    }
    let asked = mail.open_questions().unwrap();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0].from, "pickle-1");
    assert!(
        asked[0]
            .text
            .contains("BLOCKED: My resumed task did not reach my pane. Reason: "),
        "{asked:?}"
    );
}

#[test]
fn an_undelivered_resume_prompt_is_recorded_and_reported() {
    let fast = fast_timing();
    let wait = crate::messaging::delivery::Readiness {
        timeout: Duration::from_millis(20),
        poll: Duration::from_millis(1),
    };
    let tmp = tempfile::tempdir().unwrap();
    let ledger = ExecutionStore::in_db(tmp.path(), &tmp.path().join(STATE_DB), "/proj");
    ledger
        .start(crate::execution::legacy::Record {
            record_id: "rec-1".into(),
            agent: "opencode".into(),
            tier: "opencode-pickle".into(),
            model: "m".into(),
            role: "pickle-1".into(),
            session_id: Some("ses_1".into()),
            task: "t".into(),
            ..Default::default()
        })
        .unwrap();
    let told = std::cell::RefCell::new(Vec::new());
    let tell = |line: &str| -> Result<()> {
        told.borrow_mut().push(line.to_string());
        Ok(())
    };
    let (ws, worker) = opencode_pane("unknown");

    let typed = type_resumed_prompt(
        &ws,
        Some(&worker),
        "TASK",
        "pickle-1",
        Some((&ledger, "rec-1")),
        &tell,
        &wait,
        &fast,
    );
    assert!(!typed);
    let history = ledger.get("rec-1").unwrap().history;
    let note = history.iter().find(|h| h.event == "note").unwrap();
    assert!(note.text.contains("resumed task not delivered"), "{note:?}");
    assert!(note.text.contains("was not idle"), "{note:?}");
    assert!(ws.calls().iter().all(|c| c.method != "agent_prompt"));
    let told = told.take();
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(
        told[0].starts_with("[pickle-1] BLOCKED: My resumed task did not reach my pane. Reason: "),
        "{told:?}"
    );

    let (ws, worker) = opencode_pane("idle");
    assert!(type_resumed_prompt(
        &ws,
        Some(&worker),
        "TASK",
        "pickle-1",
        None,
        &|line| panic!("told the orchestrator: {line}"),
        &wait,
        &fast
    ));
    assert!(ws
        .calls()
        .iter()
        .any(|c| c.method == "agent_prompt" && c.args == [worker.clone(), "TASK".to_string()]));
}

#[cfg(unix)]
#[test]
fn the_command_to_claim_a_resumed_task_again_quotes_the_role() {
    let told = std::cell::RefCell::new(String::new());
    let tell = |line: &str| -> Result<()> {
        told.replace(line.to_string());
        Ok(())
    };
    let ws = crate::workspace::testing::FakeWorkspace::new();
    let wait = crate::messaging::delivery::Readiness {
        timeout: Duration::from_millis(1),
        poll: Duration::from_millis(1),
    };
    let role = "a $(b) `c` d'e";
    assert!(!type_resumed_prompt(
        &ws,
        None,
        "TASK",
        role,
        None,
        &tell,
        &wait,
        &fast_timing()
    ));
    let told = told.take();
    let command = "horch tell 'a $(b) `c` d'\\''e' \"Run horch ledger claim.\".";
    assert!(told.ends_with(command), "{told}");
}

#[test]
fn launch_marker_carries_the_sessions_dir() {
    let tmp = tempfile::tempdir().unwrap();
    let marker = tmp.path().join(".prime-1.launch-marker");
    let sessions = tmp.path().join("prime/prime-1-x/sessions");
    std::fs::write(&marker, marker_contents(Some(&sessions))).unwrap();
    assert_eq!(marker_sessions_dir(&marker), Some(sessions));
    std::fs::write(&marker, marker_contents(None)).unwrap();
    assert_eq!(marker_sessions_dir(&marker), None);
    assert_eq!(marker_sessions_dir(&tmp.path().join("gone")), None);
}

#[test]
fn a_session_is_looked_for_only_with_the_brief_of_the_spawn() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = RuntimeContext::from_env(
        &crate::runtime::MapEnv::new("/")
            .with("HORCH_STATE_DIR", &tmp.path().to_string_lossy())
            .with("HORCH_HERDR_BIN", "/nonexistent/herdr"),
    )
    .unwrap();
    let mailbox = Mailbox::under(tmp.path(), "w9");
    let mut brief: crate::messaging::brief::Brief = serde_json::from_value(serde_json::json!({
        "role": "opus-1", "teammate": "opus", "agent": "claude", "model": "opus",
        "record_id": "r1", "session_id": "", "resume": false, "project_dir": "/p",
    }))
    .unwrap();
    let digest = mailbox.write_brief(&brief).unwrap();
    ExecutionStore::open_in(&ctx)
        .unwrap()
        .start(crate::execution::legacy::Record {
            record_id: "r1".into(),
            role: "opus-1".into(),
            brief: Some(digest),
            ..Default::default()
        })
        .unwrap();
    discover_now(&ctx, &mailbox, "opus-1", "r1").unwrap();

    brief.workdir = Some("/elsewhere".into());
    mailbox.write_brief(&brief).unwrap();
    let err = discover_now(&ctx, &mailbox, "opus-1", "r1").unwrap_err();
    assert!(err.to_string().contains("is not the one"), "{err:#}");
}

#[test]
fn a_session_is_not_taken_while_the_ledger_cannot_say_whose_it_is() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join("state");
    let ctx = RuntimeContext::from_env(
        &crate::runtime::MapEnv::new(tmp.path())
            .with("HOME", &tmp.path().to_string_lossy())
            .with("HORCH_STATE_DIR", &state.to_string_lossy())
            .with("HORCH_HERDR_BIN", "/nonexistent/herdr"),
    )
    .unwrap();
    let sessions = tmp.path().join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let session = sessions.join("2026-12-28T00-00-00-000Z_s1.jsonl");
    std::fs::write(&session, "{}\n").unwrap();
    let session = session.to_string_lossy().into_owned();
    let ledger = ExecutionStore::open_in(&ctx).unwrap();
    for id in ["r1", "r2"] {
        ledger
            .start(crate::execution::legacy::Record {
                record_id: id.into(),
                ..Default::default()
            })
            .unwrap();
    }
    let herdr = PaneHost::of(&ctx);
    let search = Search {
        ctx: &ctx,
        agent: HarnessKind::Prime,
        herdr: &herdr,
        pane: "",
        ledger: &ledger,
        workdir: Path::new("/w"),
        since: SystemTime::UNIX_EPOCH,
        sessions_dir: Some(&sessions),
    };
    let found = |record_id: &str| discover_once(&search, record_id);
    assert_eq!(found("r1").unwrap(), Some(session.clone()));

    ledger.set_session("r2", &session).unwrap();
    assert_eq!(found("r1").unwrap(), None);

    let newer = crate::taskledger::schema::VERSION + 1;
    let conn = rusqlite::Connection::open(ledger.db()).unwrap();
    for header in ["user_version", "application_id"] {
        conn.pragma_update(None, header, newer).unwrap();
    }
    assert!(found("r1").is_err());
}

#[test]
fn only_the_last_round_says_why_no_session_was_found() {
    let failed = || Err(anyhow::anyhow!("the ledger is busy"));
    let found = |rounds: Vec<Result<Option<String>>>| first_session(rounds.into_iter());

    assert_eq!(found(vec![failed(), Ok(None)]).unwrap(), None);
    assert!(found(vec![Ok(None), failed()]).is_err());
    let session = found(vec![failed(), Ok(Some("s1".into())), failed()]);
    assert_eq!(session.unwrap().as_deref(), Some("s1"));
}
