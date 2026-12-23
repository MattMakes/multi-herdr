use std::collections::BTreeSet;
use std::path::PathBuf;

use anyhow::{anyhow, bail, Result};
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger;
use horch_core::taskledger::git::Git;
use horch_core::taskledger::triage::{self, Measure};
use horch_core::vcs::landing::{ClaimState, Landing, Skipped, Unregistered};

use super::messaging;

fn landing(ctx: &RuntimeContext) -> Landing {
    Landing::new(ctx.bins.harness.git.clone(), ctx.paths.state_root.clone())
        .with_recorded_worktrees(recorded_worktrees(ctx))
}

pub fn recorded_worktrees(ctx: &RuntimeContext) -> Vec<PathBuf> {
    if !ctx.paths.ledger_db.exists() {
        return Vec::new();
    }
    let paths = horch_core::taskledger::open(ctx)
        .and_then(|store| horch_core::taskledger::status::worktree_paths(store.conn()));
    match paths {
        Ok(paths) => paths,
        Err(error) => {
            eprintln!("horch: could not read the task ledger's worktrees ({error:#})");
            Vec::new()
        }
    }
}

pub fn note_skipped(command: &str, skipped: &[Skipped]) {
    for entry in skipped {
        eprintln!(
            "horch {command}: skipped worktree {} ({})",
            entry.path.display(),
            entry.reason
        );
    }
}

fn role(ctx: &RuntimeContext) -> &str {
    ctx.worker
        .as_ref()
        .and_then(|worker| worker.role.as_deref())
        .unwrap_or("orchestrator")
}

fn refuse_with_broker(ctx: &RuntimeContext, use_instead: &str) -> Result<()> {
    if ctx.broker_socket.is_some() {
        bail!("this sandboxed pane cannot write .git; run {use_instead}");
    }
    Ok(())
}

pub fn new(ctx: &RuntimeContext, name: &str) -> Result<()> {
    refuse_with_broker(ctx, "horch ledger worktree new <name>")?;
    let dir = ctx.paths.current_dir()?;
    let record_id = ctx
        .worker
        .as_ref()
        .and_then(|worker| worker.record_id.as_deref());
    let claim = landing(ctx)
        .create(&dir, role(ctx), record_id, name)
        .map_err(|error| {
            let text = format!("{error:#}");
            if text.contains("Operation not permitted") {
                anyhow!("{text}\nThe sandbox cannot write .git here. A Codex pane writes .git only in its \
                         own folder, under permission_mode auto or acceptEdits (the fleet_write profile).")
            } else {
                error
            }
        })?;
    println!("path: {}", claim.path.display());
    println!("branch: {}", claim.branch);
    println!("base: {}", claim.base);
    println!("next: cd {}", claim.path.display());
    Ok(())
}

pub fn land(ctx: &RuntimeContext, name: Option<&str>, check: Option<&str>) -> Result<()> {
    refuse_with_broker(ctx, "horch ledger finish")?;
    let dir = ctx.paths.current_dir()?;
    let result = landing(ctx).land(&dir, role(ctx), name, check)?;
    let short: String = result.commit.chars().take(7).collect();
    let line = format!(
        "LANDED {} -> {} {} ({} commits)",
        result.branch, result.base, short, result.commits
    );
    println!("{line}");
    if let Some(note) = &result.cleanup_note {
        println!("horch: NOTE: {note}");
    }
    if let Err(error) = messaging::tell(ctx, "orchestrator", &format!("NOTE: {line}")) {
        eprintln!("horch worktree land: could not report landing ({error:#})");
    }
    Ok(())
}

pub fn list(ctx: &RuntimeContext) -> Result<()> {
    let dir = ctx.paths.current_dir()?;
    let landing = landing(ctx);
    for claim in landing.reconcile(&dir)? {
        let status = landing.status(&claim)?;
        println!(
            "{} {} {} {} {} ahead={} dirty={} contained={}",
            claim.name,
            claim.role,
            state_label(claim.state),
            claim.branch,
            claim.base,
            status.ahead,
            status.dirty,
            status.contained
        );
    }
    let scan = landing.unregistered(&dir)?;
    note_skipped("worktree list", &scan.skipped);
    print_unregistered(&scan.entries);
    Ok(())
}

fn state_label(state: ClaimState) -> &'static str {
    match state {
        ClaimState::Open => "open",
        ClaimState::Landed => "landed",
        ClaimState::Unlanded => "unlanded",
    }
}

fn print_unregistered(entries: &[Unregistered]) {
    if entries.is_empty() {
        println!("unregistered: none");
    } else {
        println!("unregistered:");
        for entry in entries {
            println!(
                "{} branch={} ahead={} dirty={}",
                entry.path.display(),
                entry.branch.as_deref().unwrap_or("detached"),
                entry.ahead,
                entry.dirty
            );
        }
    }
}

fn triage_root(ctx: &RuntimeContext, git: &Git) -> Result<PathBuf> {
    let dir = ctx.paths.project()?;
    Ok(git
        .main_root(&dir)
        .unwrap_or_else(|| dir.canonicalize().unwrap_or(dir)))
}

pub fn triage_rows(ctx: &RuntimeContext, measure: Measure) -> Result<Vec<triage::Row>> {
    Ok(triage_rows_and_local_runs(ctx, measure)?.0)
}

fn triage_rows_and_local_runs(
    ctx: &RuntimeContext,
    measure: Measure,
) -> Result<(Vec<triage::Row>, BTreeSet<String>)> {
    let git = Git::new(&ctx.bins.harness.git);
    let root = triage_root(ctx, &git)?;
    let store = match taskledger::open_existing(ctx) {
        Ok(store) => store,
        Err(_) => taskledger::open_existing_read_only(ctx)?,
    };
    match store {
        Some(store) => {
            let rows = triage::collect(store.conn(), &git, &root, measure)?;
            let local = triage::apply::local_only_runs(store.conn(), &rows)?;
            Ok((rows, local))
        }
        None => Ok((
            triage::collect_without_ledger(&git, &root, measure)?,
            BTreeSet::new(),
        )),
    }
}

fn local_only_line(ids: &[&str]) -> Option<String> {
    (!ids.is_empty()).then(|| {
        format!(
            "PR is not offered for {}: the run is local only (--no-push).",
            ids.join(", ")
        )
    })
}

pub fn triage(ctx: &RuntimeContext, json: bool) -> Result<()> {
    let (rows, local) = triage_rows_and_local_runs(ctx, Measure::Full)?;
    let git = Git::new(&ctx.bins.harness.git);
    let remote = triage::apply::pr_remote(&git, &triage_root(ctx, &git)?, &ctx.bins.gh);
    if json {
        println!("{}", triage::to_json(&rows, remote.is_some()));
        return Ok(());
    }
    print!("{}", triage::render(&rows));
    if !rows.is_empty() {
        match &remote {
            Some(r) => println!("PR is offered: gh and the remote {r} exist."),
            None => println!("PR is not offered: gh or a git remote is missing."),
        }
    }
    let ids: Vec<&str> = rows
        .iter()
        .filter(|r| r.run_id.as_ref().is_some_and(|id| local.contains(id)))
        .map(|r| r.id.as_str())
        .collect();
    if let (true, Some(line)) = (remote.is_some(), local_only_line(&ids)) {
        println!("{line}");
    }
    Ok(())
}

fn read_reply(file: &str) -> Result<String> {
    if file == "-" {
        let mut text = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut text)?;
        return Ok(text);
    }
    std::fs::read_to_string(file).map_err(|e| anyhow!("reading the reply {file}: {e}"))
}

pub fn triage_apply(ctx: &RuntimeContext, file: &str, primary: &str) -> Result<()> {
    let text = read_reply(file)?;
    let git = Git::new(&ctx.bins.harness.git);
    let root = triage_root(ctx, &git)?;
    let mut store = taskledger::open(ctx)?;
    let rows = triage::collect(store.conn(), &git, &root, Measure::Ids)?;
    let gh = &ctx.bins.gh;
    let remote = triage::apply::pr_remote(&git, &root, gh);
    let local = triage::apply::local_only_runs(store.conn(), &rows)?;
    let decided = triage::reply::parse_with(&text, &rows, remote.is_some(), &local)?;
    let evidence = ctx
        .paths
        .ledger_db
        .parent()
        .map(|p| p.join("evidence"))
        .unwrap_or_else(|| PathBuf::from("evidence"));
    let env = triage::apply::Env {
        git: &git,
        root: &root,
        evidence_root: &evidence,
        gh: remote.is_some().then_some(gh.as_path()),
        remote: remote.as_deref(),
        primary,
    };
    let applied = triage::apply::apply(&mut store, &env, &rows, &decided)?;
    for a in &applied {
        println!("{}", a.line());
    }
    wake_for_finish(ctx, &store, &applied);
    let failed = applied.iter().filter(|a| !a.ok).count();
    if failed > 0 {
        return Err(anyhow!(
            "{failed} of {} decisions failed; nothing of theirs was deleted. Run horch worktree triage again",
            applied.len()
        ));
    }
    Ok(())
}

fn wake_for_finish(
    ctx: &RuntimeContext,
    store: &taskledger::Store,
    applied: &[triage::apply::Applied],
) {
    for q in applied.iter().filter_map(|a| a.queued.as_ref()) {
        match taskledger::runs::get(store.conn(), &q.run_id) {
            Ok(run) => super::taskledger_wake::wake(
                ctx,
                store,
                &run,
                &format!(
                    "NOTE: worktree triage queued {} (FINISH). It inherits its worktree. Spawn a worker for it.",
                    q.task
                ),
            ),
            Err(e) => eprintln!("horch worktree triage: no run {} to wake ({e:#})", q.run_id),
        }
    }
}

pub fn restore(ctx: &RuntimeContext, name: &str) -> Result<()> {
    let git = Git::new(&ctx.bins.harness.git);
    let root = triage_root(ctx, &git)?;
    let store = taskledger::open(ctx)?;
    println!("{}", triage::apply::restore(&store, &git, &root, name)?);
    Ok(())
}

pub fn gc(ctx: &RuntimeContext) -> Result<()> {
    let git = Git::new(&ctx.bins.harness.git);
    let root = triage_root(ctx, &git)?;
    let deleted = triage::refs::gc(&git, &root, horch_core::clock::now())?;
    if deleted.is_empty() {
        println!(
            "No trash ref is older than {} days.",
            triage::refs::TRASH_DAYS
        );
    }
    for r in deleted {
        println!("deleted {r}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use horch_core::runtime::MapEnv;
    use horch_core::taskledger::model::TriageDecision;
    use horch_core::taskledger::outbox;
    use horch_core::taskledger::runs::{self, NewRun};

    use super::*;

    #[test]
    fn a_finish_decision_writes_a_startable_wake_for_its_run() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("ledger.sqlite3");
        let state = dir.path().join("state");
        let env = MapEnv::new("/")
            .with("HORCH_STATE_DIR", state.to_str().unwrap())
            .with("HORCH_LEDGER_DB", db.to_str().unwrap());
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let mut store = taskledger::Store::open(&db).unwrap();
        let new = NewRun {
            slug: "r1".into(),
            ..Default::default()
        };
        let run = store
            .immediate(|tx| runs::create(tx, dir.path(), &new))
            .unwrap();
        let applied = triage::apply::Applied {
            id: "W1".into(),
            name: "parked".into(),
            decision: TriageDecision::Finish,
            ok: true,
            text: String::new(),
            queued: Some(triage::apply::Queued {
                run_id: run.run_id.clone(),
                task_id: "t-1".into(),
                task: "T-1".into(),
            }),
        };

        wake_for_finish(&ctx, &store, &[applied]);

        let rows = outbox::of_run(store.conn(), &run.run_id).unwrap();
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].event, "startable");
        assert_eq!(
            rows[0].text,
            "[horch] NOTE: worktree triage queued T-1 (FINISH). It inherits its worktree. \
             Spawn a worker for it."
        );
    }

    #[test]
    fn each_claim_state_has_its_own_word() {
        assert_eq!(state_label(ClaimState::Open), "open");
        assert_eq!(state_label(ClaimState::Landed), "landed");
        assert_eq!(state_label(ClaimState::Unlanded), "unlanded");
    }

    #[test]
    fn fu_a10_triage_names_the_rows_of_a_local_only_run() {
        assert_eq!(local_only_line(&[]), None);
        assert_eq!(
            local_only_line(&["W1", "W3"]).as_deref(),
            Some("PR is not offered for W1, W3: the run is local only (--no-push).")
        );
    }
}
