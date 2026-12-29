mod done;
mod parent_servers;
mod startup;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use anyhow::{bail, Context, Result};

use crate::digest::Digest;
use crate::execution::store::ExecutionStore;
use crate::harness::launch::{self, DiscoveryTarget, LaunchRequest};
use crate::harness::HarnessKind;
use crate::ids::WorkspaceId;
use crate::langrules::deliver::{self, Delivered};
use crate::langrules::injections::{self, Channel, Injection};
use crate::langrules::select::Scope;
use crate::messaging::brief::Brief;
use crate::messaging::mail;
use crate::messaging::mailbox::Mailbox;
use crate::messaging::post::{self, EventBy, Line, Sender};
use crate::messaging::{broker, report};
use crate::roster::{Roster, Teammate};
use crate::runtime::context::WorkerEnv;
use crate::runtime::{process, RuntimeContext};
use crate::taskledger::git::Git;
use crate::taskledger::safeguard;
use crate::taskledger::supervisor::{Checkins, Ended};
use crate::taskledger::tasks;
use crate::vcs::outside_root;
use crate::workspace::host::PaneHost;
use crate::workspace::paneshell::shell_word;

pub use done::{done, ClaimLine, DoneRequest, DoneSteps, ReportStatus, ReportTarget};
use parent_servers::{broker_socket, start_broker, start_report_server};
pub use startup::{
    await_worker, record_early_exit, startup_error_path, take_startup_error, write_startup_error,
    StartupKey, WorkerStart, EVENT_EXITED, EVENT_STARTUP_FAILED,
};

const LEDGER_WAIT: Duration = Duration::from_secs(5 * 60);

fn warn_err(result: Result<()>, what: impl std::fmt::Display) {
    if let Err(e) = result {
        eprintln!("{what}: {e:#}");
    }
}

fn warn_worker(role: &str, what: &str, result: Result<()>) {
    warn_err(result, format!("horch worker[{role}]: {what}"));
}

pub trait WorkerSteps {
    fn load_brief(&mut self) -> Result<Brief>;
    fn enter_context(&mut self, brief: &Brief) -> Result<()>;
    fn register(&mut self, brief: &Brief) -> Result<()>;
    fn set_running(&mut self, brief: &Brief) -> Result<()>;
    fn launch(&mut self, brief: &Brief) -> Result<Option<i32>>;
    fn agent_exited(&mut self, brief: &Brief, code: Option<i32>) -> Result<()>;
    fn startup_failed(&mut self, _brief: &Brief, _error: &str) -> Result<()> {
        Ok(())
    }
    fn launch_failed(&mut self, brief: &Brief, _error: &str) -> Result<()> {
        self.agent_exited(brief, None)
    }
    fn close_pane(&mut self) -> Result<()> {
        Ok(())
    }
    fn leave_startup_error(&mut self, _error: &str, _brief: Option<&Brief>) -> Result<()> {
        Ok(())
    }
}

pub fn run_worker(steps: &mut dyn WorkerSteps) -> Result<i32> {
    let brief = steps.load_brief().inspect_err(|e| {
        warn_err(
            steps.leave_startup_error(&format!("{e:#}"), None),
            "horch worker: could not leave the startup error",
        )
    })?;
    steps
        .enter_context(&brief)
        .and_then(|()| steps.register(&brief))
        .inspect_err(|e| fail_startup(steps, &brief, e))?;
    warn_worker(
        &brief.role,
        "recording the start failed",
        steps.set_running(&brief),
    );
    let code = steps
        .launch(&brief)
        .inspect_err(|e| fail_launch(steps, &brief, e))?;
    warn_worker(
        &brief.role,
        "recording the exit failed",
        steps.agent_exited(&brief, code),
    );
    Ok(code.unwrap_or(1))
}

fn fail_launch(steps: &mut dyn WorkerSteps, brief: &Brief, e: &anyhow::Error) {
    let role = &brief.role;
    let error = format!("{e:#}");
    eprintln!("horch worker[{role}]: the agent did not start: {error}");
    warn_worker(
        role,
        "recording the launch failure failed",
        steps.startup_failed(brief, &error),
    );
    warn_worker(
        role,
        "recording the exit failed",
        steps.launch_failed(brief, &error),
    );
    warn_worker(role, "could not close the pane", steps.close_pane());
}

fn fail_startup(steps: &mut dyn WorkerSteps, brief: &Brief, e: &anyhow::Error) {
    let role = &brief.role;
    warn_worker(
        role,
        "recording the startup failure failed",
        steps
            .startup_failed(brief, &format!("{e:#}"))
            .and_then(|()| steps.agent_exited(brief, None)),
    );
    eprintln!("horch worker[{role}]: startup failed: {e:#}");
    warn_worker(
        role,
        "could not leave the startup error",
        steps.leave_startup_error(&format!("{e:#}"), Some(brief)),
    );
    warn_worker(role, "could not close the pane", steps.close_pane());
}

struct AgentPlan<'a> {
    roster: &'a Roster,
    teammate: &'a Teammate,
    prompt: &'a str,
    group_worktrees: Option<&'a Path>,
}

fn run_agent(
    ctx: &RuntimeContext,
    brief: &Brief,
    mailbox: &Mailbox,
    plan: &AgentPlan<'_>,
    env: Vec<(String, String)>,
    checkins: Option<Checkins>,
) -> Result<Option<i32>> {
    let (roster, teammate) = (plan.roster, plan.teammate);
    let observe = |pid| {
        if let Some(checkins) = &checkins {
            warn_worker(
                &brief.role,
                "the task ledger did not record the agent PID",
                checkins.agent_started(ctx, pid),
            );
        }
    };
    let code = launch::run_flow_code(
        ctx,
        LaunchRequest {
            role: &brief.role,
            teammate,
            session: &brief.session,
            prompt: plan.prompt,
            model_override: None,
            exec_rules: roster.exec_rules(),
            child_env: env,
            record: Some(DiscoveryTarget {
                mailbox,
                record_id: &brief.record_id,
                workdir: brief.workdir_or_project(),
            }),
            fleet_window: roster
                .fleet_window(teammate, teammate.model.as_deref().unwrap_or_default()),
            briefing_skill: None,
            group_worktrees: plan.group_worktrees,
            base_hooks: roster.base_hooks(teammate),
            attended: false,
        },
        Some(&observe),
    );
    if let Some(c) = checkins {
        c.stop();
    }
    code
}

pub struct PaneWorker<'a> {
    pub ctx: &'a mut RuntimeContext,
    pub role: &'a str,
    pub brief: Option<Digest>,
    pub enter_dir: &'a dyn Fn(&Path) -> Result<()>,
    mailbox: Option<Mailbox>,
    path: Option<std::ffi::OsString>,
    launched: bool,
    pane_id: Option<String>,
    ledger: Option<(PathBuf, String)>,
}

impl<'a> PaneWorker<'a> {
    pub fn new(
        ctx: &'a mut RuntimeContext,
        role: &'a str,
        brief: Option<Digest>,
        enter_dir: &'a dyn Fn(&Path) -> Result<()>,
    ) -> Self {
        Self {
            ctx,
            role,
            brief,
            enter_dir,
            mailbox: None,
            path: None,
            launched: false,
            pane_id: None,
            ledger: None,
        }
    }

    fn ledger_exit(&self, brief: &Brief, code: Option<i32>) -> Option<Ended> {
        let (db, id) = self.ledger.as_ref()?;
        crate::taskledger::supervisor::agent_exited(db, id, code)
            .inspect_err(|e| {
                eprintln!(
                    "horch worker[{}]: the task ledger did not record the exit: {e:#}",
                    brief.role
                )
            })
            .ok()
    }

    fn requeue_note(&self, ended: Option<Ended>) -> Option<String> {
        let id = &self.ledger.as_ref()?.1;
        match ended? {
            Ended::Requeued { task, persona } => Some(format!(
                " The task ledger queued {task} again. Spawn {persona} with: \
                 horch spawn {} --replaces {id}",
                shell_word(&persona)
            )),
            Ended::Held { task } => Some(format!(
                " QUESTION: {task} used up its attempts and is held. Ask the operator: \
                 requeue it (horch ledger requeue {task} \"<reason>\"), change the ticket, \
                 or cancel it. Spawn no replacement."
            )),
            Ended::SafeguardStop { task } => Some(format!(" {}", safeguard::question(&task))),
            Ended::Clean | Ended::Finished => None,
        }
    }

    fn tell_orchestrator(&self, brief: &Brief, line: &str) -> Result<()> {
        let workspace = WorkspaceId::new(self.mailbox()?.workspace_id())?;
        let mut ctx = self.ctx.in_workspace(Some(workspace));
        ctx.worker = Some(WorkerEnv {
            role: Some(brief.role.clone()),
            worker_id: brief.worker_id.clone(),
            ..WorkerEnv::default()
        });
        let sent = post::send(
            &ctx,
            &Line {
                from: Sender::Role(&brief.role),
                to: "orchestrator",
                text: line,
                event: EventBy::Post,
            },
        );
        if let Ok(ReportStatus::Queued(cause)) = &sent {
            eprintln!("horch tell: queued, not yet acknowledged ({cause}); redelivered until horch inbox reads it");
        }
        warn_worker(
            &brief.role,
            "could not tell the orchestrator about the exit",
            sent.map(|_| ()),
        );
        Ok(())
    }

    fn load_roster(&self, brief: &Brief) -> Result<(Roster, Teammate)> {
        let ctx: &RuntimeContext = self.ctx;
        let roster = Roster::load_layered(
            ctx.inherited.home_var.as_deref().map(Path::new),
            ctx.bins.roster_override.as_deref(),
            brief.teammates_dir.as_deref(),
        )?;
        for w in roster.load_warnings() {
            eprintln!("warning: {w}");
        }
        let teammate = match &brief.resolved {
            Some(t) => t.clone(),
            None => roster.require(&brief.teammate)?.clone(),
        };
        let teammate = match &brief.persona {
            Some(persona) => Teammate {
                persona: persona.clone(),
                ..teammate
            },
            None => with_persona(teammate, &roster),
        };
        Ok((roster, teammate))
    }

    fn worker_prompt(&self, brief: &Brief, roster: &Roster, teammate: &Teammate) -> Result<String> {
        let ctx: &RuntimeContext = self.ctx;
        let handoff = crate::compaction::policy::handoff_path(
            &ctx.paths.state_root,
            self.mailbox()?.workspace_id(),
            self.role,
        );
        let prompt = crate::prompts::worker_prompt_with_context(
            roster,
            teammate,
            self.role,
            &brief.task,
            &brief.session,
            &crate::prompts::PromptContext {
                project_facts: &crate::project_notes::display(
                    &ctx.paths.state_root,
                    &ctx.paths.project()?,
                )?,
                host: &crate::project_notes::host_line(ctx.inherited.shell.as_deref()),
                handoff: &handoff.to_string_lossy(),
                auto_merge: false,
            },
        )?;
        let prompt = add_broker_rules(ctx, brief, teammate, prompt);
        let rules = self.brief_rules(teammate);
        if let Some(delivered) = &rules {
            if let Err(e) = self.record_injection(delivered) {
                rules_note(self.role, &e);
            }
        }
        Ok(crate::prompts::with_language_rules(
            prompt,
            rules.as_ref().map(|d| d.text.as_str()),
        ))
    }

    fn brief_rules(&self, teammate: &Teammate) -> Option<Delivered> {
        let ctx: &RuntimeContext = self.ctx;
        let delivered = ctx.paths.project().and_then(|project| {
            rules_for_brief(
                &Git::new(&ctx.bins.harness.git),
                &ctx.paths.config_root.join("rules"),
                &project,
                self.ledger.is_some(),
                teammate,
            )
        });
        delivered.unwrap_or_else(|e| {
            rules_note(self.role, &e);
            None
        })
    }

    fn record_injection(&self, delivered: &Delivered) -> Result<()> {
        let ctx: &RuntimeContext = self.ctx;
        let injection = Injection {
            at: crate::clock::now_stamp(),
            project: ctx.paths.project()?.to_string_lossy().into_owned(),
            run: None,
            task: None,
            worker: self.role.to_string(),
            channel: Channel::Prompt,
            rules: delivered.rules.clone(),
            dropped: delivered.dropped.clone(),
        };
        injections::append(&ctx.paths.state_root, &injection)
    }

    fn start_checkins(&self, brief: &Brief) -> Option<Checkins> {
        let pane_id = self.pane_id.clone()?;
        self.ledger.clone().map(|(db, id)| {
            let every = crate::taskledger::supervisor::interval(&db, &id);
            let lookup = session_lookup(
                self.ctx.clone(),
                brief.record_id.clone(),
                brief.agent.clone(),
            );
            crate::taskledger::supervisor::start_checkins(db, id, pane_id, every, lookup)
        })
    }

    fn run_smoke_agent(
        &self,
        env: &[(String, String)],
        checkins: Option<Checkins>,
    ) -> Result<Option<i32>> {
        if let Some((db, id)) = &self.ledger {
            let _ = crate::taskledger::supervisor::agent_started(db, id, std::process::id());
        }
        let out = run_smoke(env).map(|()| Some(0));
        drop(checkins);
        out
    }

    fn herdr(&self) -> PaneHost {
        PaneHost::of(self.ctx)
    }

    fn mailbox(&self) -> Result<&Mailbox> {
        self.mailbox.as_ref().context("the brief is not loaded")
    }

    fn store(&self) -> Result<ExecutionStore> {
        ExecutionStore::open_in(self.ctx)
    }
}

impl WorkerSteps for PaneWorker<'_> {
    fn load_brief(&mut self) -> Result<Brief> {
        let digest = self.brief.context(
            "another version of horch started this pane and gave no digest of its brief, so the \
             worker does not start; start it again with horch spawn, or with \
             horch spawn --resume <record id>",
        )?;
        let mailbox = Mailbox::resolve_in(&self.herdr(), self.ctx)?;
        let brief = mailbox.read_spawned_brief(self.role, &digest)?;
        self.mailbox = Some(mailbox);
        Ok(brief)
    }

    fn enter_context(&mut self, brief: &Brief) -> Result<()> {
        let project = PathBuf::from(&brief.project_dir);
        self.ctx.paths.project_dir = Some(project.clone());
        if let Some(db) = &brief.ledger_db {
            self.ctx.paths.ledger_db = PathBuf::from(db);
            self.ctx.paths.ledger_override = Some(PathBuf::from(db));
        }
        if let Some(id) = &brief.worker_id {
            self.ledger = Some((self.ctx.paths.ledger_db.clone(), id.clone()));
        }
        if let Some(state_dir) = &brief.state_dir {
            self.ctx.paths.set_state_dir(state_dir);
        }
        self.ctx.herdr.backend = brief.backend;
        self.ctx.settings.ledger_wait.get_or_insert(LEDGER_WAIT);
        self.ctx.apply_overrides(&brief.overrides());
        if !project.is_dir() {
            bail!("project dir '{}' is missing", brief.project_dir);
        }
        (self.enter_dir)(&project)
            .with_context(|| format!("entering project dir {}", brief.project_dir))?;
        self.ctx.paths.cwd = Some(project);
        self.path = self.ctx.prepend_own_dir_to_path();
        Ok(())
    }

    fn register(&mut self, _brief: &Brief) -> Result<()> {
        if self.role == "orchestrator" {
            bail!("a worker cannot register the role orchestrator: only horch fleet takes it");
        }
        let herdr = self.herdr();
        let (mailbox, pane_id) = Mailbox::register_in(&herdr, self.ctx, self.role)?;
        self.mailbox = Some(mailbox);
        self.pane_id = Some(pane_id);
        Ok(())
    }

    fn set_running(&mut self, brief: &Brief) -> Result<()> {
        if let Some((_, id)) = &self.ledger {
            let mut store = crate::taskledger::open(self.ctx)?;
            crate::taskledger::workers::set_record(store.conn(), id, &brief.record_id)?;
            if let Err(e) = crate::taskledger::supervisor::started(&mut store, id, &brief.role) {
                eprintln!(
                    "horch worker[{}]: the task ledger did not record the start: {e:#}",
                    brief.role
                );
            }
        }
        self.store()?.mark_running(&brief.record_id)
    }

    fn launch(&mut self, brief: &Brief) -> Result<Option<i32>> {
        let ctx: &RuntimeContext = self.ctx;
        let mailbox = self.mailbox()?;
        let (roster, teammate) = self.load_roster(brief)?;
        let prompt = self.worker_prompt(brief, &roster, &teammate)?;
        if let Some(workdir) = &brief.workdir {
            (self.enter_dir)(Path::new(workdir))
                .with_context(|| format!("entering workdir {workdir}"))?;
        }
        let env = child_env(mailbox, brief, &ctx.paths.state_root, self.path.clone());
        let workspace = mailbox.workspace_id();
        let _missed_mail = mail::watch_missed(ctx, workspace);
        let _report = start_report_server(ctx, brief, &teammate, workspace, &env)?;
        let group_worktrees = group_worktrees(ctx, brief, &teammate);
        let _broker = start_broker(ctx, brief, &teammate, group_worktrees.as_deref(), &env)?;
        let checkins = self.start_checkins(brief);
        if teammate.agent == HarnessKind::None {
            self.run_smoke_agent(&env, checkins)
        } else {
            let plan = AgentPlan {
                roster: &roster,
                teammate: &teammate,
                prompt: &prompt,
                group_worktrees: group_worktrees.as_deref(),
            };
            let code = run_agent(ctx, brief, mailbox, &plan, env, checkins)?;
            self.launched = true;
            Ok(code)
        }
    }

    fn agent_exited(&mut self, brief: &Brief, code: Option<i32>) -> Result<()> {
        let in_ledger = self.ledger_exit(brief, code);
        let finished = in_ledger == Some(Ended::Finished);
        let store = self.store()?;
        let ended = store.record_exit(&brief.record_id, code)?;
        if ended && self.launched && !finished {
            record_early_exit(&store, &brief.record_id, code)?;
            if brief.report_to == ReportTarget::Orchestrator {
                let mut line = early_exit_line(brief, code);
                line.extend(self.requeue_note(in_ledger));
                self.tell_orchestrator(brief, &line)?;
            }
        }
        Ok(())
    }

    fn launch_failed(&mut self, brief: &Brief, error: &str) -> Result<()> {
        let next = self
            .requeue_note(self.ledger_exit(brief, None))
            .unwrap_or_else(|| format!(" Then spawn {} again.", shell_word(&brief.teammate)));
        let recorded = self
            .store()
            .and_then(|store| store.record_exit(&brief.record_id, None));
        if brief.report_to == ReportTarget::Orchestrator {
            let role = &brief.role;
            let line = format!("[{role}] BLOCKED: horch did not start my agent: {error}.{next}");
            self.tell_orchestrator(brief, &line)?;
        }
        recorded.map(|_| ())
    }

    fn startup_failed(&mut self, brief: &Brief, error: &str) -> Result<()> {
        self.store()?
            .append(&brief.record_id, EVENT_STARTUP_FAILED, error)
    }

    fn leave_startup_error(&mut self, error: &str, brief: Option<&Brief>) -> Result<()> {
        let data_root = self.ctx.paths.data_root.clone();
        if let Some(brief) = brief {
            return write_startup_error(&data_root, StartupKey::Record(&brief.record_id), error);
        }
        let pane = self
            .ctx
            .herdr
            .pane
            .as_ref()
            .context("not inside a herdr pane or a Herdr app terminal (HERDR_PANE_ID and HC_TERMINAL_ID are unset), so horch spawn cannot be told")?;
        let public = self.herdr().pane_get(pane.as_ref())?.pane_id;
        write_startup_error(&data_root, StartupKey::Pane(&public), error)
    }

    fn close_pane(&mut self) -> Result<()> {
        let pane = self
            .ctx
            .herdr
            .pane
            .as_ref()
            .context("not inside a herdr pane or a Herdr app terminal (HERDR_PANE_ID and HC_TERMINAL_ID are unset)")?;
        let herdr = self.herdr();
        let public = herdr
            .pane_get(pane.as_ref())
            .map(|p| p.pane_id)
            .unwrap_or_else(|_| pane.as_ref().to_string());
        let out = herdr.pane_close(&public);
        if let Some((db, id)) = &self.ledger {
            let _ = crate::taskledger::supervisor::closed_own_pane(db, id, &public, &out);
        }
        out
    }
}

fn add_broker_rules(
    ctx: &RuntimeContext,
    brief: &Brief,
    teammate: &Teammate,
    prompt: String,
) -> String {
    if broker_socket(ctx, brief, teammate).is_none() {
        return prompt;
    }
    match brief.worker_id {
        Some(_) => crate::prompts::with_broker_block(&prompt),
        None => crate::prompts::with_read_only_git_block(&prompt),
    }
}

fn rules_for_brief(
    git: &Git,
    user_store: &Path,
    project: &Path,
    has_ledger_row: bool,
    teammate: &Teammate,
) -> Result<Option<Delivered>> {
    if has_ledger_row {
        return Ok(None);
    }
    let config = deliver::mirror_config(git, user_store, project)?;
    let sources = teammate.setting_sources.as_deref();
    if deliver::native(teammate.agent.capabilities(), sources, &config) {
        return Ok(None);
    }
    let tracked = crate::langrules::tracked_files(git, project)?;
    let project_store = project.join(".fleet").join("rules");
    deliver::prompt_text(
        user_store,
        Some(&project_store),
        &Scope::of_workspace(&tracked),
    )
}

fn rules_note(role: &str, error: &anyhow::Error) {
    eprintln!("horch[{role}]: NOTE: language rules are not delivered: {error:#}");
}

fn group_worktrees(ctx: &RuntimeContext, brief: &Brief, teammate: &Teammate) -> Option<PathBuf> {
    broker_socket(ctx, brief, teammate)?;
    let worker_id = brief.worker_id.as_deref()?;
    let reserved = crate::taskledger::Store::open(&ctx.paths.ledger_db)
        .and_then(|mut store| store.immediate(|tx| tasks::reserve_for_group(tx, worker_id)));
    let task = reserved.unwrap_or_else(|e| {
        eprintln!(
            "horch worker[{}]: the pane opens no group worktree: {e:#}",
            brief.role
        );
        None
    })?;
    outside_root::of_group(
        &ctx.paths.state_root,
        &task.run_id,
        task.worktree_group.as_deref()?,
    )
}

fn session_lookup(
    ctx: RuntimeContext,
    record_id: String,
    agent: String,
) -> crate::taskledger::supervisor::SessionLookup {
    Box::new(move || {
        let sid = ExecutionStore::open_in(&ctx)
            .ok()
            .and_then(|s| s.get(&record_id).ok())
            .and_then(|r| r.session_id)
            .filter(|s| !s.is_empty());
        let transcript = sid.as_deref().and_then(|sid| {
            crate::usage::read_session(
                &crate::usage::Locations::from_context(&ctx),
                &agent,
                Some(sid),
            )
            .ok()
            .map(|(p, _)| p.to_string_lossy().into_owned())
        });
        (sid, transcript)
    })
}

pub fn child_env(
    mailbox: &Mailbox,
    brief: &Brief,
    state_root: &Path,
    path: Option<std::ffi::OsString>,
) -> Vec<(String, String)> {
    let mut env = brief.transport_env();
    env.push((
        "HORCH_WORKSPACE_ID".into(),
        mailbox.workspace_id().to_string(),
    ));
    let handoff =
        crate::compaction::policy::handoff_path(state_root, mailbox.workspace_id(), &brief.role);
    env.push((
        "HORCH_HANDOFF".into(),
        handoff.to_string_lossy().into_owned(),
    ));
    if let Some(path) = path {
        env.push(("PATH".into(), path.to_string_lossy().into_owned()));
    }
    env
}

fn run_smoke(env: &[(String, String)]) -> Result<()> {
    run_horch(
        env,
        &[
            "note",
            "smoke: worker launched, brief read, ledger reachable",
        ],
    )?;
    std::thread::sleep(Duration::from_secs(1));
    let mut env = env.to_vec();
    env.push(("HORCH_TELL_GRACE_MS".into(), "0".into()));
    run_horch(&env, &["done", "smoke: machinery verified end to end"])
}

fn early_exit_line(brief: &Brief, code: Option<i32>) -> String {
    let how = match code {
        Some(code) => format!("exited with code {code}"),
        None => "was ended by a signal".to_string(),
    };
    format!(
        "[{}] BLOCKED: My agent {how} before horch done. The work can be incomplete. \
         Resume it with: horch spawn --resume {}",
        brief.role, brief.record_id
    )
}

fn run_horch_quiet(env: &[(String, String)], args: &[&str]) -> Result<()> {
    let out = horch_command("horch", env)
        .args(args)
        .output()
        .context("running horch")?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        bail!("horch {} failed: {}", args[0], stderr.trim());
    }
    Ok(())
}

fn horch_command(program: impl AsRef<std::ffi::OsStr>, env: &[(String, String)]) -> Command {
    let mut cmd = Command::new(program);
    process::inherit_env(&mut cmd, env.iter().map(|(k, v)| (k, v)));
    cmd.env_remove(report::ENV);
    for key in broker::PANE_ENV {
        cmd.env_remove(key);
    }
    cmd
}

fn run_horch(env: &[(String, String)], args: &[&str]) -> Result<()> {
    let mut cmd = horch_command("horch", env);
    let status = cmd.args(args).status().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            anyhow::anyhow!(
                "`horch` is not on PATH, so an agent in this pane could not reach the \
                 orchestrator either. Run `horch install` to put it on PATH."
            )
        } else {
            anyhow::Error::new(e).context("running horch")
        }
    })?;
    if !status.success() {
        bail!("horch {} failed: {status}", args.join(" "));
    }
    Ok(())
}

fn with_persona(mut teammate: Teammate, roster: &Roster) -> Teammate {
    if teammate.persona.is_empty() {
        if let Some(entry) = roster.get(&teammate.name) {
            teammate.persona = entry.persona.clone();
        }
    }
    teammate
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution::store::STATE_DB;
    use crate::execution::SessionMode;
    use crate::harness::launch::{agent_command, Session};
    use crate::messaging::brief::SCHEMA;
    use crate::runtime::{BinOverrides, MapEnv};
    use crate::workspace::client::WorkspaceClient;
    use crate::workspace::testing::FakeWorkspace;

    fn process_env() -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
        let mut vars: Vec<_> = std::env::vars_os().collect();
        vars.sort();
        vars
    }

    pub(super) fn report_brief(report_to: ReportTarget) -> Brief {
        Brief {
            schema: SCHEMA,
            role: "intake-auditor-1".into(),
            teammate: "intake-auditor".into(),
            agent: "claude".into(),
            model: "opus".into(),
            record_id: "r1".into(),
            session: SessionMode::Fresh(None),
            task: "t".into(),
            project_dir: "/p".into(),
            state_dir: None,
            claude_bin: None,
            codex_bin: None,
            resolved: None,
            persona: None,
            teammates_dir: None,
            workdir: None,
            bin_overrides: BinOverrides::default(),
            report_to,
            worker_id: None,
            ledger_db: None,
            controller: None,
            backend: Default::default(),
        }
    }

    #[cfg(unix)]
    pub(super) fn broker_pane(tmp: &Path) -> (RuntimeContext, Brief, Teammate, PathBuf) {
        let mut ctx = RuntimeContext::from_env(&MapEnv::new("/")).unwrap();
        ctx.paths.state_root = tmp.join("state");
        ctx.paths.ledger_db = tmp.join("ledger.sqlite3");
        let mut brief = report_brief(ReportTarget::Orchestrator);
        brief.worker_id = Some("w1".into());
        let teammate = Teammate {
            agent: HarnessKind::Claude,
            sandbox: Some(serde_json::Map::new()),
            ..Teammate::default()
        };
        let root = broker::worktree_root(&tmp.join("state-broker/r1.sock")).unwrap();
        (ctx, brief, teammate, root)
    }

    #[cfg(unix)]
    fn worker_with_a_task(ctx: &RuntimeContext, group: Option<&str>) -> (String, String) {
        use crate::taskledger::{model::Actor, runs, workers, Store};
        let mut store = Store::open(&ctx.paths.ledger_db).unwrap();
        let made = store.immediate(|tx| {
            let new = runs::NewRun {
                slug: "r1".into(),
                ..Default::default()
            };
            let run = runs::create(tx, Path::new("/repo"), &new)?;
            let task = tasks::NewTask {
                worktree_group: group.map(Into::into),
                own: vec!["src/a.rs".into()],
                ..tasks::NewTask::work("a", "a.md", "dev")
            };
            tasks::add(tx, &run, &task, Actor::Orchestrator)?;
            let new = workers::NewWorker {
                run_id: run.run_id.clone(),
                persona: "dev".into(),
                ..Default::default()
            };
            Ok((run.run_id, workers::insert(tx, &new)?))
        });
        made.unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn a_pane_opens_the_root_of_the_group_of_its_next_task_and_of_no_other() {
        for group in [Some("pair"), None] {
            let tmp = tempfile::tempdir().unwrap();
            let (ctx, mut brief, mut teammate, _) = broker_pane(tmp.path());
            let (run_id, worker) = worker_with_a_task(&ctx, group);
            brief.worker_id = Some(worker);
            let expected =
                group.and_then(|g| outside_root::of_group(&ctx.paths.state_root, &run_id, g));

            assert_eq!(group_worktrees(&ctx, &brief, &teammate), expected);

            teammate.sandbox = None;
            assert_eq!(group_worktrees(&ctx, &brief, &teammate), None);
        }
    }

    #[cfg(unix)]
    #[test]
    fn only_a_worker_with_a_broker_reads_the_broker_rules() {
        let ctx = RuntimeContext::from_env(&MapEnv::new("/")).unwrap();
        let mut brief = report_brief(ReportTarget::Orchestrator);
        let mut t = Teammate {
            agent: HarnessKind::Claude,
            sandbox: Some(serde_json::Map::new()),
            ..Teammate::default()
        };
        let rules = |brief: &Brief, t: &Teammate| add_broker_rules(&ctx, brief, t, "p".into());
        let no_task = rules(&brief, &t);
        assert!(no_task.contains("This pane has no ledger task"));
        assert!(!no_task.contains("horch ledger commit"));

        brief.worker_id = Some("w1".into());
        assert!(rules(&brief, &t).contains("horch ledger commit -m"));

        t.agent = HarnessKind::Antigravity;
        t.permission_mode = Some(crate::roster::PermissionMode::Auto);
        assert_eq!(rules(&brief, &t), "p");

        t.agent = HarnessKind::Claude;
        t.sandbox = None;
        assert_eq!(rules(&brief, &t), "p");
    }

    fn project_with_a_rust_file(root: &Path) -> PathBuf {
        let project = root.join("project");
        std::fs::create_dir_all(project.join("src")).unwrap();
        std::fs::write(project.join("src/a.rs"), "fn main() {}\n").unwrap();
        let git = Git::new("git");
        git.run(&project, &["init", "-q"]).unwrap();
        git.run(&project, &["add", "src/a.rs"]).unwrap();
        project
    }

    fn user_store_with_a_rust_rule(root: &Path) -> PathBuf {
        let store = root.join("rules");
        std::fs::create_dir_all(&store).unwrap();
        std::fs::write(
            store.join("rust-a.md"),
            "---\nhorch-rule: 1\nid: rust-a\nlanguage: rust\npaths: [\"**/*.rs\"]\nstate: active\n---\n# Rule rust-a.\n\nBody.\n",
        )
        .unwrap();
        store
    }

    #[test]
    fn a_prompt_worker_without_a_ledger_row_gets_the_rules_block() {
        let tmp = tempfile::tempdir().unwrap();
        let project = project_with_a_rust_file(tmp.path());
        let store = user_store_with_a_rust_rule(tmp.path());
        let git = Git::new("git");

        let codex = Teammate {
            agent: HarnessKind::Codex,
            ..Teammate::default()
        };

        let delivered = rules_for_brief(&git, &store, &project, false, &codex)
            .unwrap()
            .unwrap();
        assert_eq!(delivered.rules, ["rust-a"]);
        assert!(delivered.text.starts_with("== Language rules =="));
        assert_eq!(
            rules_for_brief(&git, &store, &project, true, &codex).unwrap(),
            None
        );
    }

    #[test]
    fn a_claude_worker_gets_no_rules_block_in_its_brief() {
        let tmp = tempfile::tempdir().unwrap();
        let project = project_with_a_rust_file(tmp.path());
        let store = user_store_with_a_rust_rule(tmp.path());
        let claude = Teammate {
            agent: HarnessKind::Claude,
            ..Teammate::default()
        };

        let delivered = rules_for_brief(&Git::new("git"), &store, &project, false, &claude);

        assert_eq!(delivered.unwrap(), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_horch_command_of_the_parent_has_no_agent_socket() {
        let cmd = horch_command("horch", &[]);
        for key in [report::ENV, broker::ENV, broker::PARENT_ENV] {
            let removed = cmd.get_envs().any(|(k, v)| k == key && v.is_none());
            assert!(removed, "{key}");
        }
    }

    #[test]
    fn arc_06_transport_env_applied_to_child() {
        let before = process_env();
        let tmp = tempfile::tempdir().unwrap();
        let mailbox = Mailbox::under(tmp.path(), "w9");
        let mut brief = Brief {
            schema: SCHEMA,
            role: "sonnet-1".into(),
            teammate: "sonnet".into(),
            agent: "claude".into(),
            model: "sonnet".into(),
            record_id: "r1".into(),
            session: SessionMode::Fresh(Some("s1".parse().unwrap())),
            task: "t".into(),
            project_dir: "/p".into(),
            state_dir: Some("/state".into()),
            claude_bin: None,
            codex_bin: None,
            resolved: None,
            persona: None,
            teammates_dir: Some("/roster".into()),
            workdir: None,
            bin_overrides: BinOverrides::default(),
            report_to: crate::execution::ReportTarget::Orchestrator,
            worker_id: None,
            ledger_db: None,
            controller: None,
            backend: Default::default(),
        };
        let mut env = MapEnv::new("/");
        for key in BinOverrides::VARS {
            env = env.with(key, &format!("/fake/{key}"));
        }
        brief.set_overrides(BinOverrides::from_env(&env));

        let mut ctx = RuntimeContext::from_env(&MapEnv {
            exe: Some("/opt/horch/bin/horch".into()),
            ..MapEnv::new("/")
                .with("PATH", "/usr/bin")
                .with("ANTHROPIC_API_KEY", "must-not-leak")
        })
        .unwrap();
        ctx.apply_overrides(&brief.overrides());
        let path = ctx.prepend_own_dir_to_path();

        let roster = Roster::builtin().unwrap();
        let mut teammate = roster.require("sonnet").unwrap().clone();
        teammate
            .env
            .insert("ANTHROPIC_API_KEY".into(), "from-the-teammate".into());
        let cmd = agent_command(
            &ctx,
            &teammate,
            Session::Fresh("s1"),
            "p",
            None,
            child_env(&mailbox, &brief, Path::new("/st"), path),
        )
        .unwrap();

        let envs: std::collections::BTreeMap<String, Option<String>> = cmd
            .get_envs()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.map(|v| v.to_string_lossy().into_owned()),
                )
            })
            .collect();
        for (key, value) in brief.transport_env() {
            assert_eq!(envs.get(&key), Some(&Some(value)), "{key}");
        }
        assert_eq!(envs["HORCH_WORKSPACE_ID"].as_deref(), Some("w9"));
        assert_eq!(
            envs["HORCH_HANDOFF"].as_deref(),
            Some("/st/handoffs/w9/sonnet-1-whats-next.md")
        );
        assert!(envs["PATH"]
            .as_deref()
            .unwrap()
            .starts_with("/opt/horch/bin"));
        assert_eq!(envs.get("ANTHROPIC_API_KEY"), Some(&None), "removed");
        assert_eq!(
            cmd.get_program(),
            std::ffi::OsStr::new("/fake/HORCH_CLAUDE_BIN")
        );
        assert_eq!(process_env(), before, "the test process env did not change");
    }

    mod startup_failure {
        use super::*;

        struct Steps<'a> {
            ws: &'a FakeWorkspace,
            pane: String,
            calls: Vec<&'static str>,
            fail_at: &'static str,
            startup_error: Option<String>,
            left_error: Option<String>,
            left_for: Option<Option<String>>,
        }

        impl Steps<'_> {
            fn brief() -> Brief {
                Brief {
                    schema: SCHEMA,
                    role: "sonnet-1".into(),
                    teammate: "sonnet".into(),
                    agent: "claude".into(),
                    model: "sonnet".into(),
                    record_id: "r1".into(),
                    session: SessionMode::Fresh(Some("s1".parse().unwrap())),
                    task: "t".into(),
                    project_dir: "/p".into(),
                    state_dir: None,
                    claude_bin: None,
                    codex_bin: None,
                    resolved: None,
                    persona: None,
                    teammates_dir: None,
                    workdir: None,
                    bin_overrides: BinOverrides::default(),
                    report_to: ReportTarget::Orchestrator,
                    worker_id: None,
                    ledger_db: None,
                    controller: None,
                    backend: Default::default(),
                }
            }
        }

        impl WorkerSteps for Steps<'_> {
            fn load_brief(&mut self) -> Result<Brief> {
                if self.fail_at == "load_brief" {
                    bail!("no brief at /tmp/m/sonnet-1.brief.json");
                }
                Ok(Self::brief())
            }
            fn enter_context(&mut self, _: &Brief) -> Result<()> {
                self.calls.push("enter_context");
                if self.fail_at == "enter_context" {
                    bail!("enter_context failed");
                }
                Ok(())
            }
            fn register(&mut self, _: &Brief) -> Result<()> {
                self.calls.push("register");
                Ok(())
            }
            fn set_running(&mut self, _: &Brief) -> Result<()> {
                self.calls.push("set_running");
                Ok(())
            }
            fn launch(&mut self, _: &Brief) -> Result<Option<i32>> {
                self.calls.push("launch");
                if self.fail_at == "launch" {
                    bail!("launch failed");
                }
                Ok(Some(0))
            }
            fn agent_exited(&mut self, _: &Brief, _: Option<i32>) -> Result<()> {
                self.calls.push("agent_exited");
                Ok(())
            }
            fn startup_failed(&mut self, _: &Brief, error: &str) -> Result<()> {
                self.calls.push("startup_failed");
                self.startup_error = Some(error.to_string());
                Ok(())
            }
            fn launch_failed(&mut self, _: &Brief, error: &str) -> Result<()> {
                self.calls.push("launch_failed");
                self.left_error = Some(error.to_string());
                Ok(())
            }
            fn close_pane(&mut self) -> Result<()> {
                self.calls.push("close_pane");
                self.ws.pane_close(&self.pane)
            }
            fn leave_startup_error(&mut self, error: &str, brief: Option<&Brief>) -> Result<()> {
                self.calls.push("leave_startup_error");
                self.left_error = Some(error.to_string());
                self.left_for = Some(brief.map(|b| b.record_id.clone()));
                Ok(())
            }
        }

        fn steps<'a>(ws: &'a FakeWorkspace, fail_at: &'static str) -> Steps<'a> {
            let pane = ws.workspace_create("w", None, false).unwrap().root_pane_id;
            Steps {
                ws,
                pane,
                calls: Vec::new(),
                fail_at,
                startup_error: None,
                left_error: None,
                left_for: None,
            }
        }

        #[test]
        fn closes_the_pane_after_it_records_the_failure() {
            let ws = FakeWorkspace::new();
            let mut steps = steps(&ws, "enter_context");
            let e = run_worker(&mut steps).unwrap_err();
            assert_eq!(e.to_string(), "enter_context failed");
            assert_eq!(
                steps.calls,
                [
                    "enter_context",
                    "startup_failed",
                    "agent_exited",
                    "leave_startup_error",
                    "close_pane"
                ]
            );
            assert!(ws.pane_ids().is_empty(), "the pane is closed");
            assert_eq!(steps.left_error.as_deref(), Some("enter_context failed"));
            assert_eq!(steps.left_for, Some(Some("r1".to_string())));
        }

        #[test]
        fn a_failed_launch_reports_its_error_and_then_closes_the_pane() {
            let ws = FakeWorkspace::new();
            let mut steps = steps(&ws, "launch");
            let e = run_worker(&mut steps).unwrap_err();
            assert_eq!(e.to_string(), "launch failed");
            assert_eq!(
                steps.calls,
                [
                    "enter_context",
                    "register",
                    "set_running",
                    "launch",
                    "startup_failed",
                    "launch_failed",
                    "close_pane"
                ]
            );
            assert_eq!(steps.left_error.as_deref(), Some("launch failed"));
            assert!(ws.pane_ids().is_empty(), "the pane is closed");
        }

        #[test]
        fn a_missing_brief_leaves_its_error_for_the_spawner() {
            let ws = FakeWorkspace::new();
            let mut steps = steps(&ws, "load_brief");
            let e = run_worker(&mut steps).unwrap_err();
            assert_eq!(steps.calls, ["leave_startup_error"]);
            assert_eq!(steps.left_for, Some(None), "no brief, no record key");
            assert_eq!(steps.left_error, Some(format!("{e:#}")));
            assert!(steps.left_error.unwrap().starts_with("no brief at "));
        }

        struct Flow {
            calls: Vec<String>,
            launch: Result<Option<i32>, &'static str>,
            running_fails: bool,
        }

        impl WorkerSteps for Flow {
            fn load_brief(&mut self) -> Result<Brief> {
                Ok(Steps::brief())
            }
            fn enter_context(&mut self, _: &Brief) -> Result<()> {
                Ok(())
            }
            fn register(&mut self, _: &Brief) -> Result<()> {
                Ok(())
            }
            fn set_running(&mut self, _: &Brief) -> Result<()> {
                self.calls.push("set_running".into());
                if self.running_fails {
                    bail!("ledger is read-only");
                }
                Ok(())
            }
            fn launch(&mut self, _: &Brief) -> Result<Option<i32>> {
                self.calls.push("launch".into());
                self.launch.map_err(|e| anyhow::anyhow!(e))
            }
            fn agent_exited(&mut self, _: &Brief, code: Option<i32>) -> Result<()> {
                self.calls.push(format!("agent_exited({code:?})"));
                bail!("exit not recorded")
            }
        }

        #[test]
        fn a_failed_ledger_write_does_not_stop_the_worker() {
            let mut flow = Flow {
                calls: Vec::new(),
                launch: Ok(Some(3)),
                running_fails: true,
            };
            assert_eq!(run_worker(&mut flow).unwrap(), 3);
            assert_eq!(
                flow.calls,
                ["set_running", "launch", "agent_exited(Some(3))"]
            );
        }

        #[test]
        fn a_signal_exit_is_code_1() {
            let mut flow = Flow {
                calls: Vec::new(),
                launch: Ok(None),
                running_fails: false,
            };
            assert_eq!(run_worker(&mut flow).unwrap(), 1);
            assert_eq!(flow.calls.last().unwrap(), "agent_exited(None)");
        }

        #[test]
        fn a_failed_launch_records_the_exit_and_returns_its_error() {
            let mut flow = Flow {
                calls: Vec::new(),
                launch: Err("no such harness"),
                running_fails: false,
            };
            let e = run_worker(&mut flow).unwrap_err();
            assert_eq!(e.to_string(), "no such harness");
            assert_eq!(flow.calls, ["set_running", "launch", "agent_exited(None)"]);
        }

        #[test]
        fn records_the_startup_error_text_before_the_pane_closes() {
            let ws = FakeWorkspace::new();
            let mut steps = steps(&ws, "enter_context");
            let e = run_worker(&mut steps).unwrap_err();
            assert_eq!(
                steps.startup_error.as_deref(),
                Some(format!("{e:#}").as_str())
            );
            assert_eq!(steps.startup_error.as_deref(), Some("enter_context failed"));
        }

        #[test]
        fn a_close_failure_does_not_hide_the_startup_error() {
            let ws = FakeWorkspace::new();
            let mut steps = steps(&ws, "enter_context");
            ws.fail_next("pane_close", "herdr is down");
            let e = run_worker(&mut steps).unwrap_err();
            assert_eq!(e.to_string(), "enter_context failed");
            assert_eq!(steps.calls.last(), Some(&"close_pane"));
            assert_eq!(
                ws.pane_ids().len(),
                1,
                "the pane stays when the close fails"
            );
        }

        #[test]
        fn pane_worker_records_a_startup_failure_in_the_briefs_ledger() {
            let tmp = tempfile::tempdir().unwrap();
            let state = tmp.path().join("state");
            let project = tmp.path().join("missing");
            let project_text = project.to_string_lossy().into_owned();
            let ledger = crate::execution::store::ExecutionStore::in_db(
                &state,
                &state.join(crate::execution::store::STATE_DB),
                &project_text,
            );
            ledger
                .start(crate::execution::legacy::Record {
                    record_id: "r1".into(),
                    agent: "claude".into(),
                    tier: "sonnet".into(),
                    model: "sonnet".into(),
                    role: "sonnet-1".into(),
                    task: "t".into(),
                    ..Default::default()
                })
                .unwrap();
            let home = tmp.path().join("home");
            let mut ctx = RuntimeContext::from_env(&MapEnv::new(&home)).unwrap();
            let enter_dir = |_: &Path| -> Result<()> { Ok(()) };
            let mut worker = PaneWorker::new(&mut ctx, "sonnet-1", None, &enter_dir);
            let mut brief = Steps::brief();
            brief.project_dir = project_text.clone();
            brief.state_dir = Some(state.to_string_lossy().into_owned());

            let e = worker.enter_context(&brief).unwrap_err();
            worker.startup_failed(&brief, &format!("{e:#}")).unwrap();
            worker.agent_exited(&brief, None).unwrap();

            let r = ExecutionStore::in_db(&state, &state.join(STATE_DB), &project_text)
                .get("r1")
                .unwrap();
            let h = r.history.last().unwrap();
            assert_eq!(h.event, EVENT_STARTUP_FAILED);
            assert_eq!(h.text, format!("project dir '{project_text}' is missing"));
            assert!(
                !r.execution_status().is_live(),
                "{:?}",
                r.execution_status()
            );
        }

        #[test]
        fn a_worker_that_starts_keeps_its_pane() {
            let ws = FakeWorkspace::new();
            let mut steps = steps(&ws, "none");
            assert_eq!(run_worker(&mut steps).unwrap(), 0);
            assert!(!steps.calls.contains(&"close_pane"));
            assert_eq!(ws.pane_ids().len(), 1);
        }

        #[test]
        fn trf_39_a_worker_cannot_register_the_orchestrator_role() {
            let tmp = tempfile::tempdir().unwrap();
            let mut ctx = RuntimeContext::from_env(
                &MapEnv::new(tmp.path())
                    .with(
                        "HORCH_STATE_DIR",
                        tmp.path().join("state").to_str().unwrap(),
                    )
                    .with("HORCH_HERDR_BIN", "/nonexistent/herdr"),
            )
            .unwrap();
            let enter_dir = |_: &Path| -> Result<()> { Ok(()) };
            let mut worker = PaneWorker::new(&mut ctx, "orchestrator", None, &enter_dir);
            let e = format!("{:#}", worker.register(&Steps::brief()).unwrap_err());
            assert_eq!(
                e,
                "a worker cannot register the role orchestrator: only horch fleet takes it"
            );
            assert!(!tmp.path().join("state").exists(), "no mailbox is written");
        }
    }

    #[test]
    fn a_worker_loaded_from_a_written_brief_has_its_persona() {
        let tmp = tempfile::tempdir().unwrap();
        let roster = Roster::builtin().unwrap();
        let original = roster.require("codex-luna").unwrap().clone();
        assert!(!original.persona.is_empty());
        let brief = Brief {
            schema: SCHEMA,
            role: "codex-1".into(),
            teammate: original.name.clone(),
            agent: "codex".into(),
            model: "test".into(),
            record_id: "r1".into(),
            session: SessionMode::Fresh(None),
            task: "t".into(),
            project_dir: tmp.path().to_string_lossy().into_owned(),
            state_dir: None,
            claude_bin: None,
            codex_bin: None,
            resolved: Some(original.clone()),
            persona: Some(original.persona.clone()),
            teammates_dir: None,
            workdir: None,
            bin_overrides: BinOverrides::default(),
            report_to: ReportTarget::Orchestrator,
            worker_id: None,
            ledger_db: None,
            controller: None,
            backend: Default::default(),
        };
        let mailbox = Mailbox::under(tmp.path(), "w1");
        let digest = mailbox.write_brief(&brief).unwrap();
        let loaded = mailbox.read_spawned_brief("codex-1", &digest).unwrap();
        assert!(loaded.resolved.as_ref().unwrap().persona.is_empty());
        let mut ctx = RuntimeContext::from_env(&MapEnv::new(tmp.path())).unwrap();
        let enter_dir = |_: &Path| -> Result<()> { Ok(()) };
        let worker = PaneWorker::new(&mut ctx, "codex-1", None, &enter_dir);
        let (_, teammate) = worker.load_roster(&loaded).unwrap();
        assert!(!teammate.persona.is_empty());
        assert_eq!(teammate.persona, original.persona);
    }

    fn worker_persona_from_brief(persona: Option<&str>) -> String {
        let tmp = tempfile::tempdir().unwrap();
        let roster = Roster::builtin().unwrap();
        let original = roster.require("codex-luna").unwrap();
        let mut brief = report_brief(ReportTarget::Orchestrator);
        brief.role = "codex-1".into();
        brief.teammate = original.name.clone();
        brief.project_dir = tmp.path().to_string_lossy().into_owned();
        brief.resolved = Some(original.clone());
        brief.persona = persona.map(str::to_owned);
        let mailbox = Mailbox::under(tmp.path(), "w1");
        let digest = mailbox.write_brief(&brief).unwrap();
        let loaded = mailbox.read_spawned_brief("codex-1", &digest).unwrap();
        let mut ctx = RuntimeContext::from_env(&MapEnv::new(tmp.path())).unwrap();
        let enter_dir = |_: &Path| -> Result<()> { Ok(()) };
        let worker = PaneWorker::new(&mut ctx, "codex-1", None, &enter_dir);
        let (_, teammate) = worker.load_roster(&loaded).unwrap();
        teammate.persona
    }

    #[test]
    fn written_brief_persona_takes_precedence_over_the_roster() {
        let selected = "Persona selected at spawn.";
        assert_eq!(worker_persona_from_brief(Some(selected)), selected);
    }

    #[test]
    fn written_brief_persona_preserves_an_empty_string() {
        assert_eq!(worker_persona_from_brief(Some("")), "");
    }

    #[test]
    fn written_brief_persona_falls_back_when_absent() {
        let roster = Roster::builtin().unwrap();
        let original = roster.require("codex-luna").unwrap();
        assert!(!original.persona.is_empty());
        assert_eq!(worker_persona_from_brief(None), original.persona);
    }

    #[test]
    fn a_teammate_from_the_brief_gets_its_persona_back() {
        let roster = Roster::builtin().unwrap();
        let original = roster.require("codex-luna").unwrap().clone();
        assert!(!original.persona.is_empty());
        let json = serde_json::to_string(&original).unwrap();
        let from_brief: Teammate = serde_json::from_str(&json).unwrap();
        assert!(
            from_brief.persona.is_empty(),
            "the brief does not carry the persona"
        );
        assert_eq!(with_persona(from_brief, &roster).persona, original.persona);
    }

    #[test]
    fn a_persona_that_the_brief_carries_is_kept() {
        let roster = Roster::builtin().unwrap();
        let mut teammate = roster.require("codex-luna").unwrap().clone();
        teammate.persona = "Kept as it is.".into();
        assert_eq!(with_persona(teammate, &roster).persona, "Kept as it is.");
    }

    mod brief_readers {
        use super::*;
        use crate::runtime::Backend;
        use std::cell::RefCell;

        struct WorkerPane {
            tmp: tempfile::TempDir,
            project: PathBuf,
            env: MapEnv,
        }

        impl WorkerPane {
            fn new() -> WorkerPane {
                let tmp = tempfile::tempdir().unwrap();
                let project = tmp.path().join("project");
                std::fs::create_dir_all(&project).unwrap();
                let env = MapEnv {
                    exe: Some("/opt/horch/bin/horch".into()),
                    ..MapEnv::new(tmp.path())
                        .with(
                            "HORCH_STATE_DIR",
                            &tmp.path().join("own-state").to_string_lossy(),
                        )
                        .with("PATH", &tmp.path().join("no-bin").to_string_lossy())
                        .with("HORCH_HERDR_BIN", "/nonexistent/herdr")
                };
                WorkerPane { tmp, project, env }
            }

            fn path(&self, name: &str) -> PathBuf {
                self.tmp.path().join(name)
            }

            fn text(&self, name: &str) -> String {
                self.path(name).to_string_lossy().into_owned()
            }

            fn ctx(&self) -> RuntimeContext {
                RuntimeContext::from_env(&self.env).unwrap()
            }

            fn brief(&self) -> Brief {
                let mut brief = report_brief(ReportTarget::Orchestrator);
                brief.role = "sonnet-1".into();
                brief.teammate = "sonnet".into();
                brief.project_dir = self.project.to_string_lossy().into_owned();
                brief
            }
        }

        fn failed<'a>(rows: &[(&'a str, bool)]) -> Vec<&'a str> {
            rows.iter().filter(|(_, ok)| !ok).map(|(f, _)| *f).collect()
        }

        #[test]
        fn mut_02_entering_the_context_applies_each_field_of_the_brief() {
            let pane = WorkerPane::new();
            let enter_dir = |_: &Path| -> Result<()> { Ok(()) };
            let entered = |brief: &Brief| {
                let mut ctx = pane.ctx();
                let mut worker = PaneWorker::new(&mut ctx, "sonnet-1", None, &enter_dir);
                worker.enter_context(brief).unwrap();
                let ledger = worker.ledger.clone();
                drop(worker);
                (ctx, ledger)
            };
            let mut brief = pane.brief();
            let (plain, plain_ledger) = entered(&brief);
            brief.state_dir = Some(pane.text("brief-state"));
            brief.ledger_db = Some(pane.text("brief-ledger.sqlite3"));
            brief.worker_id = Some("w-9".into());
            brief.backend = Backend::Hc;
            brief.claude_bin = Some("/side/claude".into());
            brief.codex_bin = Some("/side/codex".into());
            brief.bin_overrides = BinOverrides {
                pi: Some("/map/pi".into()),
                ..BinOverrides::default()
            };
            let (set, set_ledger) = entered(&brief);

            let state = pane.path("brief-state");
            let ledger = pane.path("brief-ledger.sqlite3");
            let rows = [
                (
                    "state_dir",
                    plain.paths.state_root != state && set.paths.state_root == state,
                ),
                (
                    "ledger_db",
                    plain.paths.ledger_db != ledger && set.paths.ledger_db == ledger,
                ),
                (
                    "worker_id",
                    plain_ledger.is_none() && set_ledger == Some((ledger.clone(), "w-9".into())),
                ),
                (
                    "backend",
                    plain.herdr.backend == Backend::Herdr && set.herdr.backend == Backend::Hc,
                ),
                (
                    "claude_bin",
                    plain.bins.harness.claude != Path::new("/side/claude")
                        && set.bins.harness.claude == Path::new("/side/claude"),
                ),
                (
                    "codex_bin",
                    plain.bins.harness.codex != Path::new("/side/codex")
                        && set.bins.harness.codex == Path::new("/side/codex"),
                ),
                (
                    "bin_overrides",
                    plain.bins.harness.pi != Path::new("/map/pi")
                        && set.bins.harness.pi == Path::new("/map/pi"),
                ),
            ];
            let wrong = failed(&rows);
            assert!(wrong.is_empty(), "not applied from the brief: {wrong:?}");
        }

        #[test]
        fn mut_02_the_roster_of_the_worker_comes_from_the_briefs_teammates_dir() {
            let pane = WorkerPane::new();
            let dir = pane.path("brief-roster");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join("custom-x.md"),
                "---\nname: custom-x\nbrief_description: From the brief roster\nagent: claude\nmodel: sonnet\n---\nbody\n",
            )
            .unwrap();
            let mut ctx = pane.ctx();
            let enter_dir = |_: &Path| -> Result<()> { Ok(()) };
            let worker = PaneWorker::new(&mut ctx, "custom-x-1", None, &enter_dir);
            let mut brief = pane.brief();
            brief.teammate = "custom-x".into();

            let err = worker.load_roster(&brief).err().unwrap();
            assert!(
                err.to_string().contains("unknown teammate 'custom-x'"),
                "{err}"
            );

            brief.teammates_dir = Some(dir.to_string_lossy().into_owned());
            let (roster, teammate) = worker.load_roster(&brief).unwrap();
            assert_eq!(teammate.brief_description, "From the brief roster");
            assert_eq!(roster.sources, vec![dir]);
        }

        #[test]
        fn mut_11_the_resolved_teammate_of_the_brief_wins_over_the_roster_entry() {
            let pane = WorkerPane::new();
            let mut ctx = pane.ctx();
            let enter_dir = |_: &Path| -> Result<()> { Ok(()) };
            let worker = PaneWorker::new(&mut ctx, "sonnet-1", None, &enter_dir);
            let roster_entry = Roster::builtin()
                .unwrap()
                .require("sonnet")
                .unwrap()
                .clone();
            let mut resolved = roster_entry.clone();
            resolved.model = Some("model-from-the-brief".into());
            resolved.brief_description = "resolved at spawn".into();
            resolved.spawn_only = vec!["intake-*".into()];
            assert_ne!(resolved, roster_entry);
            let mut brief = pane.brief();

            brief.resolved = Some(resolved.clone());
            let (_, got) = worker.load_roster(&brief).unwrap();
            assert_eq!(got, resolved, "a brief with a resolved teammate");

            brief.resolved = None;
            let (_, got) = worker.load_roster(&brief).unwrap();
            assert_eq!(got, roster_entry, "a brief without one");
        }

        #[test]
        fn mut_02_the_worker_enters_the_briefs_workdir() {
            let pane = WorkerPane::new();
            let entered: RefCell<Vec<PathBuf>> = RefCell::new(Vec::new());
            let enter_dir = |dir: &Path| -> Result<()> {
                entered.borrow_mut().push(dir.to_path_buf());
                Ok(())
            };
            let launched = |brief: &Brief| {
                entered.borrow_mut().clear();
                let mut ctx = pane.ctx();
                let mut worker = PaneWorker::new(&mut ctx, "smoke-1", None, &enter_dir);
                worker.mailbox = Some(Mailbox::under(pane.path("mail"), "w9"));
                worker.path = Some(pane.path("no-bin").into_os_string());
                let err = worker.launch(brief).err().unwrap();
                assert!(format!("{err:#}").contains("horch"), "{err:#}");
                entered.borrow().clone()
            };
            let mut brief = pane.brief();
            brief.resolved = Some(Teammate {
                name: "smoke".into(),
                agent: HarnessKind::None,
                ..Teammate::default()
            });
            assert_eq!(launched(&brief), Vec::<PathBuf>::new());
            brief.workdir = Some(pane.text("wt"));
            assert_eq!(launched(&brief), vec![pane.path("wt")]);
        }

        fn told_orchestrator(state: &Path) -> Vec<String> {
            crate::messaging::mail::Mail::under(state, "w9")
                .pending()
                .unwrap()
                .into_iter()
                .map(|m| m.text)
                .collect()
        }

        #[test]
        fn mut_02_only_a_brief_that_reports_to_the_orchestrator_tells_it_of_an_early_exit() {
            let pane = WorkerPane::new();
            let state = pane.path("brief-state");
            let project = pane.project.to_string_lossy().into_owned();
            let enter_dir = |_: &Path| -> Result<()> { Ok(()) };
            let exited = |report_to: ReportTarget, record_id: &str| {
                crate::execution::store::ExecutionStore::in_db(
                    &state,
                    &state.join(crate::execution::store::STATE_DB),
                    &project,
                )
                .start(crate::execution::legacy::Record {
                    record_id: record_id.into(),
                    agent: "claude".into(),
                    tier: "sonnet".into(),
                    model: "sonnet".into(),
                    role: "sonnet-1".into(),
                    task: "t".into(),
                    ..Default::default()
                })
                .unwrap();
                let mut brief = pane.brief();
                brief.record_id = record_id.into();
                brief.report_to = report_to;
                brief.state_dir = Some(state.to_string_lossy().into_owned());
                let mut ctx = pane.ctx();
                let mut worker = PaneWorker::new(&mut ctx, "sonnet-1", None, &enter_dir);
                worker.enter_context(&brief).unwrap();
                worker.mailbox = Some(Mailbox::under(pane.path("mail"), "w9"));
                worker.launched = true;
                worker.agent_exited(&brief, Some(3)).unwrap();
                told_orchestrator(&state)
            };

            assert!(
                exited(ReportTarget::None, "r1").is_empty(),
                "report_to none"
            );
            assert_eq!(
                exited(ReportTarget::Orchestrator, "r2"),
                ["[sonnet-1] BLOCKED: My agent exited with code 3 before horch done. The work can be \
                  incomplete. Resume it with: horch spawn --resume r2"]
            );
        }

        fn ledger_worker(db: &Path, status: &str) -> String {
            use crate::taskledger::{runs, workers};
            let mut store = crate::taskledger::Store::open(db).unwrap();
            store
                .immediate(|tx| {
                    let run = runs::create(
                        tx,
                        Path::new("/r"),
                        &runs::NewRun {
                            slug: "s".into(),
                            ..Default::default()
                        },
                    )?;
                    let id = workers::insert(
                        tx,
                        &workers::NewWorker {
                            run_id: run.run_id,
                            persona: "sonnet".into(),
                            role: Some("sonnet-1".into()),
                            ..Default::default()
                        },
                    )?;
                    tx.execute(
                        "UPDATE workers SET status = ?2 WHERE worker_id = ?1",
                        rusqlite::params![id, status],
                    )?;
                    Ok(id)
                })
                .unwrap()
        }

        fn session_r1() -> crate::execution::legacy::Record {
            crate::execution::legacy::Record {
                record_id: "r1".into(),
                agent: "claude".into(),
                tier: "sonnet".into(),
                model: "sonnet".into(),
                role: "sonnet-1".into(),
                task: "t".into(),
                ..Default::default()
            }
        }

        fn start_worker(pane: &WorkerPane, brief: &Brief, wait: Duration) -> Result<()> {
            let enter_dir = |_: &Path| -> Result<()> { Ok(()) };
            let mut ctx = pane.ctx();
            ctx.settings.ledger_wait = Some(wait);
            let mut worker = PaneWorker::new(&mut ctx, "sonnet-1", None, &enter_dir);
            worker.enter_context(brief)?;
            worker.set_running(brief)
        }

        #[test]
        fn a_worker_waits_for_a_locked_ledger_as_long_as_its_context_allows() {
            let pane = WorkerPane::new();
            let db = pane.path("ledger.sqlite3");
            let id = ledger_worker(&db, "spawning");
            let mut brief = pane.brief();
            brief.ledger_db = Some(db.to_string_lossy().into_owned());
            brief.worker_id = Some(id.clone());
            let project = pane.project.to_string_lossy().into_owned();
            let state = pane.path("brief-state");
            brief.state_dir = Some(state.to_string_lossy().into_owned());
            ExecutionStore::in_db(
                &state,
                &state.join(crate::execution::store::STATE_DB),
                &project,
            )
            .start(session_r1())
            .unwrap();
            let status = || {
                let ledger = crate::taskledger::Store::open_read_only(&db).unwrap();
                let row = crate::taskledger::workers::get(ledger.conn(), &id).unwrap();
                row.status
            };
            let holder = crate::taskledger::Store::open(&db).unwrap();
            holder.conn().execute_batch("BEGIN IMMEDIATE").unwrap();

            let (refused, while_locked, started) = std::thread::scope(|scope| {
                let patient = scope.spawn(|| start_worker(&pane, &brief, LEDGER_WAIT));
                let refused = start_worker(&pane, &brief, Duration::from_millis(50));
                let while_locked = status();
                drop(holder);
                (refused, while_locked, patient.join().unwrap())
            });

            assert!(refused.is_err());
            assert_eq!(while_locked, "spawning");
            started.unwrap();
            assert_eq!(status(), "starting");
        }

        struct LedgerExit {
            told: Vec<String>,
            message_events: i64,
            record: crate::execution::legacy::LedgerRecordV1,
        }

        fn exit_with_ledger_status(status: &str) -> LedgerExit {
            let pane = WorkerPane::new();
            let state = pane.path("brief-state");
            let project = pane.project.to_string_lossy().into_owned();
            crate::execution::store::ExecutionStore::in_db(
                &state,
                &state.join(crate::execution::store::STATE_DB),
                &project,
            )
            .start(session_r1())
            .unwrap();
            let db = pane.path("ledger.sqlite3");
            let id = ledger_worker(&db, status);
            let mut brief = pane.brief();
            brief.record_id = "r1".into();
            brief.state_dir = Some(state.to_string_lossy().into_owned());
            brief.ledger_db = Some(db.to_string_lossy().into_owned());
            brief.worker_id = Some(id.clone());
            let enter_dir = |_: &Path| -> Result<()> { Ok(()) };
            let mut ctx = pane.ctx();
            let mut worker = PaneWorker::new(&mut ctx, "sonnet-1", None, &enter_dir);
            worker.enter_context(&brief).unwrap();
            worker.mailbox = Some(Mailbox::under(pane.path("mail"), "w9"));
            worker.launched = true;
            worker.agent_exited(&brief, Some(0)).unwrap();
            let message_events = crate::taskledger::Store::open(&db)
                .unwrap()
                .conn()
                .query_row(
                    "SELECT count(*) FROM events WHERE mail_id IS NOT NULL AND worker_id = ?1",
                    [&id],
                    |r| r.get(0),
                )
                .unwrap();
            LedgerExit {
                told: told_orchestrator(&state),
                message_events,
                record: ExecutionStore::in_db(&state, &state.join(STATE_DB), &project)
                    .get("r1")
                    .unwrap(),
            }
        }

        #[cfg(unix)]
        #[test]
        fn the_command_to_replace_a_worker_quotes_the_persona() {
            let pane = WorkerPane::new();
            let enter_dir = |_: &Path| -> Result<()> { Ok(()) };
            let mut ctx = pane.ctx();
            let mut worker = PaneWorker::new(&mut ctx, "sonnet-1", None, &enter_dir);
            worker.ledger = Some((pane.path("ledger.sqlite3"), "w-1".into()));
            let requeued = Ended::Requeued {
                task: "T-1".into(),
                persona: "a $(b) `c` d'e".into(),
            };
            let note = worker.requeue_note(Some(requeued)).unwrap();
            let command = "horch spawn 'a $(b) `c` d'\\''e' --replaces w-1";
            assert!(note.ends_with(command), "{note}");
        }

        #[test]
        fn fu_a26_an_agent_that_exits_after_ledger_done_tells_nothing() {
            let exit = exit_with_ledger_status("done");
            assert!(exit.told.is_empty(), "{:?}", exit.told);
            assert!(
                exit.record.history.iter().all(|h| h.event != EVENT_EXITED),
                "{:?}",
                exit.record.history
            );
        }

        #[test]
        fn fu_a26_an_agent_that_exits_before_ledger_done_still_tells() {
            let exit = exit_with_ledger_status("incomplete");
            assert_eq!(exit.told.len(), 1, "{:?}", exit.told);
            assert!(
                exit.told[0].starts_with("[sonnet-1] BLOCKED: My agent exited with code 0"),
                "{:?}",
                exit.told
            );
            assert_eq!(exit.message_events, 1, "the message event names the worker");
        }
    }
}
