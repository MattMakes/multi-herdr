mod done;

use std::collections::BTreeMap;

use anyhow::{bail, Context, Result};
use horch_core::compaction::policy;
use horch_core::execution::lifecycle::ReportStatus;
use horch_core::execution::store::ExecutionStore;
use horch_core::messaging::channel;
use horch_core::messaging::mail::{self, Mail};
use horch_core::messaging::mailbox::{Mailbox, PaneState, RoleEntry};
use horch_core::messaging::message;
use horch_core::messaging::post::{self, EventBy, Line, Sender};
use horch_core::messaging::report;
use horch_core::prompts;
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::model::{Actor, EventKind};
use horch_core::taskledger::util::{self, About};
use horch_core::taskledger::workers::{self, Subject};
use horch_core::workspace::PaneHost;

use super::context::{self, Sources};
use crate::output;

pub use done::{close_pane, done, done_then, CLOSING};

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
    let line = Line {
        from: Sender::of(ctx),
        to: role,
        text,
        event: EventBy::Post,
    };
    match post::send(ctx, &line)? {
        ReportStatus::Delivered => Ok(()),
        ReportStatus::Queued(cause) => {
            eprintln!("horch tell: queued, not yet acknowledged ({cause}); redelivered until horch inbox reads it");
            Ok(())
        }
    }
}

pub fn tell_answer(ctx: &RuntimeContext, role: &str, question: &str, text: &str) -> Result<()> {
    let sender = ctx.worker.as_ref().and_then(|w| w.role.as_deref());
    if sender.is_some_and(|s| s != "orchestrator") {
        bail!("only the orchestrator answers a question with --answers; send a QUESTION: or NOTE: line instead");
    }
    warn_long("tell", text);
    post::answer(ctx, role, question, text).map(|_| ())
}

pub fn inbox(ctx: &RuntimeContext, roles_only: bool, peek: bool) -> Result<()> {
    let mailbox = Mailbox::resolve_in(&PaneHost::of(ctx).with_timeout(pane_list_timeout()), ctx)?;
    let herdr =
        PaneHost::for_workspace(ctx, mailbox.workspace_id()).with_timeout(pane_list_timeout());
    let roles = mailbox.role_states(&herdr);
    if let Err(error) = post::sync_question_waits(ctx, mailbox.workspace_id()) {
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
        .map(|id| ExecutionStore::open_in(ctx).and_then(|l| l.append(id, "note", text)));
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
        let ledger = ExecutionStore::open_in(ctx).ok()?;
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
        mail::start_courier(ctx, mailbox.workspace_id())?;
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

fn ledger_role_state(ctx: &RuntimeContext, workspace: &str, role: &str) -> String {
    if !ctx.paths.ledger_db.exists() {
        return String::new();
    }
    let Ok(store) = horch_core::taskledger::open(ctx) else {
        return String::new();
    };
    horch_core::taskledger::workers::role_state(store.conn(), workspace, role).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::process::ExitCode;

    use super::*;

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
        let ctx = RuntimeContext::from_env(&horch_core::runtime::MapEnv {
            exe: Some("/opt/horch/bin/horch".into()),
            ..horch_core::runtime::MapEnv::new("/")
                .with("HORCH_STATE_DIR", dir.join("state").to_str().unwrap())
                .with("HORCH_LEDGER_DB", db.to_str().unwrap())
                .with("HORCH_HERDR_BIN", bin.to_str().unwrap())
                .with("HERDR_PANE_ID", "p2")
        })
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

    fn ledger_with_a_working_worker(
        db: &std::path::Path,
        root: &std::path::Path,
    ) -> (horch_core::taskledger::Store, String) {
        use horch_core::taskledger::runs::{self, NewRun};
        use horch_core::taskledger::workers::{self, NewWorker};
        let mut store = horch_core::taskledger::Store::open(db).unwrap();
        let wid = store
            .immediate(|tx| {
                let run = runs::create(
                    tx,
                    root,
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
        (store, wid)
    }

    #[test]
    fn trf_45_note_and_ledger_progress_are_1_command_and_write_no_json() {
        use horch_core::runtime::MapEnv;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        let state = dir.path().join("state");
        std::fs::create_dir_all(&root).unwrap();
        let db = dir.path().join("ledger.sqlite3");
        let (store, wid) = ledger_with_a_working_worker(&db, &root);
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
        ExecutionStore::open_in(&both)
            .unwrap()
            .start(horch_core::execution::legacy::Record {
                record_id: "r-1".into(),
                agent: "claude".into(),
                tier: "opus".into(),
                model: "opus".into(),
                role: "opus-1".into(),
                task: "t".into(),
                ..Default::default()
            })
            .unwrap();

        assert_eq!(note(&both, "step one").unwrap(), ExitCode::SUCCESS);
        assert_eq!(
            note_as(&both, "milestone", EventKind::Progress).unwrap(),
            ExitCode::SUCCESS
        );
        assert_eq!(
            note_as(&ctx(None, Some(&wid)), "ledger only", EventKind::Progress).unwrap(),
            ExitCode::SUCCESS
        );
        let err = note(&ctx(None, None), "x").unwrap_err();
        assert!(format!("{err:#}").contains("HORCH_RECORD_ID"), "{err:#}");

        let history: Vec<String> = ExecutionStore::open_in(&both)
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
            w.ledger.append(id, "note", text).unwrap();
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
                bad.ledger.append("r-1", "note", "x").unwrap();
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
