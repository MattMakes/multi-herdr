use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use anyhow::Result;
use horch_core::fsx::FileAtPath;
use horch_core::ids::WorkspaceId;
use horch_core::messaging::channel;
use horch_core::messaging::delivery;
use horch_core::messaging::mail::{
    self, digest_line, is_note, redelivery_due, Id, Mail, Message, UnreadMail, DIGEST_FIRST,
    DIGEST_GAP, REDELIVERY_LIMIT,
};
use horch_core::messaging::mailbox::Mailbox;
use horch_core::messaging::post::{self, check_login, CourierFailure, EventBy, Line, Sender};
use horch_core::runtime::RuntimeContext;
use horch_core::workspace::PaneHost;

const POLL: Duration = Duration::from_secs(5);
const LOCK_WAIT: Duration = Duration::from_secs(10);
const LOCK_POLL: Duration = Duration::from_millis(20);

enum Step {
    Stop,
    Retry,
    Wait,
    OutOfReach,
    Deliver {
        pane: Option<(String, bool)>,
        relay_live: bool,
    },
}

struct Courier<'a> {
    ctx: &'a RuntimeContext,
    workspace: &'a str,
    mail: Mail,
    lock: File,
    herdr: PaneHost,
    mailbox: Mailbox,
    socket: PathBuf,
    poll: Duration,
    attempts: Attempts,
    told: HashSet<String>,
    orchestrator: OrchestratorPush,
}

pub fn courier(ctx: &RuntimeContext, workspace: &str) -> Result<()> {
    let mail = Mail::under(&ctx.paths.state_root, workspace);
    mail.ensure_dir()?;
    let Some(lock) = lock_when_free(&mail)? else {
        return Ok(());
    };
    Courier::new(ctx, workspace, mail, lock).run()
}

fn lock_when_free(mail: &Mail) -> Result<Option<File>> {
    let deadline = Instant::now() + LOCK_WAIT;
    loop {
        let lock = mail.lock_courier()?;
        if lock.is_some() || Instant::now() >= deadline {
            return Ok(lock);
        }
        std::thread::sleep(LOCK_POLL);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Push {
    Held,
    Failed,
    Sent,
}

impl Push {
    fn of<E>(sent: std::result::Result<(), E>) -> Self {
        match sent {
            Ok(()) => Push::Sent,
            Err(_) => Push::Failed,
        }
    }
}

fn send_if_idle(herdr: &PaneHost, id: &str, idle: bool, line: &str) -> Push {
    if !idle {
        return Push::Held;
    }
    Push::of(delivery::send_line(herdr, id, line))
}

type RoleMail = Vec<(String, Mail, Vec<Message>)>;

impl<'a> Courier<'a> {
    fn new(ctx: &'a RuntimeContext, workspace: &'a str, mail: Mail, lock: File) -> Self {
        Self {
            ctx,
            workspace,
            mail,
            lock,
            herdr: PaneHost::for_workspace(ctx, workspace).with_timeout(Duration::from_secs(5)),
            mailbox: Mailbox::in_context(ctx, workspace),
            socket: channel::socket_path(&ctx.paths.state_root, workspace),
            poll: test_duration("HORCH_TEST_MAIL_POLL_MS", POLL),
            attempts: HashMap::new(),
            told: HashSet::new(),
            orchestrator: OrchestratorPush::default(),
        }
    }

    fn run(&mut self) -> Result<()> {
        let lock_file = FileAtPath::new(self.mail.courier_lock_path(), &self.lock.metadata()?);
        loop {
            if lock_file.is_deleted_or_replaced() {
                return Ok(());
            }
            match self.pass()? {
                Step::Stop => return Ok(()),
                Step::Retry => {}
                Step::OutOfReach => {
                    if !self.retakes_the_lock_after_a_poll()? {
                        return Ok(());
                    }
                }
                Step::Wait | Step::Deliver { .. } => std::thread::sleep(self.poll),
            }
        }
    }

    fn retakes_the_lock_after_a_poll(&self) -> Result<bool> {
        self.lock.unlock()?;
        std::thread::sleep(self.poll);
        Ok(self.lock.try_lock().is_ok())
    }

    fn pass(&mut self) -> Result<Step> {
        let busy = super::taskledger_wake::drain_workspace(self.ctx, self.workspace);
        let (pending, role_mail) = self.read_mail()?;
        if busy && pending.is_empty() && role_mail.is_empty() {
            return Ok(Step::Wait);
        }
        let step = self.next_step(&pending, &role_mail)?;
        if let Step::Deliver { pane, relay_live } = &step {
            self.deliver_due(&pending, pane.as_ref(), *relay_live);
        }
        Ok(step)
    }

    fn read_mail(&mut self) -> Result<(Vec<Message>, RoleMail)> {
        let (pending, mut unread) = self.mail.readable_pending()?;
        let mut role_mail = Vec::new();
        let roles = self.mail.roles().unwrap_or_else(|error| {
            eprintln!("horch: {error:#}");
            Vec::new()
        });
        for (role, role_box) in roles {
            match role_box.readable_pending() {
                Ok((messages, faults)) => {
                    unread.extend(faults);
                    if !messages.is_empty() {
                        role_mail.push((role, role_box, messages));
                    }
                }
                Err(error) => eprintln!("horch: the mail of {role} is not read: {error:#}"),
            }
        }
        for mail in &unread {
            self.tell_unread(mail);
        }
        Ok((pending, role_mail))
    }

    fn tell_unread(&mut self, mail: &UnreadMail) {
        let path = mail.path.display();
        let text = format!(
            "NOTE: horch cannot read a mail file, so it cannot deliver this mail. The file is {path}. Cause: {}.",
            mail.cause.root_cause()
        );
        self.tell_orchestrator_once(&format!("unread-mail:{path}"), &text);
    }

    fn next_step(&mut self, pending: &[Message], role_mail: &RoleMail) -> Result<Step> {
        if pending.is_empty() && role_mail.is_empty() {
            return self.settle_empty();
        }
        let roles_reachable = self.deliver_roles(role_mail);
        let (pane, relay_live) = self.orchestrator_target(pending);
        let has_target = pane.is_some() || relay_live;
        if !(roles_reachable || has_target) {
            self.orchestrator.observe(pending, true);
            return Ok(Step::OutOfReach);
        }
        let missed = !has_target || check_login(&self.herdr, &self.mailbox, &self.mail)?;
        self.orchestrator.observe(pending, missed);
        if missed {
            return Ok(Step::Wait);
        }
        Ok(Step::Deliver { pane, relay_live })
    }

    fn orchestrator_target(&self, pending: &[Message]) -> (Option<(String, bool)>, bool) {
        if pending.is_empty() {
            return (None, false);
        }
        if channel::is_live(&self.socket) {
            return (None, true);
        }
        let pane = self.mailbox.pane_for("orchestrator").and_then(|id| {
            self.herdr
                .pane_get(&id)
                .ok()
                .map(|state| (id, state.at_prompt()))
        });
        (pane, false)
    }

    fn settle_empty(&mut self) -> Result<Step> {
        let _ = self.lock.unlock();
        let is_busy = super::taskledger_wake::drain_workspace(self.ctx, self.workspace);
        let (pending, role_mail) = self.read_mail()?;
        let is_empty = !is_busy && pending.is_empty() && role_mail.is_empty();
        if is_empty || self.lock.try_lock().is_err() {
            return Ok(Step::Stop);
        }
        Ok(Step::Retry)
    }

    fn deliver_roles(&mut self, role_mail: &RoleMail) -> bool {
        if role_mail.is_empty() {
            return false;
        }
        let registered = match self.mailbox.registrations() {
            Ok(registered) => registered,
            Err(error) => {
                eprintln!("horch: the mail of the workers waits: {error:#}");
                return false;
            }
        };
        let mut reachable = false;
        for (dir_name, role_box, messages) in role_mail {
            reachable |= self.deliver_role(&registered, dir_name, role_box, messages);
        }
        reachable
    }

    fn deliver_role(
        &mut self,
        registered: &[(String, Option<String>)],
        dir_name: &str,
        role_box: &Mail,
        messages: &[Message],
    ) -> bool {
        let state_root = &self.ctx.paths.state_root;
        let Some((role, pane)) = registered.iter().find(|(role, _)| {
            Mail::to_role(state_root, self.workspace, role).dir() == role_box.dir()
        }) else {
            if let Err(error) = role_box.ack_all() {
                eprintln!("horch: acknowledging the mail of {dir_name} failed: {error:#}");
            }
            return false;
        };
        let Some((id, state)) = pane
            .as_ref()
            .and_then(|id| Some((id, self.herdr.pane_get(id).ok()?)))
        else {
            return false;
        };
        let idle = state.at_prompt();
        let at_limit = redeliver_due(self.ctx, &mut self.attempts, messages, |_, line| {
            send_if_idle(&self.herdr, id, idle, line)
        });
        for message in at_limit {
            self.give_up(role, message);
        }
        true
    }

    fn give_up(&mut self, role: &str, message: &Message) {
        let text = format!(
            "NOTE: {role} did not acknowledge mail #{} after {REDELIVERY_LIMIT} redeliveries, so horch types it no more. \
             The mail stays unread, and {role} gets it with horch inbox.",
            message.id.short()
        );
        let key = format!("redelivery-limit:{}", message.id.as_str());
        self.tell_orchestrator_once(&key, &text);
    }

    fn tell_orchestrator_once(&mut self, key: &str, text: &str) {
        if self.told.contains(key) {
            return;
        }
        match self.tell_orchestrator(key, text) {
            Ok(()) => {
                self.told.insert(key.to_string());
            }
            Err(error) => eprintln!("horch: the orchestrator was not told: {error:#}"),
        }
    }

    fn tell_orchestrator(&self, key: &str, text: &str) -> Result<()> {
        let workspace = WorkspaceId::new(self.workspace)?;
        let ctx = self.ctx.in_workspace(Some(workspace));
        let line = Line {
            from: Sender::Horch,
            to: "orchestrator",
            text,
            event: EventBy::Post,
        };
        mail::keyed(key, || post::queue(&ctx, &line, CourierFailure::KeepMail))?
            .leave_to_courier()?;
        Ok(())
    }

    fn deliver_due(
        &mut self,
        pending: &[Message],
        pane: Option<&(String, bool)>,
        relay_live: bool,
    ) {
        let now = mail_now(self.ctx);
        self.orchestrator
            .push(pending, now, |from, line| match pane {
                Some((id, idle)) => send_if_idle(&self.herdr, id, *idle, line),
                None if relay_live => Push::of(channel::send(
                    &self.socket,
                    from,
                    line,
                    channel::SEND_TIMEOUT,
                )),
                None => Push::Held,
            });
        for message in self.orchestrator.newly_redelivered(pending) {
            if let Err(error) = self.mail.mark_redelivered(&message.id) {
                eprintln!("horch: recording the redelivery failed: {error:#}");
            }
        }
    }
}

type Attempts = HashMap<Id, Redelivery>;

struct Redelivery {
    next: usize,
    due: Option<SystemTime>,
    typed: usize,
}

#[derive(Default)]
struct OrchestratorPush {
    resends: HashMap<Id, Resend>,
    next_digest: Option<SystemTime>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Resend {
    Missed,
    IfUnpushed,
    Failed,
    Sent,
}

impl OrchestratorPush {
    fn observe(&mut self, messages: &[Message], missed: bool) {
        self.resends
            .retain(|id, _| messages.iter().any(|m| &m.id == id));
        for message in messages {
            let first_seen = match (message.redelivered, missed) {
                (true, _) => Resend::Sent,
                (false, true) => Resend::Missed,
                (false, false) => Resend::IfUnpushed,
            };
            self.resends.entry(message.id.clone()).or_insert(first_seen);
        }
    }

    fn newly_redelivered<'m>(
        &'m self,
        messages: &'m [Message],
    ) -> impl Iterator<Item = &'m Message> {
        messages
            .iter()
            .filter(|m| !m.redelivered && self.resends.get(&m.id) == Some(&Resend::Sent))
    }

    fn push(
        &mut self,
        messages: &[Message],
        now: SystemTime,
        mut send: impl FnMut(&str, &str) -> Push,
    ) {
        for message in messages {
            let Some(resend) = self.resends.get_mut(&message.id) else {
                continue;
            };
            let owes = match resend {
                Resend::Missed => true,
                Resend::IfUnpushed => !message.first_push,
                Resend::Failed | Resend::Sent => false,
            };
            let due = due_at(message.created_at, 1).is_some_and(|due| due <= now);
            if owes && due {
                let line = format!(
                    "{} (redelivery 1: not acknowledged; run horch inbox)",
                    message.line()
                );
                match send(&message.from, &line) {
                    Push::Held => {}
                    Push::Failed => *resend = Resend::Failed,
                    Push::Sent => *resend = Resend::Sent,
                }
            }
        }
        let unread: Vec<Message> = messages
            .iter()
            .filter(|m| !is_note(&m.text) || self.resends.get(&m.id) == Some(&Resend::Failed))
            .cloned()
            .collect();
        let Some(oldest) = unread.iter().map(|m| m.created_at).min() else {
            return;
        };
        let first_due = oldest
            .checked_add(scaled(DIGEST_FIRST))
            .is_some_and(|due| due <= now);
        if !first_due || self.next_digest.is_some_and(|due| now < due) {
            return;
        }
        let gap = match send("horch", &digest_line(&unread)) {
            Push::Held => return,
            Push::Failed => DIGEST_FIRST,
            Push::Sent => DIGEST_GAP,
        };
        self.next_digest = now.checked_add(scaled(gap));
    }
}

fn redeliver_due<'m>(
    ctx: &RuntimeContext,
    attempts: &mut Attempts,
    messages: &'m [Message],
    mut send: impl FnMut(&Message, &str) -> Push,
) -> Vec<&'m Message> {
    let mut at_limit = Vec::new();
    for message in messages {
        let now = mail_now(ctx);
        let redelivery = attempts.entry(message.id.clone()).or_insert_with(|| {
            let next = first_attempt_after(message.created_at, now);
            Redelivery {
                next,
                due: due_at(message.created_at, next),
                typed: 0,
            }
        });
        if redelivery.due.is_none_or(|due| now < due) {
            continue;
        }
        if redelivery.typed >= REDELIVERY_LIMIT {
            at_limit.push(message);
            continue;
        }
        let attempt = redelivery
            .next
            .max(latest_due_attempt(message.created_at, now));
        let line = format!(
            "{} (redelivery {attempt}: not acknowledged; run horch inbox)",
            message.line()
        );
        let push = send(message, &line);
        if push == Push::Held {
            continue;
        }
        let following = attempt.saturating_add(1);
        let gap = due_at(message.created_at, following)
            .zip(due_at(message.created_at, attempt))
            .and_then(|(after, before)| after.duration_since(before).ok());
        *redelivery = Redelivery {
            next: following,
            due: gap.and_then(|gap| mail_now(ctx).checked_add(gap)),
            typed: redelivery.typed + usize::from(push == Push::Sent),
        };
    }
    at_limit
}

fn latest_due_attempt(created_at: SystemTime, now: SystemTime) -> usize {
    if due_at(created_at, 6).is_some_and(|due| due <= now) {
        return first_attempt_after(created_at, now);
    }
    (1..=6)
        .rev()
        .find(|n| due_at(created_at, *n).is_some_and(|due| due <= now))
        .unwrap_or(1)
}

fn first_attempt_after(created_at: SystemTime, now: SystemTime) -> usize {
    let age = now.duration_since(created_at).unwrap_or_default();
    for attempt in 1..=6 {
        if due_at(created_at, attempt).is_some_and(|due| due > now) {
            return attempt;
        }
    }
    let base = due_at(created_at, 6).unwrap_or(created_at);
    let gap = due_at(created_at, 7)
        .and_then(|d| d.duration_since(base).ok())
        .unwrap_or(Duration::from_secs(300));
    let late_age = now.duration_since(base).unwrap_or(age);
    6usize.saturating_add((late_age.as_millis() / gap.as_millis().max(1)) as usize)
}

fn due_at(created_at: SystemTime, attempt: usize) -> Option<SystemTime> {
    #[cfg(debug_assertions)]
    if let Ok(milliseconds) = std::env::var("HORCH_TEST_MAIL_REDELIVERY_MS") {
        if let Ok(first) = milliseconds.parse::<u64>() {
            let offset = horch_core::messaging::mail::redelivery_offset(attempt)?;
            let scaled = offset.as_millis() as u64 * first / 30_000;
            return created_at.checked_add(Duration::from_millis(scaled));
        }
    }
    redelivery_due(created_at, attempt)
}

fn scaled(duration: Duration) -> Duration {
    #[cfg(debug_assertions)]
    if let Some(first) = std::env::var("HORCH_TEST_MAIL_REDELIVERY_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
    {
        return Duration::from_millis(duration.as_millis() as u64 * first / 30_000);
    }
    duration
}

fn test_duration(name: &str, default: Duration) -> Duration {
    #[cfg(debug_assertions)]
    if let Some(milliseconds) = std::env::var(name).ok().and_then(|v| v.parse().ok()) {
        return Duration::from_millis(milliseconds);
    }
    let _ = name;
    default
}

fn mail_now(ctx: &RuntimeContext) -> SystemTime {
    #[cfg(any(test, debug_assertions))]
    if let Some(at) = ctx
        .settings
        .test_mail_clock_file
        .as_deref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .as_deref()
        .and_then(horch_core::clock::parse)
    {
        return at.into();
    }
    let _ = ctx;
    horch_core::clock::now().into()
}

#[cfg(all(test, unix))]
pub(super) mod testkit {
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    const PIDS: &str = "courier.pids";

    pub fn courier_that_ends_at_once(dir: &Path) -> PathBuf {
        let exe = dir.join("horch");
        let script = format!(
            "#!/bin/sh\n[ \"$1\" = warm ] && exit 0\necho $$ >> \"$HORCH_STATE_DIR/{PIDS}\"\n"
        );
        let warm = crate::test_support::write_warmed(&exe, &script, &["warm"]);
        assert!(warm.status.success());
        exe
    }

    pub fn assert_couriers_are_reaped(state: &Path, at_least: usize) {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            let started = courier_pids(state);
            let left: Vec<_> = started
                .iter()
                .copied()
                .filter(|pid| is_unreaped_child(*pid))
                .collect();
            if started.len() >= at_least && left.is_empty() {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "after 120 s, couriers started: {started:?} ({at_least} or more expected), \
                 not reaped: {left:?}"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn courier_pids(state: &Path) -> Vec<libc::id_t> {
        let text = std::fs::read_to_string(state.join(PIDS)).unwrap_or_default();
        text.lines().map(|pid| pid.parse().unwrap()).collect()
    }

    fn is_unreaped_child(pid: libc::id_t) -> bool {
        // SAFETY: siginfo_t is plain data, and WNOWAIT leaves the child as it is.
        unsafe {
            let mut info: libc::siginfo_t = std::mem::zeroed();
            let how = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
            libc::waitid(libc::P_PID, pid, &mut info, how) == 0
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use horch_core::messaging::mail::{start_courier, Mail};

    use super::first_attempt_after;

    #[test]
    fn a_courier_that_cannot_start_is_an_error() {
        use horch_core::runtime::{MapEnv, RuntimeContext};
        let gone = RuntimeContext::from_env(&MapEnv {
            exe: Some("/nonexistent/horch".into()),
            ..MapEnv::new("/")
        })
        .unwrap();
        let err = start_courier(&gone, "w1").unwrap_err();
        assert!(
            format!("{err:#}").contains("starting the mail courier"),
            "{err:#}"
        );
        let unknown = RuntimeContext::from_env(&MapEnv::new("/")).unwrap();
        assert!(start_courier(&unknown, "w1").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_courier_that_ends_leaves_no_defunct_child() {
        use super::testkit::{assert_couriers_are_reaped, courier_that_ends_at_once};
        use horch_core::runtime::{MapEnv, RuntimeContext};
        let tmp = tempfile::tempdir().unwrap();
        let ctx = RuntimeContext::from_env(&MapEnv {
            exe: Some(courier_that_ends_at_once(tmp.path())),
            ..MapEnv::new("/").with("HORCH_STATE_DIR", tmp.path().to_str().unwrap())
        })
        .unwrap();
        start_courier(&ctx, "w1").unwrap();
        start_courier(&ctx, "w1").unwrap();
        assert_couriers_are_reaped(tmp.path(), 2);
    }

    #[test]
    fn a_redelivery_that_is_not_sent_stays_due() {
        use horch_core::messaging::mail::Mail;
        use horch_core::runtime::{MapEnv, RuntimeContext};
        let tmp = tempfile::tempdir().unwrap();
        let clock = tmp.path().join("clock");
        let ctx = RuntimeContext::from_env(
            &MapEnv::new("/").with("HORCH_TEST_MAIL_CLOCK_FILE", clock.to_str().unwrap()),
        )
        .unwrap();
        let mail = Mail::to_role(tmp.path(), "w1", "sonnet-1");
        mail.enqueue("horch", "the reviews are in").unwrap();
        let messages = mail.pending().unwrap();
        let created: chrono::DateTime<chrono::Utc> = messages[0].created_at.into();
        let mut attempts = super::Attempts::new();
        std::fs::write(&clock, horch_core::clock::stamp(created)).unwrap();
        super::redeliver_due(&ctx, &mut attempts, &messages, |_, _| {
            panic!("nothing is due at once")
        });
        let later = created + chrono::Duration::seconds(31);
        std::fs::write(&clock, horch_core::clock::stamp(later)).unwrap();

        let mut busy = 0;
        super::redeliver_due(&ctx, &mut attempts, &messages, |_, _| {
            busy += 1;
            super::Push::Held
        });
        let mut sent = Vec::new();
        super::redeliver_due(&ctx, &mut attempts, &messages, |_, line| {
            sent.push(line.to_string());
            super::Push::Sent
        });
        let mut again = 0;
        super::redeliver_due(&ctx, &mut attempts, &messages, |_, _| {
            again += 1;
            super::Push::Sent
        });

        assert_eq!(busy, 1);
        assert_eq!(
            sent,
            [format!(
                "[horch #{}] the reviews are in (redelivery 1: not acknowledged; run horch inbox)",
                messages[0].id.short()
            )]
        );
        assert_eq!(again, 0, "redelivery 2 is not due 31 s after the mail");
    }

    #[test]
    fn a_new_message_owes_the_first_redelivery() {
        let at = SystemTime::UNIX_EPOCH;
        assert_eq!(first_attempt_after(at, at), 1);
    }

    #[test]
    fn a_restarted_courier_skips_redeliveries_already_due() {
        let at = SystemTime::UNIX_EPOCH;
        assert_eq!(first_attempt_after(at, at + Duration::from_secs(100)), 3);
    }

    #[test]
    fn a_restarted_courier_continues_on_the_fixed_interval() {
        let at = SystemTime::UNIX_EPOCH;
        assert_eq!(first_attempt_after(at, at + Duration::from_secs(1050)), 6);
        assert_eq!(
            first_attempt_after(at, at + Duration::from_secs(86_400)),
            290
        );
    }

    fn courier_for(tmp: &std::path::Path) -> (horch_core::runtime::RuntimeContext, Mail) {
        use horch_core::runtime::{MapEnv, RuntimeContext};
        let ctx = RuntimeContext::from_env(
            &MapEnv::new("/").with("HORCH_STATE_DIR", tmp.to_str().unwrap()),
        )
        .unwrap();
        let mail = Mail::under(&ctx.paths.state_root, "w1");
        mail.ensure_dir().unwrap();
        (ctx, mail)
    }

    #[test]
    fn a_held_lock_leaves_the_second_courier_without_one() {
        let tmp = tempfile::tempdir().unwrap();
        let (_ctx, mail) = courier_for(tmp.path());
        let first = mail.lock_courier().unwrap();
        assert!(first.is_some());
        assert!(mail.lock_courier().unwrap().is_none());
        drop(first);
        let deadline = std::time::Instant::now() + Duration::from_secs(60);
        while mail.lock_courier().unwrap().is_none() {
            assert!(
                std::time::Instant::now() < deadline,
                "the dropped lock stayed held for 60 s"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn an_empty_queue_stops_and_mail_that_arrives_meanwhile_retries() {
        let tmp = tempfile::tempdir().unwrap();
        let (ctx, mail) = courier_for(tmp.path());
        let lock = mail.lock_courier().unwrap().unwrap();
        let mut courier = super::Courier::new(&ctx, "w1", mail.clone(), lock);
        assert!(matches!(courier.settle_empty().unwrap(), super::Step::Stop));

        mail.enqueue("worker", "late").unwrap();
        assert!(matches!(
            courier.settle_empty().unwrap(),
            super::Step::Retry
        ));
        assert!(mail.lock_courier().unwrap().is_none());
    }

    fn orchestrator_mail(
        tmp: &std::path::Path,
        texts: &[String],
        at: SystemTime,
        told: bool,
    ) -> Vec<horch_core::messaging::mail::Message> {
        let mail = Mail::under(tmp, "w1");
        for text in texts {
            let from = text[1..].split_once(']').unwrap().0;
            let id = mail.enqueue(from, text).unwrap();
            if told {
                mail.mark_pushed(&id).unwrap();
            }
        }
        let mut messages = mail.pending().unwrap();
        for message in &mut messages {
            message.created_at = at;
        }
        messages
    }

    fn an_hour_of_pushes(
        push: &mut super::OrchestratorPush,
        messages: &[horch_core::messaging::mail::Message],
        start: SystemTime,
        mut idle: impl FnMut(u64) -> bool,
    ) -> Vec<(u64, String)> {
        let mut sent = Vec::new();
        for second in (0..=3600).step_by(5) {
            let now = start + Duration::from_secs(second);
            push.push(messages, now, |_, line| {
                if !idle(second) {
                    return super::Push::Held;
                }
                sent.push((second, line.to_string()));
                super::Push::Sent
            });
        }
        sent
    }

    #[test]
    fn a_reachable_orchestrator_with_25_unread_lines_gets_digests_only() {
        let tmp = tempfile::tempdir().unwrap();
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        let kinds = ["DONE", "QUESTION", "BLOCKED", "NOTE", "NOTE"];
        let texts: Vec<String> = (0..25)
            .map(|n| format!("[worker-{n}] {}: report text {n}", kinds[n % 5]))
            .collect();
        let messages = orchestrator_mail(tmp.path(), &texts, at, true);
        let mut push = super::OrchestratorPush::default();
        push.observe(&messages, false);

        let sent = an_hour_of_pushes(&mut push, &messages, at, |_| true);

        let seconds: Vec<u64> = sent.iter().map(|(s, _)| *s).collect();
        assert_eq!(seconds, [300, 1200, 2100, 3000], "{sent:?}");
        for (_, line) in &sent {
            assert!(
                line.starts_with("[horch] NOTE: 15 unread messages ("),
                "{line}"
            );
            assert!(line.contains("worker-0 DONE, worker-1 QUESTION, worker-2 BLOCKED"));
            assert!(!line.contains("worker-3"), "a NOTE is not in the digest");
            assert!(!line.contains("report text"), "{line}");
        }
    }

    #[test]
    fn mail_that_missed_its_first_push_gets_its_full_text_once() {
        let tmp = tempfile::tempdir().unwrap();
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        let texts = [
            "[sonnet-1] NOTE: progress".to_string(),
            "[sonnet-2] DONE: all of it".to_string(),
        ];
        let messages = orchestrator_mail(tmp.path(), &texts, at, true);
        let mut push = super::OrchestratorPush::default();
        push.observe(&messages, true);

        let sent = an_hour_of_pushes(&mut push, &messages, at, |second| second >= 60);

        let lines: Vec<&str> = sent.iter().map(|(_, l)| l.as_str()).collect();
        let resend = |m: &horch_core::messaging::mail::Message| {
            format!(
                "{} (redelivery 1: not acknowledged; run horch inbox)",
                m.line()
            )
        };
        assert_eq!(lines[..2], [resend(&messages[0]), resend(&messages[1])]);
        assert!(lines[0].starts_with("[sonnet-1 #"), "{lines:?}");
        assert_eq!(sent[0].0, 60, "the busy pane kept the resend due");
        let digest = "[horch] NOTE: 1 unread message (sonnet-2 DONE). Run horch inbox.";
        assert_eq!(lines[2..], [digest; 4]);
    }

    #[test]
    fn a_notice_with_no_first_push_arrives_once_as_full_text() {
        let tmp = tempfile::tempdir().unwrap();
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        let texts = ["[horch] NOTE: Tasks can start: T-35".to_string()];
        let messages = orchestrator_mail(tmp.path(), &texts, at, false);
        let mut push = super::OrchestratorPush::default();
        push.observe(&messages, false);
        let sent = an_hour_of_pushes(&mut push, &messages, at, |_| true);
        assert_eq!(
            sent,
            [(
                30,
                format!(
                    "[horch #{}] NOTE: Tasks can start: T-35 (redelivery 1: not acknowledged; run horch inbox)",
                    messages[0].id.short()
                )
            )]
        );
    }

    #[test]
    fn mut_16_mail_read_back_from_the_store_is_resent_only_when_its_push_failed() {
        let tmp = tempfile::tempdir().unwrap();
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        let queued = Mail::for_role(tmp.path(), "w1", "orchestrator");
        let pushed = queued
            .enqueue("sonnet-1", "[sonnet-1] DONE: pushed")
            .unwrap();
        queued
            .enqueue("sonnet-2", "[sonnet-2] DONE: not pushed")
            .unwrap();
        queued.mark_pushed(&pushed).unwrap();

        let mut messages = Mail::under(tmp.path(), "w1").pending().unwrap();
        for message in &mut messages {
            message.created_at = at;
        }
        let first_push: Vec<(&str, bool)> = messages
            .iter()
            .map(|m| (m.text.as_str(), m.first_push))
            .collect();
        assert_eq!(
            first_push,
            [
                ("[sonnet-1] DONE: pushed", true),
                ("[sonnet-2] DONE: not pushed", false)
            ]
        );
        let mut push = super::OrchestratorPush::default();
        push.observe(&messages, false);
        let sent = an_hour_of_pushes(&mut push, &messages, at, |_| true);
        let resent: Vec<&str> = sent
            .iter()
            .map(|(_, line)| line.as_str())
            .filter(|line| line.contains("redelivery"))
            .collect();
        assert_eq!(
            resent,
            [format!(
                "{} (redelivery 1: not acknowledged; run horch inbox)",
                messages[1].line()
            )]
        );
    }

    #[test]
    fn mail_that_another_courier_redelivered_gets_the_digest_only() {
        let tmp = tempfile::tempdir().unwrap();
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        let texts = ["[sonnet-2] DONE: all of it".to_string()];
        let redelivered = orchestrator_mail(tmp.path(), &texts, at, false);
        let mail = Mail::under(tmp.path(), "w1");
        mail.mark_redelivered(&redelivered[0].id).unwrap();
        let mut messages = mail.pending().unwrap();
        messages[0].created_at = at;
        for missed in [true, false] {
            let mut push = super::OrchestratorPush::default();
            push.observe(&messages, missed);
            let sent = an_hour_of_pushes(&mut push, &messages, at, |_| true);
            let digest = "[horch] NOTE: 1 unread message (sonnet-2 DONE). Run horch inbox.";
            assert_eq!(sent.len(), 4, "{sent:?}");
            assert!(sent.iter().all(|(_, line)| line == digest), "{sent:?}");
        }
        mail.ack(&redelivered[0].id).unwrap();
        let markers = std::fs::read_dir(mail.dir().join("redelivered")).unwrap();
        assert_eq!(markers.count(), 0, "the acknowledgement removes the marker");
    }

    #[test]
    fn told_mail_first_seen_late_gets_the_digest_only() {
        let tmp = tempfile::tempdir().unwrap();
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        let texts = ["[sonnet-2] DONE: all of it".to_string()];
        let messages = orchestrator_mail(tmp.path(), &texts, at, true);
        let mut push = super::OrchestratorPush::default();
        push.observe(&messages, false);
        let late = at + Duration::from_secs(120);
        let sent = an_hour_of_pushes(&mut push, &messages, late, |_| true);
        let digest = "[horch] NOTE: 1 unread message (sonnet-2 DONE). Run horch inbox.";
        assert_eq!(sent.len(), 4, "{sent:?}");
        assert!(sent.iter().all(|(_, line)| line == digest), "{sent:?}");
    }

    #[test]
    fn no_digest_comes_after_the_mail_is_acknowledged() {
        let tmp = tempfile::tempdir().unwrap();
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        let texts = ["[sonnet-2] DONE: all of it".to_string()];
        let messages = orchestrator_mail(tmp.path(), &texts, at, true);
        let mut push = super::OrchestratorPush::default();
        push.observe(&messages, false);
        let mut sent = 0;
        push.push(&messages, at + Duration::from_secs(300), |_, _| {
            sent += 1;
            super::Push::Sent
        });
        assert_eq!(sent, 1);
        for second in (300..=7200).step_by(5) {
            push.push(&[], at + Duration::from_secs(second), |_, line| {
                panic!("no mail is unread: {line}")
            });
        }
    }

    #[cfg(unix)]
    const IDLE_PANE_HERDR: &str = r#"#!/bin/sh
case "$1 $2" in
'pane get') echo '{"result":{"pane":{"pane_id":"w1:p2","workspace_id":"w1","agent":"claude","agent_status":"idle"}}}' ;;
'agent prompt') printf '%s\n' "$4" >> "${0%/*}/typed" ;;
esac
"#;

    #[cfg(unix)]
    fn world_with_an_idle_worker(
        tmp: &std::path::Path,
    ) -> (
        horch_core::runtime::RuntimeContext,
        Mail,
        std::path::PathBuf,
    ) {
        use horch_core::runtime::{MapEnv, RuntimeContext};
        let (_, mail, registry) = world_with_worker_mail(tmp);
        std::fs::write(registry.join("sonnet-1.id"), "w1:p2").unwrap();
        let herdr = tmp.join("herdr");
        crate::test_support::write_warmed(&herdr, IDLE_PANE_HERDR, &["warm"]);
        let clock = tmp.join("clock");
        let ctx = RuntimeContext::from_env(
            &MapEnv::new("/")
                .with("HORCH_STATE_DIR", tmp.to_str().unwrap())
                .with("TMPDIR", tmp.to_str().unwrap())
                .with("HORCH_LEDGER_DB", tmp.join("ledger").to_str().unwrap())
                .with("HORCH_HERDR_BIN", herdr.to_str().unwrap())
                .with("HORCH_TEST_MAIL_CLOCK_FILE", clock.to_str().unwrap()),
        )
        .unwrap();
        (ctx, mail, clock)
    }

    #[cfg(unix)]
    #[test]
    fn worker_mail_is_typed_6_times_and_then_the_orchestrator_hears_of_it_once() {
        let tmp = tempfile::tempdir().unwrap();
        let (ctx, mail, clock) = world_with_an_idle_worker(tmp.path());
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_900_000_000);
        let worker_box = Mail::to_role(&ctx.paths.state_root, "w1", "sonnet-1");
        let pending = pending_since(&worker_box, start);
        let id = pending[0].id.short();
        let role_mail = vec![("sonnet-1".to_string(), worker_box.clone(), pending)];
        let lock = mail.lock_courier().unwrap().unwrap();
        let mut courier = super::Courier::new(&ctx, "w1", mail.clone(), lock);

        for seconds in [0, 30, 90, 210, 450, 750, 1050, 1350, 1650, 3600] {
            set_clock(&clock, start, seconds);
            courier.deliver_roles(&role_mail);
        }

        let typed = std::fs::read_to_string(tmp.path().join("typed")).unwrap();
        let expected: Vec<String> = (1..=6)
            .map(|n| {
                format!(
                    "[horch #{id}] NOTE: the reviews are in (redelivery {n}: not acknowledged; run horch inbox)"
                )
            })
            .collect();
        assert_eq!(typed.lines().collect::<Vec<_>>(), expected);
        assert_eq!(worker_box.pending().unwrap().len(), 1, "it stays unread");
        let told: Vec<String> = mail
            .pending()
            .unwrap()
            .into_iter()
            .map(|m| m.text)
            .collect();
        assert_eq!(
            told,
            [format!(
                "[horch] NOTE: sonnet-1 did not acknowledge mail #{id} after 6 redeliveries, so horch types it no more. \
                 The mail stays unread, and sonnet-1 gets it with horch inbox."
            )]
        );
    }

    #[test]
    fn trf_03_a_redelivery_repeats_the_same_mail_id() {
        use horch_core::runtime::{MapEnv, RuntimeContext};
        let tmp = tempfile::tempdir().unwrap();
        let clock = tmp.path().join("clock");
        let ctx = RuntimeContext::from_env(
            &MapEnv::new("/").with("HORCH_TEST_MAIL_CLOCK_FILE", clock.to_str().unwrap()),
        )
        .unwrap();
        let mail = Mail::under(tmp.path(), "w1");
        let id = mail.enqueue("sonnet-1", "[sonnet-1] NOTE: x").unwrap();
        let messages = mail.pending().unwrap();
        let created: chrono::DateTime<chrono::Utc> = messages[0].created_at.into();
        let mut attempts = super::Attempts::new();
        let mut sent = Vec::new();
        for seconds in [0, 31, 91] {
            let at = created + chrono::Duration::seconds(seconds);
            std::fs::write(&clock, horch_core::clock::stamp(at)).unwrap();
            super::redeliver_due(&ctx, &mut attempts, &messages, |_, line| {
                sent.push(line.to_string());
                super::Push::Sent
            });
        }

        let tag = format!("[sonnet-1 #{}] NOTE: x (redelivery ", id.short());
        assert_eq!(sent.len(), 2, "{sent:?}");
        assert!(sent[0].starts_with(&format!("{tag}1:")), "{sent:?}");
        assert!(sent[1].starts_with(&format!("{tag}2:")), "{sent:?}");
    }

    #[test]
    fn trf_04_a_courier_with_pending_mail_and_no_target_does_not_exit() {
        let tmp = tempfile::tempdir().unwrap();
        let (ctx, mail) = courier_for(tmp.path());
        let lock = mail.lock_courier().unwrap().unwrap();
        let mut courier = super::Courier::new(&ctx, "w1", mail.clone(), lock);
        courier.poll = Duration::from_millis(1);
        mail.enqueue("sonnet-1", "[sonnet-1] NOTE: x").unwrap();
        let pending = mail.pending().unwrap();
        for _ in 0..3 {
            let step = courier.next_step(&pending, &Vec::new()).unwrap();
            assert!(matches!(step, super::Step::OutOfReach));
            assert!(courier.retakes_the_lock_after_a_poll().unwrap());
        }

        mail.ack_all().unwrap();
        let step = courier.next_step(&[], &Vec::new()).unwrap();
        assert!(matches!(step, super::Step::Stop));
    }

    #[cfg(unix)]
    struct Relay {
        _dir: tempfile::TempDir,
        socket: std::path::PathBuf,
        refusals_left: std::sync::Arc<std::sync::atomic::AtomicUsize>,
        lines: std::sync::mpsc::Receiver<String>,
    }

    #[cfg(unix)]
    impl Relay {
        fn start() -> Self {
            use std::io::{BufRead, BufReader, Write};
            use std::sync::atomic::{AtomicUsize, Ordering};
            let dir = tempfile::Builder::new()
                .prefix("hm-")
                .tempdir_in("/tmp")
                .unwrap();
            let socket = dir.path().join("relay.sock");
            let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
            let refusals_left = std::sync::Arc::new(AtomicUsize::new(0));
            let refusals = refusals_left.clone();
            let (seen, lines) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let mut stream = stream.unwrap();
                    let mut request = String::new();
                    BufReader::new(&stream).read_line(&mut request).unwrap();
                    let request: serde_json::Value = serde_json::from_str(&request).unwrap();
                    let refused = request["text"].as_str().is_some_and(|text| {
                        let _ = seen.send(text.to_string());
                        let left = refusals.load(Ordering::SeqCst);
                        refusals.store(left.saturating_sub(1), Ordering::SeqCst);
                        left > 0
                    });
                    let answer: &[u8] = if refused {
                        b"codex queue failed\n"
                    } else {
                        b"ok\n"
                    };
                    stream.write_all(answer).unwrap();
                }
            });
            Self {
                _dir: dir,
                socket,
                refusals_left,
                lines,
            }
        }

        fn refuse_next(&self, count: usize) {
            self.refusals_left
                .store(count, std::sync::atomic::Ordering::SeqCst);
        }

        fn take_lines(&self) -> Vec<String> {
            self.lines.try_iter().collect()
        }
    }

    fn courier_with_clock(
        tmp: &std::path::Path,
    ) -> (
        horch_core::runtime::RuntimeContext,
        Mail,
        std::path::PathBuf,
    ) {
        use horch_core::runtime::{MapEnv, RuntimeContext};
        let clock = tmp.join("clock");
        let ctx = RuntimeContext::from_env(
            &MapEnv::new("/")
                .with("HORCH_STATE_DIR", tmp.to_str().unwrap())
                .with("TMPDIR", tmp.to_str().unwrap())
                .with("HORCH_HERDR_BIN", "/usr/bin/false")
                .with("HORCH_WORKSPACE_ID", "w1")
                .with("HORCH_TEST_MAIL_CLOCK_FILE", clock.to_str().unwrap()),
        )
        .unwrap();
        let mail = Mail::under(&ctx.paths.state_root, "w1");
        mail.ensure_dir().unwrap();
        (ctx, mail, clock)
    }

    fn set_clock(clock: &std::path::Path, start: SystemTime, seconds: u64) {
        let at: chrono::DateTime<chrono::Utc> = (start + Duration::from_secs(seconds)).into();
        std::fs::write(clock, horch_core::clock::stamp(at)).unwrap();
    }

    fn pending_since(mail: &Mail, start: SystemTime) -> Vec<horch_core::messaging::mail::Message> {
        let mut pending = mail.pending().unwrap();
        for message in &mut pending {
            message.created_at = start;
        }
        pending
    }

    #[cfg(unix)]
    fn courier_over<'a>(
        ctx: &'a horch_core::runtime::RuntimeContext,
        mail: &Mail,
        relay: &Relay,
        pending: &[horch_core::messaging::mail::Message],
    ) -> super::Courier<'a> {
        let lock = mail.lock_courier().unwrap().unwrap();
        let mut courier = super::Courier::new(ctx, "w1", mail.clone(), lock);
        courier.socket = relay.socket.clone();
        courier.orchestrator.observe(pending, false);
        courier
    }

    #[cfg(unix)]
    #[test]
    fn a_notice_that_the_relay_refused_is_named_in_the_digest() {
        let tmp = tempfile::tempdir().unwrap();
        let (ctx, mail, clock) = courier_with_clock(tmp.path());
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_900_000_000);
        let relay = Relay::start();
        mail.enqueue("horch", "[horch] NOTE: Tasks can start: T-35")
            .unwrap();
        let pending = pending_since(&mail, start);
        let mut courier = courier_over(&ctx, &mail, &relay, &pending);

        relay.refuse_next(1);
        set_clock(&clock, start, 31);
        courier.deliver_due(&pending, None, true);
        let refused = relay.take_lines();
        assert_eq!(refused.len(), 1, "{refused:?}");
        assert!(refused[0].contains("Tasks can start: T-35 (redelivery 1:"));

        for seconds in [36, 301, 306] {
            set_clock(&clock, start, seconds);
            courier.deliver_due(&pending, None, true);
        }
        assert_eq!(
            relay.take_lines(),
            ["[horch] NOTE: 1 unread message (horch NOTE). Run horch inbox."]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_notice_that_the_pane_did_not_take_is_named_in_the_digest() {
        let tmp = tempfile::tempdir().unwrap();
        let (ctx, mail, clock) = courier_with_clock(tmp.path());
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_900_000_000);
        let relay = Relay::start();
        mail.enqueue("horch", "[horch] NOTE: Tasks can start: T-35")
            .unwrap();
        let pending = pending_since(&mail, start);
        let mut courier = courier_over(&ctx, &mail, &relay, &pending);

        set_clock(&clock, start, 31);
        courier.deliver_due(&pending, Some(&("w1:p1".into(), true)), false);
        set_clock(&clock, start, 301);
        courier.deliver_due(&pending, None, true);

        assert_eq!(
            relay.take_lines(),
            ["[horch] NOTE: 1 unread message (horch NOTE). Run horch inbox."]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_digest_that_was_refused_is_tried_again_after_5_minutes() {
        let tmp = tempfile::tempdir().unwrap();
        let (ctx, mail, clock) = courier_with_clock(tmp.path());
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_900_000_000);
        let relay = Relay::start();
        let id = mail.enqueue("sonnet-1", "[sonnet-1] DONE: all").unwrap();
        mail.mark_pushed(&id).unwrap();
        let pending = pending_since(&mail, start);
        let mut courier = courier_over(&ctx, &mail, &relay, &pending);

        relay.refuse_next(1);
        let mut digests = Vec::new();
        for seconds in (0..=1600).step_by(5) {
            set_clock(&clock, start, seconds);
            courier.deliver_due(&pending, None, true);
            digests.extend(relay.take_lines().iter().map(|_| seconds));
        }
        assert_eq!(digests, [300, 600, 1500]);
    }

    fn deliver_worker_mail(ctx: &horch_core::runtime::RuntimeContext, mail: &Mail) -> usize {
        let lock = mail.lock_courier().unwrap().unwrap();
        let mut courier = super::Courier::new(ctx, "w1", mail.clone(), lock);
        let (_, role_mail) = courier.read_mail().unwrap();
        courier.deliver_roles(&role_mail);
        courier.lock.unlock().unwrap();
        let worker_box = Mail::to_role(&ctx.paths.state_root, "w1", "sonnet-1");
        worker_box.pending().unwrap().len()
    }

    fn world_with_worker_mail(
        tmp: &std::path::Path,
    ) -> (
        horch_core::runtime::RuntimeContext,
        Mail,
        std::path::PathBuf,
    ) {
        use horch_core::messaging::mailbox::Mailbox;
        let (ctx, mail, _) = courier_with_clock(tmp);
        Mail::to_role(&ctx.paths.state_root, "w1", "sonnet-1")
            .enqueue("horch", "[horch] NOTE: the reviews are in")
            .unwrap();
        let registry = Mailbox::in_context(&ctx, "w1").dir().to_path_buf();
        std::fs::create_dir_all(&registry).unwrap();
        (ctx, mail, registry)
    }

    #[cfg(unix)]
    #[test]
    fn worker_mail_stays_unread_while_the_registry_cannot_be_read() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let (ctx, mail, registry) = world_with_worker_mail(tmp.path());
        std::fs::write(registry.join("sonnet-1.id"), "w1:p2").unwrap();
        let mode = |mode| {
            std::fs::set_permissions(&registry, std::fs::Permissions::from_mode(mode)).unwrap();
        };

        mode(0o777);
        assert_eq!(deliver_worker_mail(&ctx, &mail), 1);
        mode(0o700);
        assert_eq!(deliver_worker_mail(&ctx, &mail), 1);
    }

    #[test]
    fn worker_mail_stays_unread_while_the_pane_file_of_the_role_cannot_be_read() {
        let tmp = tempfile::tempdir().unwrap();
        let (ctx, mail, registry) = world_with_worker_mail(tmp.path());
        std::fs::write(registry.join("sonnet-1.id"), [0xff, 0xfe]).unwrap();
        assert_eq!(deliver_worker_mail(&ctx, &mail), 1);
    }

    #[test]
    fn mail_of_a_role_that_is_not_registered_is_acknowledged() {
        let tmp = tempfile::tempdir().unwrap();
        let (ctx, mail, registry) = world_with_worker_mail(tmp.path());
        std::fs::write(registry.join("sonnet-2.id"), [0xff, 0xfe]).unwrap();
        assert_eq!(deliver_worker_mail(&ctx, &mail), 0);
    }

    #[cfg(unix)]
    #[test]
    fn a_damaged_mail_file_does_not_stop_the_courier_and_is_reported() {
        let tmp = tempfile::tempdir().unwrap();
        let (ctx, mail, clock) = world_with_an_idle_worker(tmp.path());
        let workers = Mail::to_role(&ctx.paths.state_root, "w1", "sonnet-1");
        let created = workers.pending().unwrap()[0].created_at;
        for damaged in [&mail, &workers] {
            let pending = damaged.dir().join("pending");
            std::fs::create_dir_all(&pending).unwrap();
            std::fs::write(pending.join("0-damaged.json"), "{").unwrap();
        }
        set_clock(&clock, created, 0);

        let lock = mail.lock_courier().unwrap().unwrap();
        let mut courier = super::Courier::new(&ctx, "w1", mail.clone(), lock);
        courier.pass().unwrap();
        set_clock(&clock, created, 31);
        courier.pass().unwrap();

        let typed = std::fs::read_to_string(tmp.path().join("typed")).unwrap();
        assert!(typed.contains("the reviews are in"), "{typed}");
        let told = mail.pending().unwrap();
        assert_eq!(told.len(), 2, "{told:?}");
        for (told, damaged) in told.iter().zip([&mail, &workers]) {
            let kept = damaged.dir().join("damaged").join("0-damaged.json");
            assert_eq!(std::fs::read_to_string(&kept).unwrap(), "{");
            assert!(told.text.starts_with("[horch] NOTE: "), "{}", told.text);
            assert!(told.text.contains(kept.to_str().unwrap()), "{}", told.text);
        }
    }
}
