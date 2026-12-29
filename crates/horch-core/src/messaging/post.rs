use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};

use crate::execution::lifecycle::ReportStatus;
use crate::messaging::mail::{self, Enqueued, Id, Mail, Message};
use crate::messaging::mailbox::Mailbox;
use crate::messaging::{channel, delivery, message};
use crate::runtime::RuntimeContext;
use crate::taskledger::evidence::{self, Evidence, NewRunFile};
use crate::taskledger::model::{Actor, EventKind, RunFileKind};
use crate::taskledger::orchestrator_heartbeat::is_heartbeat;
use crate::taskledger::util;
use crate::taskledger::workers::{self, MessageEnds, MessageEvent, Subject};
use crate::workspace::paneshell::shell_word;
use crate::workspace::PaneHost;

const HORCH: &str = "horch";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sender<'a> {
    Untagged,
    Role(&'a str),
    Horch,
}

impl<'a> Sender<'a> {
    pub fn of(ctx: &'a RuntimeContext) -> Self {
        ctx.worker
            .as_ref()
            .and_then(|w| w.role.as_deref())
            .map_or(Sender::Untagged, Sender::Role)
    }

    fn name(self) -> Option<&'a str> {
        match self {
            Sender::Untagged => None,
            Sender::Role(role) => Some(role),
            Sender::Horch => Some(HORCH),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventBy {
    Post,
    Caller,
}

pub struct Line<'a> {
    pub from: Sender<'a>,
    pub to: &'a str,
    pub text: &'a str,
    pub event: EventBy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CourierFailure {
    KeepMail,
    TakeBack,
}

pub fn send(ctx: &RuntimeContext, line: &Line) -> Result<ReportStatus> {
    let _budget = (line.from.name() == Some(HORCH))
        .then(|| delivery::start_push_budget(delivery::done_push_budget(&ctx.settings.faults)))
        .flatten();
    queue(ctx, line, CourierFailure::KeepMail)?.push()
}

pub fn answer(
    ctx: &RuntimeContext,
    role: &str,
    question: &str,
    text: &str,
) -> Result<ReportStatus> {
    let line = Line {
        from: Sender::of(ctx),
        to: role,
        text,
        event: EventBy::Post,
    };
    queue_line(ctx, &line, CourierFailure::KeepMail, Some(question))?.push()
}

pub fn queue<'a>(
    ctx: &'a RuntimeContext,
    line: &Line,
    on_failure: CourierFailure,
) -> Result<Queued<'a>> {
    queue_line(ctx, line, on_failure, None)
}

pub struct Queued<'a>(Stage<'a>);

enum Stage<'a> {
    New(Box<Outgoing<'a>>),
    Earlier(ReportStatus),
}

impl Queued<'_> {
    pub fn push(self) -> Result<ReportStatus> {
        match self.0 {
            Stage::New(outgoing) => outgoing.push(),
            Stage::Earlier(status) => Ok(status),
        }
    }

    pub fn leave_to_courier(self) -> Result<ReportStatus> {
        let outgoing = match self.0 {
            Stage::New(outgoing) => outgoing,
            Stage::Earlier(status) => return Ok(status),
        };
        if outgoing.courier_after {
            mail::start_courier(outgoing.ctx, outgoing.mailbox.workspace_id())?;
        }
        Ok(ReportStatus::Queued(
            "the courier types it when the pane is idle".into(),
        ))
    }
}

fn queue_line<'a>(
    ctx: &'a RuntimeContext,
    new: &Line,
    on_failure: CourierFailure,
    answers: Option<&str>,
) -> Result<Queued<'a>> {
    let (role, sender) = (new.to, new.from.name());
    let mailbox = Mailbox::resolve_in(&PaneHost::of(ctx).until(delivery::push_deadline()), ctx)
        .context("horch tell must run inside a herdr pane, or with HORCH_WORKSPACE_ID set")?;
    let workspace = mailbox.workspace_id();
    let herdr = PaneHost::for_workspace(ctx, workspace).until(delivery::push_deadline());
    let text = match sender {
        Some(HORCH) => Cow::Owned(mail::horch_line(new.text)),
        _ => Cow::Borrowed(new.text),
    };
    let question = answers
        .map(|key| open_question(ctx, workspace, role, key))
        .transpose()?;
    let asked = question.as_ref().map(|q| q.id.short());
    let mut trail = Trail::begin(ctx, workspace, new, &text, asked.as_deref());
    let full = match (&asked, sender) {
        (Some(id), _) => answer_line(id, &text),
        (None, Some(me)) => message::ensure_tag(&text, me),
        (None, None) => text.to_string(),
    };
    let line = fit_line(ctx, workspace, sender, role, full, trail.as_mut())?;
    let durable = is_durable(sender, role) && !is_heartbeat(&text);
    let courier_now = durable && delivery::push_time_left().is_some();
    let mut outgoing = Outgoing {
        ctx,
        herdr,
        target: mailbox.pane_for(role),
        mailbox,
        role: role.to_string(),
        sender: sender.map(str::to_string),
        line,
        durable,
        queued: None,
        courier_after: durable && !courier_now,
        answers: question.map(|q| q.id.as_str().to_string()),
        trail,
    };
    if let (true, Some(from)) = (durable, sender) {
        let courier = Courier::pick(courier_now, on_failure);
        if let Some(status) = outgoing.store(from, &text, courier)? {
            return Ok(Queued(Stage::Earlier(status)));
        }
    }
    Ok(Queued(Stage::New(Box::new(outgoing))))
}

fn is_durable(sender: Option<&str>, role: &str) -> bool {
    match sender {
        Some(HORCH) => true,
        Some(_) => role == "orchestrator",
        None => false,
    }
}

fn open_question(ctx: &RuntimeContext, workspace: &str, role: &str, key: &str) -> Result<Message> {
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
        bail!(
            "question #{short} is from {asker}, not {role}; run (write a ' in the answer as '\\''): horch tell {} --answers {short} '<answer>'",
            shell_word(asker)
        );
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

impl Outgoing<'_> {
    fn store(
        &mut self,
        from: &str,
        original: &str,
        courier: Courier,
    ) -> Result<Option<ReportStatus>> {
        let (ctx, workspace) = (self.ctx, self.mailbox.workspace_id());
        let enqueued = enqueue_durable(
            ctx,
            &DurableLine {
                workspace,
                role: &self.role,
                from,
                line: &self.line,
                original,
            },
            courier,
        )?;
        if enqueued.already_published {
            if let Some(trail) = &self.trail {
                trail.drop_spool();
            }
            return Ok(Some(earlier(ctx, workspace, &self.role, &enqueued.id)));
        }
        let id = enqueued.id;
        self.line = message::with_mail_id(&self.line, from, &id.short());
        if let Some(mut trail) = self.trail.take() {
            trail.mail_id = id.short();
            trail.record(ctx);
        }
        self.queued = Some(id);
        if self.to_orchestrator() {
            if let Err(error) = sync_question_waits(ctx, workspace) {
                eprintln!(
                    "horch tell: question wait projection failed ({error:#}); mail remains durable"
                );
            }
        }
        Ok(None)
    }

    fn push(self) -> Result<ReportStatus> {
        let mail = Mail::under(&self.ctx.paths.state_root, self.mailbox.workspace_id());
        let gone = self.target.is_none()
            && ledger_role_ended(self.ctx, self.mailbox.workspace_id(), &self.role);
        let pushed = self.deliver(&mail)?;
        self.record_push(&pushed);
        self.start_courier_after();
        if self.durable {
            return Ok(self.durable_status(pushed));
        }
        if let Some(id) = &self.answers {
            return self.close_answered(id, &mail, pushed, gone);
        }
        pushed?;
        self.record_trail();
        Ok(ReportStatus::Delivered)
    }

    fn to_orchestrator(&self) -> bool {
        self.role == "orchestrator"
    }

    fn deliver(&self, mail: &Mail) -> Result<Result<()>> {
        let herdr = self.herdr.clone().until(delivery::push_deadline());
        if self.durable && self.to_orchestrator() && check_login(&herdr, &self.mailbox, mail)? {
            return Ok(Err(anyhow!("the orchestrator needs /login")));
        }
        let tell = Tell {
            ctx: self.ctx,
            herdr: &herdr,
            mailbox: &self.mailbox,
            role: &self.role,
            sender: self.sender.as_deref(),
        };
        Ok(push_line(&tell, self.target.as_deref(), self.line.clone()))
    }

    fn record_push(&self, pushed: &Result<()>) {
        let Some(id) = &self.queued else {
            return;
        };
        let state_root = &self.ctx.paths.state_root;
        let queued = Mail::for_role(state_root, self.mailbox.workspace_id(), &self.role);
        let recorded = match pushed {
            Ok(()) => queued.mark_pushed(id),
            Err(_) => queued.mark_missed(id),
        };
        if let Err(error) = recorded {
            eprintln!("horch tell: recording the push failed ({error:#})");
        }
    }

    fn start_courier_after(&self) {
        if !self.courier_after {
            return;
        }
        if let Err(error) = mail::start_courier(self.ctx, self.mailbox.workspace_id()) {
            eprintln!("horch tell: {error:#}; `horch inbox` still shows the mail");
        }
    }

    fn durable_status(&self, pushed: Result<()>) -> ReportStatus {
        match pushed {
            Ok(()) if self.to_orchestrator() => ReportStatus::Queued(
                "notification written; awaiting horch inbox acknowledgement".into(),
            ),
            Ok(()) => ReportStatus::Delivered,
            Err(error) => ReportStatus::Queued(format!("{error:#}")),
        }
    }

    fn close_answered(
        &self,
        id: &str,
        mail: &Mail,
        pushed: Result<()>,
        gone: bool,
    ) -> Result<ReportStatus> {
        let undelivered = pushed.is_err() && gone;
        if !undelivered {
            pushed?;
        }
        self.record_trail();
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

    fn record_trail(&self) {
        if let Some(trail) = &self.trail {
            trail.record(self.ctx);
        }
    }
}

fn earlier(ctx: &RuntimeContext, workspace: &str, role: &str, id: &Id) -> ReportStatus {
    if Mail::for_role(&ctx.paths.state_root, workspace, role).is_unread(id) {
        ReportStatus::Queued("it is in the mailbox already, and not acknowledged".into())
    } else {
        ReportStatus::Delivered
    }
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
    fn pick(now: bool, on_failure: CourierFailure) -> Self {
        match (now, on_failure) {
            (false, _) => Courier::Later,
            (true, CourierFailure::KeepMail) => Courier::NowKeepOnFailure,
            (true, CourierFailure::TakeBack) => Courier::NowTakeBackOnFailure,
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
    let Err(error) = mail::start_courier(ctx, d.workspace) else {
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
        line: &Line,
        text: &str,
        question: Option<&str>,
    ) -> Option<Trail> {
        if line.event == EventBy::Caller || is_heartbeat(text) {
            return None;
        }
        let from = line.from.name().unwrap_or("orchestrator");
        let subject =
            Self::subject(ctx, workspace, from, line.to, question).unwrap_or_else(|error| {
                eprintln!("horch tell: the task ledger cannot record the message ({error:#})");
                None
            })?;
        Some(Trail {
            subject,
            kind: match question {
                Some(_) => EventKind::Answered,
                None => mail::event_kind(from, text),
            },
            mail_id: question.map_or_else(|| util::new_id()[..8].to_string(), str::to_string),
            workspace: workspace.to_string(),
            from: from.to_string(),
            to: line.to.to_string(),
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
        let Some(store) = crate::taskledger::open_existing(ctx)? else {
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

    fn keep_spool(&mut self, ctx: &RuntimeContext, text: &str) -> Option<PathBuf> {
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
        crate::taskledger::open(ctx)?.immediate(|tx| {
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

struct Tell<'a> {
    ctx: &'a RuntimeContext,
    herdr: &'a PaneHost,
    mailbox: &'a Mailbox,
    role: &'a str,
    sender: Option<&'a str>,
}

fn push_line(tell: &Tell, target: Option<&str>, line: String) -> Result<()> {
    let Some(line) = try_relay(tell, line)? else {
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
        target,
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
    let timeout = delivery::capped(relay_send_timeout(tell.ctx));
    match channel::send(&socket, from, &line, timeout) {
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

fn relay_answered_or_live(error: &channel::SendError, socket: &Path) -> bool {
    matches!(error, channel::SendError::Refused(_)) || channel::is_live(socket)
}

fn relay_send_timeout(ctx: &RuntimeContext) -> Duration {
    ctx.settings
        .test_channel_send_timeout
        .filter(|_| cfg!(debug_assertions))
        .unwrap_or(channel::SEND_TIMEOUT)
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
    anyhow!(
        "role '{}' is not registered in {}\n       known roles: {known}{hint}",
        tell.role,
        tell.mailbox.dir().display(),
    )
}

fn grace_left(age: Option<Duration>, grace: Duration) -> Duration {
    age.map_or(Duration::ZERO, |age| grace.saturating_sub(age))
}

fn no_orchestrator_hint(role: &str, sender: Option<&str>) -> &'static str {
    if role == "orchestrator" && sender.is_some() {
        "\n       no orchestrator runs in this workspace, so nobody reads reports here.\n       \
         `horch done \"<summary>\"` still records your summary and closes your pane."
    } else {
        ""
    }
}

pub fn check_login(herdr: &PaneHost, mailbox: &Mailbox, mail: &Mail) -> Result<bool> {
    let herdr = herdr.clone().with_timeout(Duration::from_secs(5));
    if let Some(pane) = mailbox.pane_for("orchestrator") {
        if let Ok(screen) = herdr.pane_read(&pane, "recent-unwrapped") {
            let required = mail::needs_login(&screen);
            if mail.set_login_required(required)? {
                if let Err(error) = herdr.notification_show(
                    "Orchestrator needs /login",
                    "The orchestrator needs /login in its Claude Code pane. Mail remains queued.",
                ) {
                    eprintln!("horch: login notification failed: {error:#}");
                }
            }
            return Ok(required);
        }
    }
    Ok(mail.login_required())
}

pub fn sync_question_waits(ctx: &RuntimeContext, workspace: &str) -> Result<()> {
    if !ctx.paths.ledger_db.exists() {
        return Ok(());
    }
    let store = crate::taskledger::open(ctx)?;
    workers::sync_questions(store.conn(), &ctx.paths.state_root, workspace)
}

fn ledger_role_ended(ctx: &RuntimeContext, workspace: &str, role: &str) -> bool {
    if !ctx.paths.ledger_db.exists() {
        return false;
    }
    crate::taskledger::open(ctx)
        .and_then(|store| workers::role_ended(store.conn(), workspace, role))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::MapEnv;

    #[cfg(unix)]
    #[test]
    fn the_command_to_answer_another_role_quotes_the_role() {
        let refused = check_answer_role("a $(b) `c` d'e", "opus-1", "12ab").unwrap_err();
        let command = "horch tell 'a $(b) `c` d'\\''e' --answers 12ab '<answer>'";
        assert!(refused.to_string().ends_with(command), "{refused}");
    }

    fn run_with_orchestrator(dir: &Path) -> RuntimeContext {
        use crate::taskledger::runs::{self, NewRun};
        let state = dir.join("state");
        let db = dir.join("ledger.sqlite3");
        let new = NewRun {
            slug: "r1".into(),
            workspace_id: Some("w1".into()),
            ..Default::default()
        };
        crate::taskledger::Store::open(&db)
            .unwrap()
            .immediate(|tx| runs::create(tx, dir, &new))
            .unwrap();
        RuntimeContext::from_env(&MapEnv {
            exe: Some("/usr/bin/true".into()),
            ..MapEnv::new("/")
                .with("HORCH_STATE_DIR", &state.to_string_lossy())
                .with("HORCH_LEDGER_DB", &db.to_string_lossy())
                .with("HORCH_WORKSPACE_ID", "w1")
                .with("HORCH_HERDR_BIN", "/usr/bin/false")
        })
        .unwrap()
    }

    fn without_a_courier(dir: &Path) -> RuntimeContext {
        RuntimeContext::from_env(&MapEnv {
            exe: Some("/nonexistent/horch".into()),
            ..MapEnv::new("/")
                .with("HOME", &dir.to_string_lossy())
                .with("HORCH_STATE_DIR", &dir.to_string_lossy())
                .with(
                    "HORCH_LEDGER_DB",
                    &dir.join("ledger.sqlite3").to_string_lossy(),
                )
                .with("HORCH_WORKSPACE_ID", "w1")
                .with("HORCH_HERDR_BIN", "/usr/bin/false")
        })
        .unwrap()
    }

    fn message_events(ctx: &RuntimeContext) -> Vec<(String, String)> {
        crate::taskledger::open(ctx)
            .unwrap()
            .conn()
            .prepare("SELECT actor, text FROM events WHERE mail_id IS NOT NULL ORDER BY event_id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    fn to_orchestrator<'a>(from: Sender<'a>, text: &'a str) -> Line<'a> {
        Line {
            from,
            to: "orchestrator",
            text,
            event: EventBy::Post,
        }
    }

    #[test]
    fn a_redelivered_message_has_1_event_and_leaves_no_second_spool() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = run_with_orchestrator(dir.path());
        let text = "x".repeat(message::MAX_INLINE + 1);
        for _ in 0..2 {
            mail::keyed("wake-1", || {
                send(&ctx, &to_orchestrator(Sender::Horch, &text))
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
        let operator = Sender::Role("operator");
        let recorded = Line {
            event: EventBy::Caller,
            ..to_orchestrator(operator, "NOTE: Review passed")
        };
        send(&ctx, &recorded).unwrap();
        assert_eq!(message_events(&ctx), []);
        let mail = Mail::under(&ctx.paths.state_root, "w1").pending().unwrap();
        assert_eq!(mail.len(), 1);

        send(&ctx, &to_orchestrator(operator, "NOTE: asks")).unwrap();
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
        let ctx = without_a_courier(tmp.path());
        let _budget = delivery::start_push_budget(Duration::from_secs(60)).unwrap();
        let line = to_orchestrator(Sender::Role("opus-1"), "DONE: x");
        let err = queue(&ctx, &line, CourierFailure::TakeBack)
            .err()
            .expect("the line has no courier");
        assert!(format!("{err:#}").contains("mail courier"), "{err:#}");
        let mail = Mail::under(&ctx.paths.state_root, "w1");
        assert!(mail.pending().unwrap().is_empty(), "no mail stays queued");
    }

    #[test]
    fn courier_pick_names_each_flag_pair() {
        use CourierFailure::{KeepMail, TakeBack};
        assert_eq!(Courier::pick(false, KeepMail), Courier::Later);
        assert_eq!(Courier::pick(false, TakeBack), Courier::Later);
        assert_eq!(Courier::pick(true, KeepMail), Courier::NowKeepOnFailure);
        assert_eq!(Courier::pick(true, TakeBack), Courier::NowTakeBackOnFailure);
    }

    #[test]
    fn a_durable_wake_without_a_courier_stays_queued() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = without_a_courier(tmp.path());
        let _budget = delivery::start_push_budget(Duration::from_secs(60)).unwrap();
        let line = to_orchestrator(Sender::Horch, "all tasks are done");
        queue(&ctx, &line, CourierFailure::KeepMail).expect("the wake stays queued");
        let mail = Mail::under(&ctx.paths.state_root, "w1");
        assert_eq!(
            mail.pending().unwrap().len(),
            1,
            "the wake stays in the mail"
        );
    }

    #[test]
    fn a_line_to_an_unregistered_role_names_the_known_roles() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = without_a_courier(tmp.path());
        let herdr = PaneHost::of(&ctx);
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
    fn tell_waits_only_the_rest_of_the_grace() {
        let grace = Duration::from_secs(30);
        let left = |s| grace_left(Some(Duration::from_secs(s)), grace);
        assert_eq!(left(0), grace);
        assert_eq!(left(29), Duration::from_secs(1));
        assert_eq!(left(30), Duration::ZERO);
        assert_eq!(left(3600), Duration::ZERO);
        assert_eq!(grace_left(None, grace), Duration::ZERO);
    }
}
