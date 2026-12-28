use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Duration;

use anyhow::Result;

use super::policy::{EVENT_COMPACTED, EVENT_FAILED, EVENT_RESUMED};
use crate::execution::legacy::KIND_ORCHESTRATOR;
use crate::harness::HarnessKind;
use crate::telemetry::context::{CompactionMark, Reading};
use crate::telemetry::readers::Unreadable;
use crate::workspace::model::at_prompt;

pub trait JobPorts {
    fn pane_status(&self) -> Result<Option<String>>;
    fn pane_ended(&self) -> bool {
        false
    }
    fn send(&self, line: &str) -> Result<()>;
    fn pane_text(&self) -> Result<String>;
    fn reading(&self) -> Result<Reading, Unreadable>;
    fn native_compaction(&self) -> Option<CompactionMark> {
        None
    }
    fn record_event(&self, event: &str, text: &str) -> Result<()>;
    fn report(&self, line: &str) -> Result<()>;
    fn record_result(
        &self,
        _tokens_before: Option<u64>,
        _result: &Result<JobOutcome, JobFailure>,
    ) -> Result<()> {
        Ok(())
    }
    fn restore_mode(&self) -> Option<Result<()>> {
        None
    }
    fn tell_worker(&self, _line: &str) -> Result<()> {
        Ok(())
    }
    fn log(&self, step: Step, text: &str);
    fn sleep(&self, d: Duration);
    fn elapsed(&self) -> Duration;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobPlan {
    pub compact_line: String,
    pub max_sends: u8,
    pub resume_line: String,
    pub reported_tmpl: String,
    pub failed_tmpl: String,
    pub handoff: String,
    pub role: String,
    pub harness: String,
    pub failure_lines: Vec<String>,
    pub log_path: String,
    pub poll: Duration,
    pub idle_polls: u8,
    pub idle_timeout: Duration,
    pub resend_after: Duration,
    pub marker_timeout: Duration,
    pub settle_timeout: Duration,
    pub reading_timeout: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Start,
    WaitIdle,
    Send,
    WaitMarker,
    WaitIdleAfter,
    RestoreMode,
    Resume,
    WaitReading,
    Report,
}

const STEP_NAMES: [&str; 9] = [
    "start",
    "wait-idle",
    "send",
    "wait-marker",
    "wait-idle-after",
    "restore-mode",
    "resume",
    "wait-reading",
    "report",
];

impl Step {
    pub fn as_str(self) -> &'static str {
        STEP_NAMES[self as usize]
    }

    fn is_after_the_compaction(self) -> bool {
        matches!(self, Step::WaitIdleAfter | Step::RestoreMode | Step::Resume)
    }
}

impl std::fmt::Display for Step {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobFailure {
    pub step: Step,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobOutcome {
    pub pre: Option<u64>,
    pub post: Option<u64>,
    pub mark: CompactionMark,
    pub native: bool,
}

pub fn run(ports: &dyn JobPorts, plan: &JobPlan) -> Result<JobOutcome, JobFailure> {
    let mut pre = None;
    let result =
        steps(ports, plan, &mut pre).map_err(|fail| restore_mode_after_failure(ports, fail));
    best_effort(ports, Step::Report, ports.record_result(pre, &result));
    match &result {
        Ok(done) => {
            ports.log(Step::Report, "compacted");
            let text = super::policy::compacted_text(done.pre, done.post, &plan.handoff);
            let event = if done.native {
                EVENT_RESUMED
            } else {
                EVENT_COMPACTED
            };
            best_effort(ports, Step::Report, ports.record_event(event, &text));
            let line = fill(&plan.reported_tmpl, done.pre, done.post, Step::Report, "");
            best_effort(ports, Step::Report, ports.report(&line));
        }
        Err(fail) if ports.pane_ended() => ports.log(fail.step, PANE_CLOSED),
        Err(fail) => {
            ports.log(fail.step, &format!("failed: {}", fail.reason));
            let text = format!("step {}: {}", fail.step, fail.reason);
            best_effort(ports, fail.step, ports.record_event(EVENT_FAILED, &text));
            let line = fill(&plan.failed_tmpl, pre, None, fail.step, &fail.reason);
            send_failure(ports, plan, fail, line);
        }
    }
    result
}

fn send_failure(ports: &dyn JobPorts, plan: &JobPlan, fail: &JobFailure, mut line: String) {
    let next = next_step_after_failure(plan, fail);
    if plan.role == KIND_ORCHESTRATOR {
        line.push_str(&format!(" {next}"));
        best_effort(ports, fail.step, ports.report(&line));
        return;
    }
    if fail.step.is_after_the_compaction() {
        line.push_str(&format!(
            " The session is compacted and got no resume line. \
             Tell {} to read {} and to continue.",
            plan.role, plan.handoff
        ));
    }
    best_effort(ports, fail.step, ports.report(&line));
    let line = format!(
        "Your compaction failed at step {}: {}. {next}",
        fail.step, fail.reason
    );
    best_effort(ports, fail.step, ports.tell_worker(&line));
}

fn next_step_after_failure(plan: &JobPlan, fail: &JobFailure) -> String {
    if fail.step.is_after_the_compaction() {
        format!(
            "Your session is compacted. Read {} now. \
             Then continue your task from its next step.",
            plan.handoff
        )
    } else {
        "Do not wait for it. Go on with your task now.".into()
    }
}

fn restore_mode_after_failure(ports: &dyn JobPorts, fail: JobFailure) -> JobFailure {
    if fail.step == Step::RestoreMode || ports.pane_ended() {
        return fail;
    }
    match ports.restore_mode() {
        None => fail,
        Some(Ok(())) => {
            ports.log(fail.step, "back to the launch mode after the failure");
            fail
        }
        Some(Err(e)) => failed(
            fail.step,
            format!(
                "{}; the pane is not back in its launch mode: {e:#}",
                fail.reason
            ),
        ),
    }
}

fn steps(
    ports: &dyn JobPorts,
    plan: &JobPlan,
    pre_out: &mut Option<u64>,
) -> Result<JobOutcome, JobFailure> {
    let first = ports
        .reading()
        .map_err(|e| failed(Step::Start, format!("no reading of the session: {e}")))?;
    let pre = first.tokens;
    *pre_out = pre;
    let after_newest_marker = |r: &Reading| r.last_compaction.as_ref().map_or(0, |m| m.offset + 1);

    let idle = wait_idle(ports, plan, Step::WaitIdle, plan.idle_timeout);
    let by_harness = ports.native_compaction();
    let native = by_harness.is_some();
    let mark = by_harness.map_or_else(
        || {
            idle?;
            let before_send = ports.reading().unwrap_or(first);
            send_until_marker(ports, plan, after_newest_marker(&before_send))
        },
        Ok,
    )?;
    ports.log(Step::WaitMarker, &format!("marker at byte {}", mark.offset));
    resume(ports, plan)?;
    let post = wait_post_tokens(ports, plan);
    Ok(JobOutcome {
        pre: mark.pre_tokens.filter(|_| native).or(pre),
        post: post.or(mark.post_tokens),
        mark,
        native,
    })
}

fn failed(step: Step, reason: String) -> JobFailure {
    JobFailure { step, reason }
}

struct Sent {
    before: Option<String>,
    start: u64,
    at: Duration,
    n: u8,
    max: u8,
}

enum Poll {
    Marked(CompactionMark),
    Failed(JobFailure),
    Resend,
    Wait,
}

fn send_until_marker(
    ports: &dyn JobPorts,
    plan: &JobPlan,
    start: u64,
) -> Result<CompactionMark, JobFailure> {
    let max = plan.max_sends.max(1);
    let mut n = 0u8;
    loop {
        n += 1;
        let before = pane_before(ports, plan);
        ports.log(Step::Send, &plan.compact_line);
        ports
            .send(&plan.compact_line)
            .map_err(|e| failed(Step::Send, format!("{e:#}")))?;
        let at = ports.elapsed();
        ports.log(Step::WaitMarker, &format!("send {n} of {max}"));
        let sent = Sent {
            before,
            start,
            at,
            n,
            max,
        };
        match await_marker(ports, plan, &sent) {
            Poll::Marked(mark) => break Ok(mark),
            Poll::Failed(fail) => break Err(fail),
            Poll::Resend | Poll::Wait => {
                let idle = wait_idle(ports, plan, Step::WaitIdle, plan.idle_timeout);
                if let Some(mark) = marker_since(ports, start) {
                    break Ok(mark);
                }
                idle?;
            }
        }
    }
}

fn await_marker(ports: &dyn JobPorts, plan: &JobPlan, sent: &Sent) -> Poll {
    loop {
        let poll = poll_marker(ports, plan, sent);
        if !matches!(poll, Poll::Wait) {
            break poll;
        }
        ports.sleep(plan.poll);
    }
}

fn marker_since(ports: &dyn JobPorts, start: u64) -> Option<CompactionMark> {
    ports
        .reading()
        .ok()
        .and_then(|r| r.last_compaction)
        .filter(|m| m.offset >= start)
}

fn poll_marker(ports: &dyn JobPorts, plan: &JobPlan, sent: &Sent) -> Poll {
    if let Some(mark) = marker_since(ports, sent.start) {
        Poll::Marked(mark)
    } else if ports.pane_ended() {
        Poll::Failed(failed(Step::WaitMarker, PANE_CLOSED.into()))
    } else if let Some(line) = sent
        .before
        .as_ref()
        .and_then(|b| new_failure(ports, plan, b))
    {
        let reason = format!("{} said \"{line}\"", plan.harness);
        Poll::Failed(failed(Step::WaitMarker, reason))
    } else {
        poll_clock(ports, plan, sent)
    }
}

fn poll_clock(ports: &dyn JobPorts, plan: &JobPlan, sent: &Sent) -> Poll {
    let waited = ports.elapsed().saturating_sub(sent.at);
    if waited >= plan.marker_timeout {
        let reason = format!("no compaction marker after {} sends", sent.n);
        Poll::Failed(failed(Step::WaitMarker, reason))
    } else if sent.n < sent.max && waited >= plan.resend_after {
        Poll::Resend
    } else {
        Poll::Wait
    }
}

const RESUME_TRIES: u8 = 3;

fn resume(ports: &dyn JobPorts, plan: &JobPlan) -> Result<(), JobFailure> {
    let mut tries = 1;
    loop {
        if !wait_next_stop(ports, plan)? {
            finish_without_a_stop(ports);
            break Ok(());
        }
        match type_resume_line(ports, plan) {
            Err(fail) if tries < RESUME_TRIES => {
                let text = format!("try {tries} of {RESUME_TRIES}: {}", fail.reason);
                ports.log(fail.step, &text);
            }
            typed => break typed,
        }
        tries += 1;
        ports.sleep(plan.resend_after);
    }
}

fn finish_without_a_stop(ports: &dyn JobPorts) {
    if ports.pane_ended() {
        ports.log(Step::Resume, "the pane closed; no resume line");
        return;
    }
    ports.log(
        Step::Resume,
        "the worker went on without a stop; no resume line",
    );
    if let Some(Err(e)) = ports.restore_mode() {
        ports.log(Step::RestoreMode, &format!("{e:#}"));
    }
}

fn type_resume_line(ports: &dyn JobPorts, plan: &JobPlan) -> Result<(), JobFailure> {
    if let Some(restored) = ports.restore_mode() {
        ports.log(Step::RestoreMode, "back to the launch mode");
        restored.map_err(|e| failed(Step::RestoreMode, format!("{e:#}")))?;
    }
    ports.log(Step::Resume, &plan.resume_line);
    ports
        .send(&plan.resume_line)
        .map_err(|e| failed(Step::Resume, format!("{e:#}")))
}

fn wait_post_tokens(ports: &dyn JobPorts, plan: &JobPlan) -> Option<u64> {
    ports.log(Step::WaitReading, "waiting for a response after the marker");
    let begin = ports.elapsed();
    loop {
        if let Some(reading) = ports.reading().ok().filter(|r| !r.pending) {
            break reading.tokens;
        }
        if ports.elapsed().saturating_sub(begin) >= plan.reading_timeout {
            break None;
        }
        ports.sleep(plan.poll);
    }
}

fn wait_idle(
    ports: &dyn JobPorts,
    plan: &JobPlan,
    step: Step,
    timeout: Duration,
) -> Result<(), JobFailure> {
    ports.log(step, "waiting for idle");
    let begin = ports.elapsed();
    let mut idle = 0u8;
    loop {
        let status = ports.pane_status();
        if status.is_err() && ports.pane_ended() {
            break Err(failed(step, PANE_CLOSED.into()));
        }
        let stopped = status.is_ok_and(|s| at_a_stop(ports, plan, s.as_deref()));
        idle = if stopped { idle + 1 } else { 0 };
        if idle >= plan.idle_polls.max(1) {
            break Ok(());
        }
        if ports.elapsed().saturating_sub(begin) >= timeout {
            break Err(no_idle(step, timeout));
        }
        ports.sleep(plan.poll);
    }
}

fn no_idle(step: Step, timeout: Duration) -> JobFailure {
    failed(step, format!("no idle status in {} s", timeout.as_secs()))
}

fn wait_next_stop(ports: &dyn JobPorts, plan: &JobPlan) -> Result<bool, JobFailure> {
    let step = Step::WaitIdleAfter;
    ports.log(step, "waiting for idle");
    let begin = ports.elapsed();
    let mut quiet_since = begin;
    let mut idle = 0u8;
    let mut worked = false;
    loop {
        let status = ports.pane_status();
        if status.is_err() && ports.pane_ended() {
            break Ok(false);
        }
        let shown = status.as_ref().ok().and_then(Option::as_deref);
        let stopped = at_a_stop(ports, plan, shown);
        idle = if stopped { idle + 1 } else { 0 };
        if idle >= plan.idle_polls.max(1) {
            break Ok(true);
        }
        if !stopped && in_turn(shown) {
            if !worked {
                ports.log(step, "the worker works again; waiting for its next stop");
            }
            worked = true;
            quiet_since = ports.elapsed();
        }
        let now = ports.elapsed();
        let quiet_too_long = now.saturating_sub(quiet_since) >= plan.settle_timeout;
        if worked && (quiet_too_long || now.saturating_sub(begin) >= plan.idle_timeout) {
            break Ok(false);
        }
        if quiet_too_long {
            break Err(no_idle(step, plan.settle_timeout));
        }
        ports.sleep(plan.poll);
    }
}

fn at_a_stop(ports: &dyn JobPorts, plan: &JobPlan, agent_status: Option<&str>) -> bool {
    at_prompt(agent_status)
        || (agent_status == Some("working")
            && plan.harness == HarnessKind::Claude.as_str()
            && ports
                .reading()
                .is_ok_and(|r| claude_turn_is_over(&r.transcript).unwrap_or(false)))
}

const FIRST_TAIL: u64 = 256 << 10;

fn claude_turn_is_over(transcript: &Path) -> std::io::Result<bool> {
    let mut file = File::open(transcript)?;
    let len = file.metadata()?.len();
    let mut window = FIRST_TAIL;
    loop {
        let from = len.saturating_sub(window);
        let mut tail = Vec::new();
        file.seek(SeekFrom::Start(from))?;
        (&mut file).take(len - from).read_to_end(&mut tail)?;
        let tail = String::from_utf8_lossy(&tail);
        let whole_lines = match from {
            0 => &tail[..],
            _ => tail.split_once('\n').map_or("", |(_, rest)| rest),
        };
        if let Some(over) = super::policy::claude_turn_is_over(whole_lines) {
            return Ok(over);
        }
        if from == 0 {
            return Ok(false);
        }
        window = window.saturating_mul(2);
    }
}

fn in_turn(agent_status: Option<&str>) -> bool {
    matches!(agent_status, Some("working" | "blocked"))
}

fn pane_before(ports: &dyn JobPorts, plan: &JobPlan) -> Option<String> {
    if plan.failure_lines.is_empty() {
        return None;
    }
    match ports.pane_text() {
        Ok(text) => Some(text),
        Err(e) => {
            ports.log(
                Step::Send,
                &format!("no pane text, no failure check: {e:#}"),
            );
            None
        }
    }
}

fn new_failure(ports: &dyn JobPorts, plan: &JobPlan, before: &str) -> Option<String> {
    let now = ports.pane_text().ok()?;
    let failure = |l: &&str| plan.failure_lines.iter().any(|f| l.contains(f.as_str()));
    let count = |text: &str, line: &str| text.lines().filter(|l| l.trim() == line).count();
    now.lines()
        .filter(failure)
        .map(str::trim)
        .find(|line| count(&now, line) > count(before, line))
        .map(|line| line.chars().take(MAX_LINE_CHARS).collect())
}

const MAX_LINE_CHARS: usize = 200;

const PANE_CLOSED: &str = "the pane is closed, nothing to compact";

fn best_effort(ports: &dyn JobPorts, step: Step, result: Result<()>) {
    if let Err(e) = result {
        ports.log(step, &format!("not sent: {e:#}"));
    }
}

fn number(n: Option<u64>) -> String {
    n.map_or_else(|| "unknown".into(), |n| n.to_string())
}

fn fill(tmpl: &str, pre: Option<u64>, post: Option<u64>, step: Step, reason: &str) -> String {
    tmpl.replace("{pre}", &number(pre))
        .replace("{post}", &number(post))
        .replace("{step}", step.as_str())
        .replace("{reason}", reason)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::io::Write;

    use super::*;

    const REPLY: &str = r#"{"type":"assistant","message":{"stop_reason":"end_turn"}}"#;
    const TURN_END: &str = r#"{"type":"system","subtype":"turn_duration","durationMs":1873124}"#;
    const NOTIFICATION: &str =
        r#"{"type":"user","message":{"content":"<task-notification>done</task-notification>"}}"#;
    const COMPACTED_BY_COMMAND: &str =
        r#"{"type":"system","subtype":"compact_boundary","compactMetadata":{"trigger":"manual"}}"#;
    const COMMAND_OUTPUT: &str = r#"{"type":"user","message":{"content":"<local-command-stdout>Compacted</local-command-stdout>"}}"#;

    struct Fake {
        trail: RefCell<Vec<String>>,
        sent: Cell<u8>,
        clock: Cell<Duration>,
        restore: Option<Result<(), String>>,
        marker_on_send: u8,
        idle: bool,
        pending: bool,
        tokens_after: u64,
        texts: RefCell<Vec<String>>,
        native: Option<CompactionMark>,
        silent_until: Duration,
        closes_at: Option<Duration>,
        logs: RefCell<Vec<String>>,
        transcript: tempfile::NamedTempFile,
    }

    impl Fake {
        fn new(restore: Option<Result<(), String>>) -> Fake {
            Fake {
                trail: RefCell::new(vec![]),
                sent: Cell::new(0),
                clock: Cell::new(Duration::ZERO),
                restore,
                marker_on_send: 1,
                idle: true,
                pending: false,
                tokens_after: 5,
                texts: RefCell::new(vec![String::new()]),
                native: None,
                silent_until: Duration::ZERO,
                closes_at: None,
                logs: RefCell::new(vec![]),
                transcript: tempfile::NamedTempFile::new().unwrap(),
            }
        }

        fn busy_with_transcript(records: &[&str]) -> Fake {
            let mut fake = Fake::new(None);
            fake.idle = false;
            fake.transcribe(records);
            fake
        }

        fn transcribe(&self, records: &[&str]) {
            let mut file = self.transcript.as_file();
            for record in records {
                writeln!(file, "{record}").unwrap();
            }
        }

        fn trail(&self) -> Vec<String> {
            self.trail.borrow().clone()
        }

        fn closed(&self) -> bool {
            self.closes_at.is_some_and(|at| self.clock.get() >= at)
        }

        fn last_log(&self) -> String {
            self.logs.borrow().last().cloned().unwrap_or_default()
        }
    }

    impl JobPorts for Fake {
        fn pane_status(&self) -> Result<Option<String>> {
            if self.closed() || self.clock.get() < self.silent_until {
                anyhow::bail!("no answer for the pane");
            }
            Ok(Some(if self.idle { "idle" } else { "working" }.into()))
        }
        fn pane_ended(&self) -> bool {
            self.closed()
        }
        fn send(&self, line: &str) -> Result<()> {
            self.trail.borrow_mut().push(format!("send {line}"));
            self.sent.set(self.sent.get() + 1);
            if line == "/compact" {
                self.transcribe(&[COMPACTED_BY_COMMAND, COMMAND_OUTPUT]);
            }
            Ok(())
        }
        fn pane_text(&self) -> Result<String> {
            let mut texts = self.texts.borrow_mut();
            Ok(if texts.len() > 1 {
                texts.remove(0)
            } else {
                texts[0].clone()
            })
        }
        fn reading(&self) -> Result<Reading, Unreadable> {
            let sent = self.sent.get();
            let marked = self.marker_on_send > 0 && sent >= self.marker_on_send;
            let mark = marked.then(|| CompactionMark {
                at: "2026-10-07T00:00:00Z".into(),
                offset: 10,
                trigger: None,
                pre_tokens: None,
                post_tokens: Some(5),
            });
            Ok(Reading {
                tokens: Some(if mark.is_some() {
                    self.tokens_after
                } else {
                    100
                }),
                provisional: false,
                pending: self.pending && mark.is_some(),
                window: None,
                model: None,
                last_compaction: mark,
                marks: 0,
                marks_at: vec![],
                transcript: self.transcript.path().to_path_buf(),
            })
        }
        fn native_compaction(&self) -> Option<CompactionMark> {
            self.native.clone()
        }
        fn record_event(&self, event: &str, text: &str) -> Result<()> {
            self.trail
                .borrow_mut()
                .push(format!("event {event} {text}"));
            Ok(())
        }
        fn report(&self, line: &str) -> Result<()> {
            self.trail.borrow_mut().push(format!("report {line}"));
            Ok(())
        }
        fn tell_worker(&self, line: &str) -> Result<()> {
            self.trail.borrow_mut().push(format!("tell-worker {line}"));
            Ok(())
        }
        fn restore_mode(&self) -> Option<Result<()>> {
            let r = self.restore.clone()?;
            self.trail.borrow_mut().push("restore-mode".into());
            Some(r.map_err(|e| anyhow::anyhow!(e)))
        }
        fn log(&self, step: Step, text: &str) {
            self.logs.borrow_mut().push(format!("{step} {text}"));
        }
        fn sleep(&self, d: Duration) {
            self.clock.set(self.clock.get() + d);
        }
        fn elapsed(&self) -> Duration {
            self.clock.get()
        }
    }

    fn plan() -> JobPlan {
        JobPlan {
            compact_line: "/compact".into(),
            max_sends: 1,
            resume_line: "resume".into(),
            reported_tmpl: "ok {pre} -> {post}".into(),
            failed_tmpl: "failed at {step}: {reason}".into(),
            handoff: "h.md".into(),
            role: "codex-plan-1".into(),
            harness: "codex".into(),
            failure_lines: vec![],
            log_path: "job.log".into(),
            poll: Duration::from_secs(1),
            idle_polls: 2,
            idle_timeout: Duration::from_secs(10),
            resend_after: Duration::from_secs(30),
            marker_timeout: Duration::from_secs(60),
            settle_timeout: Duration::from_secs(10),
            reading_timeout: Duration::from_secs(10),
        }
    }

    #[test]
    fn a_native_compaction_skips_the_compact_line_and_restores_the_mode_first() {
        let mut fake = Fake::new(Some(Ok(())));
        fake.marker_on_send = 0;
        fake.native = Some(CompactionMark {
            at: "2026-10-07T00:00:00Z".into(),
            offset: 10,
            trigger: Some("auto".into()),
            pre_tokens: Some(467),
            post_tokens: Some(5),
        });
        run(&fake, &plan()).unwrap();
        assert_eq!(
            fake.trail(),
            [
                "restore-mode",
                "send resume",
                "event compact-resumed 467 -> 100 tokens; handoff h.md",
                "report ok 467 -> 100",
            ]
        );
    }

    #[test]
    fn a_plan_pane_is_restored_before_the_resume_line() {
        let fake = Fake::new(Some(Ok(())));
        assert!(run(&fake, &plan()).is_ok());
        assert_eq!(
            fake.trail()[..3],
            ["send /compact", "restore-mode", "send resume"]
        );
    }

    #[test]
    fn a_failed_restore_stops_the_job_before_the_resume_line() {
        let fake = Fake::new(Some(Err("the menu did not open".into())));
        let fail = run(&fake, &plan()).unwrap_err();
        assert_eq!(fail.step, Step::RestoreMode);
        assert_eq!(
            fake.trail(),
            [
                "send /compact",
                "restore-mode",
                "restore-mode",
                "restore-mode",
                "event compact-failed step restore-mode: the menu did not open",
                "report failed at restore-mode: the menu did not open \
                 The session is compacted and got no resume line. \
                 Tell codex-plan-1 to read h.md and to continue.",
                "tell-worker Your compaction failed at step restore-mode: the menu did not open. \
                 Your session is compacted. Read h.md now. Then continue your task from its next step.",
            ]
        );
    }

    #[test]
    fn no_restore_without_a_mode_to_restore() {
        let fake = Fake::new(None);
        assert!(run(&fake, &plan()).is_ok());
        assert_eq!(fake.trail()[..2], ["send /compact", "send resume"]);
    }

    #[test]
    fn a_missing_marker_sends_the_line_again_after_the_resend_wait() {
        let mut fake = Fake::new(None);
        fake.marker_on_send = 2;
        let mut p = plan();
        p.max_sends = 2;
        assert!(run(&fake, &p).is_ok());
        assert_eq!(
            fake.trail()[..3],
            ["send /compact", "send /compact", "send resume"]
        );
    }

    #[test]
    fn no_marker_fails_the_job_at_wait_marker_after_the_timeout() {
        let mut fake = Fake::new(None);
        fake.marker_on_send = 0;
        let fail = run(&fake, &plan()).unwrap_err();
        assert_eq!(fail.step, Step::WaitMarker);
        assert_eq!(fail.reason, "no compaction marker after 1 sends");
        assert_eq!(
            fake.trail()
                .iter()
                .filter(|t| *t == "send /compact")
                .count(),
            1
        );
        assert_eq!(fake.elapsed(), Duration::from_secs(61));
    }

    #[test]
    fn a_new_failure_line_stops_the_wait_for_the_marker() {
        let mut fake = Fake::new(None);
        fake.marker_on_send = 0;
        *fake.texts.borrow_mut() = vec!["ready".into(), "ready\n  boom: no room  ".into()];
        let mut p = plan();
        p.failure_lines = vec!["boom".into()];
        let fail = run(&fake, &p).unwrap_err();
        assert_eq!(fail.step, Step::WaitMarker);
        assert_eq!(fail.reason, "codex said \"boom: no room\"");
        assert_eq!(fake.elapsed(), Duration::from_secs(1));
    }

    #[test]
    fn an_old_failure_line_does_not_stop_the_job() {
        let fake = Fake::new(None);
        *fake.texts.borrow_mut() = vec!["boom".into()];
        let mut p = plan();
        p.failure_lines = vec!["boom".into()];
        assert!(run(&fake, &p).is_ok());
    }

    #[test]
    fn a_pane_that_never_idles_fails_the_job_at_wait_idle() {
        let mut fake = Fake::new(None);
        fake.idle = false;
        let fail = run(&fake, &plan()).unwrap_err();
        assert_eq!(fail.step, Step::WaitIdle);
        assert_eq!(fail.reason, "no idle status in 10 s");
        assert!(fake.trail().iter().all(|t| !t.starts_with("send")));
    }

    fn claude_plan() -> JobPlan {
        JobPlan {
            harness: "claude".into(),
            ..plan()
        }
    }

    #[test]
    fn a_background_command_after_the_end_of_the_turn_does_not_delay_the_compaction() {
        let fake = Fake::busy_with_transcript(&[REPLY, TURN_END]);
        run(&fake, &claude_plan()).unwrap();
        assert_eq!(fake.trail()[..2], ["send /compact", "send resume"]);
        assert!(fake.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn the_end_of_the_turn_is_found_behind_a_record_larger_than_the_first_read() {
        let hint = format!(
            r#"{{"type":"attachment","text":"{}"}}"#,
            "x".repeat(700_000)
        );
        let fake = Fake::busy_with_transcript(&[REPLY, TURN_END, &hint]);
        run(&fake, &claude_plan()).unwrap();
        assert_eq!(fake.trail()[0], "send /compact");
    }

    #[test]
    fn a_claude_pane_in_its_turn_gets_no_compact_line() {
        for records in [
            &[TURN_END, NOTIFICATION, REPLY][..],
            &[TURN_END, NOTIFICATION],
            &[],
        ] {
            let fake = Fake::busy_with_transcript(records);
            let fail = run(&fake, &claude_plan()).unwrap_err();
            assert_eq!(fail.step, Step::WaitIdle);
            assert!(fake.trail().iter().all(|t| !t.starts_with("send")));
        }
    }

    #[test]
    fn a_job_that_fails_before_the_compaction_tells_the_worker_once_to_go_on() {
        let mut fake = Fake::new(None);
        fake.idle = false;
        run(&fake, &plan()).unwrap_err();
        let told: Vec<_> = fake
            .trail()
            .into_iter()
            .filter(|t| t.starts_with("tell-worker"))
            .collect();
        assert_eq!(
            told,
            [
                "tell-worker Your compaction failed at step wait-idle: no idle status in 10 s. \
              Do not wait for it. Go on with your task now."
            ]
        );
    }

    #[test]
    fn a_failed_compaction_of_the_orchestrator_sends_it_one_message() {
        let mut plan = plan();
        plan.role = "orchestrator".into();
        let sent_to_it = |fake: &Fake| -> Vec<String> {
            let is_message = |t: &String| t.starts_with("report") || t.starts_with("tell-worker");
            fake.trail().into_iter().filter(is_message).collect()
        };

        let mut busy = Fake::new(None);
        busy.idle = false;
        run(&busy, &plan).unwrap_err();
        assert_eq!(
            sent_to_it(&busy),
            ["report failed at wait-idle: no idle status in 10 s \
              Do not wait for it. Go on with your task now."]
        );

        let compacted = Fake::new(Some(Err("no menu".into())));
        run(&compacted, &plan).unwrap_err();
        assert_eq!(
            sent_to_it(&compacted),
            ["report failed at restore-mode: no menu \
              Your session is compacted. Read h.md now. \
              Then continue your task from its next step."]
        );
    }

    #[test]
    fn a_pane_that_closes_before_the_compact_line_ends_the_job_with_no_report() {
        let mut fake = Fake::new(None);
        fake.idle = false;
        fake.closes_at = Some(Duration::from_secs(3));
        let fail = run(&fake, &plan()).unwrap_err();
        assert_eq!(fail.step, Step::WaitIdle);
        assert_eq!(fake.elapsed(), Duration::from_secs(3));
        assert_eq!(fake.trail(), [""; 0]);
        assert_eq!(
            fake.last_log(),
            "wait-idle the pane is closed, nothing to compact"
        );
    }

    #[test]
    fn a_pane_that_closes_before_the_marker_ends_the_job_with_no_report() {
        let mut fake = Fake::new(None);
        fake.marker_on_send = 0;
        fake.closes_at = Some(Duration::from_secs(3));
        let fail = run(&fake, &plan()).unwrap_err();
        assert_eq!(fail.step, Step::WaitMarker);
        assert_eq!(fake.elapsed(), Duration::from_secs(3));
        assert_eq!(fake.trail(), ["send /compact"]);
        assert_eq!(
            fake.last_log(),
            "wait-marker the pane is closed, nothing to compact"
        );
    }

    #[test]
    fn a_pane_that_closes_after_the_marker_ends_the_job_with_no_resume_line() {
        let mut fake = Fake::new(None);
        fake.closes_at = Some(Duration::from_secs(2));
        run(&fake, &plan()).unwrap();
        assert_eq!(fake.elapsed(), Duration::from_secs(2));
        assert_eq!(
            fake.trail(),
            [
                "send /compact",
                "event compacted 100 -> 5 tokens; handoff h.md",
                "report ok 100 -> 5",
            ]
        );
    }

    #[test]
    fn a_backend_that_does_not_answer_for_a_moment_keeps_the_job_waiting() {
        let mut fake = Fake::new(None);
        fake.silent_until = Duration::from_secs(4);
        run(&fake, &plan()).unwrap();
        assert_eq!(fake.trail()[..2], ["send /compact", "send resume"]);
        assert_eq!(fake.elapsed(), Duration::from_secs(6));
    }

    #[test]
    fn the_outcome_carries_the_reading_after_the_resume_line() {
        let mut fake = Fake::new(None);
        fake.tokens_after = 7;
        let done = run(&fake, &plan()).unwrap();
        assert_eq!((done.pre, done.post), (Some(100), Some(7)));
        assert_eq!(done.mark.offset, 10);
        assert_eq!(fake.trail().last().unwrap(), "report ok 100 -> 7");
    }

    #[test]
    fn a_pending_reading_falls_back_to_the_marker_post_tokens() {
        let mut fake = Fake::new(None);
        fake.pending = true;
        fake.tokens_after = 7;
        let done = run(&fake, &plan()).unwrap();
        assert_eq!(done.post, Some(5));
        assert_eq!(fake.elapsed(), Duration::from_secs(12));
    }

    #[test]
    fn step_names_are_kebab_case_in_order() {
        let all = [
            Step::Start,
            Step::WaitIdle,
            Step::Send,
            Step::WaitMarker,
            Step::WaitIdleAfter,
            Step::RestoreMode,
            Step::Resume,
            Step::WaitReading,
            Step::Report,
        ];
        let names: Vec<_> = all.iter().map(|s| s.as_str()).collect();
        assert_eq!(
            names,
            [
                "start",
                "wait-idle",
                "send",
                "wait-marker",
                "wait-idle-after",
                "restore-mode",
                "resume",
                "wait-reading",
                "report"
            ]
        );
    }
}
