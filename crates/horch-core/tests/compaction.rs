use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use horch_core::clock::civil::{DateTime, Utc};
use horch_core::compaction::job::{run, JobFailure, JobPlan, JobPorts, Step};
use horch_core::compaction::jobfile::{
    self, claim_lost, create_job, start_locked, JobRecord, Started, JOB_FILE, LOG_FILE, LOST_FILE,
    SPAWNED_FILE,
};
use horch_core::compaction::policy::{
    already_asked, asked_at, classify, compact_line, count_compactions, handoff_fresh,
    handoff_path, legacy_handoff_path, legacy_is_newer, should_warn, watch_base, HandoffProblem,
    JobLiveness, RowInputs, RowState,
};
use horch_core::compaction::window::{
    decide, fleet_window, headroom, native_trigger, threshold, OperatorWindow, WindowSource,
    BASE_THRESHOLD,
};
use horch_core::execution::legacy::HistoryEntry;
use horch_core::harness::HarnessKind;
use horch_core::heartbeat::{self, Heartbeat, Liveness, HEARTBEAT_FILE, STALE_AFTER};
use horch_core::runtime::{MapEnv, RuntimeContext};
use horch_core::telemetry::context::{CompactionMark, Reading};
use horch_core::telemetry::readers::Unreadable;

fn at(s: &str) -> DateTime<Utc> {
    horch_core::clock::parse(s).unwrap()
}

fn sys(s: &str) -> SystemTime {
    SystemTime::from(at(s))
}

fn ev(at: &str, event: &str) -> HistoryEntry {
    HistoryEntry {
        at: at.into(),
        event: event.into(),
        text: String::new(),
    }
}

fn mark(at: &str, offset: u64, post: Option<u64>) -> CompactionMark {
    CompactionMark {
        at: at.into(),
        offset,
        trigger: Some("manual".into()),
        pre_tokens: Some(311_225),
        post_tokens: post,
    }
}

fn reading(tokens: Option<u64>) -> Reading {
    Reading {
        tokens,
        provisional: false,
        pending: false,
        window: None,
        model: None,
        last_compaction: None,
        marks: 0,
        marks_at: Vec::new(),
        transcript: PathBuf::from("/t/rollout.jsonl"),
    }
}

fn caps(kind: HarnessKind) -> horch_core::harness::capabilities::CompactionCaps {
    kind.capabilities().compaction
}

#[test]
fn ctx_07_threshold_is_min_of_base_and_eight_tenths() {
    assert_eq!(threshold(300_000, Some(467_000)), 300_000);
    assert_eq!(threshold(300_000, Some(117_000)), 93_600);
    assert_eq!(threshold(300_000, Some(200_000)), 160_000);
    assert_eq!(threshold(300_000, Some(183_616)), 146_892);
}

#[test]
fn ctx_07_unknown_native_uses_base() {
    assert_eq!(threshold(300_000, None), 300_000);
    assert_eq!(threshold(BASE_THRESHOLD, None), BASE_THRESHOLD);
}

#[test]
fn ctx_07_native_trigger_per_rule() {
    let native = |kind: HarnessKind, model: &str, setting, window| {
        native_trigger(caps(kind).trigger, kind.as_str(), model, setting, window)
    };
    let claude = |setting| native(HarnessKind::Claude, "claude-opus-5-5", setting, None);
    assert_eq!(claude(Some(500_000)), Some(467_000));
    assert_eq!(claude(Some(150_000)), Some(117_000));
    assert_eq!(claude(None), Some(967_000));
    assert_eq!(
        native(HarnessKind::Claude, "claude-haiku-4-5", None, None),
        Some(167_000)
    );
    let codex = |limit, window| native(HarnessKind::Codex, "gpt-6.2-sol", limit, window);
    assert_eq!(codex(Some(200_000), Some(258_400)), Some(200_000));
    assert_eq!(codex(None, Some(258_400)), Some(244_800));
    assert_eq!(codex(None, None), None);
    assert_eq!(codex(Some(150_000), None), Some(150_000));
    assert_eq!(
        native(
            HarnessKind::Prime,
            "anthropic/claude-opus-5-5",
            Some(200_000),
            None
        ),
        Some(183_616)
    );
    assert_eq!(native(HarnessKind::Pi, "ollama/qwen3.8", None, None), None);
    assert_eq!(
        native(HarnessKind::OpenCode, "opencode/big-pickle", None, None),
        Some(140_000)
    );
    assert_eq!(
        native(HarnessKind::Prime, "no/such-model", None, None),
        None
    );
    assert_eq!(
        native(HarnessKind::OpenCode, "no/such-model", None, None),
        None
    );
    assert_eq!(native(HarnessKind::Antigravity, "gemini", None, None), None);
    assert_eq!(headroom(117_000, 93_600), 23_400);

    let windows: BTreeMap<String, u64> = [
        ("claude/orchestrator".to_string(), 300_000),
        ("claude/opus".to_string(), 200_000),
    ]
    .into();
    assert_eq!(
        fleet_window(&windows, "claude", "orchestrator", "opus", Some(123_000)),
        Some((123_000, "teammate orchestrator compact_window".into()))
    );
    assert_eq!(
        fleet_window(&windows, "claude", "orchestrator", "opus", None),
        Some((300_000, "context-policy windows claude/orchestrator".into()))
    );
    assert_eq!(
        fleet_window(&windows, "claude", "opus-architect", "opus", None),
        Some((200_000, "context-policy windows claude/opus".into()))
    );
    assert_eq!(
        fleet_window(&windows, "codex", "orchestrator", "opus", None),
        None
    );

    let op = OperatorWindow {
        tokens: Some(500_000),
        detail: "~/.claude/settings.json".into(),
    };
    let d = decide(Some(op), Some((150_000, "fleet".into())));
    assert_eq!(
        (d.tokens, d.source, d.applied),
        (Some(500_000), WindowSource::Operator, false)
    );
    assert_eq!(d.detail, "~/.claude/settings.json");
    let d = decide(
        None,
        Some((150_000, "context-policy windows claude/sonnet".into())),
    );
    assert_eq!(
        (d.tokens, d.source, d.applied),
        (Some(150_000), WindowSource::Fleet, true)
    );
    let d = decide(None, None);
    assert_eq!(
        (d.tokens, d.source, d.applied),
        (None, WindowSource::Harness, false)
    );
    assert_eq!(d.detail, "harness default");
}

#[test]
fn ctx_07_pi_native_trigger_uses_the_configured_window() {
    let home = tempfile::tempdir().unwrap();
    let agent = home.path().join(".pi/agent");
    std::fs::create_dir_all(&agent).unwrap();
    std::fs::write(
        agent.join("models.json"),
        r#"{"providers":{"test":{"models":[{"id":"work","contextWindow":120000}]}}}"#,
    )
    .unwrap();
    std::fs::write(
        agent.join("settings.json"),
        r#"{"defaultProvider":"test","defaultModel":"work","compaction":{"reserveTokens":20000}}"#,
    )
    .unwrap();
    let env = MapEnv::new(home.path()).with("HOME", home.path().to_str().unwrap());
    let ctx = RuntimeContext::from_env(&env).unwrap();
    let pi = HarnessKind::Pi.adapter();
    let model = pi.resolve_default_model(&ctx).unwrap();
    let spec = pi.model_context_spec(&ctx, &model).unwrap();
    assert_eq!(model, "test/work");
    assert_eq!(spec.native_trigger, 100_000);
}

type RowCase = (
    String,
    Result<Reading, Unreadable>,
    Vec<HistoryEntry>,
    JobLiveness,
    RowState,
);

fn row_cases() -> Vec<RowCase> {
    let over = || Ok(reading(Some(311_225)));
    let asked = || vec![ev("2026-09-20T10:06:00Z", "compact-requested")];
    let pending = Reading {
        pending: true,
        tokens: Some(18_207),
        provisional: true,
        ..reading(None)
    };
    let lost = || JobLiveness::Lost {
        step: "wait-marker".into(),
    };
    vec![
        (
            "over, asked".into(),
            over(),
            asked(),
            JobLiveness::None,
            RowState::Requested,
        ),
        (
            "over, not asked".into(),
            over(),
            vec![],
            JobLiveness::None,
            RowState::Over,
        ),
        (
            "1 token".into(),
            Ok(reading(Some(1))),
            vec![],
            JobLiveness::None,
            RowState::Ok,
        ),
        (
            "job live".into(),
            over(),
            vec![],
            JobLiveness::Live,
            RowState::Compacting,
        ),
        (
            "pending".into(),
            Ok(pending),
            vec![],
            JobLiveness::None,
            RowState::Pending,
        ),
        (
            "no session".into(),
            Err(Unreadable::NoSessionId),
            vec![],
            JobLiveness::None,
            RowState::NoSession,
        ),
        (
            "not read".into(),
            Err(Unreadable::NotRead("slice 2".into())),
            vec![],
            JobLiveness::None,
            RowState::NotRead,
        ),
        (
            "no transcript".into(),
            Err(Unreadable::NoTranscript("/x".into())),
            vec![],
            JobLiveness::None,
            RowState::NoTranscript,
        ),
        (
            "failed".into(),
            Err(Unreadable::Failed("bad".into())),
            vec![],
            JobLiveness::None,
            RowState::Unknown,
        ),
        (
            "no tokens".into(),
            Ok(reading(None)),
            vec![],
            JobLiveness::None,
            RowState::Unknown,
        ),
        (
            "job lost".into(),
            over(),
            vec![],
            lost(),
            RowState::CompactLost,
        ),
        (
            "job lost, unreadable".into(),
            Err(Unreadable::NoTranscript("/x".into())),
            vec![],
            lost(),
            RowState::CompactLost,
        ),
    ]
}

#[test]
fn ctx_11_requested_state_after_ask() {
    for (name, reading, history, job, want) in row_cases() {
        let i = RowInputs {
            reading: reading.as_ref(),
            threshold: 300_000,
            history: &history,
            job: &job,
            now: at("2026-09-20T10:10:00Z"),
        };
        assert_eq!(classify(&i), want, "{name}");
    }
    assert_eq!(RowState::CompactLost.as_str(), "compact-lost");
    assert_eq!(RowState::NoTranscript.as_str(), "no-transcript");
}

#[test]
fn ctx_10_should_warn_is_classify_over() {
    let mut warned = 0;
    for (name, reading, history, job, _) in row_cases() {
        let i = RowInputs {
            reading: reading.as_ref(),
            threshold: 300_000,
            history: &history,
            job: &job,
            now: at("2026-09-20T10:10:00Z"),
        };
        assert_eq!(should_warn(&i), classify(&i) == RowState::Over, "{name}");
        warned += usize::from(should_warn(&i));
    }
    assert_eq!(warned, 1, "only the over, not asked row warns");
    assert_eq!(watch_base(None), BASE_THRESHOLD);
    assert_eq!(watch_base(Some(120_000)), 120_000);
}

#[test]
fn ctx_10_rule_a_cycle_starts_at_newest_compaction() {
    let m = mark("2026-09-20T10:05:00.000Z", 900, Some(18_207));
    let warned = ev("2026-09-20T10:00:00Z", "context-warned");
    assert!(!already_asked(std::slice::from_ref(&warned), Some(&m)));
    assert!(already_asked(std::slice::from_ref(&warned), None));
    let asked = ev("2026-09-20T10:06:00Z", "compact-requested");
    assert!(already_asked(&[warned.clone(), asked.clone()], Some(&m)));
    let same = ev("2026-09-20T10:05:00Z", "compact-requested");
    assert!(
        already_asked(&[same], Some(&m)),
        "at the cycle start counts"
    );
    let compacted = ev("2026-09-20T10:10:00Z", "compacted");
    assert!(!already_asked(
        &[warned.clone(), asked.clone(), compacted.clone()],
        Some(&m)
    ));
    assert!(!already_asked(&[asked, compacted.clone()], None));
    let later = ev("2026-09-20T10:11:00.000Z", "context-warned");
    assert!(already_asked(&[compacted, later], Some(&m)));
    assert!(!already_asked(
        &[ev("2026-09-20T10:06:00Z", "note")],
        Some(&m)
    ));
}

fn marks_at(at: &[&str]) -> Vec<String> {
    at.iter().map(|s| s.to_string()).collect()
}

#[test]
fn ctx_25_counts_native_and_horch_compactions() {
    let marks = marks_at(&["2026-09-20T09:00:00Z", "2026-09-20T10:05:00Z"]);
    let history = vec![
        ev("2026-09-20T10:04:00Z", "compact-requested"),
        ev("2026-09-20T10:06:00Z", "compacted"),
    ];
    assert_eq!(count_compactions(&marks, &history), (1, 1));

    assert_eq!(count_compactions(&[], &history), (0, 0));

    let mark = marks_at(&["2026-09-20T10:00:00Z"]);
    for (event_at, want) in [
        ("2026-09-20T10:00:00Z", (0, 1)),
        ("2026-09-20T10:15:00Z", (0, 1)),
        ("2026-09-20T10:15:01Z", (1, 0)),
        ("2026-09-20T09:59:59Z", (1, 0)),
    ] {
        let history = vec![ev(event_at, "compacted")];
        assert_eq!(count_compactions(&mark, &history), want, "{event_at}");
    }

    let close = marks_at(&["2026-09-20T10:00:00Z", "2026-09-20T10:01:00Z"]);
    let one = vec![ev("2026-09-20T10:02:00Z", "compacted")];
    assert_eq!(count_compactions(&close, &one), (1, 1));
    let two = vec![
        ev("2026-09-20T10:02:00Z", "compacted"),
        ev("2026-09-20T10:03:00Z", "compacted"),
    ];
    assert_eq!(count_compactions(&close, &two), (0, 2));

    let other = vec![
        ev("2026-09-20T10:01:00Z", "compact-failed"),
        ev("2026-09-20T10:01:00Z", "context-warned"),
    ];
    assert_eq!(count_compactions(&mark, &other), (1, 0));
    let offset = marks_at(&["2026-09-20T12:00:00+02:00"]);
    let utc = vec![ev("2026-09-20T10:05:00.000Z", "compacted")];
    assert_eq!(count_compactions(&offset, &utc), (0, 1));

    let bad = marks_at(&[""]);
    assert_eq!(count_compactions(&bad, &utc), (1, 0));
}

#[test]
fn ctx_12_handoff_path_per_role_is_distinct() {
    let root = Path::new("/state");
    let at = |ws: &str, role: &str| handoff_path(root, ws, role);
    assert_eq!(
        at("w1", "sonnet-1"),
        Path::new("/state/handoffs/w1/sonnet-1-whats-next.md")
    );
    assert_eq!(
        at("w1", "orchestrator"),
        Path::new("/state/handoffs/w1/orchestrator-whats-next.md")
    );
    assert_ne!(at("w1", "sonnet-1"), at("w1", "sonnet-2"));
    assert_ne!(at("w1", "sonnet-1"), at("w2", "sonnet-1"));
    assert_eq!(
        at("w1", "a/b"),
        Path::new("/state/handoffs/w1/a-b-whats-next.md")
    );
    assert_eq!(
        at("w1", "x y.z_1"),
        Path::new("/state/handoffs/w1/x-y.z_1-whats-next.md")
    );
}

#[test]
fn fu_a16_the_workspace_is_made_safe_and_falls_back_to_none() {
    let root = Path::new("/state");
    for (ws, dir) in [
        ("", "none"),
        ("  ", "none"),
        ("..", "none"),
        ("a/../b", "a-..-b"),
        ("w:1", "w-1"),
    ] {
        assert_eq!(
            handoff_path(root, ws, "s-1"),
            root.join("handoffs").join(dir).join("s-1-whats-next.md"),
            "{ws:?}"
        );
    }
}

#[test]
fn fu_a17_the_legacy_path_stays_under_the_workdir() {
    assert_eq!(
        legacy_handoff_path(Path::new("/w"), "a/b"),
        Path::new("/w/ai_docs/handoffs/a-b-whats-next.md")
    );
}

#[test]
fn fu_a17_the_newer_file_wins_and_a_missing_legacy_never_does() {
    let t = |s| Some(sys(s));
    let (old, new) = ("2026-10-06T10:00:00Z", "2026-10-06T10:01:00Z");
    assert!(!legacy_is_newer(None, None));
    assert!(!legacy_is_newer(t(old), None));
    assert!(legacy_is_newer(None, t(old)));
    assert!(legacy_is_newer(t(old), t(new)));
    assert!(!legacy_is_newer(t(new), t(old)));
    assert!(!legacy_is_newer(t(old), t(old)));
}

#[test]
fn ctx_14_handoff_freshness_rule() {
    let now = sys("2026-10-06T11:00:00Z");
    assert_eq!(handoff_fresh(None, None, now), Err(HandoffProblem::Missing));
    assert_eq!(
        handoff_fresh(Some(sys("2026-10-06T10:01:00Z")), None, now),
        Ok(())
    );
    assert_eq!(
        handoff_fresh(Some(sys("2026-10-06T09:59:00Z")), None, now),
        Err(HandoffProblem::Stale { minutes: 61 })
    );
    let asked = Some(sys("2026-10-06T10:00:00Z"));
    let later = sys("2026-10-06T12:01:00Z");
    assert_eq!(
        handoff_fresh(Some(sys("2026-10-06T10:01:00Z")), asked, later),
        Ok(())
    );
    assert_eq!(
        handoff_fresh(Some(sys("2026-10-06T09:59:00Z")), asked, now),
        Err(HandoffProblem::BeforeAsk {
            asked_at: "2026-10-06T10:00:00Z".into()
        })
    );
    assert_eq!(
        handoff_fresh(None, asked, now),
        Err(HandoffProblem::Missing)
    );
    let history = [
        ev("2026-10-06T09:00:00Z", "compact-requested"),
        ev("2026-10-06T10:00:00.000Z", "context-warned"),
        ev("2026-10-06T10:30:00Z", "note"),
    ];
    assert_eq!(asked_at(&history), asked);
    assert_eq!(asked_at(&history[2..]), None);
}

#[test]
fn ctx_20_compact_line_has_keep_list_only_where_accepted() {
    assert_eq!(
        compact_line(caps(HarnessKind::Claude), "keep X"),
        Some("/compact keep X".into())
    );
    assert_eq!(
        compact_line(caps(HarnessKind::Codex), "keep X"),
        Some("/compact".into())
    );
    assert_eq!(compact_line(caps(HarnessKind::Antigravity), "keep X"), None);
    assert_eq!(compact_line(caps(HarnessKind::None), "keep X"), None);
    assert_eq!(
        compact_line(caps(HarnessKind::Claude), "keep X\nthen Y"),
        None,
        "a second line would be typed as a prompt"
    );
}

const OLD_MARK: u64 = 100;
const NEW_MARK: u64 = 5_000;
const FAILED: &str =
    "[horch] BLOCKED: compaction of sonnet-1 failed at step {step}: {reason}. log /s/job.log";
const REPORTED: &str = "[horch] NOTE: sonnet-1 compacted. {pre} -> {post} tokens.";

struct Fake {
    statuses: RefCell<VecDeque<&'static str>>,
    marker_after: Option<usize>,
    post: Option<u64>,
    mark_post: Option<u64>,
    clock: Cell<Duration>,
    trace: RefCell<Vec<String>>,
    sends: RefCell<Vec<String>>,
    events: RefCell<Vec<(String, String)>>,
    reports: RefCell<Vec<String>>,
    scrollback: String,
    pane_line: Option<(usize, &'static str)>,
    pane_reads: Cell<usize>,
    marker_at: Option<Duration>,
    native: bool,
    plan_pane: bool,
    restore_error: Option<&'static str>,
    closed: bool,
    refused_resumes: Cell<usize>,
}

const GONE: &str = "gone";
const JOB_MUST_END_BY: Duration = Duration::from_secs(6 * 60 * 60);

impl Fake {
    fn new(statuses: &[&'static str], marker_after: Option<usize>) -> Fake {
        Fake {
            statuses: RefCell::new(statuses.iter().copied().collect()),
            marker_after,
            post: Some(18_207),
            mark_post: Some(18_207),
            clock: Cell::new(Duration::ZERO),
            trace: RefCell::default(),
            sends: RefCell::default(),
            events: RefCell::default(),
            reports: RefCell::default(),
            scrollback: String::new(),
            pane_line: None,
            pane_reads: Cell::new(0),
            marker_at: None,
            native: false,
            plan_pane: false,
            restore_error: None,
            closed: false,
            refused_resumes: Cell::new(0),
        }
    }

    fn marker_seen(&self) -> bool {
        self.marker_after
            .is_some_and(|n| self.sends.borrow().len() >= n)
            || self.marker_at.is_some_and(|at| self.clock.get() >= at)
    }
}

impl JobPorts for Fake {
    fn pane_status(&self) -> anyhow::Result<Option<String>> {
        let mut q = self.statuses.borrow_mut();
        let s = if q.len() > 1 {
            q.pop_front().unwrap()
        } else {
            q.front().copied().unwrap_or("idle")
        };
        self.trace.borrow_mut().push(format!("status {s}"));
        anyhow::ensure!(s != GONE, "no such pane");
        Ok(Some(s.into()))
    }

    fn pane_ended(&self) -> bool {
        self.closed && self.statuses.borrow().front() == Some(&GONE)
    }

    fn native_compaction(&self) -> Option<CompactionMark> {
        (self.native && self.marker_seen()).then(|| mark("2026-09-20T10:05:00Z", NEW_MARK, None))
    }

    fn restore_mode(&self) -> Option<anyhow::Result<()>> {
        self.plan_pane.then(|| {
            self.trace.borrow_mut().push("restore-mode".into());
            self.restore_error
                .map_or(Ok(()), |e| Err(anyhow::anyhow!(e)))
        })
    }

    fn send(&self, line: &str) -> anyhow::Result<()> {
        let refused = self.refused_resumes.get();
        if line.starts_with("Resume") && refused > 0 {
            self.refused_resumes.set(refused - 1);
            anyhow::bail!("the server is busy");
        }
        self.trace.borrow_mut().push(format!("send {line}"));
        self.sends.borrow_mut().push(line.into());
        Ok(())
    }

    fn reading(&self) -> Result<Reading, Unreadable> {
        let old = mark("2026-09-20T09:00:00Z", OLD_MARK, Some(9_000));
        if !self.marker_seen() {
            return Ok(Reading {
                last_compaction: Some(old),
                marks: 1,
                ..reading(Some(311_225))
            });
        }
        self.trace.borrow_mut().push("marker".into());
        Ok(Reading {
            pending: self.post.is_none(),
            last_compaction: Some(mark("2026-09-20T10:05:00Z", NEW_MARK, self.mark_post)),
            marks: 2,
            ..reading(self.post)
        })
    }

    fn pane_text(&self) -> anyhow::Result<String> {
        self.pane_reads.set(self.pane_reads.get() + 1);
        let mut text = self.scrollback.clone();
        let sends = compact_sends(self);
        if let Some((after, line)) = self.pane_line {
            for _ in after..=sends {
                text.push_str(line);
                text.push('\n');
            }
        }
        Ok(text)
    }

    fn record_event(&self, event: &str, text: &str) -> anyhow::Result<()> {
        self.events.borrow_mut().push((event.into(), text.into()));
        Ok(())
    }

    fn report(&self, line: &str) -> anyhow::Result<()> {
        self.reports.borrow_mut().push(line.into());
        Ok(())
    }

    fn log(&self, _step: Step, _text: &str) {}

    fn sleep(&self, d: Duration) {
        self.clock.set(self.clock.get() + d);
        assert!(self.clock.get() < JOB_MUST_END_BY, "the job does not end");
    }

    fn elapsed(&self) -> Duration {
        self.clock.get()
    }
}

fn plan(max_sends: u8) -> JobPlan {
    JobPlan {
        compact_line: "/compact keep X".into(),
        max_sends,
        resume_line: "Resume from ai_docs/handoffs/sonnet-1-whats-next.md".into(),
        reported_tmpl: REPORTED.into(),
        failed_tmpl: FAILED.into(),
        handoff: "ai_docs/handoffs/sonnet-1-whats-next.md".into(),
        role: "sonnet-1".into(),
        harness: "pi".into(),
        failure_lines: caps(HarnessKind::Pi)
            .failure_lines
            .iter()
            .map(|s| s.to_string())
            .collect(),
        log_path: "/s/job.log".into(),
        poll: Duration::from_secs(2),
        idle_polls: 2,
        idle_timeout: Duration::from_secs(1800),
        resend_after: Duration::from_secs(30),
        marker_timeout: Duration::from_secs(600),
        settle_timeout: Duration::from_secs(600),
        reading_timeout: Duration::from_secs(180),
    }
}

fn compact_sends(f: &Fake) -> usize {
    f.sends
        .borrow()
        .iter()
        .filter(|s| s.starts_with("/compact"))
        .count()
}

#[test]
fn ctx_13_job_waits_for_two_idle_polls() {
    let f = Fake::new(&["working", "idle", "working", "idle", "idle"], Some(1));
    run(&f, &plan(1)).unwrap();
    let trace = f.trace.borrow();
    let first_send = trace.iter().position(|t| t.starts_with("send")).unwrap();
    let polls = trace[..first_send]
        .iter()
        .filter(|t| t.starts_with("status"))
        .count();
    assert_eq!(polls, 5, "the send follows the 5th poll: {trace:?}");
    assert_eq!(compact_sends(&f), 1);
}

#[test]
fn ctx_13_job_confirms_by_marker_then_types_resume() {
    let f = Fake::new(&["idle"], Some(1));
    let done = run(&f, &plan(1)).unwrap();
    assert_eq!(done.mark.offset, NEW_MARK);
    let trace = f.trace.borrow();
    let resume = trace
        .iter()
        .position(|t| t.starts_with("send Resume"))
        .unwrap();
    let marker = trace.iter().position(|t| t == "marker").unwrap();
    assert!(marker < resume, "{trace:?}");
    assert_eq!(
        trace[marker + 1..resume],
        ["status idle".to_string(), "status idle".to_string()],
        "2 idle polls between the marker and the resume"
    );
    assert_eq!(f.sends.borrow().len(), 2, "the compact line and the resume");
}

#[test]
fn ctx_13_codex_resends_at_most_three_times() {
    let f = Fake::new(&["idle"], None);
    let err = run(&f, &plan(3)).unwrap_err();
    assert_eq!(compact_sends(&f), 3);
    assert_eq!(
        err,
        JobFailure {
            step: Step::WaitMarker,
            reason: "no compaction marker after 3 sends".into()
        }
    );
}

#[test]
fn ctx_13_claude_gets_one_send() {
    let f = Fake::new(&["idle"], None);
    let err = run(&f, &plan(1)).unwrap_err();
    assert_eq!(compact_sends(&f), 1);
    assert_eq!(err.step, Step::WaitMarker);
    assert_eq!(err.reason, "no compaction marker after 1 sends");
    assert!(f.elapsed() >= Duration::from_secs(600), "{:?}", f.elapsed());
    assert!(f.elapsed() < Duration::from_secs(610), "{:?}", f.elapsed());
}

#[test]
fn ctx_15_idle_timeout_fails_with_step_and_reason() {
    let f = Fake::new(&["working"], Some(1));
    let err = run(&f, &plan(1)).unwrap_err();
    assert_eq!(
        err,
        JobFailure {
            step: Step::WaitIdle,
            reason: "no idle status in 1800 s".into()
        }
    );
    assert!(f.sends.borrow().is_empty());
}

#[test]
fn ctx_15_failure_reports_blocked_line_and_event() {
    let f = Fake::new(&["working"], Some(1));
    run(&f, &plan(1)).unwrap_err();
    assert_eq!(
        *f.events.borrow(),
        [(
            "compact-failed".to_string(),
            "step wait-idle: no idle status in 1800 s".to_string()
        )]
    );
    assert_eq!(
        *f.reports.borrow(),
        [
            "[horch] BLOCKED: compaction of sonnet-1 failed at step wait-idle: \
          no idle status in 1800 s. log /s/job.log"
                .to_string()
        ]
    );
}

#[test]
fn ctx_22_job_records_compacted_with_exact_text() {
    let f = Fake::new(&["idle"], Some(1));
    let done = run(&f, &plan(1)).unwrap();
    assert_eq!((done.pre, done.post), (Some(311_225), Some(18_207)));
    assert_eq!(
        *f.events.borrow(),
        [(
            "compacted".to_string(),
            "311225 -> 18207 tokens; handoff ai_docs/handoffs/sonnet-1-whats-next.md".to_string()
        )]
    );

    let mut f = Fake::new(&["idle"], Some(1));
    f.post = None;
    f.mark_post = None;
    let done = run(&f, &plan(1)).unwrap();
    assert_eq!(done.post, None);
    assert_eq!(
        f.events.borrow()[0].1,
        "311225 -> unknown tokens; handoff ai_docs/handoffs/sonnet-1-whats-next.md"
    );
}

#[test]
fn ctx_23_job_reports_success_once() {
    let f = Fake::new(&["idle"], Some(1));
    run(&f, &plan(1)).unwrap();
    assert_eq!(
        *f.reports.borrow(),
        ["[horch] NOTE: sonnet-1 compacted. 311225 -> 18207 tokens.".to_string()]
    );
}

fn statuses(runs: &[(&'static str, usize)]) -> Vec<&'static str> {
    runs.iter()
        .flat_map(|&(status, polls)| std::iter::repeat_n(status, polls))
        .collect()
}

const PAST_SETTLE: usize = 400;
const PAST_IDLE: usize = 1_000;

fn assert_counted_complete(f: &Fake, event: &str) {
    assert_eq!(
        *f.events.borrow(),
        [(
            event.to_string(),
            "311225 -> 18207 tokens; handoff ai_docs/handoffs/sonnet-1-whats-next.md".to_string()
        )]
    );
    assert_eq!(
        *f.reports.borrow(),
        ["[horch] NOTE: sonnet-1 compacted. 311225 -> 18207 tokens.".to_string()]
    );
}

fn assert_resumed_at_a_stop(f: &Fake) {
    let trace = f.trace.borrow();
    let resume = trace
        .iter()
        .position(|t| t.starts_with("send Resume"))
        .unwrap();
    let before: Vec<&str> = trace[..resume]
        .iter()
        .map(String::as_str)
        .filter(|t| t.starts_with("status") || *t == "restore-mode")
        .collect();
    assert_eq!(
        before[before.len() - 3..],
        ["status idle", "status idle", "restore-mode"],
        "the mode and the resume line wait for the next stop"
    );
}

#[test]
fn ctx_13_worker_busy_past_the_settle_limit_is_not_a_failure() {
    for busy in ["working", "blocked"] {
        let runs = [("idle", 2), (busy, PAST_SETTLE), ("idle", 2)];
        let mut f = Fake::new(&statuses(&runs), Some(1));
        f.plan_pane = true;
        run(&f, &plan(1)).unwrap();
        assert_counted_complete(&f, "compacted");
        assert_resumed_at_a_stop(&f);
        assert_eq!(f.sends.borrow().len(), 2, "no text into the busy turn");
    }
}

#[test]
fn ctx_13_pane_closed_after_the_busy_turn_counts_as_complete() {
    let mut f = Fake::new(
        &statuses(&[("idle", 2), ("working", 3), (GONE, 1)]),
        Some(1),
    );
    f.plan_pane = true;
    f.closed = true;
    run(&f, &plan(1)).unwrap();
    assert_counted_complete(&f, "compacted");
    assert_eq!(*f.sends.borrow(), ["/compact keep X"]);
    assert!(!f.trace.borrow().iter().any(|t| t == "restore-mode"));
}

#[test]
fn ctx_13_pane_with_no_work_after_the_marker_still_fails() {
    for after in [&[("unknown", 1)][..], &[(GONE, 1)]] {
        let runs = [&[("idle", 2)][..], after].concat();
        let f = Fake::new(&statuses(&runs), Some(1));
        let err = run(&f, &plan(1)).unwrap_err();
        assert_eq!(err.step, Step::WaitIdleAfter, "{after:?}");
        assert_eq!(err.reason, "no idle status in 600 s", "{after:?}");
        assert_eq!(*f.sends.borrow(), ["/compact keep X"], "{after:?}");
    }
}

#[test]
fn ctx_13_native_compaction_of_a_worker_busy_past_the_idle_limit_completes() {
    let runs = [("working", PAST_IDLE), ("idle", 2)];
    let mut f = Fake::new(&statuses(&runs), None);
    f.native = true;
    f.marker_at = Some(Duration::ZERO);
    run(&f, &plan(1)).unwrap();
    assert_counted_complete(&f, "compact-resumed");
    assert_eq!(
        *f.sends.borrow(),
        ["Resume from ai_docs/handoffs/sonnet-1-whats-next.md"]
    );
}

#[test]
fn ctx_13_marker_seen_while_waiting_to_resend_stops_the_resend() {
    for busy_polls in [20, PAST_IDLE] {
        let runs = [("idle", 17), ("working", busy_polls), ("idle", 2)];
        let mut f = Fake::new(&statuses(&runs), None);
        f.marker_at = Some(Duration::from_secs(34));
        run(&f, &plan(3)).unwrap();
        assert_counted_complete(&f, "compacted");
        assert_eq!(compact_sends(&f), 1, "{busy_polls}: no second /compact");
    }
}

#[test]
fn a_native_compaction_in_the_first_wait_is_no_proof_of_the_line_of_horch() {
    let mut f = Fake::new(&statuses(&[("working", 5), ("idle", 1)]), None);
    f.marker_at = Some(Duration::from_secs(6));
    let err = run(&f, &plan(1)).unwrap_err();
    assert_eq!(err.step, Step::WaitMarker);
    assert_eq!(err.reason, "no compaction marker after 1 sends");
    assert_eq!(*f.sends.borrow(), ["/compact keep X"]);
}

#[test]
fn a_line_sent_again_after_a_long_busy_turn_gets_the_full_marker_wait() {
    let mut f = Fake::new(
        &statuses(&[("idle", 2), ("working", 350), ("idle", 1)]),
        None,
    );
    f.marker_at = Some(Duration::from_secs(750));
    run(&f, &plan(2)).unwrap();
    assert_eq!(compact_sends(&f), 2);
    assert_counted_complete(&f, "compacted");
}

fn restores(f: &Fake) -> usize {
    f.trace
        .borrow()
        .iter()
        .filter(|t| *t == "restore-mode")
        .count()
}

#[test]
fn a_plan_pane_goes_back_to_its_launch_mode_when_the_job_fails() {
    let after_the_marker = statuses(&[("idle", 2), ("unknown", 1)]);
    for (shown, marker_after, step) in [
        (&["working"][..], None, Step::WaitIdle),
        (&["idle"][..], None, Step::WaitMarker),
        (&after_the_marker[..], Some(1), Step::WaitIdleAfter),
    ] {
        let mut f = Fake::new(shown, marker_after);
        f.plan_pane = true;
        assert_eq!(run(&f, &plan(1)).unwrap_err().step, step);
        assert_eq!(restores(&f), 1, "{step}");
    }
}

#[test]
fn a_backend_that_refuses_the_resume_line_twice_still_gets_it_typed() {
    let f = Fake::new(&["idle"], Some(1));
    f.refused_resumes.set(2);
    run(&f, &plan(1)).unwrap();
    assert_counted_complete(&f, "compacted");
    assert_eq!(
        *f.sends.borrow(),
        [
            "/compact keep X",
            "Resume from ai_docs/handoffs/sonnet-1-whats-next.md"
        ]
    );
}

const NO_RESUME_LINE: &str = " The session is compacted and got no resume line. \
     Tell sonnet-1 to read ai_docs/handoffs/sonnet-1-whats-next.md and to continue.";

#[test]
fn a_job_that_never_types_the_resume_line_tells_the_orchestrator_to_do_it() {
    let refused = Fake::new(&["idle"], Some(1));
    refused.refused_resumes.set(3);
    let no_prompt = Fake::new(&statuses(&[("idle", 2), ("unknown", 1)]), Some(1));
    for (f, step) in [(refused, Step::Resume), (no_prompt, Step::WaitIdleAfter)] {
        assert_eq!(run(&f, &plan(1)).unwrap_err().step, step);
        let reports = f.reports.borrow();
        assert_eq!(reports.len(), 1);
        assert!(reports[0].ends_with(NO_RESUME_LINE), "{reports:?}");
    }
}

#[test]
fn a_job_that_fails_before_the_compaction_asks_for_no_resume_line() {
    let f = Fake::new(&["idle"], None);
    run(&f, &plan(1)).unwrap_err();
    assert!(!f.reports.borrow()[0].contains("resume line"));
}

#[test]
fn a_worker_that_works_after_the_marker_and_shows_no_stop_is_a_complete_compaction() {
    for (after, ends_by_s) in [("working", 1_810), ("unknown", 620), (GONE, 620)] {
        let runs = [("idle", 2), ("working", 3), (after, 1)];
        let mut f = Fake::new(&statuses(&runs), Some(1));
        f.plan_pane = true;
        run(&f, &plan(1)).unwrap();
        assert_counted_complete(&f, "compacted");
        assert_eq!(*f.sends.borrow(), ["/compact keep X"], "{after}");
        assert_eq!(restores(&f), 1, "{after}: the plan pane is not forgotten");
        assert!(f.elapsed() < Duration::from_secs(ends_by_s), "{after}");
    }
}

#[test]
fn a_failed_job_says_that_the_pane_keeps_its_write_mode() {
    let mut f = Fake::new(&["working"], None);
    f.plan_pane = true;
    f.restore_error = Some("switching back to plan: the pane is not at its prompt");
    run(&f, &plan(1)).unwrap_err();
    let reason = "no idle status in 1800 s; the pane is not back in its launch mode: \
                  switching back to plan: the pane is not at its prompt";
    assert_eq!(f.events.borrow()[0].1, format!("step wait-idle: {reason}"));
    assert!(f.reports.borrow()[0].contains(reason));
}

const PI_FAILURE: &str = "  Error: Compaction failed: Nothing to compact (session too small)";
const CODEX_BUSY: &str = "  '/compact' is disabled while a task is in progress.";

#[test]
fn ctx_13_harness_failure_line_stops_the_job_within_one_poll() {
    let mut f = Fake::new(&["idle"], None);
    f.pane_line = Some((1, PI_FAILURE));
    let err = run(&f, &plan(1)).unwrap_err();
    assert_eq!(compact_sends(&f), 1, "no second send");
    let line = PI_FAILURE.trim();
    assert_eq!(
        err,
        JobFailure {
            step: Step::WaitMarker,
            reason: format!("pi said \"{line}\""),
        }
    );
    assert!(f.elapsed() <= Duration::from_secs(4), "{:?}", f.elapsed());
    assert_eq!(
        *f.events.borrow(),
        [(
            "compact-failed".to_string(),
            format!("step wait-marker: pi said \"{line}\"")
        )]
    );
    assert_eq!(
        *f.reports.borrow(),
        [format!(
            "[horch] BLOCKED: compaction of sonnet-1 failed at step wait-marker: \
             pi said \"{line}\". log /s/job.log"
        )]
    );
}

#[test]
fn ctx_13_failure_line_in_old_scrollback_does_not_stop_the_job() {
    let mut f = Fake::new(&["idle"], Some(1));
    f.scrollback = format!("{PI_FAILURE}\n> /compact\n");
    let done = run(&f, &plan(1)).unwrap();
    assert_eq!(done.mark.offset, NEW_MARK);

    let mut f = Fake::new(&["idle"], None);
    f.scrollback = format!("{PI_FAILURE}\n");
    let err = run(&f, &plan(1)).unwrap_err();
    assert_eq!(err.reason, "no compaction marker after 1 sends");
    assert!(f.pane_reads.get() > 2, "the job read the pane at each poll");
}

#[test]
fn ctx_13_codex_busy_rejection_still_resends() {
    let mut f = Fake::new(&["idle"], Some(2));
    f.pane_line = Some((1, CODEX_BUSY));
    let mut p = plan(3);
    p.harness = "codex".into();
    p.failure_lines = caps(HarnessKind::Codex)
        .failure_lines
        .iter()
        .map(|s| s.to_string())
        .collect();
    let done = run(&f, &p).unwrap();
    assert_eq!(done.mark.offset, NEW_MARK);
    assert_eq!(compact_sends(&f), 2, "the busy rejection led to a resend");
}

#[test]
fn ctx_13_failure_lines_are_cited_per_harness() {
    for kind in [
        HarnessKind::Claude,
        HarnessKind::Codex,
        HarnessKind::OpenCode,
        HarnessKind::Pi,
        HarnessKind::Prime,
    ] {
        let lines = caps(kind).failure_lines;
        assert!(!lines.is_empty(), "{kind:?}");
        for line in lines {
            assert!(!line.trim().is_empty(), "{kind:?}");
            assert!(!CODEX_BUSY.contains(line), "{kind:?}: {line}");
        }
    }
    for kind in [HarnessKind::Antigravity, HarnessKind::None] {
        assert!(caps(kind).failure_lines.is_empty(), "{kind:?}");
    }
    assert!(caps(HarnessKind::Pi)
        .failure_lines
        .iter()
        .any(|l| PI_FAILURE.contains(l)));
}

fn write_json(dir: &Path, name: &str, value: &impl serde::Serialize) {
    std::fs::write(dir.join(name), serde_json::to_vec(value).unwrap()).unwrap();
}

fn job(step: &str) -> JobRecord {
    JobRecord {
        v: 1,
        role: "sonnet-1".into(),
        record_id: "rec-1".into(),
        started_at: "2026-10-06T10:00:00Z".into(),
        step: step.into(),
    }
}

fn own_heartbeat() -> Heartbeat {
    let pid = std::process::id();
    Heartbeat {
        pid,
        at: horch_core::clock::stamp(Utc::now()),
        started: horch_core::procid::start_time(pid),
    }
}

fn dead_heartbeat() -> Heartbeat {
    let mut child = std::process::Command::new("true").spawn().unwrap();
    let pid = child.id();
    child.wait().unwrap();
    Heartbeat {
        pid,
        at: horch_core::clock::stamp(Utc::now()),
        started: Some(1),
    }
}

#[test]
fn ctx_15_lost_job_classifies_compact_lost() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = jobfile::job_dir(tmp.path(), "ws1", "sonnet-1");
    assert_eq!(dir, tmp.path().join("compact/ws1-sonnet-1"));
    std::fs::create_dir_all(&dir).unwrap();
    let now = Utc::now();

    assert_eq!(jobfile::liveness(&dir, "rec-1", now), JobLiveness::None);

    write_json(
        &dir,
        SPAWNED_FILE,
        &jobfile::Spawned {
            pid: 1,
            at: horch_core::clock::stamp(now),
        },
    );
    assert_eq!(jobfile::liveness(&dir, "rec-1", now), JobLiveness::Live);
    std::fs::remove_file(dir.join(SPAWNED_FILE)).unwrap();

    create_job(&dir, &job("wait-idle")).unwrap();
    let again = create_job(&dir, &job("wait-idle")).unwrap_err();
    assert_eq!(again.kind(), std::io::ErrorKind::AlreadyExists);

    write_json(&dir, HEARTBEAT_FILE, &own_heartbeat());
    assert_eq!(jobfile::liveness(&dir, "rec-1", now), JobLiveness::Live);

    jobfile::write_step(&dir, &job("wait-marker")).unwrap();
    write_json(&dir, HEARTBEAT_FILE, &dead_heartbeat());
    assert_eq!(
        jobfile::liveness(&dir, "rec-1", now),
        JobLiveness::Lost {
            step: "wait-marker".into()
        }
    );

    assert_eq!(claim_lost(&dir).unwrap(), Some(job("wait-marker")));
    assert_eq!(claim_lost(&dir).unwrap(), None);

    std::fs::write(dir.join(LOG_FILE), "old log\n").unwrap();
    write_json(
        &dir,
        SPAWNED_FILE,
        &jobfile::Spawned {
            pid: 9,
            at: "2026-10-06T09:00:00Z".into(),
        },
    );
    let calls = Cell::new(0);
    let started = start_locked(&dir, || {
        calls.set(calls.get() + 1);
        Ok(4242)
    })
    .unwrap();
    assert_eq!(started, Started::Spawned { pid: 4242 });
    assert_eq!(calls.get(), 1);
    for gone in [JOB_FILE, HEARTBEAT_FILE, LOST_FILE] {
        assert!(!dir.join(gone).exists(), "{gone} stays");
    }
    assert_eq!(
        std::fs::read_to_string(dir.join(LOG_FILE)).unwrap(),
        "old log\n"
    );
    let spawned: jobfile::Spawned =
        serde_json::from_slice(&std::fs::read(dir.join(SPAWNED_FILE)).unwrap()).unwrap();
    assert_eq!(spawned.pid, 4242, "the new spawn replaces the old file");

    create_job(&dir, &job("wait-idle")).unwrap();
    write_json(&dir, HEARTBEAT_FILE, &own_heartbeat());
    let started = start_locked(&dir, || {
        calls.set(calls.get() + 1);
        Ok(1)
    })
    .unwrap();
    assert_eq!(started, Started::AlreadyRunning);
    assert_eq!(calls.get(), 1);
    assert!(dir.join(JOB_FILE).exists());

    jobfile::clear_on_exit(&dir);
    assert_eq!(
        jobfile::liveness(&dir, "rec-1", Utc::now()),
        JobLiveness::None
    );
    assert!(dir.join(LOG_FILE).exists());
}

#[test]
fn ctx_15_heartbeat_pid_and_spawn_time_decide_the_liveness() {
    let now = at("2026-10-02T12:00:30Z");
    let hb = |at: &str| Heartbeat {
        pid: 7,
        at: at.into(),
        started: None,
    };
    let cases = [
        (None, false, None, Liveness::NotStarted),
        (
            Some(hb("2026-10-02T12:00:25Z")),
            true,
            None,
            Liveness::Running { pid: 7 },
        ),
        (
            None,
            false,
            Some(at("2026-10-02T12:00:10Z")),
            Liveness::Running { pid: 0 },
        ),
        (
            Some(hb("2026-10-02T12:00:25Z")),
            false,
            None,
            Liveness::Lost,
        ),
        (Some(hb("2026-10-02T11:59:00Z")), true, None, Liveness::Lost),
        (
            None,
            false,
            Some(at("2026-10-02T11:59:00Z")),
            Liveness::Lost,
        ),
    ];
    for (hb, pid_alive, spawned_at, live) in cases {
        let got = heartbeat::liveness(hb.as_ref(), pid_alive, spawned_at, now, STALE_AFTER);
        assert_eq!(got, live, "{hb:?} {pid_alive} {spawned_at:?}");
    }
}
