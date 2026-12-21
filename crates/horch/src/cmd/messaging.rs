use std::collections::BTreeMap;

use anyhow::{bail, Context, Result};
use horch_core::compaction::policy;
use horch_core::execution::lifecycle::{
    self, ClaimLine, DoneRequest, DoneSteps, ReportStatus, ReportTarget,
};
use horch_core::execution::records::{SessionLedger, EVENT_REPORT_FAILED, EVENT_REPORT_QUEUED};
use horch_core::harness::launch;
use horch_core::messaging::channel;
use horch_core::messaging::delivery;
use horch_core::messaging::mail::{Enqueued, Id, Mail};
use horch_core::messaging::mailbox::{Mailbox, PaneState, RoleEntry};
use horch_core::messaging::message;
use horch_core::messaging::report;
use horch_core::prompts;
use horch_core::runtime::process::spawn_detached;
use horch_core::runtime::{Backend, RuntimeContext};
use horch_core::skills::catalog::marketplace::GitError;
use horch_core::taskledger::evidence::{self, Evidence, NewRunFile};
use horch_core::taskledger::model::{Actor, EventKind, RunFileKind};
use horch_core::taskledger::orchestrator_heartbeat::is_heartbeat;
use horch_core::taskledger::util::{self, About};
use horch_core::taskledger::workers::{self, MessageEnds, MessageEvent, Subject};
use horch_core::vcs::git::GitCli;
use horch_core::vcs::git::GitClient;
use horch_core::vcs::landing::Landing;
use horch_core::workspace::arrange;
use horch_core::workspace::PaneHost;

use super::context::{self, Sources};
use crate::output;

pub fn report_mode(socket: &std::path::Path, request: Option<report::Request>) -> Result<()> {
    let Some(request) = request else {
        bail!(
            "this pane has horch_access: report. Only `horch ledger progress <text>`, \
             `horch tell <report target> <text>`, `horch message <file>` and \
             `horch done <summary>` work here"
        );
    };
    match &request {
        report::Request::Tell { text, .. } => warn_long("tell", text),
        report::Request::Done { text } => warn_long("done", text),
        _ => {}
    }
    if let Some(text) = report::send(socket, &request)? {
        output::println(&text);
    }
    Ok(())
}

fn warn_long(command: &str, text: &str) {
    let count = text.chars().count();
    if count > message::MAX_INLINE {
        eprintln!(
            "horch {command}: the text has {count} characters. Put content longer than 1 line in a file, and name its path in the message"
        );
    }
}

pub fn tell(ctx: &RuntimeContext, role: &str, text: &str) -> Result<()> {
    super::compact::record_ready_line(ctx, role, text);
    warn_long("tell", text);
    match tell_outcome(ctx, role, text)? {
        ReportStatus::Delivered => Ok(()),
        ReportStatus::Queued(cause) => {
            eprintln!("horch tell: queued, not yet acknowledged ({cause}); redelivered until horch inbox reads it");
            Ok(())
        }
    }
}

pub fn tell_answer(ctx: &RuntimeContext, role: &str, question: &str, text: &str) -> Result<()> {
    let sender = ctx.worker.as_ref().and_then(|w| w.role.clone());
    if sender.as_deref().is_some_and(|s| s != "orchestrator") {
        bail!("only the orchestrator answers a question with --answers; send a QUESTION: or NOTE: line instead");
    }
    warn_long("tell", text);
    let line = NewLine {
        answers: Some(question),
        ..NewLine::new(sender, role, text)
    };
    match queue_as(ctx, line)? {
        Queueing::New(outgoing) => outgoing.push().map(|_| ()),
        Queueing::Earlier(_) => Ok(()),
    }
}

fn tell_outcome(ctx: &RuntimeContext, role: &str, text: &str) -> Result<ReportStatus> {
    let sender = ctx.worker.as_ref().and_then(|w| w.role.clone());
    tell_as(ctx, sender, role, text)
}

pub fn tell_as(
    ctx: &RuntimeContext,
    sender: Option<String>,
    role: &str,
    text: &str,
) -> Result<ReportStatus> {
    tell_line(ctx, NewLine::new(sender, role, text))
}

pub fn tell_recorded(
    ctx: &RuntimeContext,
    sender: Option<String>,
    role: &str,
    text: &str,
) -> Result<ReportStatus> {
    let line = NewLine {
        event: EventBy::Caller,
        ..NewLine::new(sender, role, text)
    };
    tell_line(ctx, line)
}

fn tell_line(ctx: &RuntimeContext, line: NewLine) -> Result<ReportStatus> {
    let _budget = (line.sender.as_deref() == Some(HORCH))
        .then(|| delivery::start_push_budget(delivery::done_push_budget(&ctx.settings.faults)))
        .flatten();
    match queue_as(ctx, line)? {
        Queueing::New(outgoing) => outgoing.push(),
        Queueing::Earlier(status) => Ok(status),
    }
}

pub fn queue_for_orchestrator(ctx: &RuntimeContext, text: &str) -> Result<ReportStatus> {
    let sender = Some(HORCH.to_string());
    let line = match queue_as(ctx, NewLine::new(sender, "orchestrator", text))? {
        Queueing::New(line) => line,
        Queueing::Earlier(status) => return Ok(status),
    };
    if line.courier_after {
        super::mail::start_courier(ctx, line.mailbox.workspace_id())?;
    }
    Ok(ReportStatus::Queued(
        "the courier types it when the pane is idle".into(),
    ))
}

const HORCH: &str = "horch";

fn is_durable(sender: Option<&str>, role: &str) -> bool {
    match sender {
        Some(HORCH) => true,
        Some(_) => role == "orchestrator",
        None => false,
    }
}

struct Outgoing<'a> {
    ctx: &'a RuntimeContext,
    herdr: PaneHost,
    mailbox: Mailbox,
    role: String,
    sender: Option<String>,
    target: Option<String>,
    line: String,
    durable: bool,
    queued: Option<Id>,
    courier_after: bool,
    answers: Option<String>,
    trail: Option<Trail>,
}

struct NewLine<'a> {
    sender: Option<String>,
    role: &'a str,
    text: &'a str,
    take_back: bool,
    answers: Option<&'a str>,
    event: EventBy,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EventBy {
    Tell,
    Caller,
}

impl<'a> NewLine<'a> {
    fn new(sender: Option<String>, role: &'a str, text: &'a str) -> Self {
        NewLine {
            sender,
            role,
            text,
            take_back: false,
            answers: None,
            event: EventBy::Tell,
        }
    }
}

struct Trail {
    subject: Subject,
    kind: EventKind,
    mail_id: String,
    workspace: String,
    from: String,
    to: String,
    text: String,
    spool: Option<Evidence>,
}

impl Trail {
    fn begin(
        ctx: &RuntimeContext,
        workspace: &str,
        line: &NewLine,
        text: &str,
        question: Option<&str>,
    ) -> Option<Trail> {
        if line.event == EventBy::Caller || is_heartbeat(text) {
            return None;
        }
        let from = line.sender.as_deref().unwrap_or("orchestrator");
        let subject =
            Self::subject(ctx, workspace, from, line.role, question).unwrap_or_else(|error| {
                eprintln!("horch tell: the task ledger cannot record the message ({error:#})");
                None
            })?;
        Some(Trail {
            subject,
            kind: match question {
                Some(_) => EventKind::Answered,
                None => horch_core::messaging::mail::event_kind(from, text),
            },
            mail_id: question.map_or_else(|| util::new_id()[..8].to_string(), str::to_string),
            workspace: workspace.to_string(),
            from: from.to_string(),
            to: line.role.to_string(),
            text: text.to_string(),
            spool: None,
        })
    }

    fn subject(
        ctx: &RuntimeContext,
        workspace: &str,
        from: &str,
        to: &str,
        answers: Option<&str>,
    ) -> Result<Option<Subject>> {
        let Some(store) = horch_core::taskledger::open_existing(ctx)? else {
            return Ok(None);
        };
        let caller = ctx
            .worker
            .as_ref()
            .filter(|w| w.role.as_deref() == Some(from));
        let ends = MessageEnds {
            workspace,
            sender_worker: caller.and_then(|w| w.worker_id.as_deref()),
            from,
            to,
            answers,
        };
        workers::message_subject(store.conn(), &ends)
    }

    fn keep_spool(&mut self, ctx: &RuntimeContext, text: &str) -> Option<std::path::PathBuf> {
        let owner = match &self.subject.task_id {
            Some(task) => task.clone(),
            None => format!("run-{}", self.subject.run_id),
        };
        let root = evidence::evidence_root(&ctx.paths.ledger_db);
        match message::spool_evidence(&root, &owner, &self.workspace, &self.from, &self.to, text) {
            Ok(kept) => {
                let path = kept.path.clone();
                self.spool = Some(kept);
                Some(path)
            }
            Err(error) => {
                let error = anyhow::Error::from(error);
                eprintln!("horch tell: the long message is not kept as evidence ({error:#})");
                None
            }
        }
    }

    fn drop_spool(&self) {
        let Some(spool) = &self.spool else {
            return;
        };
        if let Err(error) = std::fs::remove_file(&spool.path) {
            eprintln!("horch tell: removing {}: {error}", spool.path.display());
        }
    }

    fn record(&self, ctx: &RuntimeContext) {
        if let Err(error) = self.write(ctx) {
            eprintln!("horch tell: the task ledger did not record the message ({error:#})");
        }
    }

    fn write(&self, ctx: &RuntimeContext) -> Result<()> {
        let path = self.spool.as_ref().map(|s| s.path.to_string_lossy());
        let event = MessageEvent {
            subject: &self.subject,
            actor: actor_of(&self.from),
            kind: self.kind,
            mail_id: &self.mail_id,
            from: &self.from,
            to: &self.to,
            text: &self.text,
            ref_path: path.as_deref(),
        };
        horch_core::taskledger::open(ctx)?.immediate(|tx| {
            workers::record_message(tx, &event)?;
            if let Some(spool) = &self.spool {
                evidence::record_run_file(
                    tx,
                    &NewRunFile {
                        run_id: &self.subject.run_id,
                        task_id: self.subject.task_id.as_deref(),
                        worker_id: self.subject.worker_id.as_deref(),
                        kind: RunFileKind::MessageSpool,
                        original_path: &spool.path,
                        evidence_path: Some(&spool.path),
                        sha256: &spool.sha256,
                    },
                )?;
            }
            Ok(())
        })
    }
}

fn actor_of(role: &str) -> Actor {
    match role {
        "orchestrator" => Actor::Orchestrator,
        HORCH => Actor::Horch,
        "operator" => Actor::Operator,
        _ => Actor::Worker,
    }
}

enum Queueing<'a> {
    New(Box<Outgoing<'a>>),
    Earlier(ReportStatus),
}

fn earlier(ctx: &RuntimeContext, workspace: &str, role: &str, id: &Id) -> ReportStatus {
    if Mail::for_role(&ctx.paths.state_root, workspace, role).is_unread(id) {
        ReportStatus::Queued("it is in the mailbox already, and not acknowledged".into())
    } else {
        ReportStatus::Delivered
    }
}

fn queue_as<'a>(ctx: &'a RuntimeContext, new: NewLine) -> Result<Queueing<'a>> {
    let (role, sender) = (new.role, new.sender.clone());
    let mailbox = Mailbox::resolve_in(&PaneHost::of(ctx).until(delivery::push_deadline()), ctx)
        .context("horch tell must run inside a herdr pane, or with HORCH_WORKSPACE_ID set")?;
    let herdr =
        PaneHost::for_workspace(ctx, mailbox.workspace_id()).until(delivery::push_deadline());
    let horch_text;
    let text = if sender.as_deref() == Some(HORCH) {
        horch_text = horch_core::messaging::mail::horch_line(new.text);
        horch_text.as_str()
    } else {
        new.text
    };
    let question = new
        .answers
        .map(|key| open_question(ctx, mailbox.workspace_id(), role, key))
        .transpose()?;
    let asked = question.as_ref().map(|q| q.id.short());
    let mut trail = Trail::begin(ctx, mailbox.workspace_id(), &new, text, asked.as_deref());
    let full = match (&asked, sender.as_deref()) {
        (Some(id), _) => answer_line(id, text),
        (None, Some(me)) => message::ensure_tag(text, me),
        (None, None) => text.to_string(),
    };
    let mut line = fit_line(
        ctx,
        mailbox.workspace_id(),
        sender.as_deref(),
        role,
        full,
        trail.as_mut(),
    )?;
    let target = mailbox.pane_for(role);
    let durable = is_durable(sender.as_deref(), role) && !is_heartbeat(text);
    let courier_now = durable && delivery::push_time_left().is_some();
    let mut queued = None;
    if durable {
        let from = sender.as_deref().expect("durable mail has a sender");
        let enqueued = enqueue_durable(
            ctx,
            &DurableLine {
                workspace: mailbox.workspace_id(),
                role,
                from,
                line: &line,
                original: text,
            },
            Courier::pick(courier_now, new.take_back),
        )?;
        if enqueued.already_published {
            if let Some(trail) = &trail {
                trail.drop_spool();
            }
            let status = earlier(ctx, mailbox.workspace_id(), role, &enqueued.id);
            return Ok(Queueing::Earlier(status));
        }
        let id = enqueued.id;
        line = message::with_mail_id(&line, from, &id.short());
        if let Some(mut trail) = trail.take() {
            trail.mail_id = id.short();
            trail.record(ctx);
        }
        queued = Some(id);
        if role != "orchestrator" {
        } else if let Err(error) = sync_question_waits(ctx, mailbox.workspace_id()) {
            eprintln!(
                "horch tell: question wait projection failed ({error:#}); mail remains durable"
            );
        }
    }
    Ok(Queueing::New(Box::new(Outgoing {
        ctx,
        herdr,
        mailbox,
        role: role.to_string(),
        sender,
        target,
        line,
        durable,
        queued,
        courier_after: durable && !courier_now,
        answers: question.map(|q| q.id.as_str().to_string()),
        trail,
    })))
}

fn open_question(
    ctx: &RuntimeContext,
    workspace: &str,
    role: &str,
    key: &str,
) -> Result<horch_core::messaging::mail::Message> {
    let mail = Mail::under(&ctx.paths.state_root, workspace);
    let Some(question) = mail.find_question(key)? else {
        bail!(
            "no open question #{}; horch inbox --roles lists the open questions",
            key.trim_start_matches('#')
        );
    };
    check_answer_role(&question.from, role, &question.id.short())?;
    Ok(question)
}

fn check_answer_role(asker: &str, role: &str, short: &str) -> Result<()> {
    if asker != role {
        bail!("question #{short} is from {asker}, not {role}; run: horch tell {asker} --answers {short} \"<answer>\"");
    }
    Ok(())
}

fn answer_line(short: &str, text: &str) -> String {
    let body = text.trim_start();
    let body = body
        .strip_prefix("[orchestrator]")
        .unwrap_or(body)
        .trim_start();
    format!("[orchestrator re #{short}] {body}")
}

fn fit_line(
    ctx: &RuntimeContext,
    workspace: &str,
    sender: Option<&str>,
    role: &str,
    text: String,
    trail: Option<&mut Trail>,
) -> Result<String> {
    if text.chars().count() <= message::MAX_INLINE {
        return Ok(text);
    }
    let path = match trail.and_then(|trail| trail.keep_spool(ctx, &text)) {
        Some(path) => path,
        None => message::spool_long(
            &ctx.paths.state_root,
            workspace,
            sender.unwrap_or("orchestrator"),
            role,
            &text,
        )?,
    };
    Ok(message::reference_line(&text, &path))
}

struct DurableLine<'a> {
    workspace: &'a str,
    role: &'a str,
    from: &'a str,
    line: &'a str,
    original: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Courier {
    Later,
    NowKeepOnFailure,
    NowTakeBackOnFailure,
}

impl Courier {
    fn pick(now: bool, take_back: bool) -> Self {
        match (now, take_back) {
            (false, _) => Courier::Later,
            (true, false) => Courier::NowKeepOnFailure,
            (true, true) => Courier::NowTakeBackOnFailure,
        }
    }
}

fn enqueue_durable(ctx: &RuntimeContext, d: &DurableLine, courier: Courier) -> Result<Enqueued> {
    let mail = Mail::for_role(&ctx.paths.state_root, d.workspace, d.role);
    let queued = mail.enqueue_once(d.from, d.line, d.original)?;
    if courier == Courier::Later || queued.already_published {
        return Ok(queued);
    }
    let id = queued.id.clone();
    let Err(error) = super::mail::start_courier(ctx, d.workspace) else {
        return Ok(queued);
    };
    if courier == Courier::NowKeepOnFailure {
        eprintln!("horch tell: {error:#}; `horch inbox` still shows the mail");
        return Ok(queued);
    }
    if let Err(ack_error) = mail.ack(&id) {
        eprintln!("horch tell: could not take back the queued line ({ack_error:#})");
    }
    Err(error)
}

impl Outgoing<'_> {
    fn push(self) -> Result<ReportStatus> {
        let herdr = self.herdr.clone().until(delivery::push_deadline());
        let mail = Mail::under(&self.ctx.paths.state_root, self.mailbox.workspace_id());
        let to_orchestrator = self.role == "orchestrator";
        let gone = self.target.is_none()
            && ledger_role_ended(self.ctx, self.mailbox.workspace_id(), &self.role);
        let login = self.durable
            && to_orchestrator
            && super::mail::check_login(&herdr, &self.mailbox, &mail)?;
        let pushed = if login {
            Err(anyhow::anyhow!("the orchestrator needs /login"))
        } else {
            push_line(
                &Tell {
                    ctx: self.ctx,
                    herdr: &herdr,
                    mailbox: &self.mailbox,
                    role: &self.role,
                    sender: self.sender.as_deref(),
                },
                self.target,
                self.line,
                true,
            )
        };
        if let (Ok(()), Some(id)) = (&pushed, &self.queued) {
            let state_root = &self.ctx.paths.state_root;
            let queued = Mail::for_role(state_root, self.mailbox.workspace_id(), &self.role);
            if let Err(error) = queued.mark_pushed(id) {
                eprintln!("horch tell: recording the push failed ({error:#})");
            }
        }
        if self.courier_after {
            if let Err(error) = super::mail::start_courier(self.ctx, self.mailbox.workspace_id()) {
                eprintln!("horch tell: {error:#}; `horch inbox` still shows the mail");
            }
        }
        if self.durable && !to_orchestrator {
            return Ok(match pushed {
                Ok(()) => ReportStatus::Delivered,
                Err(error) => ReportStatus::Queued(format!("{error:#}")),
            });
        }
        if self.durable {
            return Ok(match pushed {
                Ok(()) => ReportStatus::Queued(
                    "notification written; awaiting horch inbox acknowledgement".into(),
                ),
                Err(error) => ReportStatus::Queued(format!("{error:#}")),
            });
        }
        let Some(id) = &self.answers else {
            pushed?;
            if let Some(trail) = &self.trail {
                trail.record(self.ctx);
            }
            return Ok(ReportStatus::Delivered);
        };
        let undelivered = pushed.is_err() && gone;
        if !undelivered {
            pushed?;
        }
        if let Some(trail) = &self.trail {
            trail.record(self.ctx);
        }
        let closed = mail.close_question(id)?;
        sync_question_waits(self.ctx, self.mailbox.workspace_id())?;
        if let Some(q) = closed.filter(|_| undelivered) {
            eprintln!(
                "horch tell: {} is not registered; question #{} is closed without delivery",
                self.role,
                q.id.short()
            );
        }
        Ok(ReportStatus::Delivered)
    }
}

struct Tell<'a> {
    ctx: &'a RuntimeContext,
    herdr: &'a PaneHost,
    mailbox: &'a Mailbox,
    role: &'a str,
    sender: Option<&'a str>,
}

fn push_line(tell: &Tell, target: Option<String>, line: String, relay: bool) -> Result<()> {
    let Some(line) = (if relay {
        try_relay(tell, line)?
    } else {
        Some(line)
    }) else {
        return Ok(());
    };
    let Some(target) = target else {
        return Err(not_registered(tell));
    };
    let grace = tell.ctx.settings.tell_grace.unwrap_or(delivery::TELL_GRACE);
    let age = tell
        .mailbox
        .registered_at(tell.role)
        .and_then(|at| at.elapsed().ok());
    delivery::send_line_when_ready(
        tell.herdr,
        &target,
        &line,
        grace_left(age, grace),
        &delivery::Readiness::DEFAULT,
        &delivery::Timing::DEFAULT,
    )
}

fn try_relay(tell: &Tell, mut line: String) -> Result<Option<String>> {
    let spent = delivery::push_time_left().is_some_and(|left| left.is_zero());
    if tell.role != "orchestrator" || spent {
        return Ok(Some(line));
    }
    let socket = channel::socket_path(&tell.ctx.paths.state_root, tell.mailbox.workspace_id());
    let from = tell.sender.unwrap_or("orchestrator");
    match channel::send(&socket, from, &line, delivery::capped(send_timeout())) {
        Ok(()) => return Ok(None),
        Err(error) if tell.sender.is_some() && relay_answered_or_live(&error, &socket) => {
            bail!("the channel relay did not take or confirm the message ({error}); the courier redelivers it through the relay")
        }
        Err(channel::SendError::NotDelivered(error) | channel::SendError::Refused(error))
            if socket.exists() =>
        {
            eprintln!(
                "horch tell: the channel relay did not take the message ({error}); typing it instead"
            );
        }
        Err(channel::SendError::Unconfirmed(error)) => {
            eprintln!(
                "horch tell: the channel relay did not confirm the message ({error}); typing it again with a duplicate warning"
            );
            line.push_str(" (sent again: the channel relay did not confirm)");
        }
        Err(_) => {}
    }
    Ok(Some(line))
}

fn relay_answered_or_live(error: &channel::SendError, socket: &std::path::Path) -> bool {
    matches!(error, channel::SendError::Refused(_)) || channel::is_live(socket)
}

fn send_timeout() -> std::time::Duration {
    #[cfg(debug_assertions)]
    if let Some(ms) = std::env::var("HORCH_TEST_CHANNEL_SEND_TIMEOUT_MS")
        .ok()
        .and_then(|value| value.parse().ok())
    {
        return std::time::Duration::from_millis(ms);
    }
    channel::SEND_TIMEOUT
}

fn not_registered(tell: &Tell) -> anyhow::Error {
    let known: Vec<String> = tell.mailbox.roles().into_iter().map(|(r, _)| r).collect();
    let known = if known.is_empty() {
        "none yet".to_string()
    } else {
        known.join(" ")
    };
    let relay_live = tell.role == "orchestrator"
        && channel::is_live(&channel::socket_path(
            &tell.ctx.paths.state_root,
            tell.mailbox.workspace_id(),
        ));
    let hint = if relay_live {
        ""
    } else {
        no_orchestrator_hint(tell.role, tell.sender)
    };
    anyhow::anyhow!(
        "role '{}' is not registered in {}\n       known roles: {known}{hint}",
        tell.role,
        tell.mailbox.dir().display(),
    )
}

fn grace_left(age: Option<std::time::Duration>, grace: std::time::Duration) -> std::time::Duration {
    age.map_or(std::time::Duration::ZERO, |age| grace.saturating_sub(age))
}

fn no_orchestrator_hint(role: &str, sender: Option<&str>) -> &'static str {
    if role == "orchestrator" && sender.is_some() {
        "\n       no orchestrator runs in this workspace, so nobody reads reports here.\n       \
         `horch done \"<summary>\"` still records your summary and closes your pane."
    } else {
        ""
    }
}

pub fn inbox(ctx: &RuntimeContext, roles_only: bool, peek: bool) -> Result<()> {
    let mailbox = Mailbox::resolve_in(&PaneHost::of(ctx).with_timeout(pane_list_timeout()), ctx)?;
    let herdr =
        PaneHost::for_workspace(ctx, mailbox.workspace_id()).with_timeout(pane_list_timeout());
    let roles = mailbox.role_states(&herdr);
    if let Err(error) = sync_question_waits(ctx, mailbox.workspace_id()) {
        eprintln!("horch inbox: question wait projection failed ({error:#})");
    }
    let question_mail = Mail::under(&ctx.paths.state_root, mailbox.workspace_id());
    let questions = question_mail.open_questions()?;
    let now: std::time::SystemTime = horch_core::clock::now().into();
    let print_question = |question: &horch_core::messaging::mail::Message| {
        let age = now
            .duration_since(question.created_at)
            .unwrap_or_default()
            .as_secs();
        output::println(&format!(
            "  {} #{} open ({age}s ago): {}",
            question.from,
            question.id.short(),
            question.text
        ));
    };
    if roles.is_empty() {
        output::println("no roles registered yet");
    } else {
        if roles.iter().any(|r| r.state == PaneState::Unknown) {
            eprintln!("roles unavailable: herdr did not answer, so pane states are unknown");
        }
        let socket = channel::socket_path(&ctx.paths.state_root, mailbox.workspace_id());
        let channel_live = channel::is_live(&socket);
        for r in &roles {
            output::print(&inbox_listing(std::slice::from_ref(r), channel_live));
            let status = match r.state {
                PaneState::Closed => "closed".to_string(),
                PaneState::Unknown => "unknown".to_string(),
                PaneState::Open => herdr
                    .pane_get(&r.pane)
                    .ok()
                    .and_then(|p| p.agent_status)
                    .filter(|s| matches!(s.as_str(), "idle" | "working" | "blocked" | "done"))
                    .unwrap_or_else(|| "unknown".into()),
            };
            output::println(&format!(
                "  {}: {status}{}",
                r.role,
                ledger_role_state(ctx, mailbox.workspace_id(), &r.role)
            ));
            for question in questions.iter().filter(|q| q.from == r.role) {
                print_question(question);
            }
        }
    }
    for question in questions
        .iter()
        .filter(|q| !roles.iter().any(|r| r.role == q.from))
    {
        print_question(question);
    }
    if roles_only {
        return Ok(());
    }
    if let Some(role) = ctx.worker.as_ref().and_then(|w| w.role.as_deref()) {
        let mail = Mail::to_role(&ctx.paths.state_root, mailbox.workspace_id(), role);
        return print_mail(&mail, &Reader::new(ctx, &mailbox, role), peek);
    }
    print_orchestrator_mail(ctx, &herdr, &mailbox, peek)
}

fn print_orchestrator_mail(
    ctx: &RuntimeContext,
    herdr: &PaneHost,
    mailbox: &Mailbox,
    peek: bool,
) -> Result<()> {
    let seat = may_acknowledge(
        ctx.herdr.pane.as_ref().map(|p| p.as_str()),
        |pane| herdr.pane_get(pane).ok().map(|p| p.pane_id),
        mailbox.pane_for("orchestrator").as_deref(),
    );
    if !peek && !seat {
        eprintln!(
            "horch inbox: this pane is not the orchestrator's, so the mail is shown, not acknowledged"
        );
    }
    print_mail(
        &Mail::under(&ctx.paths.state_root, mailbox.workspace_id()),
        &Reader::new(ctx, mailbox, "orchestrator"),
        peek || !seat,
    )
}

struct Reader<'a> {
    state_root: &'a std::path::Path,
    workspace: &'a str,
    role: &'a str,
}

impl<'a> Reader<'a> {
    fn new(ctx: &'a RuntimeContext, mailbox: &'a Mailbox, role: &'a str) -> Self {
        Reader {
            state_root: &ctx.paths.state_root,
            workspace: mailbox.workspace_id(),
            role,
        }
    }

    fn line(&self, mail: &horch_core::messaging::mail::Message) -> String {
        match message::full_text(self.state_root, self.workspace, self.role, &mail.text) {
            Some(text) => message::with_mail_id(&text, &mail.from, &mail.id.short()),
            None => mail.line(),
        }
    }
}

fn may_acknowledge(
    caller: Option<&str>,
    public_id: impl FnOnce(&str) -> Option<String>,
    orchestrator: Option<&str>,
) -> bool {
    let (Some(caller), Some(orchestrator)) = (caller, orchestrator) else {
        return true;
    };
    caller == orchestrator || public_id(caller).is_some_and(|id| id == orchestrator)
}

pub fn ack_role_mail(ctx: &RuntimeContext, role: &str) {
    let herdr = match ctx.herdr.workspace.as_ref() {
        Some(ws) => PaneHost::for_workspace(ctx, ws.as_str()),
        None => PaneHost::of(ctx),
    }
    .with_timeout(pane_list_timeout());
    let Ok(mailbox) = Mailbox::resolve_in(&herdr, ctx) else {
        return;
    };
    let mail = Mail::to_role(&ctx.paths.state_root, mailbox.workspace_id(), role);
    if let Err(error) = mail.ack_all() {
        eprintln!("horch: acknowledging the mail of {role} failed: {error:#}");
    }
}

fn print_mail(mail: &Mail, reader: &Reader, peek: bool) -> Result<()> {
    let pending = mail.pending()?;
    for message in &pending {
        output::println(&reader.line(message));
        if !peek {
            mail.ack(&message.id)?;
        }
    }
    let count = pending.len();
    let noun = if count == 1 { "message" } else { "messages" };
    if peek {
        output::println(&format!("{count} {noun} pending, not acknowledged"));
    } else {
        output::println(&format!("{count} {noun} acknowledged"));
    }
    Ok(())
}

fn pane_list_timeout() -> std::time::Duration {
    #[cfg(debug_assertions)]
    if let Some(ms) = std::env::var("HORCH_TEST_PANE_LIST_MS")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        return std::time::Duration::from_millis(ms);
    }
    std::time::Duration::from_secs(5)
}

pub fn remind_pending(ctx: &RuntimeContext) {
    if ctx
        .worker
        .as_ref()
        .and_then(|worker| worker.role.as_ref())
        .is_some()
    {
        return;
    }
    let herdr = match ctx.herdr.workspace.as_ref() {
        Some(ws) => PaneHost::for_workspace(ctx, ws.as_str()),
        None => PaneHost::of(ctx),
    }
    .with_timeout(pane_list_timeout());
    let Some(count) = Mailbox::resolve_in(&herdr, ctx)
        .ok()
        .and_then(|mailbox| {
            Mail::under(&ctx.paths.state_root, mailbox.workspace_id())
                .pending()
                .ok()
        })
        .map(|messages| messages.len())
        .filter(|count| *count > 0)
    else {
        return;
    };
    let (message, verb) = if count == 1 {
        ("message", "is")
    } else {
        ("messages", "are")
    };
    eprintln!("horch: {count} {message} {verb} not acknowledged; run horch inbox");
}

fn inbox_listing(roles: &[RoleEntry], channel_live: bool) -> String {
    let mut listing = String::new();
    for r in roles {
        let mark = match r.state {
            PaneState::Closed => "  (pane closed)",
            PaneState::Open | PaneState::Unknown => "",
        };
        let channel = if channel_live && r.role == "orchestrator" {
            "  (channel)"
        } else {
            ""
        };
        listing.push_str(&format!("{:<12} {}{mark}{channel}\n", r.role, r.pane));
    }
    listing
}

pub fn note(ctx: &RuntimeContext, text: &str) -> Result<std::process::ExitCode> {
    note_as(ctx, text, EventKind::Note)
}

pub fn note_fact(ctx: &RuntimeContext, text: &str) -> Result<std::process::ExitCode> {
    let added =
        horch_core::project_notes::record(&ctx.paths.state_root, &ctx.paths.project()?, text)?;
    output::println(if added {
        "Project fact recorded."
    } else {
        "Project fact already recorded."
    });
    if let Err(error) = record_fact(ctx, text) {
        eprintln!("horch note: the task ledger did not record the fact ({error:#})");
    }
    Ok(std::process::ExitCode::SUCCESS)
}

fn record_fact(ctx: &RuntimeContext, text: &str) -> Result<()> {
    let Some(mut store) = horch_core::taskledger::open_existing(ctx)? else {
        return Ok(());
    };
    store.immediate(|tx| {
        let Some((actor, subject)) = fact_author(ctx, tx)? else {
            return Ok(());
        };
        let about = About {
            run: Some(&subject.run_id),
            task: subject.task_id.as_deref(),
            worker: subject.worker_id.as_deref(),
        };
        util::event(tx, &about, actor, EventKind::Note, &format!("Fact: {text}"))
    })
}

fn fact_author(
    ctx: &RuntimeContext,
    conn: &rusqlite::Connection,
) -> Result<Option<(Actor, Subject)>> {
    let role = worker_var(ctx, |w| &w.role);
    if role.is_some_and(|role| role != "orchestrator") {
        let worker = match super::taskledger::worker_id_opt(ctx) {
            Some(id) => workers::find(conn, &id)?,
            None => None,
        };
        let subject = match worker {
            Some(worker) => workers::worker_subject(conn, &worker)?,
            None => None,
        };
        return Ok(subject.map(|s| (Actor::Worker, s)));
    }
    let Some(workspace) = &ctx.herdr.workspace else {
        return Ok(None);
    };
    let subject = workers::orchestrator_subject(conn, workspace.as_str())?;
    Ok(subject.map(|s| (Actor::Orchestrator, s)))
}

pub fn note_as(
    ctx: &RuntimeContext,
    text: &str,
    kind: EventKind,
) -> Result<std::process::ExitCode> {
    let record_id = worker_var(ctx, |w| &w.record_id);
    let worker_id = super::taskledger::worker_id_opt(ctx);
    if record_id.is_none() && worker_id.is_none() {
        require_env("HORCH_RECORD_ID", record_id.clone())?;
    }
    let session = record_id
        .as_deref()
        .map(|id| SessionLedger::open_in(ctx).and_then(|l| l.note(id, text)));
    let ledger = super::taskledger::progress_from_worker(ctx, kind, text);
    match (session, ledger) {
        (None, Ok(true)) | (Some(Ok(())), Ok(_)) => {}
        (None, Ok(false)) => bail!(
            "the task ledger has no worker {}",
            worker_id.unwrap_or_default()
        ),
        (None, Err(e)) => return Err(e),
        (Some(Ok(())), Err(e)) => {
            eprintln!("horch: the task ledger did not record the note: {e:#}")
        }
        (Some(Err(e)), Ok(true)) => {
            eprintln!("horch: the session record did not record the note: {e:#}")
        }
        (Some(Err(e)), _) => return Err(e),
    }
    if let Some(line) = super::taskledger::note_handoff_warning(ctx) {
        output::println(&line);
    }
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        super::compact::worker_note_context(ctx, text)
    }));
    std::panic::set_hook(hook);
    Ok(context_followup_exit(result))
}

fn context_followup_exit(result: std::thread::Result<Result<()>>) -> std::process::ExitCode {
    if let Ok(Err(error)) = result {
        eprintln!("horch note: context follow-up: {error:#}");
    }
    std::process::ExitCode::SUCCESS
}

#[cfg(test)]
fn quiet_note_check(ctx: &RuntimeContext, record_id: &str) -> Option<String> {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let ledger = SessionLedger::open_in(ctx).ok()?;
        let roster = super::load_roster_unwarned(ctx, None).ok()?;
        let loc = horch_core::usage::Locations::from_context(ctx);
        let cache = context::cache_dir(ctx);
        let src = Sources {
            ctx,
            ledger: &ledger,
            roster: &roster,
            loc: &loc,
            cache_dir: &cache,
        };
        note_check(&src, record_id).ok().flatten()
    }));
    std::panic::set_hook(hook);
    result.ok().flatten()
}

pub(crate) fn note_check(src: &Sources, record_id: &str) -> Result<Option<String>> {
    let record = src.ledger.get(record_id)?;
    let Some((row, tokens)) = warn_row(src, record) else {
        return Ok(None);
    };
    let key = if row.record.is_orchestrator() {
        "warning-orchestrator"
    } else {
        "warning"
    };
    let tokens = tokens.to_string();
    let threshold = row.threshold.to_string();
    let handoff = context::record_handoff(src.ctx, &row.record);
    let handoff = handoff.to_string_lossy();
    let vars = BTreeMap::from([
        ("role", row.record.role.as_str()),
        ("tokens", tokens.as_str()),
        ("threshold", threshold.as_str()),
        ("handoff", handoff.as_ref()),
    ]);
    let line = prompts::context_message(src.roster, key, &vars)?;
    context::warn_unrecorded(
        src,
        record_id,
        policy::EVENT_WARNED,
        &format!("tokens {tokens} threshold {threshold}"),
    );
    Ok(Some(line))
}

fn warn_row(
    src: &Sources,
    record: horch_core::execution::legacy::Record,
) -> Option<(context::Row, u64)> {
    if !record.execution_status().is_live() {
        return None;
    }
    let workspace = src.ctx.herdr.workspace.as_ref().map(|w| w.to_string());
    let row = context::build_row(src, record, workspace.as_deref());
    if !policy::should_warn(&row.inputs()) {
        return None;
    }
    let tokens = row.tokens()?;
    Some((row, tokens))
}

pub fn done(ctx: &RuntimeContext, summary: &str, unlanded: Option<&str>) -> Result<()> {
    warn_long("done", summary);
    if super::taskledger::is_ledger_worker(ctx) {
        let store = horch_core::taskledger::open(ctx)?;
        return super::taskledger::done_cmd(ctx, store, summary, unlanded);
    }
    done_then(ctx, summary, unlanded, &|| end_taskless_row(ctx))
}

fn end_taskless_row(ctx: &RuntimeContext) {
    use horch_core::taskledger::{model::WorkerStatus, workers};
    let Some(wid) = super::taskledger::worker_id_opt(ctx) else {
        return;
    };
    let ended =
        horch_core::taskledger::open(ctx).and_then(|s| match workers::find(s.conn(), &wid)? {
            Some(w) if w.task_id.is_none() => {
                workers::end(s.conn(), &wid, WorkerStatus::Done, "done", None).map(|_| ())
            }
            _ => Ok(()),
        });
    if let Err(e) = ended {
        eprintln!("horch done: the task ledger did not end worker {wid}: {e:#}");
    }
}

pub fn done_then(
    ctx: &RuntimeContext,
    summary: &str,
    unlanded: Option<&str>,
    after_mark_done: &dyn Fn(),
) -> Result<()> {
    let record_id = require_env("HORCH_RECORD_ID", worker_var(ctx, |w| &w.record_id))?;
    let role = require_env("HORCH_ROLE", worker_var(ctx, |w| &w.role))?;
    let pane_env = require_env(
        "HERDR_PANE_ID",
        ctx.herdr.pane.as_ref().map(|p| p.to_string()),
    )
    .context("horch done must run inside a herdr pane")?;
    let workspace = ctx.herdr.workspace.as_ref().map(|w| w.to_string());
    let budget = delivery::start_push_budget(delivery::done_push_budget(&ctx.settings.faults));
    if budget.is_some() {
        eprintln!("{CLOSING}");
    }

    let herdr = match workspace.as_deref() {
        Some(ws) => PaneHost::for_workspace(ctx, ws),
        None => PaneHost::of(ctx),
    };
    let steps = CliDone {
        ctx,
        outgoing: std::cell::RefCell::new(None),
        after_mark_done,
        backend: herdr.backend(),
        pane_env: &pane_env,
        unsettled: std::cell::RefCell::new(None),
        closes_later: std::cell::Cell::new(false),
    };
    let closed = lifecycle::done(
        &herdr,
        &steps,
        &DoneRequest {
            record_id: &record_id,
            role: &role,
            pane: &pane_env,
            workspace: workspace.as_deref(),
            summary,
            report_to: report_target(ctx, workspace.as_deref(), &role),
            unlanded,
        },
    );
    if steps.closes_later.get() {
        output::println(&format!(
            "The summary is recorded. This pane closes in {} s. End your turn now.",
            CLOSE_DELAY.as_secs()
        ));
        return closed;
    }
    steps.settle_now();
    if closed.is_ok() {
        finish_prime(ctx, &pane_env);
    }
    closed
}

fn finish_prime(ctx: &RuntimeContext, pane_env: &str) {
    horch_core::harness::prime::finish_pane(
        &ctx.paths.state_root,
        &ctx.bins.harness.prime,
        pane_env,
    );
}

const CLOSE_DELAY: std::time::Duration = std::time::Duration::from_secs(2);

pub fn close_pane(ctx: &RuntimeContext, pane: &str) -> Result<()> {
    std::io::copy(&mut std::io::stdin(), &mut std::io::sink())?;
    std::thread::sleep(CLOSE_DELAY);
    let host = PaneHost::of(ctx);
    let closed = host.pane_close(pane).or_else(|e| {
        if host.pane_get(pane).is_err() && host.server_reachable() {
            Ok(())
        } else {
            Err(e)
        }
    });
    if let Some(workspace) = &ctx.herdr.workspace {
        arrange::settle_after_close(ctx, workspace.as_str());
    }
    let pane_env = ctx.herdr.pane.as_ref().map_or(pane, |p| p.as_str());
    match (&closed, super::taskledger::worker_id_opt(ctx)) {
        (Ok(()), _) => finish_prime(ctx, pane_env),
        (Err(_), Some(id)) => horch_core::taskledger::supervisor::closed_own_pane(
            &ctx.paths.ledger_db,
            &id,
            pane,
            &closed,
        )?,
        (Err(_), None) => {}
    }
    closed
}

fn report_target(ctx: &RuntimeContext, workspace: Option<&str>, role: &str) -> ReportTarget {
    workspace
        .and_then(|w| Mailbox::in_context(ctx, w).read_brief(role).ok())
        .map_or(ReportTarget::Orchestrator, |b| b.report_to)
}

fn outside_repo(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        let git_not_found = cause
            .downcast_ref::<std::io::Error>()
            .is_some_and(|source| source.kind() == std::io::ErrorKind::NotFound);
        let not_work_tree = matches!(
            cause.downcast_ref::<GitError>(),
            Some(GitError::Failed { args, status: 128, .. })
                if args == &["rev-parse", "--show-toplevel"]
        );
        git_not_found || not_work_tree
    })
}

pub const CLOSING: &str = "closing: reporting to the orchestrator";

struct CliDone<'a> {
    ctx: &'a RuntimeContext,
    outgoing: std::cell::RefCell<Option<Outgoing<'a>>>,
    after_mark_done: &'a dyn Fn(),
    backend: Backend,
    pane_env: &'a str,
    unsettled: std::cell::RefCell<Option<String>>,
    closes_later: std::cell::Cell<bool>,
}

impl CliDone<'_> {
    fn settle_now(&self) {
        if let Some(workspace) = self.unsettled.take() {
            arrange::settle_after_close(self.ctx, &workspace);
        }
    }

    fn start_close(&self, pane: &str) -> Result<()> {
        let exe = self
            .ctx
            .bins
            .current_exe
            .clone()
            .context("the horch binary path is unknown")?;
        let pane_key = match self.backend {
            Backend::Herdr => "HERDR_PANE_ID",
            Backend::Hc => "HC_TERMINAL_ID",
        };
        let workspace = self.unsettled.borrow().clone();
        let worker_id = super::taskledger::worker_id_opt(self.ctx);
        let mut cmd = std::process::Command::new(&exe);
        cmd.args(["close-pane", pane])
            .env("HORCH_STATE_DIR", &self.ctx.paths.state_root)
            .env("HORCH_BACKEND", self.backend.as_str())
            .env(pane_key, self.pane_env)
            .envs(workspace.map(|w| ("HORCH_WORKSPACE_ID", w)))
            .envs(worker_id.map(|id| ("HORCH_WORKER_ID", id)))
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        let child =
            spawn_detached(&mut cmd).with_context(|| format!("starting {}", exe.display()))?;
        std::mem::forget(child);
        Ok(())
    }

    fn scan_unregistered(&self, dir: &std::path::Path) -> Result<Vec<String>> {
        Landing::new(
            self.ctx.bins.harness.git.clone(),
            self.ctx.paths.state_root.clone(),
        )
        .with_recorded_worktrees(super::worktree::recorded_worktrees(self.ctx))
        .unregistered(dir)
        .map(|scan| {
            super::worktree::note_skipped("done", &scan.skipped);
            scan.entries
                .into_iter()
                .map(|entry| {
                    format!(
                        "{} branch {} ahead {} dirty {}",
                        entry.path.display(),
                        entry.branch.as_deref().unwrap_or("detached"),
                        entry.ahead,
                        entry.dirty
                    )
                })
                .collect()
        })
    }

    fn drop_role_mail(&self, workspace: &str, role: &str) {
        let mail = Mail::to_role(&self.ctx.paths.state_root, workspace, role);
        if let Err(error) = mail.ack_all() {
            eprintln!("horch: acknowledging the mail of {role} failed: {error:#}");
        }
    }
}

impl DoneSteps for CliDone<'_> {
    fn open_claims(&self, record_id: &str) -> Result<Vec<ClaimLine>> {
        let landing = Landing::new(
            self.ctx.bins.harness.git.clone(),
            self.ctx.paths.state_root.clone(),
        );
        landing.reopen_landed_for_record(record_id)?;
        if !landing.record_has_open_claims(record_id)? {
            return Ok(Vec::new());
        }
        let dir = self.ctx.paths.project()?;
        landing
            .open_claims_for_record(&dir, record_id)?
            .into_iter()
            .map(|claim| claim_line(self.ctx, &landing, claim))
            .collect()
    }

    fn mark_unlanded(&self, record_id: &str, reason: &str) -> Result<Vec<ClaimLine>> {
        let landing = Landing::new(
            self.ctx.bins.harness.git.clone(),
            self.ctx.paths.state_root.clone(),
        );
        if !landing.record_has_open_claims(record_id)? {
            return Ok(Vec::new());
        }
        let dir = self.ctx.paths.project()?;
        let claims = landing.open_claims_for_record(&dir, record_id)?;
        claims
            .into_iter()
            .map(|claim| {
                let line = claim_line(self.ctx, &landing, claim.clone())?;
                landing.mark_unlanded(&dir, &claim.id, reason)?;
                Ok(line)
            })
            .collect()
    }

    fn unregistered(&self) -> Result<Vec<String>> {
        let dir = self.ctx.paths.project()?;
        let git = GitCli::new(self.ctx.bins.harness.git.clone());
        let Err(error) = git.toplevel(&dir) else {
            return self.scan_unregistered(&dir);
        };
        if outside_repo(&error) {
            Ok(Vec::new())
        } else {
            Err(error)
        }
    }

    fn mark_done(&self, record_id: &str, summary: &str) -> Result<()> {
        SessionLedger::open_in(self.ctx)?.done(record_id, summary)
    }

    fn recorded(&self, record_id: &str) -> Result<bool> {
        SessionLedger::open_in(self.ctx)?.done_recorded(record_id)
    }

    fn report_failed(&self, record_id: &str, error: &str) {
        let noted = SessionLedger::open_in(self.ctx)
            .and_then(|l| l.record_event(record_id, EVENT_REPORT_FAILED, error));
        if let Err(e) = noted {
            eprintln!("horch done: could not record the failed report ({e:#})");
        }
    }

    fn report_queued(&self, record_id: &str, error: &str) {
        let noted = SessionLedger::open_in(self.ctx)
            .and_then(|ledger| ledger.record_event(record_id, EVENT_REPORT_QUEUED, error));
        if let Err(event_error) = noted {
            eprintln!("horch done: could not record the queued report ({event_error:#})");
        }
    }

    fn queue_report(&self, line: &str) -> Result<()> {
        let sender = self.ctx.worker.as_ref().and_then(|w| w.role.clone());
        let line = NewLine {
            take_back: true,
            ..NewLine::new(sender, "orchestrator", line)
        };
        *self.outgoing.borrow_mut() = match queue_as(self.ctx, line)? {
            Queueing::New(outgoing) => Some(*outgoing),
            Queueing::Earlier(_) => None,
        };
        Ok(())
    }

    fn after_mark_done(&self) {
        (self.after_mark_done)();
    }

    fn push_report(&self) -> ReportStatus {
        match self.outgoing.borrow_mut().take().map(Outgoing::push) {
            None | Some(Ok(ReportStatus::Delivered)) => ReportStatus::Delivered,
            Some(Ok(queued @ ReportStatus::Queued(_))) => queued,
            Some(Err(error)) => ReportStatus::Queued(format!("{error:#}")),
        }
    }

    fn unregister(&self, workspace: &str, role: &str) {
        Mailbox::in_context(self.ctx, workspace).unregister(role);
        self.drop_role_mail(workspace, role);
    }

    fn try_unregister(&self, workspace: &str, role: &str) -> Result<()> {
        Mailbox::in_context(self.ctx, workspace).try_unregister(role)?;
        self.drop_role_mail(workspace, role);
        Ok(())
    }

    fn settle(&self, workspace: &str) {
        *self.unsettled.borrow_mut() = Some(workspace.to_string());
    }

    fn closes_later(&self, pane: &str) -> bool {
        match self.start_close(pane) {
            Ok(()) => self.closes_later.set(true),
            Err(e) => {
                eprintln!("horch done: closing the pane now ({e:#})");
                self.settle_now();
            }
        }
        self.closes_later.get()
    }

    fn record_session(&self, workspace: &str, role: &str, record_id: &str) -> Result<()> {
        launch::discover_now(
            self.ctx,
            &Mailbox::in_context(self.ctx, workspace),
            role,
            record_id,
        )
    }

    fn close_failed(&self, pane: &str, error: &anyhow::Error) {
        let Some(wid) = super::taskledger::worker_id_opt(self.ctx) else {
            return;
        };
        let failed = Err(anyhow::anyhow!("{error:#}"));
        let noted = horch_core::taskledger::supervisor::closed_own_pane(
            &self.ctx.paths.ledger_db,
            &wid,
            pane,
            &failed,
        );
        if let Err(e) = noted {
            eprintln!("horch done: the task ledger did not record the failed close ({e:#})");
        }
    }
}

fn claim_line(
    ctx: &RuntimeContext,
    landing: &Landing,
    claim: horch_core::vcs::landing::Claim,
) -> Result<ClaimLine> {
    let status = landing.status(&claim)?;
    let git = GitCli::new(ctx.bins.harness.git.clone());
    let sha = git
        .rev_parse(&ctx.paths.project()?, &claim.branch)?
        .or(claim.landed_commit)
        .unwrap_or_else(|| "unknown".into());
    Ok(ClaimLine {
        branch: claim.branch,
        short_sha: sha.chars().take(7).collect(),
        ahead: status.ahead,
        base: claim.base,
        path: claim.path,
    })
}

pub fn register(ctx: &mut RuntimeContext, role: &str) -> Result<()> {
    let (mailbox, pane_id, lock) = super::recipes::register_pane(
        ctx,
        role,
        &super::recipes::PaneIdentity::default(),
        role == "orchestrator",
    )?;
    drop(lock);
    println!(
        "registered {role} as {pane_id} in {}",
        mailbox.dir().display()
    );
    if role == "orchestrator" {
        super::taskledger_claim::at_register(ctx);
    }
    if role == "orchestrator"
        && !Mail::under(&ctx.paths.state_root, mailbox.workspace_id())
            .pending()?
            .is_empty()
    {
        super::mail::start_courier(ctx, mailbox.workspace_id())?;
    }
    Ok(())
}

fn worker_var(
    ctx: &RuntimeContext,
    field: impl Fn(&horch_core::runtime::WorkerEnv) -> &Option<String>,
) -> Option<String> {
    ctx.worker.as_ref().and_then(|w| field(w).clone())
}

fn require_env(key: &str, value: Option<String>) -> Result<String> {
    value.filter(|v| !v.is_empty()).with_context(|| {
        format!(
            "{key} is unset (this command runs inside a `horch spawn` worker pane). \
             Do not set it yourself: in Codex, a command with a variable prefix runs in \
             the sandbox and cannot reach the orchestrator. Run the plain horch command \
             from the project directory, and tell the operator if it fails again"
        )
    })
}

pub fn peek(ctx: &RuntimeContext, role: &str, lines: usize) -> Result<()> {
    let mailbox = Mailbox::resolve_in(&PaneHost::of(ctx).with_timeout(pane_list_timeout()), ctx)?;
    let herdr =
        PaneHost::for_workspace(ctx, mailbox.workspace_id()).with_timeout(pane_list_timeout());
    let pane = mailbox
        .pane_for(role)
        .with_context(|| format!("role '{role}' is not registered"))?;
    let screen = herdr.pane_read(&pane, "recent-unwrapped")?;
    let tail: Vec<_> = screen
        .trim_end_matches('\n')
        .lines()
        .rev()
        .take(lines)
        .collect();
    for line in tail.into_iter().rev() {
        output::println(line);
    }
    Ok(())
}

fn sync_question_waits(ctx: &RuntimeContext, workspace: &str) -> Result<()> {
    if !ctx.paths.ledger_db.exists() {
        return Ok(());
    }
    let store = horch_core::taskledger::open(ctx)?;
    horch_core::taskledger::workers::sync_questions(store.conn(), &ctx.paths.state_root, workspace)
}

fn ledger_role_state(ctx: &RuntimeContext, workspace: &str, role: &str) -> String {
    if !ctx.paths.ledger_db.exists() {
        return String::new();
    }
    let Ok(store) = horch_core::taskledger::open(ctx) else {
        return String::new();
    };
    horch_core::taskledger::workers::role_state(store.conn(), workspace, role).unwrap_or_default()
}

fn ledger_role_ended(ctx: &RuntimeContext, workspace: &str, role: &str) -> bool {
    if !ctx.paths.ledger_db.exists() {
        return false;
    }
    horch_core::taskledger::open(ctx)
        .and_then(|store| {
            horch_core::taskledger::workers::role_ended(store.conn(), workspace, role)
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn mut_02_horch_done_reports_to_the_target_of_the_brief() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = RuntimeContext::from_env(&horch_core::runtime::MapEnv::new(tmp.path()).with(
            "HORCH_STATE_DIR",
            tmp.path().join("state").to_str().unwrap(),
        ))
        .unwrap();
        let target = || report_target(&ctx, Some("w1"), "sonnet-1");
        assert_eq!(target(), ReportTarget::Orchestrator, "no brief");
        let brief: horch_core::messaging::brief::Brief =
            serde_json::from_value(serde_json::json!({
                "role": "sonnet-1",
                "teammate": "sonnet",
                "agent": "claude",
                "model": "sonnet",
                "record_id": "r1",
                "session_id": "",
                "resume": false,
                "project_dir": "/p",
                "report_to": "none",
            }))
            .unwrap();
        Mailbox::in_context(&ctx, "w1").write_brief(&brief).unwrap();
        assert_eq!(target(), ReportTarget::None, "report_to none");
    }

    fn register_ctx(dir: &std::path::Path) -> (RuntimeContext, std::path::PathBuf) {
        let bin = dir.join("herdr");
        let warm = crate::test_support::write_warmed(
            &bin,
            "#!/bin/sh\n\
             case \"$*\" in\n\
             'pane get p2') echo '{\"result\":{\"pane\":{\"pane_id\":\"p2\",\"workspace_id\":\"w1\"}}}' ;;\n\
             warm*) ;;\n\
             *) exit 1 ;;\n\
             esac\n",
            &["warm"],
        );
        assert!(warm.status.success());
        let db = dir.join("ledger.sqlite3");
        let ctx = RuntimeContext::from_env(
            &horch_core::runtime::MapEnv::new("/")
                .with_exe("/opt/horch/bin/horch")
                .with("HORCH_STATE_DIR", dir.join("state").to_str().unwrap())
                .with("HORCH_LEDGER_DB", db.to_str().unwrap())
                .with("HORCH_HERDR_BIN", bin.to_str().unwrap())
                .with("HERDR_PANE_ID", "p2"),
        )
        .unwrap();
        let locks = horch_core::taskledger::orchestrator::lock_dir(&db);
        std::fs::create_dir_all(&locks).unwrap();
        (ctx, locks)
    }

    #[test]
    fn trf_39_register_refuses_the_orchestrator_role_while_another_holds_the_lock() {
        use horch_core::taskledger::orchestrator;
        let dir = tempfile::tempdir().unwrap();
        let (mut ctx, locks) = register_ctx(dir.path());
        let _live = orchestrator::lock(&locks, "w1").unwrap().unwrap();
        let mailbox = Mailbox::under(&ctx.paths.state_root, "w1");
        std::fs::create_dir_all(mailbox.dir()).unwrap();
        mailbox.register_role("orchestrator", "p1").unwrap();

        let err = register(&mut ctx, "orchestrator").unwrap_err().to_string();
        assert_eq!(
            err,
            format!(
                "an orchestrator already runs in workspace w1 (PID {}); \
                 1 workspace has 1 orchestrator",
                std::process::id()
            )
        );
        assert!(!err.contains('\n'), "1 line: {err}");
        assert_eq!(mailbox.pane_for("orchestrator").as_deref(), Some("p1"));

        register(&mut ctx, "dev-1").unwrap();
        assert_eq!(mailbox.pane_for("dev-1").as_deref(), Some("p2"));
    }

    #[test]
    fn trf_39_register_takes_the_orchestrator_role_when_the_lock_is_free() {
        use horch_core::taskledger::orchestrator;
        let dir = tempfile::tempdir().unwrap();
        let (mut ctx, locks) = register_ctx(dir.path());

        register(&mut ctx, "orchestrator").unwrap();
        let mailbox = Mailbox::under(&ctx.paths.state_root, "w1");
        assert_eq!(mailbox.pane_for("orchestrator").as_deref(), Some("p2"));
        assert!(
            orchestrator::lock(&locks, "w1").unwrap().is_some(),
            "register frees the lock when it ends"
        );
    }

    #[test]
    fn a_failed_close_of_a_ledger_worker_is_recorded_for_its_supervisor() {
        use horch_core::runtime::MapEnv;
        use horch_core::taskledger::runs::{self, NewRun};
        use horch_core::taskledger::workers::{self, NewWorker};
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("ledger.sqlite3");
        let mut store = horch_core::taskledger::Store::open(&db).unwrap();
        let wid = store
            .immediate(|tx| {
                let run = runs::create(
                    tx,
                    dir.path(),
                    &NewRun {
                        slug: "r1".into(),
                        ..Default::default()
                    },
                )?;
                workers::insert(
                    tx,
                    &NewWorker {
                        run_id: run.run_id,
                        persona: "agy".into(),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        let rows = || -> i64 {
            store
                .conn()
                .query_row(
                    "SELECT COUNT(*) FROM stops WHERE requested_by = 'self'
                     AND target = 'pane' AND result = 'error' AND reason LIKE '%unreachable%'",
                    [],
                    |r| r.get(0),
                )
                .unwrap()
        };
        let close_failed = |worker: Option<&str>| {
            let mut env = MapEnv::new(dir.path())
                .with("HOME", &dir.path().to_string_lossy())
                .with("HORCH_LEDGER_DB", &db.to_string_lossy());
            if let Some(id) = worker {
                env = env.with("HORCH_WORKER_ID", id);
            }
            let ctx = RuntimeContext::from_env(&env).unwrap();
            let steps = CliDone {
                ctx: &ctx,
                outgoing: std::cell::RefCell::new(None),
                after_mark_done: &|| {},
                backend: Backend::Herdr,
                pane_env: "p1",
                unsettled: std::cell::RefCell::new(None),
                closes_later: std::cell::Cell::new(false),
            };
            steps.close_failed("p1", &anyhow::anyhow!("herdr is unreachable"));
        };
        close_failed(None);
        assert_eq!(rows(), 0);
        close_failed(Some(&wid));
        assert_eq!(rows(), 1);
    }

    #[test]
    fn trf_45_note_and_ledger_progress_are_1_command_and_write_no_json() {
        use horch_core::runtime::MapEnv;
        use horch_core::taskledger::runs::{self, NewRun};
        use horch_core::taskledger::workers::{self, NewWorker};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        let state = dir.path().join("state");
        std::fs::create_dir_all(&root).unwrap();
        let db = dir.path().join("ledger.sqlite3");
        let mut store = horch_core::taskledger::Store::open(&db).unwrap();
        let wid = store
            .immediate(|tx| {
                let run = runs::create(
                    tx,
                    &root,
                    &NewRun {
                        slug: "r1".into(),
                        ..Default::default()
                    },
                )?;
                let id = workers::insert(
                    tx,
                    &NewWorker {
                        run_id: run.run_id,
                        persona: "opus".into(),
                        role: Some("opus-1".into()),
                        legacy_record_id: Some("r-1".into()),
                        ..Default::default()
                    },
                )?;
                tx.execute(
                    "UPDATE workers SET status = 'working' WHERE worker_id = ?1",
                    [&id],
                )?;
                Ok(id)
            })
            .unwrap();
        let ctx = |record: Option<&str>, worker: Option<&str>| {
            let mut env = MapEnv::new(&root)
                .with("HOME", &dir.path().to_string_lossy())
                .with("HORCH_STATE_DIR", &state.to_string_lossy())
                .with("HORCH_LEDGER_DB", &db.to_string_lossy())
                .with("HORCH_PROJECT_DIR", &root.to_string_lossy())
                .with("HORCH_ROLE", "opus-1");
            if let Some(id) = record {
                env = env.with("HORCH_RECORD_ID", id);
            }
            if let Some(id) = worker {
                env = env.with("HORCH_WORKER_ID", id);
            }
            RuntimeContext::from_env(&env).unwrap()
        };
        let both = ctx(Some("r-1"), Some(&wid));
        SessionLedger::open_in(&both)
            .unwrap()
            .add(horch_core::execution::records::NewRecord {
                record_id: "r-1",
                agent: "claude",
                tier: "opus",
                model: "opus",
                role: "opus-1",
                session_id: None,
                task: "t",
                phase: None,
            })
            .unwrap();

        note(&both, "step one").unwrap();
        note_as(&both, "milestone", EventKind::Progress).unwrap();
        note_as(&ctx(None, Some(&wid)), "ledger only", EventKind::Progress).unwrap();
        let err = note(&ctx(None, None), "x").unwrap_err();
        assert!(format!("{err:#}").contains("HORCH_RECORD_ID"), "{err:#}");

        let history: Vec<String> = SessionLedger::open_in(&both)
            .unwrap()
            .get("r-1")
            .unwrap()
            .history
            .into_iter()
            .filter(|h| h.event == "note")
            .map(|h| h.text)
            .collect();
        assert_eq!(history, ["step one", "milestone"]);
        let texts: Vec<String> = store
            .conn()
            .prepare("SELECT text FROM events WHERE worker_id = ?1 AND kind IN ('note', 'progress') ORDER BY rowid")
            .unwrap()
            .query_map([&wid], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(texts, ["step one", "milestone", "ledger only"]);
        let json: Vec<_> = std::fs::read_dir(&state)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".json"))
            .collect();
        assert!(json.is_empty(), "{json:?}");
    }

    fn run_with_orchestrator(dir: &std::path::Path) -> RuntimeContext {
        use horch_core::taskledger::runs::{self, NewRun};
        let state = dir.join("state");
        let db = dir.join("ledger.sqlite3");
        let new = NewRun {
            slug: "r1".into(),
            workspace_id: Some("w1".into()),
            ..Default::default()
        };
        horch_core::taskledger::Store::open(&db)
            .unwrap()
            .immediate(|tx| runs::create(tx, dir, &new))
            .unwrap();
        RuntimeContext::from_env(
            &horch_core::runtime::MapEnv::new("/")
                .with_exe("/usr/bin/true")
                .with("HORCH_STATE_DIR", &state.to_string_lossy())
                .with("HORCH_LEDGER_DB", &db.to_string_lossy())
                .with("HORCH_WORKSPACE_ID", "w1")
                .with("HORCH_HERDR_BIN", "/usr/bin/false"),
        )
        .unwrap()
    }

    fn message_events(ctx: &RuntimeContext) -> Vec<(String, String)> {
        horch_core::taskledger::open(ctx)
            .unwrap()
            .conn()
            .prepare("SELECT actor, text FROM events WHERE mail_id IS NOT NULL ORDER BY event_id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    #[test]
    fn a_redelivered_message_has_1_event_and_leaves_no_second_spool() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = run_with_orchestrator(dir.path());
        let text = "x".repeat(message::MAX_INLINE + 1);
        for _ in 0..2 {
            horch_core::messaging::mail::keyed("wake-1", || {
                tell_as(&ctx, Some(HORCH.into()), "orchestrator", &text)
            })
            .unwrap();
        }
        assert_eq!(message_events(&ctx), [("horch".to_string(), text)]);
        let owner = std::fs::read_dir(dir.path().join("evidence"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        let spools = std::fs::read_dir(owner.path().join("messages")).unwrap();
        assert_eq!(spools.count(), 1);
    }

    #[test]
    fn a_message_that_its_caller_recorded_gets_mail_and_no_event() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = run_with_orchestrator(dir.path());
        let operator = || Some("operator".to_string());
        tell_recorded(&ctx, operator(), "orchestrator", "NOTE: Review passed").unwrap();
        assert_eq!(message_events(&ctx), []);
        let mail = Mail::under(&ctx.paths.state_root, "w1").pending().unwrap();
        assert_eq!(mail.len(), 1);

        tell_as(&ctx, operator(), "orchestrator", "NOTE: asks").unwrap();
        assert_eq!(
            message_events(&ctx),
            [("operator".to_string(), "NOTE: asks".to_string())]
        );
    }

    #[test]
    fn trf_25_an_answer_line_names_the_question_id() {
        assert_eq!(
            answer_line("0a1b2c3d", "Use A"),
            "[orchestrator re #0a1b2c3d] Use A"
        );
        assert_eq!(
            answer_line("0a1b2c3d", "  [orchestrator] Use A"),
            "[orchestrator re #0a1b2c3d] Use A"
        );
    }

    #[test]
    fn trf_25_an_answer_goes_only_to_the_role_that_asked() {
        assert!(check_answer_role("opus-1", "opus-1", "0a1b2c3d").is_ok());
        let err = check_answer_role("opus-1", "opus-2", "0a1b2c3d")
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("horch tell opus-1 --answers 0a1b2c3d"),
            "{err}"
        );
    }

    #[test]
    fn a_durable_line_without_a_courier_is_taken_back() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = RuntimeContext::from_env(
            &horch_core::runtime::MapEnv::new("/")
                .with("HORCH_STATE_DIR", &tmp.path().to_string_lossy())
                .with_exe("/nonexistent/horch"),
        )
        .unwrap();
        let err = enqueue_durable(
            &ctx,
            &DurableLine {
                workspace: "w1",
                role: "orchestrator",
                from: "opus-1",
                line: "[opus-1] DONE: x",
                original: "DONE: x",
            },
            Courier::NowTakeBackOnFailure,
        )
        .unwrap_err();
        assert!(format!("{err:#}").contains("mail courier"), "{err:#}");
        let mail = Mail::under(&ctx.paths.state_root, "w1");
        assert!(mail.pending().unwrap().is_empty(), "no mail stays queued");
    }

    #[test]
    fn courier_pick_names_each_flag_pair() {
        assert_eq!(Courier::pick(false, false), Courier::Later);
        assert_eq!(Courier::pick(false, true), Courier::Later);
        assert_eq!(Courier::pick(true, false), Courier::NowKeepOnFailure);
        assert_eq!(Courier::pick(true, true), Courier::NowTakeBackOnFailure);
    }

    #[test]
    fn a_durable_wake_without_a_courier_stays_queued() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = RuntimeContext::from_env(
            &horch_core::runtime::MapEnv::new("/")
                .with("HORCH_STATE_DIR", &tmp.path().to_string_lossy())
                .with_exe("/nonexistent/horch"),
        )
        .unwrap();
        enqueue_durable(
            &ctx,
            &DurableLine {
                workspace: "w1",
                role: "orchestrator",
                from: "horch",
                line: "[horch] all tasks are done",
                original: "all tasks are done",
            },
            Courier::NowKeepOnFailure,
        )
        .expect("the wake stays queued");
        let mail = Mail::under(&ctx.paths.state_root, "w1");
        assert_eq!(
            mail.pending().unwrap().len(),
            1,
            "the wake stays in the mail"
        );
    }

    #[test]
    fn inbox_listing_marks_closed_panes() {
        let roles = [RoleEntry {
            role: "sonnet-1".into(),
            pane: "p2".into(),
            state: PaneState::Closed,
        }];
        assert_eq!(
            inbox_listing(&roles, false),
            "sonnet-1     p2  (pane closed)\n"
        );
    }

    #[test]
    fn arc_30_inbox_marks_a_live_relay() {
        let roles = [
            RoleEntry {
                role: "orchestrator".into(),
                pane: "p1".into(),
                state: PaneState::Open,
            },
            RoleEntry {
                role: "sonnet-1".into(),
                pane: "p2".into(),
                state: PaneState::Open,
            },
        ];
        assert_eq!(
            inbox_listing(&roles, true),
            "orchestrator p1  (channel)\nsonnet-1     p2\n"
        );
    }

    #[test]
    fn w2_an_unset_variable_says_not_to_set_it_inline() {
        let text = require_env("HORCH_RECORD_ID", None)
            .unwrap_err()
            .to_string();
        assert!(text.starts_with("HORCH_RECORD_ID is unset"), "{text}");
        assert!(text.contains("Do not set it yourself"), "{text}");
        assert_eq!(require_env("HORCH_ROLE", Some("r".into())).unwrap(), "r");
    }

    fn failed(status: i32, args: &[&str]) -> anyhow::Error {
        GitError::Failed {
            args: args.iter().map(|a| a.to_string()).collect(),
            status,
            stderr: String::new(),
        }
        .into()
    }

    #[test]
    fn outside_repo_means_no_git_or_no_work_tree() {
        let toplevel = ["rev-parse", "--show-toplevel"];
        assert!(outside_repo(&failed(128, &toplevel)));
        assert!(!outside_repo(&failed(1, &toplevel)));
        assert!(!outside_repo(&failed(128, &["status"])));
        let missing = anyhow::Error::new(std::io::Error::from(std::io::ErrorKind::NotFound));
        assert!(outside_repo(&missing.context("running git")));
        let denied = anyhow::Error::new(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
        assert!(!outside_repo(&denied));
    }

    #[test]
    fn a_line_to_an_unregistered_role_names_the_known_roles() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = RuntimeContext::from_env(
            &horch_core::runtime::MapEnv::new("/")
                .with("HORCH_STATE_DIR", &tmp.path().to_string_lossy())
                .with_exe("/nonexistent/horch"),
        )
        .unwrap();
        let herdr = PaneHost::herdr_bin(&ctx.bins.harness.herdr);
        let mailbox = Mailbox::under(&ctx.paths.state_root, "w1");
        let tell = |role, sender| {
            not_registered(&Tell {
                ctx: &ctx,
                herdr: &herdr,
                mailbox: &mailbox,
                role,
                sender,
            })
            .to_string()
        };
        let dir = mailbox.dir().display().to_string();
        assert_eq!(
            tell("sonnet-9", Some("sonnet-1")),
            format!("role 'sonnet-9' is not registered in {dir}\n       known roles: none yet")
        );
        let hinted = tell("orchestrator", Some("sonnet-1"));
        assert!(
            hinted.contains("no orchestrator runs in this workspace"),
            "{hinted}"
        );
        let operator = tell("orchestrator", None);
        assert!(!operator.contains("no orchestrator runs"), "{operator}");
    }

    #[test]
    fn only_the_orchestrator_pane_acknowledges_the_inbox() {
        let public = |pane: &str| Some(format!("w1:{pane}"));
        assert!(may_acknowledge(Some("p1"), public, Some("w1:p1")));
        assert!(may_acknowledge(Some("w1:p1"), |_| None, Some("w1:p1")));
        assert!(!may_acknowledge(Some("p2"), public, Some("w1:p1")));
        assert!(!may_acknowledge(Some("w1:p2"), |_| None, Some("w1:p1")));
        assert!(may_acknowledge(None, public, Some("w1:p1")));
        assert!(may_acknowledge(Some("p2"), public, None));
    }

    #[test]
    fn tell_waits_only_the_rest_of_the_grace() {
        let grace = Duration::from_secs(30);
        let left = |s| grace_left(Some(Duration::from_secs(s)), grace);
        assert_eq!(left(0), grace);
        assert_eq!(left(29), Duration::from_secs(1));
        assert_eq!(left(30), Duration::ZERO);
        assert_eq!(left(3600), Duration::ZERO);
        assert_eq!(grace_left(None, grace), Duration::ZERO);
    }

    mod note_warning {
        use super::super::context::testkit::*;
        use super::super::*;

        fn sonnet_handoff(w: &World) -> String {
            w.ctx
                .paths
                .state_root
                .join("handoffs/w1/sonnet-1-whats-next.md")
                .display()
                .to_string()
        }

        fn sonnet_warning(w: &World) -> String {
            let handoff = sonnet_handoff(w);
            let vars = BTreeMap::from([
                ("role", "sonnet-1"),
                ("tokens", "311225"),
                ("threshold", "300000"),
                ("handoff", handoff.as_str()),
            ]);
            prompts::context_message(&w.roster, "warning", &vars).unwrap()
        }

        fn note_in(w: &World, id: &str, text: &str) -> Option<String> {
            w.ledger.note(id, text).unwrap();
            note_check(&w.sources(), id).ok().flatten()
        }

        #[test]
        fn ctx_10_note_warns_once_over_threshold() {
            let w = World::new();
            w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(OVER));
            let first = note_in(&w, "r-1", "step 1 done");
            let handoff = sonnet_handoff(&w);
            assert_eq!(
                first,
                Some(format!(
                    "NOTE: Context warning. Your context is 311225 tokens. Your threshold is \
                     300000 tokens. This horch note call is your stopping point. Do not start \
                     new work. Write {handoff} with the \
                     horch:handoff skill. Then run: horch note \"handoff: \
                     {handoff}\". Then send: horch tell \
                     orchestrator \"[sonnet-1] NOTE: COMPACT-READY \
                     {handoff}\". Then end your turn. If DONE WHEN \
                     is met, run horch ledger finish, then horch ledger done (or horch done) instead."
                ))
            );
            assert_eq!(first, Some(sonnet_warning(&w)));
            assert_eq!(note_in(&w, "r-1", "step 2 done"), None);
            let events: Vec<String> = w.history("r-1").into_iter().map(|(e, _)| e).collect();
            assert_eq!(events, ["spawned", "note", "context-warned", "note"]);
        }

        #[test]
        fn ctx_10_note_silent_on_unknown_pending_or_error() {
            let w = World::new();
            w.worker(
                "r-none",
                "sonnet-1",
                "claude",
                "sonnet",
                Some("99999999-9999-4999-8999-999999999999"),
            );
            w.worker("r-pend", "sonnet-2", "claude", "sonnet", Some(PENDING));
            w.worker("r-ag", "ag-1", "antigravity", "antigravity", Some("s-ag"));
            for id in ["r-none", "r-pend", "r-ag"] {
                assert_eq!(note_in(&w, id, "x"), None, "{id}");
                assert_eq!(w.events(id, "note"), ["x"], "{id}");
                assert!(w.events(id, policy::EVENT_WARNED).is_empty(), "{id}");
            }

            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let broken = w.tmp.path().join("broken-roster");
                std::fs::create_dir_all(&broken).unwrap();
                std::fs::set_permissions(&broken, std::fs::Permissions::from_mode(0o000)).unwrap();
                let bad = World::with_env(&fixture_home(), |e| {
                    e.with("HORCH_TEAMMATES_DIR", &broken.to_string_lossy())
                });
                assert!(super::super::super::load_roster_unwarned(&bad.ctx, None).is_err());
                bad.worker("r-1", "sonnet-1", "claude", "sonnet", Some(OVER));
                bad.ledger.note("r-1", "x").unwrap();
                let line = quiet_note_check(&bad.ctx, "r-1");
                std::fs::set_permissions(&broken, std::fs::Permissions::from_mode(0o700)).unwrap();
                assert_eq!(line, None);
                assert_eq!(bad.events("r-1", "note"), ["x"]);
            }
        }

        #[test]
        fn ctx_10_note_warns_again_after_compaction() {
            let w = World::new();
            w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(OVER));
            w.event_at(
                "r-1",
                "2026-10-06T10:00:00Z",
                policy::EVENT_WARNED,
                "tokens 311225 threshold 300000",
            );
            assert_eq!(note_in(&w, "r-1", "x"), None, "asked in this cycle");
            w.event_at(
                "r-1",
                "2026-10-06T10:05:00Z",
                policy::EVENT_COMPACTED,
                "311225 -> 10486 tokens; handoff h",
            );
            assert_eq!(note_in(&w, "r-1", "y"), Some(sonnet_warning(&w)));
        }

        #[cfg(unix)]
        #[test]
        fn ctx_10_note_warns_with_a_read_only_cache_dir() {
            use std::os::unix::fs::PermissionsExt;
            let w = World::new();
            w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(OVER));
            std::fs::create_dir_all(&w.cache).unwrap();
            std::fs::set_permissions(&w.cache, std::fs::Permissions::from_mode(0o500)).unwrap();
            let line = note_in(&w, "r-1", "x");
            std::fs::set_permissions(&w.cache, std::fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(line, Some(sonnet_warning(&w)));
            assert!(!w.cache.join("markers").exists());
        }

        #[test]
        fn a_saved_note_with_a_refused_compaction_follow_up_exits_0() {
            let success = std::process::ExitCode::SUCCESS;
            let refused = Err(anyhow::anyhow!("handoff file is missing"));
            assert_eq!(context_followup_exit(Ok(refused)), success);
            assert_eq!(context_followup_exit(Ok(Ok(()))), success);
            assert_eq!(context_followup_exit(Err(Box::new("panic"))), success);
        }
    }
}
