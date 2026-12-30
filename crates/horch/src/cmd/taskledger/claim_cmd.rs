use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::Subcommand;
use horch::project::project_facts;
use horch_core::execution::ExecutionPlan;
use horch_core::langrules::{
    self, deliver,
    injections::{self, Channel, Injection},
    select::Scope,
};
use horch_core::runtime::RuntimeContext;
use horch_core::skill_graph::render::render_trigger_list;
use horch_core::skill_graph::search::load_first::{resolve_load_first_skills, LOAD_FIRST_MAX};
use horch_core::skill_graph::search::{SearchRequest, Searcher};
use horch_core::skill_graph::{Inputs, SkillsFrom, TeammatesFrom};
use horch_core::skills::{SkillCatalog, SkillResolution};
use horch_core::taskledger::finish::claim::claim_task;
use horch_core::taskledger::finish::hooks::after_claim;
use horch_core::taskledger::gates::{self, AnsweredBy, Release};
use horch_core::taskledger::git::Git;
use horch_core::taskledger::map;
use horch_core::taskledger::model::{
    EventKind, ProgressSource, SearchFollowVia, SearchKind, SearchSource, SkillStepStatus,
    WorkerKind,
};
use horch_core::taskledger::orchestrator_steps::{self, Report};
use horch_core::taskledger::runs::{self, Run};
use horch_core::taskledger::searches::{self, Caller, NewHit, NewSearch};
use horch_core::taskledger::tasks::{self, ClaimOutcome, Claimed, ONE_OFF_TICKET};
use horch_core::taskledger::teams::{self, Missing, TeamView};
use horch_core::taskledger::workers::{self, NewWorker};
use horch_core::taskledger::{self, Store};
use horch_core::workflows::catalog::WorkflowCatalog;
use horch_core::workspace::paneshell::shell_word;

use super::finish_cmd::{evidence_root, tools_with_hooks};
use super::queue_cmd::work_name;
use super::{json, project_root, worker_id, worker_id_opt, RunArg};
use crate::cmd::taskledger_claim::run_to_change;
use crate::cmd::{context, load_roster_unwarned, messaging, skillscmd};
use crate::output;

const WORK_BETWEEN_GATES: &str = r#"Between 2 gates, do not wait for the operator. This wins over each line of the ticket that tells you to ask, to send a QUESTION or to wait.
1. When a choice is open, take the option that keeps what the operator has now: each function, result, approved text, limit and security control. Add no dependency and no outside service that nobody approved. Then do the rest of the work.
2. Write the choice, the option that you took and your recommendation as a fact under "Open points" in your output file, before its last line. With no output file, write it in your done summary. Never write that someone must ask.
3. In a review, write a finding that no fix can close as an open line with what closes it, and give the negative verdict. Never accept it, and ask nobody to accept it.
4. Send a QUESTION and wait only in these cases:
   - only the operator has a fact that the work needs
   - an answer in this ticket is wrong and switches a phase
   - the ticket orders an approval by the operator
   - the step deletes data, costs money, publishes or installs something, or needs a login or a decision about a licence
   - you found a security hole, and a landing would publish it
   - no option keeps what the operator has
5. Send a question that the orchestrator can answer, for example 2 files that do not agree, to the orchestrator.
"#;

#[derive(Subcommand)]
pub enum WorkerCommand {
    /// Insert a worker row and print its id.
    New {
        #[arg(long)]
        persona: String,
        #[arg(long)]
        role: Option<String>,
        #[arg(long)]
        replaces: Option<String>,
        /// The herdr pane the worker runs in.
        #[arg(long)]
        pane: Option<String>,
        #[command(flatten)]
        run: RunArg,
    },
    /// Record a PID for a worker row (supervisor or agent).
    Pid {
        worker: String,
        #[arg(long)]
        supervisor: Option<u32>,
        #[arg(long)]
        agent: Option<u32>,
    },
}

pub(super) struct StepReport {
    pub(super) skill: String,
    pub(super) step_id: String,
    pub(super) status: String,
    pub(super) note: Option<String>,
}

#[derive(Debug)]
enum StepRefusal {
    UnknownSkill {
        skill: String,
    },
    UnknownStep {
        skill: String,
        step: String,
        valid: Vec<String>,
    },
}

impl std::fmt::Display for StepRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StepRefusal::UnknownSkill { skill } => write!(
                f,
                "'{skill}' is not in the skill catalog; list skills with horch skills"
            ),
            StepRefusal::UnknownStep { skill, step, valid } => write!(
                f,
                "'{step}' is not a step or topic of skill '{skill}'; valid ids: {}",
                valid.join(", ")
            ),
        }
    }
}

impl std::error::Error for StepRefusal {}

fn graph_ids(
    catalog: &SkillCatalog,
    entry: &horch_core::skills::catalog::CatalogEntry,
) -> Result<Option<Vec<String>>> {
    let skill = entry.id.as_str();
    let Some(found) = horch_core::skill_graph::logic_of(catalog, skill)
        .with_context(|| format!("run horch skills graph check for skill '{skill}'"))?
    else {
        return Ok(None);
    };
    let logic = &found.logic;
    let steps = logic.steps().map(|s| s.id.clone());
    let topics = logic.topics.iter().map(|t| t.id.clone());
    Ok(Some(steps.chain(topics).collect()))
}

fn checked_skill(catalog: &SkillCatalog, skill: &str, step: &str) -> Result<String> {
    let skill = skill.strip_prefix("horch:").unwrap_or(skill);
    let Some(entry) = catalog.lookup(skill) else {
        return Err(StepRefusal::UnknownSkill {
            skill: skill.to_string(),
        }
        .into());
    };
    match graph_ids(catalog, entry)? {
        Some(valid) if !valid.iter().any(|id| id == step) => Err(StepRefusal::UnknownStep {
            skill: skill.to_string(),
            step: step.to_string(),
            valid,
        }
        .into()),
        _ => Ok(skill.to_string()),
    }
}

pub(super) fn step_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    report: &StepReport,
    as_json: bool,
) -> Result<ExitCode> {
    let wid = worker_id(ctx)?;
    let status = SkillStepStatus::parse(&report.status)?;
    let catalog = SkillCatalog::installed(&ctx.paths.data_root)?;
    let skill_id = checked_skill(&catalog, &report.skill, &report.step_id)?;
    let step = tasks::NewSkillStep {
        skill_id: &skill_id,
        step_id: &report.step_id,
        status,
        note: report.note.as_deref(),
    };
    let saved = store.immediate(|tx| tasks::record_skill_step(tx, &wid, &step))?;
    skillscmd::follow_skill_offer(ctx, store, &skill_id, SearchFollowVia::SkillStep);
    if as_json {
        json(&saved)?;
    } else {
        output::println(&format!(
            "Recorded step {} {}: {} (attempt {}).",
            saved.skill_id, saved.step_id, saved.status, saved.attempt
        ));
    }
    Ok(ExitCode::SUCCESS)
}

pub(super) fn claim(ctx: &RuntimeContext, store: &mut Store, as_json: bool) -> Result<ExitCode> {
    let wid = worker_id(ctx)?;
    let git = Git::new(&ctx.bins.harness.git);
    let mut outcome = claim_task(store, &git, &evidence_root(ctx), &wid)?;
    if let ClaimOutcome::Claimed(c) = &mut outcome {
        absolute_ticket_if_missing(ctx, store, c);
    }
    let said = match &outcome {
        ClaimOutcome::Claimed(_) => {
            let workflows = WorkflowCatalog::bundled();
            after_claim(store, &tools_with_hooks(ctx), &workflows, &wid)
                .unwrap_or_else(|e| vec![format!("NOTE: the post_claim hooks did not run: {e:#}")])
        }
        ClaimOutcome::NoTask { .. } => Vec::new(),
    };
    if as_json {
        json(&outcome)?;
        for line in said {
            eprintln!("{line}");
        }
        return Ok(ExitCode::SUCCESS);
    }
    let worker = workers::get(store.conn(), &wid)?;
    let claimant = Claimant {
        persona: worker.persona,
        role: worker.role.unwrap_or(wid),
        run: claimed_run_slug(store, &outcome),
    };
    let printed = print_claim(ctx, store, outcome, &claimant)?;
    for line in said {
        output::println(&line);
    }
    Ok(printed)
}

struct Claimant {
    persona: Option<String>,
    role: String,
    run: Option<String>,
}

fn claimed_run_slug(store: &Store, outcome: &ClaimOutcome) -> Option<String> {
    match outcome {
        ClaimOutcome::Claimed(c) => runs::get(store.conn(), &c.task.run_id).ok().map(|r| r.slug),
        ClaimOutcome::NoTask { .. } => None,
    }
}

fn print_claim(
    ctx: &RuntimeContext,
    store: &mut Store,
    outcome: ClaimOutcome,
    claimant: &Claimant,
) -> Result<ExitCode> {
    match outcome {
        ClaimOutcome::NoTask { persona, .. } => {
            output::println(&format!(
                "No task for {persona}. Run this line to close your pane:"
            ));
            let result = shell_word(&format!("No task for {persona}."));
            output::println(&format!("horch done {result}"));
        }
        ClaimOutcome::Claimed(c) => {
            let delivery = claim_delivery(ctx, store, &c, claimant)?;
            output::print(&render_claim(&c, &delivery));
            let facts =
                horch_core::project_notes::display(&ctx.paths.state_root, &ctx.paths.project()?)?;
            if !facts.is_empty() {
                output::println(&facts);
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn absolute_ticket_if_missing(ctx: &RuntimeContext, store: &Store, c: &mut Claimed) {
    let Some(file) = c.task.task_file.clone() else {
        return;
    };
    if Path::new(&file).is_absolute() || (c.worktree.is_none() && !c.task.uses_worktree()) {
        return;
    }
    let Ok(run) = runs::get(store.conn(), &c.task.run_id) else {
        return;
    };
    let in_root = Path::new(&run.project_root).join(&file);
    if !in_root.is_file() {
        return;
    }
    if !worktree_holds(ctx, c, &run, &file) {
        c.task.task_file = Some(in_root.to_string_lossy().into_owned());
    }
}

fn worktree_holds(ctx: &RuntimeContext, c: &Claimed, run: &Run, file: &str) -> bool {
    match (&c.worktree, &run.run_branch) {
        (Some(w), _) => Path::new(w).join(file).is_file(),
        (None, Some(b)) => Git::new(&ctx.bins.harness.git)
            .try_run(
                Path::new(&run.project_root),
                &["cat-file", "-t", &format!("{b}:{file}")],
            )
            .is_ok_and(|o| o.ok && o.stdout == "blob"),
        (None, None) => true,
    }
}

pub(crate) fn add_ticket_skills(
    store: &Store,
    worker_id: &str,
    skills: &SkillResolution,
    plan: &mut ExecutionPlan,
) -> Result<()> {
    let have = &plan.launch.teammate;
    let wanted: Vec<String> = tasks::skills_to_claim(store.conn(), worker_id)?
        .into_iter()
        .filter(|s| !have.skills.contains(s) && !have.available_skills.contains(s))
        .collect();
    if wanted.is_empty() {
        return Ok(());
    }
    let mut teammate = have.clone();
    teammate.available_skills.extend(wanted);
    match skills.plan(&teammate) {
        Ok(activation) => {
            plan.execution.skills = activation.activated.clone();
            plan.skills = activation;
            plan.launch.teammate = teammate;
        }
        Err(e) => eprintln!(
            "horch spawn: NOTE: the ticket skills are not in the bundle of {}: {e:#}. The worker reads them with horch skills read.",
            teammate.name
        ),
    }
    Ok(())
}

pub struct ClaimDelivery {
    pub load_first: Vec<String>,
    pub load_first_failure: Option<String>,
    pub triggers: String,
    pub language_rules: Option<String>,
    pub gate_releases: Vec<Release>,
    pub decisions: Vec<Report>,
    pub missing: Vec<Missing>,
    pub team: Option<TeamView>,
}

impl ClaimDelivery {
    pub fn ticket_skills_only(c: &Claimed) -> ClaimDelivery {
        ClaimDelivery {
            load_first: c.task.skills.clone(),
            load_first_failure: None,
            triggers: String::new(),
            language_rules: None,
            gate_releases: Vec::new(),
            decisions: Vec::new(),
            missing: Vec::new(),
            team: None,
        }
    }
}

fn claim_delivery(
    ctx: &RuntimeContext,
    store: &mut Store,
    c: &Claimed,
    claimant: &Claimant,
) -> Result<ClaimDelivery> {
    let delivery = match graph_delivery(ctx, store, c, claimant.persona.as_deref()) {
        Ok(delivery) => delivery,
        Err(e) => {
            eprintln!("horch ledger claim: NOTE: the skill graph is not available: {e:#}");
            ClaimDelivery::ticket_skills_only(c)
        }
    };
    Ok(ClaimDelivery {
        language_rules: claim_rules(ctx, c, claimant),
        gate_releases: gates::releases(store.conn(), &c.task.task_id)?,
        decisions: orchestrator_steps::decisions_before(store.conn(), &c.task.task_id)?,
        missing: teams::missing_before(store.conn(), &c.task)?,
        team: teams::view_for_member(store.conn(), &c.task)?,
        ..delivery
    })
}

fn claim_rules(ctx: &RuntimeContext, c: &Claimed, claimant: &Claimant) -> Option<String> {
    let delivered = deliver_claim_rules(ctx, c, claimant);
    delivered.unwrap_or_else(|e| {
        eprintln!("horch ledger claim: NOTE: language rules are not delivered: {e:#}");
        None
    })
}

fn deliver_claim_rules(
    ctx: &RuntimeContext,
    c: &Claimed,
    claimant: &Claimant,
) -> Result<Option<String>> {
    let project = project_root(ctx)?;
    let git = Git::new(&ctx.bins.harness.git);
    let user_store = ctx.paths.config_root.join("rules");
    let project_store = project.join(".fleet").join("rules");
    let tracked = langrules::tracked_files(&git, &project)?;
    let scope = Scope::of_task(&c.own, &tracked);
    let delivered = if claims_natively(ctx, &git, &project, claimant.persona.as_deref())? {
        native_claim_line(&deliver::matching_ids(
            &user_store,
            Some(&project_store),
            &scope,
        ))
    } else {
        deliver::prompt_text(&user_store, Some(&project_store), &scope)?
            .map(|d| (d.text, Channel::Prompt, d.rules, d.dropped))
    };
    let Some((text, channel, rules, dropped)) = delivered else {
        return Ok(None);
    };
    let injection = Injection {
        at: horch_core::clock::now_stamp(),
        project: project.to_string_lossy().into_owned(),
        run: claimant.run.clone(),
        task: Some(c.task.short()),
        worker: claimant.role.clone(),
        channel,
        rules,
        dropped,
    };
    if let Err(e) = injections::append(&ctx.paths.state_root, &injection) {
        eprintln!("horch ledger claim: NOTE: language rules are not delivered: {e:#}");
    }
    Ok(Some(text))
}

type ClaimRules = (String, Channel, Vec<String>, Vec<String>);

fn native_claim_line(ids: &[String]) -> Option<ClaimRules> {
    if ids.is_empty() {
        return None;
    }
    let line = format!(
        "LANGUAGE RULES: {} rules apply to this task: {}. Claude loads each one from .claude/rules/horch/ when you open a matching file.",
        ids.len(),
        ids.join(", ")
    );
    Some((line, Channel::Native, ids.to_vec(), Vec::new()))
}

fn claims_natively(
    ctx: &RuntimeContext,
    git: &Git,
    project: &Path,
    persona: Option<&str>,
) -> Result<bool> {
    let Some(persona) = persona else {
        return Ok(false);
    };
    let roster = load_roster_unwarned(ctx, None)?;
    let Some(teammate) = roster.get(persona) else {
        return Ok(false);
    };
    let config = deliver::mirror_config(git, &ctx.paths.config_root.join("rules"), project)?;
    let sources = teammate.setting_sources.as_deref();
    Ok(deliver::native(
        teammate.agent.capabilities(),
        sources,
        &config,
    ))
}

fn graph_delivery(
    ctx: &RuntimeContext,
    store: &mut Store,
    c: &Claimed,
    persona: Option<&str>,
) -> Result<ClaimDelivery> {
    let catalog = SkillCatalog::installed(&ctx.paths.data_root)?;
    let roster = load_roster_unwarned(ctx, None)?;
    let inputs = Inputs::load(
        SkillsFrom::Catalog(&catalog),
        TeammatesFrom::Roster(&roster),
    )?;
    let facts = ctx.paths.project().ok().map(|dir| project_facts(&dir));
    let snapshot = c.ticket_snapshot.as_deref().unwrap_or_default();
    let searcher = Searcher::new(&inputs);
    let resolved = resolve_load_first_skills(
        &c.task.skills,
        &c.task.title,
        snapshot,
        persona,
        facts.as_ref(),
        &searcher,
    );
    let triggers = persona
        .map(|p| render_trigger_list(searcher.graph(), p))
        .unwrap_or_default();
    if resolved.is_ok() && c.task.skills.len() < LOAD_FIRST_MAX {
        let mut request = SearchRequest::new(&c.task.title);
        request.persona = persona.map(str::to_owned);
        request.project = facts;
        if let Err(e) = record_title_search(ctx, store, &searcher, &request) {
            eprintln!("horch ledger claim: NOTE: the skill search is not recorded: {e:#}");
        }
    }
    let (load_first, load_first_failure) = match resolved {
        Ok(skills) => (skills, None),
        Err(e) => (c.task.skills.clone(), Some(e.to_string())),
    };
    Ok(ClaimDelivery {
        load_first,
        load_first_failure,
        triggers,
        language_rules: None,
        gate_releases: Vec::new(),
        decisions: Vec::new(),
        missing: Vec::new(),
        team: None,
    })
}

fn record_title_search(
    ctx: &RuntimeContext,
    store: &mut Store,
    searcher: &Searcher,
    request: &SearchRequest,
) -> Result<()> {
    let hits: Vec<NewHit> = searcher
        .search(request)?
        .skills
        .iter()
        .map(NewHit::from)
        .collect();
    let search = NewSearch {
        caller: &Caller::of(ctx),
        kind: SearchKind::Skill,
        source: SearchSource::ClaimLoadFirst,
        query: &request.query,
        hits: &hits,
        at: &horch_core::clock::now_stamp(),
    };
    searches::record_search(store, &search)?;
    Ok(())
}

pub fn render_claim(c: &Claimed, delivery: &ClaimDelivery) -> String {
    let load_first = &delivery.load_first;
    let triggers = delivery.triggers.as_str();
    let t = &c.task;
    let mut out = format!(
        "Claimed {} (attempt {}): {}\n",
        t.short(),
        c.attempt,
        t.title
    );
    if let Some(path) = &c.handoff_path {
        out.push_str(&format!("PRIOR WORK: read {path} first\n"));
    }
    if !load_first.is_empty() {
        out.push_str(&format!(
            "LOAD FIRST: run horch skills read <id> for each of: {}. Do this before your first edit.\n",
            load_first.join(", ")
        ));
    }
    if let Some(reason) = &delivery.load_first_failure {
        out.push_str(&format!(
            "NOTE: {reason}. LOAD FIRST names only the skills of the ticket.\n"
        ));
    }
    if !triggers.is_empty() {
        out.push_str("Load a skill when its condition holds:\n");
        out.push_str(triggers);
    }
    if let Some(rules) = &delivery.language_rules {
        out.push_str(rules.trim_end());
        out.push_str("\n\n");
    }
    render_ticket(c, &mut out);
    render_gate_releases(&delivery.gate_releases, &mut out);
    render_decisions(&delivery.decisions, &mut out);
    for missing in &delivery.missing {
        out.push_str(&missing.to_string());
    }
    render_team(delivery.team.as_ref(), &mut out);
    if let Some(p) = &t.phase {
        out.push_str(&format!("Phase: {p}.\n"));
        out.push_str(WORK_BETWEEN_GATES);
    }
    if !c.own.is_empty() {
        out.push_str(&format!("Own: {}\n", c.own.join(", ")));
    }
    if !c.do_not_touch.is_empty() {
        out.push_str(&format!("Do not touch: {}\n", c.do_not_touch.join(", ")));
    }
    if t.is_review() {
        out.push_str("This is a review task. Deliver your findings as the ticket says. If the ticket names no command for that, run: horch ledger done \"<summary>\"\n");
        return out;
    }
    render_workplace(c, &mut out);
    if let Some(from) = &c.reopened_from {
        out.push_str(&format!(
            "Reopened from unfinished past work:\n    {from}\nUse what you can of it. Read each earlier transcript in chunks first.\n"
        ));
    }
    render_prior(&c.prior, &mut out);
    out.push_str("Record milestones with: horch ledger progress \"<text>\"\n");
    out.push_str("When the work is complete, run: horch ledger finish\n");
    out
}

fn render_ticket(c: &Claimed, out: &mut String) {
    let file = c.task.task_file.as_deref().unwrap_or("-");
    let Some(snapshot) = &c.ticket_snapshot else {
        out.push_str(&format!(
            "Ticket: {file}. Read it in full and follow it exactly.\n"
        ));
        return;
    };
    let sha = c.task.ticket_sha.as_deref().unwrap_or("");
    if file == ONE_OFF_TICKET {
        out.push_str(&format!(
            "Task (one-off, no ticket file):\n-----\n{}\n-----\nThe text above is the whole task. Do it exactly.\n",
            snapshot.trim_end()
        ));
        return;
    }
    out.push_str(&format!(
        "Ticket snapshot (sha256 {}), as add-map queued it:\n-----\n{}\n-----\n",
        &sha[..sha.len().min(12)],
        snapshot.trim_end()
    ));
    out.push_str(&format!(
        "Ticket: {file}. The snapshot above is the ticket. Follow it exactly. The file can differ from it.\n"
    ));
    let facts = map::ticket_facts(snapshot);
    if facts.check != c.task.land_check || facts.check_none != c.task.check_none {
        out.push_str(&format!(
            "Check (changed by horch ledger set-check): {}\n",
            c.task.check_label()
        ));
    }
}

fn render_gate_releases(releases: &[Release], out: &mut String) {
    for Release {
        question,
        answer,
        by,
    } in releases
    {
        out.push_str(&match by {
            AnsweredBy::Operator => format!(
                "The operator answered the gate of this task.\n  Question: {question}\n  Answer: {answer}\nThe answer limits your work: do only what it approves, also when the ticket asks for more.\n"
            ),
            AnsweredBy::Default => format!(
                "The gate of this task opened by its default. The operator did not answer.\n  Question: {question}\n  Result: {answer}\n"
            ),
        });
    }
}

fn render_decisions(decisions: &[Report], out: &mut String) {
    for Report { task, title, path } in decisions {
        out.push_str(&format!(
            "The orchestrator decided in {task} ({title}). Read this file before you start, and follow it: {path}\n"
        ));
    }
}

fn render_team(team: Option<&TeamView>, out: &mut String) {
    let Some(team) = team else { return };
    out.push_str(&format!(
        "You work together with the other members of this team.\n{team}Your part is the ticket above. Tell the team what it needs to know: horch ledger note \"<text>\". Read the notes and the present members again: horch ledger show {}\n",
        team.team
    ));
}

fn render_workplace(c: &Claimed, out: &mut String) {
    let t = &c.task;
    match (&c.worktree, t.uses_worktree()) {
        (Some(path), _) => {
            out.push_str(&format!(
                "Worktree: {path} (branch {}). It holds the earlier attempt's work. Work there.\n",
                c.worktree_branch.as_deref().unwrap_or("?")
            ));
            if let Some(landed) = &c.landed_commit {
                out.push_str(&format!(
                    "Its work already landed at {}. The finish steps left: {}. A new commit is checked, reviewed and landed again.\n",
                    &landed[..landed.len().min(12)],
                    if c.steps_after_land.is_empty() {
                        "none".to_string()
                    } else {
                        c.steps_after_land.join(", ")
                    }
                ));
            }
        }
        (None, true) if t.declares_no_worktree() => out.push_str(
            "This task has no worktree. Write the report in the main checkout and commit nothing.\n",
        ),
        (None, true) if t.allows_no_worktree() => out.push_str(&format!(
            "A worktree is optional. Make one with horch ledger worktree new {} only when you commit files.\n",
            work_name(&t.title)
        )),
        (None, true) => out.push_str(&format!(
            "Make your worktree first: horch ledger worktree new {}\n",
            work_name(&t.title)
        )),
        (None, false) => out.push_str("Work in the shared checkout.\n"),
    }
    out.extend(super::group_cmd::claim_group_briefing(c));
}

fn render_prior(prior: &[tasks::PriorAttempt], out: &mut String) {
    if prior.is_empty() {
        return;
    }
    out.push_str("Earlier attempts, oldest first:\n");
    for p in prior {
        out.push_str(&format!(
            "  Attempt {} by {}: {}{}.\n    Summary: {}\n    Transcript: {}\n",
            p.attempt.unwrap_or(0),
            p.role.as_deref().unwrap_or(&p.worker_id),
            p.status,
            p.end_reason
                .as_deref()
                .map(|r| format!(" ({r})"))
                .unwrap_or_default(),
            p.summary.as_deref().unwrap_or("(none)"),
            p.transcript_path.as_deref().unwrap_or("(unknown)")
        ));
    }
    out.push_str(
        "Use what you can of the earlier work. Before you continue, read each earlier transcript in chunks to learn what went wrong.\n",
    );
}

pub(super) fn progress(ctx: &RuntimeContext, kind: EventKind, text: &str) -> Result<ExitCode> {
    worker_id(ctx)?;
    let exit = messaging::note_as(ctx, text, kind)?;
    if kind == EventKind::Progress && workers::mentions_an_unrecorded_wait(text) {
        output::println(
            "NOTE: horch recorded no wait. If you wait, run: horch ledger progress \"waiting: <what>\"",
        );
    }
    Ok(exit)
}

pub fn progress_from_worker(ctx: &RuntimeContext, kind: EventKind, text: &str) -> Result<bool> {
    let Some(wid) = worker_id_opt(ctx) else {
        return Ok(false);
    };
    let mut s = taskledger::open(ctx)?;
    if workers::find(s.conn(), &wid)?.is_none() {
        return Ok(false);
    }
    s.immediate(|tx| workers::progress(tx, &wid, ProgressSource::Agent, kind, text))?;
    Ok(true)
}

pub(crate) fn note_handoff_warning(ctx: &RuntimeContext) -> Option<String> {
    use horch_core::execution::store::ExecutionStore;
    let record_id = ctx.worker.as_ref()?.record_id.as_deref()?;
    let ledger = ExecutionStore::open_in(ctx).ok()?;
    let record = ledger.get(record_id).ok()?;
    if !record.execution_status().is_live() {
        return None;
    }
    let roster = load_roster_unwarned(ctx, None)
        .or_else(|_| horch_core::roster::Roster::builtin())
        .ok()?;
    let loc = horch_core::usage::Locations::from_context(ctx);
    let cache = context::cache_dir(ctx);
    let src = context::Sources {
        ctx,
        ledger: &ledger,
        roster: &roster,
        loc: &loc,
        cache_dir: &cache,
    };
    let workspace = ctx.herdr.workspace.as_ref().map(|w| w.to_string());
    let row = context::build_row(&src, record, workspace.as_deref());
    let file = context::record_handoff(ctx, &row.record);
    handoff_warning(row.state, &row.record.role, &file)
}

fn handoff_warning(
    state: horch_core::compaction::policy::RowState,
    role: &str,
    file: &Path,
) -> Option<String> {
    use horch_core::compaction::policy::RowState;
    (state == RowState::Handoff).then(|| {
        let word = shell_word(&file.to_string_lossy());
        let file = file.display();
        format!(
            "NOTE: Context handoff: {role} is still over its threshold after 1 compaction. \
             Do not wait for a compaction. Write {file}, then run: horch ledger handoff {word}"
        )
    })
}

pub(super) fn worker_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    command: WorkerCommand,
) -> Result<ExitCode> {
    match command {
        WorkerCommand::New {
            persona,
            role,
            replaces,
            pane,
            run,
        } => new_worker(ctx, store, persona, role, replaces, pane, &run),
        WorkerCommand::Pid {
            worker,
            supervisor,
            agent,
        } => record_pids(store, &worker, supervisor, agent),
    }
}

fn new_worker(
    ctx: &RuntimeContext,
    store: &mut Store,
    persona: String,
    role: Option<String>,
    replaces: Option<String>,
    pane: Option<String>,
    run: &RunArg,
) -> Result<ExitCode> {
    let r = run_to_change(ctx, store, run)?;
    let id = store.immediate(|tx| {
        workers::insert(
            tx,
            &NewWorker {
                run_id: r.run_id.clone(),
                kind: Some(WorkerKind::Worker),
                persona,
                role,
                previous_worker_id: replaces,
                pane_id: pane,
                ..Default::default()
            },
        )
    })?;
    output::println(&id);
    Ok(ExitCode::SUCCESS)
}

fn record_pids(
    store: &mut Store,
    worker: &str,
    supervisor: Option<u32>,
    agent: Option<u32>,
) -> Result<ExitCode> {
    store.immediate(|tx| {
        if let Some(pid) = supervisor {
            workers::supervisor_started(tx, worker, pid, horch_core::procid::start_time(pid))?;
        }
        if let Some(pid) = agent {
            workers::agent_started(tx, worker, pid, horch_core::procid::start_time(pid))?;
        }
        Ok(ExitCode::SUCCESS)
    })
}

#[cfg(test)]
pub(super) const CLAIMS: &[&str] = &["worker new"];

#[cfg(test)]
pub(super) const WRITES_WITHOUT_A_CLAIM: &[&str] =
    &["claim", "note", "progress", "step", "worker pid"];

#[cfg(test)]
pub(super) const READS: &[&str] = &[];

#[cfg(test)]
mod tests {
    use std::path::Path;

    use horch_core::execution::plan::{plan_launch, MintedIds, PlanInputs};
    use horch_core::execution::{ExecutionPlan, SpawnRequest};
    use horch_core::roster::Roster;
    use horch_core::skills::{harness_support, Bundle, SkillCatalog, SkillResolution};
    use horch_core::taskledger::model::{Actor, WorkKind, WorktreeMode};
    use horch_core::taskledger::runs::{self, NewRun};
    use horch_core::taskledger::tasks::{self, Claimed, NewTask};
    use horch_core::taskledger::workers::{self, NewWorker};
    use horch_core::taskledger::Store;

    use super::{absolute_ticket_if_missing, handoff_warning, render_claim, ClaimDelivery};
    use crate::cmd::taskledger::tests::{claimed, project, task_world};

    #[test]
    fn trf_37_a_claim_prints_prior_work_before_the_ticket_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), true);
        let (_ctx, _store, mut c) = claimed(dir.path(), &root, None, |t| {
            t.ticket_snapshot = Some("# t\n".into());
        });
        assert!(!render_claim(&c, &ClaimDelivery::ticket_skills_only(&c)).contains("PRIOR WORK"));
        c.handoff_path = Some("/w/ai_docs/handoffs/opus-1-whats-next.md".into());
        let out = render_claim(&c, &ClaimDelivery::ticket_skills_only(&c));
        let prior = out
            .find("PRIOR WORK: read /w/ai_docs/handoffs/opus-1-whats-next.md first\n")
            .expect("the PRIOR WORK line");
        assert!(prior < out.find("Ticket snapshot").unwrap(), "{out}");
    }

    #[test]
    fn a_claim_of_a_report_with_worktree_none_asks_for_no_worktree() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), true);
        let (_ctx, _store, c) = claimed(dir.path(), &root, None, |t| {
            t.work_kind = Some(WorkKind::Report);
            t.land_check = Some("true".into());
            t.ticket_snapshot = Some(
                "# 01: R\n\n<!-- horch-ticket: 1 -->\n**Kind:** report\n**Worktree:** none\n"
                    .into(),
            );
        });
        let out = render_claim(&c, &ClaimDelivery::ticket_skills_only(&c));
        assert!(out.contains("This task has no worktree."), "{out}");
        assert!(!out.contains("worktree new"), "{out}");
    }

    #[cfg(unix)]
    #[test]
    fn the_handoff_command_quotes_the_path() {
        use horch_core::compaction::policy::RowState;
        let file = Path::new("/a $(b) `c`/d'e\nf");
        let line = handoff_warning(RowState::Handoff, "opus-1", file).unwrap();
        let command = "horch ledger handoff '/a $(b) `c`/d'\\''e\nf'";
        assert!(line.ends_with(command), "{line}");
    }

    #[test]
    fn trf_37_note_warns_once_only_in_the_handoff_state() {
        use horch_core::compaction::policy::RowState;
        let file = Path::new("/st/handoffs/w1/opus-1-whats-next.md");
        let line = handoff_warning(RowState::Handoff, "opus-1", file).expect("a warning");
        assert_eq!(line.lines().count(), 1, "{line}");
        assert!(
            line.contains("horch ledger handoff /st/handoffs/w1/opus-1-whats-next.md"),
            "{line}"
        );
        for s in RowState::ALL
            .into_iter()
            .filter(|s| *s != RowState::Handoff)
        {
            assert_eq!(handoff_warning(s, "opus-1", file), None, "{}", s.as_str());
        }
    }

    fn ticket_of(c: &Claimed) -> &str {
        c.task.task_file.as_deref().unwrap()
    }

    #[test]
    fn a_claim_keeps_the_ticket_path_when_the_project_root_has_no_such_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), false);
        let (ctx, store, mut c) = claimed(dir.path(), &root, Some("fleet/r1"), |_| {});
        absolute_ticket_if_missing(&ctx, &store, &mut c);
        assert_eq!(ticket_of(&c), "tickets/t.md");
    }

    #[test]
    fn a_claim_whose_run_is_gone_keeps_the_ticket_path() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), true);
        let (ctx, store, mut c) = claimed(dir.path(), &root, Some("fleet/r1"), |_| {});
        c.task.run_id = "no-such-run".into();
        absolute_ticket_if_missing(&ctx, &store, &mut c);
        assert_eq!(ticket_of(&c), "tickets/t.md");
    }

    #[test]
    fn a_shared_task_without_a_worktree_keeps_its_relative_ticket_path() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), true);
        let (ctx, store, mut c) = claimed(dir.path(), &root, Some("fleet/r1"), |t| {
            t.worktree_mode = WorktreeMode::Shared
        });
        assert!(c.worktree.is_none());
        absolute_ticket_if_missing(&ctx, &store, &mut c);
        assert_eq!(ticket_of(&c), "tickets/t.md");
    }

    #[test]
    fn a_claim_with_a_worktree_names_the_ticket_by_the_root_only_when_the_worktree_lacks_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), true);
        let with = dir.path().join("with");
        std::fs::create_dir_all(with.join("tickets")).unwrap();
        std::fs::write(with.join("tickets/t.md"), "# t\n").unwrap();
        let without = dir.path().join("without");
        std::fs::create_dir_all(&without).unwrap();

        let (ctx, store, mut c) = claimed(dir.path(), &root, Some("fleet/r1"), |_| {});
        c.worktree = Some(with.to_string_lossy().into_owned());
        absolute_ticket_if_missing(&ctx, &store, &mut c);
        assert_eq!(ticket_of(&c), "tickets/t.md");

        c.worktree = Some(without.to_string_lossy().into_owned());
        absolute_ticket_if_missing(&ctx, &store, &mut c);
        assert_eq!(
            Path::new(ticket_of(&c)),
            root.join("tickets/t.md"),
            "the claim names the ticket in the project root"
        );

        let other = tempfile::tempdir().unwrap();
        let (ctx, store, mut shared) = claimed(other.path(), &root, Some("fleet/r1"), |t| {
            t.worktree_mode = WorktreeMode::Shared
        });
        shared.worktree = Some(without.to_string_lossy().into_owned());
        absolute_ticket_if_missing(&ctx, &store, &mut shared);
        assert_eq!(Path::new(ticket_of(&shared)), root.join("tickets/t.md"));
    }

    #[test]
    fn a_run_without_a_branch_keeps_the_relative_ticket_path_and_one_with_a_branch_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), true);
        let (ctx, store, mut c) = claimed(dir.path(), &root, None, |_| {});
        absolute_ticket_if_missing(&ctx, &store, &mut c);
        assert_eq!(ticket_of(&c), "tickets/t.md", "no branch to cut from");

        let other = tempfile::tempdir().unwrap();
        let (ctx, store, mut c) = claimed(other.path(), &root, Some("fleet/r1"), |_| {});
        absolute_ticket_if_missing(&ctx, &store, &mut c);
        assert_eq!(Path::new(ticket_of(&c)), root.join("tickets/t.md"));
    }

    fn sonnet_plan(skills: &SkillResolution) -> ExecutionPlan {
        let mut req = SpawnRequest::worker(Some("sonnet".parse().unwrap()), "claim");
        req.pinned = true;
        plan_launch(
            &req,
            &PlanInputs {
                roster: &Roster::builtin().unwrap(),
                skills,
                gate: None,
                existing: None,
                now: horch_core::clock::now(),
                ids: &MintedIds {
                    execution: "e1".parse().unwrap(),
                    session: "s1".parse().unwrap(),
                },
                project: Path::new("/work/alpha"),
            },
        )
        .unwrap()
    }

    fn queued_worker(dir: &Path, root: &Path, skills: &[&str]) -> (Store, String) {
        let (_ctx, mut store) = task_world(dir, root, None);
        let new_run = NewRun {
            slug: "r1".into(),
            ..Default::default()
        };
        let run = store
            .immediate(|tx| runs::create(tx, root, &new_run))
            .unwrap();
        let mut task = NewTask::work("t", "tickets/t.md", "sonnet");
        task.skills = skills.iter().map(|s| s.to_string()).collect();
        store
            .immediate(|tx| tasks::add(tx, &run, &task, Actor::Orchestrator))
            .unwrap();
        let worker = NewWorker {
            run_id: run.run_id.clone(),
            persona: "sonnet".into(),
            ..Default::default()
        };
        let worker = store.immediate(|tx| workers::insert(tx, &worker)).unwrap();
        (store, worker)
    }

    fn activates_the_build_check(plan: &ExecutionPlan) -> bool {
        let activated = &plan.skills.activated;
        activated
            .iter()
            .any(|s| s.id.as_str() == "godot-build-verify")
    }

    #[test]
    fn the_bundle_holds_a_ticket_skill_that_the_persona_lacks() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), true);
        let (store, worker) = queued_worker(dir.path(), &root, &["godot-build-verify", "tdd"]);
        let skills = SkillResolution::read(
            SkillCatalog::bundled().unwrap(),
            None,
            None,
            harness_support,
        )
        .unwrap();
        let mut plan = sonnet_plan(&skills);
        assert!(!activates_the_build_check(&plan));
        super::add_ticket_skills(&store, &worker, &skills, &mut plan).unwrap();
        assert!(activates_the_build_check(&plan));
        assert_eq!(plan.execution.skills, plan.skills.activated);
        let bundle = Bundle::install(&dir.path().join("state"), &plan.launch.teammate)
            .unwrap()
            .unwrap();
        for skill in ["godot-build-verify", "tdd"] {
            let file = bundle.skills_dir().join(skill).join("SKILL.md");
            assert!(file.is_file(), "{}", file.display());
        }
    }

    #[test]
    fn a_teammate_that_loads_no_skills_still_spawns_without_the_ticket_skills() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), true);
        let (store, worker) = queued_worker(dir.path(), &root, &["tdd"]);
        let skills = SkillResolution::read(
            SkillCatalog::bundled().unwrap(),
            None,
            None,
            harness_support,
        )
        .unwrap();
        let mut plan = sonnet_plan(&skills);
        plan.launch.teammate.skills.clear();
        plan.launch.teammate.available_skills.clear();
        plan.launch.teammate.disable_skills = true;
        let before = plan.clone();
        super::add_ticket_skills(&store, &worker, &skills, &mut plan).unwrap();
        assert_eq!(plan, before);
    }

    #[test]
    fn trf_42_a_one_off_claim_does_not_name_add_map() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), false);
        let (_ctx, _store, c) = claimed(dir.path(), &root, None, |t| {
            t.task_file = super::ONE_OFF_TICKET.into();
            t.ticket_snapshot = Some("# fix a typo\n".into());
        });
        let out = render_claim(&c, &ClaimDelivery::ticket_skills_only(&c));
        assert!(!out.contains("add-map"), "{out}");
        assert!(out.contains("# fix a typo"), "{out}");
    }
}
