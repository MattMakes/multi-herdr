use horch_core::clock;
use horch_core::clock::civil::{DateTime, Duration, FixedOffset, NaiveDate, Utc};
use horch_core::execution::legacy::{HistoryEntry, Record};
use horch_core::routing::policy::Policy;
use horch_core::taskledger::runs::Run;
use horch_core::taskledger::tasks::Task;
use horch_core::taskledger::workers::Worker;
use horch_core::telemetry::hooks::{HookEvent, HookHarness, HookKind};
use horch_core::telemetry::journal::summaries::{self, SummaryRecord, SummaryStatus};
use horch_core::telemetry::journal::{
    DayRequest, FleetEntry, IdleClose, JournalDay, JournalInputs, ProgressNote, SummarySource,
};

const ROOT: &str = "/work/Alpha";

fn at(stamp: &str) -> DateTime<Utc> {
    clock::parse(stamp).unwrap()
}

fn now() -> DateTime<Utc> {
    at("2026-12-12T12:00:00Z")
}

fn offset(text: &str) -> FixedOffset {
    horch_core::runtime::tz_offset(text).unwrap()
}

fn date(text: &str) -> NaiveDate {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
}

fn request(day: &str, tz: &str) -> DayRequest {
    DayRequest {
        date: date(day),
        offset: offset(tz),
        project: None,
        now: now(),
        idle: IdleClose::from(&Policy::default()),
    }
}

fn run(id: &str, slug: &str, root: &str) -> Run {
    Run {
        run_id: id.into(),
        project_id: format!("p-{id}"),
        project_root: root.into(),
        slug: slug.into(),
        title: Some(format!("{slug} title")),
        orchestrator_worker_id: None,
        workspace_id: None,
        base_branch: Some("main".into()),
        run_branch: Some(format!("fleet/{slug}")),
        remote: None,
        pr_number: Some(7),
        pr_url: Some("https://example.test/pr/7".into()),
        finish_steps: Vec::new(),
        check_every_s: 600,
        stall_rounds: 3,
        heartbeat_every_s: 60,
        heartbeat_stale_s: 300,
        timer_tolerance_s: 60,
        max_attempts: 3,
        watchdog_pid: None,
        watchdog_started: None,
        watchdog_checkin_at: None,
        watchdog_version: None,
        watchdog_exe: None,
        status: "active".into(),
        origin: "native".into(),
        started_at: "2026-12-01T00:00:00Z".into(),
        ended_at: None,
        auto_spawn_paused: false,
        auto_spawn_paused_reason: None,
        auto_merge: false,
        merge_method: None,
        pr_merged_at: None,
        pr_merge_commit: None,
    }
}

fn task(id: &str, run_id: &str, seq: i64, status: &str, finished: Option<&str>) -> Task {
    Task {
        task_id: id.into(),
        run_id: run_id.into(),
        seq,
        title: format!("task {seq}"),
        task_file: None,
        issue_url: None,
        spec_ref: None,
        primary_persona: Some("opus".into()),
        fallback_persona: None,
        claimable_by: None,
        fallback_reason: None,
        phase: None,
        parallel: true,
        priority: 0,
        wave: None,
        worktree_mode: "worktree".into(),
        land_check: None,
        kind: "work".into(),
        parent_task_id: None,
        status: status.into(),
        attempts: 1,
        held_reason: None,
        attempt_floor: 0,
        current_worker_id: None,
        summary: finished.map(|_| format!("summary of task {seq}")),
        origin: "native".into(),
        created_at: "2026-12-01T00:00:00Z".into(),
        updated_at: "2026-12-01T00:00:00Z".into(),
        finished_at: finished.map(String::from),
        work_kind: None,
        review_mode: None,
        ticket_snapshot: None,
        ticket_sha: None,
        check_none: false,
        skills: Vec::new(),
        category: None,
        worktree_group: None,
        supersedes_task_id: None,
        in_solo_run: false,
    }
}

struct W<'a> {
    id: &'a str,
    run: Option<&'a str>,
    task: Option<&'a str>,
    session: Option<&'a str>,
    status: &'a str,
    started: &'a str,
    ended: Option<&'a str>,
}

fn worker(w: W<'_>) -> Worker {
    Worker {
        worker_id: w.id.into(),
        run_id: w.run.map(String::from),
        kind: "worker".into(),
        persona: Some("opus".into()),
        role: Some(format!("role-{}", w.id)),
        harness: Some("claude".into()),
        model: None,
        effort: None,
        host: None,
        workspace_id: None,
        pane_id: None,
        supervisor_pid: None,
        supervisor_started: None,
        agent_pid: None,
        agent_started: None,
        previous_worker_id: None,
        resumed_from_session: None,
        session_id: w.session.map(String::from),
        transcript_path: None,
        legacy_record_id: Some(format!("rec-{}", w.id)),
        last_checkin_at: None,
        last_progress_at: None,
        last_progress_source: None,
        stall_rounds: 0,
        task_id: w.task.map(String::from),
        attempt: Some(1),
        status: w.status.into(),
        exit_code: None,
        end_reason: None,
        summary: None,
        origin: "native".into(),
        spawned_at: Some(w.started.into()),
        started_at: Some(w.started.into()),
        claimed_at: Some(w.started.into()),
        ended_at: w.ended.map(String::from),
        handoff_path: None,
        target_task_id: None,
        backend: Default::default(),
        controller_worker_id: None,
        brief_path: None,
        requested_persona: None,
        substituted_from: None,
        substitution_reason: None,
        project_root: None,
    }
}

fn hook(session: &str, kind: HookKind, ts: &str) -> HookEvent {
    HookEvent {
        event_id: format!("{session}-{ts}-{kind:?}"),
        ts: ts.into(),
        harness: HookHarness::Claude,
        session_id: session.into(),
        kind,
        project: None,
        model: None,
        tool_name: None,
        tool_error: false,
        prompt_preview: None,
        record_id: None,
        worker_id: None,
        role: None,
    }
}

fn prompt(session: &str, ts: &str, text: &str) -> HookEvent {
    HookEvent {
        prompt_preview: Some(text.into()),
        project: Some(ROOT.into()),
        ..hook(session, HookKind::Prompt, ts)
    }
}

fn tool(session: &str, ts: &str, name: &str) -> HookEvent {
    HookEvent {
        tool_name: Some(name.into()),
        ..hook(session, HookKind::ToolStart, ts)
    }
}

fn entries(day: &JournalDay) -> Vec<&FleetEntry> {
    day.runs.iter().flat_map(|r| r.tasks.iter()).collect()
}

fn task_ids(day: &JournalDay) -> Vec<String> {
    entries(day)
        .iter()
        .filter_map(|e| e.task_id.clone())
        .collect()
}

fn spanning(start: &str, end: &str) -> JournalInputs {
    JournalInputs {
        runs: vec![run("r1", "night", ROOT)],
        tasks: vec![task("t1", "r1", 1, "done", Some(end))],
        workers: vec![worker(W {
            id: "w1",
            run: Some("r1"),
            task: Some("t1"),
            session: Some("s-1"),
            status: "done",
            started: start,
            ended: Some(end),
        })],
        ..JournalInputs::default()
    }
}

#[test]
fn an_entry_across_local_midnight_shows_on_both_local_days_and_no_other() {
    for (tz, start, end, days) in [
        (
            "-07:00",
            "2026-12-11T06:30:00Z",
            "2026-12-11T08:30:00Z",
            ["2026-12-09", "2026-12-10", "2026-12-11", "2026-12-12"],
        ),
        (
            "+09:00",
            "2026-12-10T14:30:00Z",
            "2026-12-10T15:30:00Z",
            ["2026-12-09", "2026-12-10", "2026-12-11", "2026-12-12"],
        ),
    ] {
        let inputs = spanning(start, end);
        let seen: Vec<bool> = days
            .iter()
            .map(|d| !inputs.day(&request(d, tz)).runs.is_empty())
            .collect();
        assert_eq!(seen, [false, true, true, false], "{tz}");
    }
}

#[test]
fn the_day_window_is_local_midnight_to_local_midnight_in_utc() {
    let day = JournalInputs::default().day(&request("2026-12-10", "-07:00"));
    assert_eq!(day.from, "2026-12-10T07:00:00Z");
    assert_eq!(day.to, "2026-12-11T07:00:00Z");
    assert_eq!(day.date, "2026-12-10");
    assert_eq!(day.offset, "-07:00");
}

#[test]
fn a_future_day_is_empty() {
    let inputs = spanning("2026-12-12T11:00:00Z", "2026-12-12T11:30:00Z");
    let mut inputs = inputs;
    inputs
        .hooks
        .push(prompt("op-1", "2026-12-12T11:00:00Z", "hello"));
    let day = inputs.day(&request("2026-12-13", "+00:00"));
    assert!(day.runs.is_empty() && day.standalone.is_empty() && day.operator.is_empty());
}

#[test]
fn a_task_with_3_attempts_is_1_entry_with_every_session_in_time_order() {
    let attempt = |id, session, started, ended, status| {
        worker(W {
            id,
            run: Some("r1"),
            task: Some("t1"),
            session: Some(session),
            status,
            started,
            ended,
        })
    };
    let inputs = JournalInputs {
        runs: vec![run("r1", "retry", ROOT)],
        tasks: vec![task("t1", "r1", 4, "done", Some("2026-12-12T10:00:00Z"))],
        workers: vec![
            attempt(
                "w3",
                "s-c",
                "2026-12-12T09:00:00Z",
                Some("2026-12-12T10:00:00Z"),
                "done",
            ),
            attempt(
                "w1",
                "s-a",
                "2026-12-12T07:00:00Z",
                Some("2026-12-12T07:30:00Z"),
                "stopped",
            ),
            attempt(
                "w2",
                "s-b",
                "2026-12-12T08:00:00Z",
                Some("2026-12-12T08:30:00Z"),
                "incomplete",
            ),
        ],
        ..JournalInputs::default()
    };
    let day = inputs.day(&request("2026-12-12", "+00:00"));
    let all = entries(&day);
    assert_eq!(all.len(), 1);
    let e = all[0];
    assert_eq!(e.task_id.as_deref(), Some("T-4"));
    assert_eq!(e.session_ids, ["s-a", "s-b", "s-c"]);
    assert_eq!(e.started_at.as_deref(), Some("2026-12-12T07:00:00Z"));
    assert_eq!(e.ended_at.as_deref(), Some("2026-12-12T10:00:00Z"));
    assert_eq!(e.role.as_deref(), Some("role-w3"));
    assert_eq!(e.summary.as_deref(), Some("summary of task 4"));
    assert!(!e.in_flight && e.live.is_none());
}

fn live_fleet() -> JournalInputs {
    JournalInputs {
        runs: vec![run("r1", "live", ROOT)],
        tasks: vec![
            task("t1", "r1", 1, "running", None),
            task("t2", "r1", 2, "queued", None),
        ],
        workers: vec![worker(W {
            id: "w1",
            run: Some("r1"),
            task: Some("t1"),
            session: Some("s-live"),
            status: "working",
            started: "2026-12-12T11:00:00Z",
            ended: None,
        })],
        ..JournalInputs::default()
    }
}

#[test]
fn hooks_correlate_by_worker_id_then_record_id_then_session_id() {
    let mut by_worker = tool("s-other", "2026-12-12T11:10:00Z", "Bash");
    by_worker.worker_id = Some("w1".into());
    let mut by_record = tool("s-other2", "2026-12-12T11:20:00Z", "Edit");
    by_record.record_id = Some("rec-w1".into());
    let by_session = tool("s-live", "2026-12-12T11:30:00Z", "Read");
    let stranger = prompt("s-op", "2026-12-12T11:40:00Z", "fix the login page");
    for (hooks, tool_name, sessions, operators) in [
        (
            vec![by_worker.clone()],
            "Bash",
            vec!["s-live", "s-other"],
            0,
        ),
        (
            vec![by_record.clone()],
            "Edit",
            vec!["s-live", "s-other2"],
            0,
        ),
        (vec![by_session.clone()], "Read", vec!["s-live"], 0),
        (
            vec![by_session.clone(), stranger.clone()],
            "Read",
            vec!["s-live"],
            1,
        ),
    ] {
        let inputs = JournalInputs {
            hooks,
            ..live_fleet()
        };
        let day = inputs.day(&request("2026-12-12", "+00:00"));
        let e = entries(&day)[0];
        assert_eq!(e.session_ids, sessions, "{tool_name}");
        let live = e.live.as_ref().unwrap();
        assert_eq!(live.last_tool_name.as_deref(), Some(tool_name));
        assert_eq!(day.operator.len(), operators, "{tool_name}");
    }
}

#[test]
fn a_hint_on_1_event_carries_the_whole_session_to_the_task() {
    let mut hinted = prompt("s-x", "2026-12-12T11:05:00Z", "start");
    hinted.worker_id = Some("w1".into());
    let later = tool("s-x", "2026-12-12T11:50:00Z", "Grep");
    let inputs = JournalInputs {
        hooks: vec![hinted, later],
        ..live_fleet()
    };
    let day = inputs.day(&request("2026-12-12", "+00:00"));
    assert!(day.operator.is_empty());
    let live = entries(&day)[0].live.clone().unwrap();
    assert_eq!(live.last_tool_name.as_deref(), Some("Grep"));
    assert_eq!(live.last_hook_at.as_deref(), Some("2026-12-12T11:50:00Z"));
}

#[test]
fn an_in_flight_task_shows_its_latest_progress_note_and_queued_tasks_are_left_out() {
    let inputs = JournalInputs {
        progress: vec![
            ProgressNote {
                task_id: "t1".into(),
                at: "2026-12-12T11:15:00Z".into(),
                text: "tests written".into(),
            },
            ProgressNote {
                task_id: "t1".into(),
                at: "2026-12-12T11:45:00Z".into(),
                text: "green\nnow refactoring".into(),
            },
        ],
        ..live_fleet()
    };
    let day = inputs.day(&request("2026-12-12", "+00:00"));
    assert_eq!(task_ids(&day), ["T-1"]);
    let e = entries(&day)[0];
    assert!(e.in_flight);
    assert_eq!(e.ended_at, None);
    let live = e.live.as_ref().unwrap();
    assert_eq!(live.progress_line.as_deref(), Some("green now refactoring"));
    assert_eq!(live.last_hook_at, None);
    assert_eq!(live.last_tool_name, None);
    let md = day.markdown();
    assert!(md.contains("in flight"), "{md}");
    assert!(md.contains("last hook -"), "{md}");
    assert!(md.contains("last tool -"), "{md}");
}

#[test]
fn an_in_flight_task_without_progress_shows_its_last_prompt() {
    let mut p = prompt("s-live", "2026-12-12T11:05:00Z", "build the parser");
    p.worker_id = Some("w1".into());
    let inputs = JournalInputs {
        hooks: vec![p],
        ..live_fleet()
    };
    let day = inputs.day(&request("2026-12-12", "+00:00"));
    let live = entries(&day)[0].live.clone().unwrap();
    assert_eq!(live.progress_line.as_deref(), Some("build the parser"));
}

#[test]
fn a_task_with_a_live_worker_is_in_flight_while_queued() {
    let mut inputs = live_fleet();
    inputs.tasks[0].status = "queued".into();
    let day = inputs.day(&request("2026-12-12", "+00:00"));
    assert!(entries(&day)[0].in_flight);
}

#[test]
fn orchestrator_sessions_attach_to_their_run_and_taskless_workers_are_standalone() {
    let mut orch = worker(W {
        id: "o1",
        run: Some("r1"),
        task: None,
        session: Some("s-orch"),
        status: "working",
        started: "2026-12-12T10:00:00Z",
        ended: None,
    });
    orch.kind = "orchestrator".into();
    let mut solo = worker(W {
        id: "solo",
        run: None,
        task: None,
        session: Some("s-solo"),
        status: "done",
        started: "2026-12-12T09:00:00Z",
        ended: Some("2026-12-12T09:40:00Z"),
    });
    solo.summary = Some("cleaned the cache".into());
    let mut inputs = live_fleet();
    inputs.workers.extend([orch, solo]);
    let day = inputs.day(&request("2026-12-12", "+00:00"));
    assert_eq!(day.runs.len(), 1);
    assert_eq!(day.runs[0].orchestrator_session_ids, ["s-orch"]);
    assert_eq!(task_ids(&day), ["T-1"]);
    assert_eq!(day.standalone.len(), 1);
    assert_eq!(day.standalone[0].session_ids, ["s-solo"]);
    assert_eq!(
        day.standalone[0].summary.as_deref(),
        Some("cleaned the cache")
    );
}

#[test]
fn a_session_record_without_a_worker_is_a_standalone_session() {
    let record = Record {
        record_id: "rec-spawn".into(),
        session_id: Some("s-spawn".into()),
        role: "scout".into(),
        agent: "codex".into(),
        status: "done".into(),
        task: "look around".into(),
        created_at: "2026-12-12T08:00:00Z".into(),
        updated_at: "2026-12-12T08:20:00Z".into(),
        finished_at: Some("2026-12-12T08:20:00Z".into()),
        project: Some(ROOT.into()),
        history: vec![HistoryEntry {
            at: "2026-12-12T08:20:00Z".into(),
            event: "done".into(),
            text: "mapped the repo".into(),
        }],
        ..Record::default()
    };
    let mut hint = tool("s-spawn-hook", "2026-12-12T08:10:00Z", "Bash");
    hint.record_id = Some("rec-spawn".into());
    let inputs = JournalInputs {
        records: vec![record],
        hooks: vec![hint],
        ..JournalInputs::default()
    };
    let day = inputs.day(&request("2026-12-12", "+00:00"));
    assert!(day.operator.is_empty());
    let e = &day.standalone[0];
    assert_eq!(e.session_ids, ["s-spawn", "s-spawn-hook"]);
    assert_eq!(e.summary.as_deref(), Some("mapped the repo"));
    assert_eq!(e.harness.as_deref(), Some("codex"));
    assert!(!e.in_flight);
}

#[test]
fn the_project_filter_takes_a_canonical_path_or_a_base_name_in_any_case() {
    let mut inputs = live_fleet();
    inputs.runs.push(run("r2", "other", "/work/Beta"));
    inputs.tasks.push(task("t9", "r2", 9, "running", None));
    inputs.workers.push(worker(W {
        id: "w9",
        run: Some("r2"),
        task: Some("t9"),
        session: Some("s-9"),
        status: "working",
        started: "2026-12-12T11:00:00Z",
        ended: None,
    }));
    inputs
        .hooks
        .push(prompt("s-op", "2026-12-12T11:40:00Z", "alpha work"));
    let mut beta = prompt("s-op-b", "2026-12-12T11:40:00Z", "beta work");
    beta.project = Some("/work/Beta".into());
    inputs.hooks.push(beta);
    for (filter, slugs, operators) in [
        (None, vec!["live", "other"], vec!["s-op", "s-op-b"]),
        (Some("/work/Alpha"), vec!["live"], vec!["s-op"]),
        (Some("alpha"), vec!["live"], vec!["s-op"]),
        (Some("BETA"), vec!["other"], vec!["s-op-b"]),
        (Some("gamma"), vec![], vec![]),
    ] {
        let mut req = request("2026-12-12", "+00:00");
        req.project = filter.map(String::from);
        let day = inputs.day(&req);
        let got: Vec<&str> = day.runs.iter().map(|r| r.slug.as_str()).collect();
        assert_eq!(got, slugs, "{filter:?}");
        let ops: Vec<&str> = day.operator.iter().map(|o| o.session_id.as_str()).collect();
        assert_eq!(ops, operators, "{filter:?}");
        assert_eq!(day.project.as_deref(), filter);
    }
}

fn antigravity(events: &[(HookKind, i64)]) -> JournalInputs {
    let hooks = events
        .iter()
        .map(|(kind, min_ago)| {
            let ts = clock::stamp(now() - Duration::minutes(*min_ago));
            HookEvent {
                harness: HookHarness::Antigravity,
                prompt_preview: (*kind == HookKind::Prompt).then(|| "plan the week".into()),
                ..hook("agy-1", *kind, &ts)
            }
        })
        .collect();
    JournalInputs {
        hooks,
        ..JournalInputs::default()
    }
}

#[test]
fn an_antigravity_session_closes_after_30_min_idle_after_a_turn_end_or_60_min_without() {
    for (events, in_flight) in [
        (vec![(HookKind::Prompt, 40), (HookKind::TurnEnd, 29)], true),
        (vec![(HookKind::Prompt, 40), (HookKind::TurnEnd, 31)], false),
        (vec![(HookKind::Prompt, 59)], true),
        (vec![(HookKind::Prompt, 61)], false),
        (
            vec![(HookKind::Prompt, 50), (HookKind::SessionEnd, 1)],
            false,
        ),
    ] {
        let day = antigravity(&events).day(&request("2026-12-12", "+00:00"));
        let op = &day.operator[0];
        assert_eq!(op.in_flight, in_flight, "{events:?}");
        let last = clock::stamp(now() - Duration::minutes(events.last().unwrap().1));
        let want_end = (!in_flight).then_some(last);
        assert_eq!(op.ended_at, want_end, "{events:?}");
        assert_eq!(op.live.is_some(), in_flight, "{events:?}");
    }
}

#[test]
fn the_idle_thresholds_come_from_policy() {
    let policy = Policy {
        journal_idle_after_turn_min: 10,
        ..Policy::default()
    };
    let mut req = request("2026-12-12", "+00:00");
    req.idle = IdleClose::from(&policy);
    let day = antigravity(&[(HookKind::Prompt, 40), (HookKind::TurnEnd, 15)]).day(&req);
    assert!(!day.operator[0].in_flight);
}

fn operator_with(summary: Option<SummaryRecord>) -> JournalDay {
    let mut first = prompt("op-1", "2026-12-12T09:00:00Z", "rename the\tbilling module");
    first.model = Some("claude-opus".into());
    let inputs = JournalInputs {
        hooks: vec![
            first,
            prompt("op-1", "2026-12-12T09:10:00Z", "second prompt"),
            hook("op-1", HookKind::SessionEnd, "2026-12-12T09:20:00Z"),
        ],
        summaries: summary.into_iter().collect(),
        ..JournalInputs::default()
    };
    inputs.day(&request("2026-12-12", "+00:00"))
}

fn summary(status: SummaryStatus, text: Option<&str>) -> SummaryRecord {
    SummaryRecord {
        session_id: "op-1".into(),
        harness: HookHarness::Claude,
        generated_at: "2026-12-12T09:30:00Z".into(),
        status,
        summary: text.map(String::from),
        error: None,
    }
}

#[test]
fn an_operator_summary_comes_from_the_model_else_the_first_prompt() {
    for (record, text, source) in [
        (
            Some(summary(SummaryStatus::Ok, Some("Renamed billing"))),
            "Renamed billing",
            SummarySource::Model,
        ),
        (
            Some(summary(SummaryStatus::Failed, None)),
            "rename the billing module",
            SummarySource::PromptFallback,
        ),
        (None, "rename the billing module", SummarySource::Pending),
    ] {
        let day = operator_with(record);
        let op = &day.operator[0];
        assert_eq!(op.summary, text);
        assert_eq!(op.summary_source, source);
        assert_eq!(op.started_at, "2026-12-12T09:00:00Z");
        assert_eq!(op.ended_at.as_deref(), Some("2026-12-12T09:20:00Z"));
        assert_eq!(op.model.as_deref(), Some("claude-opus"));
        assert_eq!(op.project.as_deref(), Some(ROOT));
    }
}

#[test]
fn the_markdown_has_the_header_and_3_sections_in_order() {
    let mut inputs = live_fleet();
    inputs
        .hooks
        .push(prompt("op-1", "2026-12-12T11:40:00Z", "ask a question"));
    let mut req = request("2026-12-12", "+09:00");
    req.project = Some("alpha".into());
    let md = inputs.day(&req).markdown();
    let order: Vec<usize> = [
        "# Journal 2026-12-12 (+09:00)",
        "Project: alpha",
        "## In Flight",
        "## Fleet Runs",
        "### live",
        "## Operator Sessions",
    ]
    .iter()
    .map(|h| md.find(h).unwrap_or_else(|| panic!("{h} missing in\n{md}")))
    .collect();
    let mut sorted = order.clone();
    sorted.sort();
    assert_eq!(order, sorted, "{md}");
    assert!(md.contains("T-1"), "{md}");
    assert!(md.contains("ask a question"), "{md}");
    assert!(md.contains("20:00"), "{md}");
}

#[test]
fn the_journal_day_serializes_to_json() {
    let day = operator_with(None);
    let json = serde_json::to_value(&day).unwrap();
    assert_eq!(json["operator"][0]["summary_source"], "pending");
    assert_eq!(json["operator"][0]["harness"], "claude");
    assert_eq!(json["date"], "2026-12-12");
}

#[test]
fn the_summary_store_keeps_the_latest_line_per_session_in_a_private_month_file() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path();
    let mut first = summary(SummaryStatus::Failed, None);
    first.error = Some("timeout".into());
    let mut second = summary(SummaryStatus::Ok, Some("Renamed billing"));
    second.generated_at = "2026-12-12T10:30:00Z".into();
    let mut other = summary(SummaryStatus::Ok, Some("Other"));
    other.session_id = "op-2".into();
    other.generated_at = "2026-11-03T10:00:00Z".into();
    for r in [&second, &first, &other] {
        summaries::append(state, r).unwrap();
    }
    let mut got = summaries::load(state);
    got.sort_by(|a, b| a.session_id.cmp(&b.session_id));
    assert_eq!(got, vec![second, other]);
    let file = horch_core::telemetry::dir(state).join("journal-summaries-2026-12.jsonl");
    assert_eq!(std::fs::read_to_string(&file).unwrap().lines().count(), 2);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[test]
fn the_summary_store_prunes_months_older_than_400_days() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path();
    let mut old = summary(SummaryStatus::Ok, Some("old"));
    old.generated_at = "2025-10-15T00:00:00Z".into();
    let mut kept = summary(SummaryStatus::Ok, Some("kept"));
    kept.session_id = "op-2".into();
    kept.generated_at = "2025-11-20T00:00:00Z".into();
    summaries::append(state, &old).unwrap();
    summaries::append(state, &kept).unwrap();
    assert_eq!(summaries::prune(state, now()).unwrap(), 1);
    assert_eq!(summaries::load(state), vec![kept]);
}

#[test]
fn load_and_load_with_hooks_give_the_same_inputs_for_the_same_hook_events() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state");
    let telemetry = horch_core::telemetry::dir(&state);
    std::fs::create_dir_all(&telemetry).unwrap();
    let events = [
        prompt("s-op", "2026-12-12T10:00:00Z", "fix the login"),
        tool("s-op", "2026-12-12T10:05:00Z", "Bash"),
    ];
    let lines: Vec<String> = events
        .iter()
        .map(|e| serde_json::to_string(e).unwrap())
        .collect();
    std::fs::write(
        telemetry.join("hooks-2026-12.jsonl"),
        lines.join("\n") + "\n",
    )
    .unwrap();
    let env = horch_core::runtime::MapEnv::new(dir.path())
        .with("HOME", &dir.path().join("home").to_string_lossy())
        .with("HORCH_STATE_DIR", &state.to_string_lossy())
        .with(
            "HORCH_LEDGER_DB",
            &dir.path().join("ledger.db").to_string_lossy(),
        );
    let ctx = horch_core::runtime::RuntimeContext::from_env(&env).unwrap();
    let req = request("2026-12-12", "+00:00");
    let from_disk = JournalInputs::load(&ctx, &req).unwrap();
    let given = JournalInputs::load_with_hooks(&ctx, &req, events.to_vec()).unwrap();
    assert_eq!(from_disk.hooks, events.to_vec());
    assert_eq!(given.hooks, from_disk.hooks);
    assert_eq!(given.day(&req), from_disk.day(&req));
    assert_eq!(from_disk.day(&req).operator.len(), 1);
}
