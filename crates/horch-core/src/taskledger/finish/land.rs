use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use rusqlite::params;

use super::check::{check_command, check_in, require_clean, CheckResult, CHECK_TIMEOUT};
use super::group::{self, Part};
use super::locks::{
    broker_lock, land_lock_noted, lock_stale_age, write_note_keeping_waits, LAND_LOCK, PUSH_LOCK,
};
use super::reuse::EarlierRun;
use super::{all_through, cleaned_worktree, set_worktree, worktree_of, Ctx, Outcome, WorktreeRow};
use crate::messaging::broker::{Broker, Reply, Request};
use crate::taskledger::debug;
use crate::taskledger::evidence::write_log;
use crate::taskledger::git::{Git, Out};
use crate::taskledger::model::{Actor, EventKind, StepName, WorktreeStatus};
use crate::taskledger::runs;
use crate::taskledger::sql_words::{word, WORKTREES_HELD, WORKTREES_OPEN};
use crate::taskledger::store::Store;
use crate::taskledger::tasks::Task;
use crate::taskledger::util::{self, About};
use crate::taskledger::workers::{self, Worker};
use crate::taskledger::worktree_ops;
use crate::vcs::network::PUSH_BOUND;
use crate::workspace::paneshell::shell_word;

const MAX_LAND_TRIES: u32 = 5;

const MAX_PUSH_TRIES: u32 = 3;

const MAX_NAMED_FILES: usize = 5;

pub const RESOLVE_REBASE: &str = "edit the files and remove the conflict markers, then run \
     horch ledger rebase-continue -- <paths>, or go back with horch ledger rebase-abort";

pub fn land(store: &mut Store, cx: &Ctx<'_>) -> Result<Outcome> {
    let run_branch = cx
        .run
        .run_branch
        .clone()
        .context("the run has no run branch")?;
    let log = cx.evidence_dir.join(format!("{}-land.log", cx.seq));
    if let Some(refused) = unlanded_work_of_a_gone_worktree(store, cx, &run_branch)? {
        return Ok(refused);
    }
    if let Some(wt) = cx.worktree.as_ref() {
        if has_nothing_to_land(&cx.tools.git, wt, Some(&run_branch))? {
            return Ok(Outcome::not_applicable("no commits")
                .judged(cx.tools.git.tree(Path::new(&wt.path)).ok()));
        }
    }
    if let Err(e) = check_command(cx) {
        return Ok(Outcome::fail("no check", None, &format!("{e:#}")));
    }
    let Some(wt) = cx.worktree.clone() else {
        if let Some(o) = cx.without_worktree() {
            return Ok(o);
        }
        if let Some(o) = waits_for_fix(store, cx)? {
            return Ok(o);
        }
        return land_shared(store, cx, &run_branch, &log);
    };
    if is_landed(&wt) && !reopen_if_new_commits(store, &cx.tools.git, &cx.root, &wt, &run_branch)? {
        return land_again(store, cx, &wt, &run_branch, &log);
    }
    if let Some(o) = waits_for_fix(store, cx)? {
        return Ok(o);
    }
    let dir = PathBuf::from(&wt.path);
    if let Some(broker) = &cx.tools.broker {
        return land_by_broker(store, cx, &wt, broker, log);
    }
    match land_stages(store, cx, &wt, &dir, &run_branch, &log) {
        Ok((_lock, landed)) => {
            record_changed_files(store, cx, &landed.files)?;
            let outcome = finish_landed(store, cx, &wt, &run_branch, &landed.commit, log)?;
            Ok(naming_the_check(outcome, landed.earlier_check))
        }
        Err(Stop::Red(why)) => red(store, cx, &wt, log, why, &[]),
        Err(Stop::Conflict { why, files }) => red(store, cx, &wt, log, why, &files),
        Err(Stop::NotMine(o)) => Ok(*o),
        Err(Stop::Error(e)) => {
            let _ = reopen_landing(store, &wt, &format!("{e:#}"));
            Err(e)
        }
    }
}

fn unlanded_work_of_a_gone_worktree(
    store: &Store,
    cx: &Ctx<'_>,
    run_branch: &str,
) -> Result<Option<Outcome>> {
    if !cx.task.uses_worktree() {
        return Ok(None);
    }
    let gone = match &cx.worktree {
        Some(live) => (!Path::new(&live.path).exists()).then(|| live.clone()),
        None => cleaned_worktree(store.conn(), cx.task)?,
    };
    let Some(gone) = gone else {
        return Ok(None);
    };
    let missing = unlanded_commits(&cx.tools.git, &cx.root, &gone, run_branch)?;
    if missing.is_empty() {
        return Ok(None);
    }
    let commits: Vec<&str> = missing.iter().map(|c| &c[..c.len().min(12)]).collect();
    let why = format!(
        "the worktree {} is gone, and these commits of {} are not on {run_branch}: {}",
        gone.path,
        gone.branch,
        commits.join(", ")
    );
    Ok(Some(Outcome::fail("not landed", None, &why)))
}

pub(super) fn unlanded_commits(
    git: &Git,
    root: &Path,
    wt: &WorktreeRow,
    run_branch: &str,
) -> Result<Vec<String>> {
    let branch = git
        .branch_exists(root, &wt.branch)
        .then_some(wt.branch.as_str());
    let mut missing = Vec::new();
    for tip in branch.into_iter().chain(wt.landed_commit.as_deref()) {
        for commit in git.commits_missing_from(root, tip, run_branch)? {
            if !missing.contains(&commit) {
                missing.push(commit);
            }
        }
    }
    Ok(missing)
}

fn waits_for_fix(store: &Store, cx: &Ctx<'_>) -> Result<Option<Outcome>> {
    let open = match &cx.part {
        Part::Close(members) => {
            debug::open_blockers(store.conn(), members.iter().map(|m| &m.task))?
        }
        Part::Alone | Part::Member(_) => debug::open_blockers(store.conn(), [cx.task])?,
    };
    if open.is_empty() {
        return Ok(None);
    }
    let names: Vec<String> = open.iter().map(Task::short).collect();
    let names = names.join(", ");
    let ids: Vec<String> = open.into_iter().map(|t| t.task_id).collect();
    workers::set_wait(
        store.conn(),
        &cx.worker.worker_id,
        workers::REVIEWS_WAIT,
        &format!("the landing waits for {names}"),
        &ids,
        workers::REVIEWS_WAIT_SECS,
    )?;
    let note = format!(
        "the landing waits for the fix of {names} (--blocks-me). End your turn. horch tells you \
         when the fix is done. Then run horch ledger finish again"
    );
    Ok(Some(Outcome::fail("waits for a fix", None, &note)))
}

pub(crate) fn has_nothing_to_land(
    git: &Git,
    wt: &WorktreeRow,
    run_branch: Option<&str>,
) -> Result<bool> {
    let Some(base) = wt.base_commit.as_deref() else {
        return Ok(false);
    };
    let dir = Path::new(&wt.path);
    if !dir.exists() || !git.dirty(dir)?.is_empty() {
        return Ok(false);
    }
    if git.rev(dir, "HEAD")? == base {
        return Ok(true);
    }
    match run_branch {
        Some(run_branch) if !is_landed(wt) => only_moved_forward(git, wt, base, run_branch),
        _ => Ok(false),
    }
}

fn only_moved_forward(git: &Git, wt: &WorktreeRow, base: &str, run_branch: &str) -> Result<bool> {
    let dir = Path::new(&wt.path);
    if git.current_branch(dir).as_deref() != Some(wt.branch.as_str()) {
        return Ok(false);
    }
    let own_branch = format!("refs/heads/{}", wt.branch);
    let moves = git.run(dir, &["log", "-g", "--format=%H %gs", &own_branch, "--"])?;
    let moves: Vec<(&str, &str)> = moves.lines().filter_map(|l| l.split_once(' ')).collect();
    let Some(((created_at, _), later)) = moves.split_last() else {
        return Ok(false);
    };
    if *created_at != base || !later.iter().all(|(tip, how)| is_fast_forward(tip, how)) {
        return Ok(false);
    }
    let not_run_branch = format!("^refs/heads/{run_branch}");
    let mut args = vec!["rev-list", "--max-count=1", &own_branch, &not_run_branch];
    args.extend(later.iter().map(|(tip, _)| *tip));
    Ok(git.run(dir, &args)?.is_empty())
}

fn is_fast_forward(tip: &str, how: &str) -> bool {
    let Some((command, result)) = how.split_once(": ") else {
        return false;
    };
    match command.split(' ').next() {
        Some("merge" | "pull") => result.starts_with("Fast-forward"),
        Some("rebase") => result.ends_with(&format!(" onto {tip}")),
        _ => false,
    }
}

fn reopen_landing(store: &Store, wt: &WorktreeRow, why: &str) -> Result<()> {
    store.conn().execute(
        &format!(
            "UPDATE worktrees SET status = {open}, reason = ?2
             WHERE worktree_id = ?1 AND status = {landing}",
            open = word(WorktreeStatus::Open),
            landing = word(WorktreeStatus::Landing)
        ),
        params![wt.worktree_id, why],
    )?;
    Ok(())
}

enum Stop {
    Red(String),
    Conflict { why: String, files: Vec<String> },
    NotMine(Box<Outcome>),
    Error(anyhow::Error),
}

impl From<anyhow::Error> for Stop {
    fn from(e: anyhow::Error) -> Self {
        Stop::Error(e)
    }
}

pub(super) fn about<'a>(cx: &'a Ctx<'_>) -> About<'a> {
    About {
        run: Some(&cx.run.run_id),
        task: Some(&cx.task.task_id),
        worker: Some(&cx.worker.worker_id),
    }
}

struct LandedWork {
    commit: String,
    files: Vec<String>,
    earlier_check: Option<EarlierRun>,
}

fn naming_the_check(landed: Outcome, earlier_check: Option<EarlierRun>) -> Outcome {
    let Some(earlier) = earlier_check else {
        return landed;
    };
    let name = |text: &str| format!("{text}; the check {earlier}");
    Outcome {
        verdict: landed.verdict.as_deref().map(name),
        note: name(&landed.note),
        ..landed
    }
}

fn record_changed_files(store: &mut Store, cx: &Ctx<'_>, files: &[String]) -> Result<()> {
    let changed: Vec<(&str, &str, &[String])> = match &cx.part {
        Part::Close(members) => members
            .iter()
            .map(|m| (&*m.task.task_id, &*m.worker_id, &*m.files))
            .collect(),
        Part::Alone | Part::Member(_) => vec![(&cx.task.task_id, &cx.worker.worker_id, files)],
    };
    store.immediate(|tx| {
        let mut insert = tx.prepare(
            "INSERT OR IGNORE INTO task_changed_files (task_id, worker_id, path)
             VALUES (?1, ?2, ?3)",
        )?;
        for (task, worker, files) in changed {
            for file in files {
                insert.execute(params![task, worker, file])?;
            }
        }
        Ok(())
    })
}

fn sorted_once(mut files: Vec<String>) -> Vec<String> {
    files.sort();
    files.dedup();
    files
}

fn record_conflict(
    store: &Store,
    cx: &Ctx<'_>,
    run_branch: &str,
    target: &str,
    files: &[String],
) -> Result<()> {
    store.conn().execute(
        "INSERT INTO task_conflicts
            (run_id, task_id, worker_id, target_branch, target_sha, files_json, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            cx.run.run_id,
            cx.task.task_id,
            cx.worker.worker_id,
            run_branch,
            target,
            util::json_list(files),
            util::now()
        ],
    )?;
    Ok(())
}

fn land_stages(
    store: &Store,
    cx: &Ctx<'_>,
    wt: &WorktreeRow,
    dir: &Path,
    run_branch: &str,
    log: &Path,
) -> Result<(crate::fsx::DirLockGuard, LandedWork), Stop> {
    require_clean(&cx.tools.git, dir, false)?;
    still_mine(store, cx)?;
    set_worktree(store.conn(), &wt.worktree_id, WorktreeStatus::Landing, None)?;
    land_started(store, cx, wt, run_branch)?;
    let tip = cx.tools.git.rev(dir, "HEAD")?;
    let mut head = tip.clone();
    write_log(log, "").map_err(anyhow::Error::from)?;
    let landed =
        rebase_and_check(store, cx, dir, run_branch, log, &mut head).and_then(|(lock, checked)| {
            let CheckedWork {
                target_before,
                commit,
                earlier_check,
            } = checked;
            let git = &cx.tools.git;
            let files = git.changed_files_range(&cx.root, &target_before, &commit)?;
            still_mine(store, cx)?;
            fast_forward(cx, run_branch, &commit)?;
            let landed = LandedWork {
                commit,
                files,
                earlier_check,
            };
            Ok((lock, landed))
        });
    landed.map_err(|stop| undo_rebase(&cx.tools.git, dir, &tip, &head, stop))
}

fn land_by_broker(
    store: &mut Store,
    cx: &Ctx<'_>,
    wt: &WorktreeRow,
    broker: &Broker,
    log: PathBuf,
) -> Result<Outcome> {
    match broker_stages(store, cx, wt, broker, &log) {
        Ok((reply, files, earlier_check)) => {
            record_changed_files(store, cx, &files)?;
            let outcome = advanced(cx, wt, reply, log)?;
            Ok(naming_the_check(outcome, earlier_check))
        }
        Err(Stop::Red(why) | Stop::Conflict { why, .. }) => red(store, cx, wt, log, why, &[]),
        Err(Stop::NotMine(o)) => Ok(*o),
        Err(Stop::Error(e)) => Err(e),
    }
}

fn advanced(cx: &Ctx<'_>, wt: &WorktreeRow, reply: Reply, log: PathBuf) -> Result<Outcome> {
    let run_branch = cx.run.run_branch.as_deref().unwrap_or_default();
    match pushed_by_broker(cx, run_branch, &reply) {
        Pushed::Failed(why) => Ok(Outcome::fail("landed, not pushed", Some(log), &why)),
        Pushed::Done(pushed) => {
            let new = reply.landed.context("the broker reply has no landed")?;
            let note = landed_note(wt, run_branch, &new);
            landed_outcome(&new, log, &format!("{note}{pushed}"))
        }
    }
}

fn pushed_by_broker(cx: &Ctx<'_>, run_branch: &str, reply: &Reply) -> Pushed {
    let remote = cx.run.remote.as_deref().unwrap_or_default();
    match reply.pushed {
        None => Pushed::Done(String::new()),
        Some(true) => Pushed::Done(format!("; pushed to {remote}")),
        Some(false) => Pushed::Failed(push_failed(
            run_branch,
            remote,
            reply.push_error.as_deref().unwrap_or_default(),
        )),
    }
}

fn push_failed(run_branch: &str, remote: &str, git: &str) -> String {
    format!("push of {run_branch} to {remote} failed: {git}")
}

fn broker_stages(
    store: &Store,
    cx: &Ctx<'_>,
    wt: &WorktreeRow,
    broker: &Broker,
    log: &Path,
) -> Result<(Reply, Vec<String>, Option<EarlierRun>), Stop> {
    let dir = Path::new(&wt.path);
    let run_branch = cx.run.run_branch.as_deref().unwrap_or_default();
    require_no_rebase(&cx.tools.git, dir)?;
    require_clean(&cx.tools.git, dir, false)?;
    still_mine(store, cx)?;
    land_started(store, cx, wt, run_branch)?;
    for _ in 0..MAX_LAND_TRIES {
        let head = broker_rebase(store, cx, broker, run_branch, log)?;
        let earlier_check = check_after_rebase(cx, dir, log)?;
        require_unchanged(&cx.tools.git, dir, &head)?;
        still_mine(store, cx)?;
        let git = &cx.tools.git;
        let target_before = git.rev(&cx.root, run_branch)?;
        let files = git.changed_files_range(&cx.root, &target_before, &head)?;
        if let Some(reply) = broker_advance(cx, broker, run_branch, &head)? {
            return Ok((reply, files, earlier_check));
        }
    }
    Err(moved_too_often(run_branch))
}

fn broker_rebase(
    store: &Store,
    cx: &Ctx<'_>,
    broker: &Broker,
    run_branch: &str,
    log: &Path,
) -> Result<String, Stop> {
    let reply = broker.send(&Request::LandRebase {})?;
    if reply.conflict {
        let files = sorted_once(reply.files);
        let target = cx.tools.git.rev(&cx.root, run_branch)?;
        record_conflict(store, cx, run_branch, &target, &files)?;
        let files = files.join(", ");
        write_log(log, &format!("conflicts in: {files}\n")).map_err(anyhow::Error::from)?;
        return Err(Stop::Red(format!(
            "rebase on {run_branch} conflicts in: {files}; {RESOLVE_REBASE}, then run finish again"
        )));
    }
    let head = reply.head.context("the broker reply has no head")?;
    Ok(head)
}

fn broker_advance(
    cx: &Ctx<'_>,
    broker: &Broker,
    run_branch: &str,
    head: &str,
) -> Result<Option<Reply>, Stop> {
    let request = Request::LandAdvance {
        tested: head.to_string(),
    };
    match broker.send(&request) {
        Ok(reply) => Ok(Some(reply)),
        Err(_) if !cx.tools.git.is_ancestor(&cx.root, run_branch, head) => Ok(None),
        Err(e) => Err(Stop::Error(e)),
    }
}

fn moved_too_often(run_branch: &str) -> Stop {
    Stop::Red(format!(
        "{run_branch} moved during each of {MAX_LAND_TRIES} checks; run finish again"
    ))
}

fn land_started(store: &Store, cx: &Ctx<'_>, wt: &WorktreeRow, run_branch: &str) -> Result<()> {
    util::event(
        store.conn(),
        &about(cx),
        Actor::Worker,
        EventKind::LandStarted,
        &format!("Landing {} on {run_branch}.", wt.branch),
    )
}

fn undo_rebase(git: &Git, dir: &Path, tip: &str, rebased: &str, stop: Stop) -> Stop {
    if matches!(stop, Stop::NotMine(_)) || rebased == tip {
        return stop;
    }
    let Err(e) = put_back(git, dir, tip, rebased) else {
        return stop;
    };
    let kept = format!("the branch stays on its rebase, {}: {e:#}", short(rebased));
    match stop {
        Stop::Red(why) => Stop::Red(format!("{why}; {kept}")),
        Stop::Conflict { why, files } => Stop::Conflict {
            why: format!("{why}; {kept}"),
            files,
        },
        Stop::Error(err) => Stop::Error(err.context(kept)),
        other => other,
    }
}

fn put_back(git: &Git, dir: &Path, tip: &str, rebased: &str) -> Result<()> {
    if let Some(change) = change_since(git, dir, rebased, &git.dirty_tracked(dir)?)? {
        bail!("{change}");
    }
    move_head(git, dir, rebased, tip)?;
    let files = git.try_run(dir, &["read-tree", "-m", "-u", rebased, tip])?;
    if !files.ok {
        move_head(git, dir, tip, rebased)?;
        bail!("git read-tree: {}", files.stderr);
    }
    Ok(())
}

enum Change {
    Head { was: String, is: String },
    Files(Vec<String>),
}

impl Change {
    fn next_step(&self) -> &'static str {
        match self {
            Change::Head { .. } => "Run finish again, so that the check sees the new head",
            Change::Files(_) => {
                "Add a file that the check makes to .gitignore, or commit your own edit. \
                 Then run finish again"
            }
        }
    }
}

impl std::fmt::Display for Change {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Change::Head { was, is } => {
                write!(f, "the head moved from {} to {}", short(was), short(is))
            }
            Change::Files(files) => {
                let named = files[..files.len().min(MAX_NAMED_FILES)].join(", ");
                write!(
                    f,
                    "the check, or an edit during the check, changed these files: {named}"
                )?;
                match files.len().saturating_sub(MAX_NAMED_FILES) {
                    0 => Ok(()),
                    more => write!(f, " and {more} more"),
                }
            }
        }
    }
}

fn change_since(
    git: &Git,
    dir: &Path,
    head: &str,
    uncommitted: &[String],
) -> Result<Option<Change>> {
    let is = git.rev(dir, "HEAD")?;
    if is != head {
        let was = head.to_string();
        return Ok(Some(Change::Head { was, is }));
    }
    let files: Vec<String> = uncommitted.iter().map(|line| file_of(line)).collect();
    Ok((!files.is_empty()).then_some(Change::Files(files)))
}

fn file_of(status_line: &str) -> String {
    let line = status_line.trim();
    line.split_once(' ')
        .map_or(line, |(_, file)| file.trim())
        .to_string()
}

fn move_head(git: &Git, dir: &Path, from: &str, to: &str) -> Result<()> {
    let why = "horch: undo the rebase of the land";
    let moved = git.try_run(dir, &["update-ref", "-m", why, "HEAD", to, from])?;
    if !moved.ok {
        bail!("git update-ref: {}", moved.stderr);
    }
    Ok(())
}

fn short(commit: &str) -> &str {
    &commit[..commit.len().min(12)]
}

fn still_mine(store: &Store, cx: &Ctx<'_>) -> Result<(), Stop> {
    let t = super::tasks::get(store.conn(), &cx.task.task_id)?;
    let is_same_claim = t.current_worker_id == cx.task.current_worker_id;
    if t.status == "landing" && is_same_claim {
        Ok(())
    } else {
        let why = format!(
            "{} is {}: nothing landed. Stop work, then run horch done",
            t.short(),
            t.status
        );
        Err(Stop::NotMine(Box::new(Outcome::fail(
            "not landed",
            None,
            &why,
        ))))
    }
}

fn rebase_and_check(
    store: &Store,
    cx: &Ctx<'_>,
    dir: &Path,
    run_branch: &str,
    log: &Path,
    head: &mut String,
) -> Result<(crate::fsx::DirLockGuard, CheckedWork), Stop> {
    let mut held: Option<crate::fsx::DirLockGuard> = None;
    for _ in 0..MAX_LAND_TRIES {
        if let Some(lock) = &held {
            lock.refresh().map_err(anyhow::Error::from)?;
        }
        let checked = rebased_and_checked(store, cx, dir, run_branch, log, head)?;
        let lock = match held.take() {
            Some(lock) => lock,
            None => land_lock_noted(store, cx, log).map_err(lock_wait_stop)?,
        };
        if cx.tools.git.rev(&cx.root, run_branch)? == checked.target_before {
            return Ok((lock, checked));
        }
        held = Some(lock);
    }
    Err(moved_too_often(run_branch))
}

fn lock_wait_stop(e: anyhow::Error) -> Stop {
    match e.downcast_ref::<crate::fsx::FsxError>() {
        Some(crate::fsx::FsxError::LockTimeout { waited, .. }) => Stop::Red(format!(
            "the land lock stayed held for the whole {} s wait; run finish again",
            waited.as_secs()
        )),
        _ => Stop::Error(e),
    }
}

struct CheckedWork {
    target_before: String,
    commit: String,
    earlier_check: Option<EarlierRun>,
}

fn check_after_rebase(cx: &Ctx<'_>, dir: &Path, log: &Path) -> Result<Option<EarlierRun>, Stop> {
    match check_in(cx, dir, log)? {
        CheckResult::Green(earlier) => Ok(earlier),
        CheckResult::Red(_, why) => Err(Stop::Red(format!("after the rebase: {why}"))),
    }
}

fn rebased_and_checked(
    store: &Store,
    cx: &Ctx<'_>,
    dir: &Path,
    run_branch: &str,
    log: &Path,
    head: &mut String,
) -> Result<CheckedWork, Stop> {
    let git = &cx.tools.git;
    require_unchanged(git, dir, head)?;
    let target_before = git.rev(&cx.root, run_branch)?;
    rebase(store, cx, dir, run_branch, &target_before, log)?;
    *head = git.rev(dir, "HEAD")?;
    let earlier_check = check_after_rebase(cx, dir, log)?;
    require_unchanged(git, dir, head)?;
    if git.is_ancestor(&cx.root, &target_before, head) {
        Ok(CheckedWork {
            target_before,
            commit: head.clone(),
            earlier_check,
        })
    } else {
        Err(Stop::Red(
            "the rebased branch does not contain the run branch".into(),
        ))
    }
}

fn require_unchanged(git: &Git, dir: &Path, head: &str) -> Result<(), Stop> {
    match change_since(git, dir, head, &git.dirty(dir)?)? {
        None => Ok(()),
        Some(change) => Err(Stop::Red(format!(
            "in {}, {change}. Nothing landed, and the work is kept. {}",
            dir.display(),
            change.next_step()
        ))),
    }
}

fn rebase(
    store: &Store,
    cx: &Ctx<'_>,
    dir: &Path,
    run_branch: &str,
    target: &str,
    log: &Path,
) -> Result<(), Stop> {
    let Some(stopped) = rebase_onto(&cx.tools.git, dir, target)? else {
        return Ok(());
    };
    write_log(log, &stopped.output).map_err(anyhow::Error::from)?;
    if !stopped.conflicts.is_empty() {
        record_conflict(store, cx, run_branch, target, &stopped.conflicts)?;
    }
    Err(Stop::Conflict {
        why: rebase_conflict(run_branch, dir),
        files: stopped.conflicts,
    })
}

fn rebase_conflict(run_branch: &str, dir: &Path) -> String {
    format!(
        "rebase on {run_branch} conflicts; resolve it with git rebase {} in {}, commit, then run finish again",
        shell_word(run_branch),
        dir.display()
    )
}

struct StoppedRebase {
    output: String,
    conflicts: Vec<String>,
}

fn rebase_onto(git: &Git, dir: &Path, target: &str) -> Result<Option<StoppedRebase>> {
    if git.is_ancestor(dir, target, "HEAD") {
        return Ok(None);
    }
    let rebase = git.try_run(dir, &["rebase", target])?;
    if rebase.ok {
        return Ok(None);
    }
    let conflicts = git.conflicts(dir);
    let _ = git.try_run(dir, &["rebase", "--abort"]);
    Ok(Some(StoppedRebase {
        output: format!("{}\n{}", rebase.stdout, rebase.stderr),
        conflicts: sorted_once(conflicts?),
    }))
}

fn fast_forward(cx: &Ctx<'_>, run_branch: &str, new: &str) -> Result<(), Stop> {
    let git = &cx.tools.git;
    let from = git.rev(&cx.root, run_branch)?;
    match BranchMove::of(git, &cx.root, run_branch).run(&from, new)? {
        Some(why) => Err(Stop::Red(why)),
        None => Ok(()),
    }
}

struct BranchMove<'a> {
    git: &'a Git,
    root: &'a Path,
    run_branch: &'a str,
    checked_out: bool,
}

impl<'a> BranchMove<'a> {
    fn of(git: &'a Git, root: &'a Path, run_branch: &'a str) -> BranchMove<'a> {
        BranchMove {
            git,
            root,
            run_branch,
            checked_out: git.current_branch(root).as_deref() == Some(run_branch),
        }
    }

    fn run(&self, from: &str, new: &str) -> Result<Option<String>> {
        let run_branch = self.run_branch;
        if self.checked_out {
            let ff = self.git.try_run(self.root, &["merge", "--ff-only", new])?;
            return Ok(
                (!ff.ok).then(|| format!("fast-forward of {run_branch} failed: {}", ff.stderr))
            );
        }
        let to = format!("refs/heads/{run_branch}");
        let cas = self
            .git
            .try_run(self.root, &["update-ref", &to, new, from])?;
        if cas.ok {
            return Ok(None);
        }
        Ok(Some(if self.git.rev(self.root, run_branch)? == from {
            format!(
                "the update of {run_branch} failed; run finish again: {}",
                cas.stderr
            )
        } else {
            format!("{run_branch} moved during the land; run finish again")
        }))
    }
}

fn require_landable(git: &Git, wt: &WorktreeRow) -> Result<String> {
    if !WORKTREES_OPEN.iter().any(|s| s.as_str() == wt.status) {
        bail!("the worktree {} is {}", wt.path, wt.status);
    }
    require_recorded_branch(git, wt)
}

pub(crate) fn require_recorded_branch(git: &Git, wt: &WorktreeRow) -> Result<String> {
    let dir = Path::new(&wt.path);
    let on = git.current_branch(dir);
    if on.as_deref() != Some(wt.branch.as_str()) {
        bail!(
            "{} is on {}, not its recorded branch {}",
            wt.path,
            on.as_deref().unwrap_or("a detached HEAD"),
            wt.branch
        );
    }
    branch_head(git, Path::new(&wt.repo_root), &wt.branch)
}

fn branch_head(git: &Git, root: &Path, branch: &str) -> Result<String> {
    git.rev(root, &format!("refs/heads/{branch}"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rebased {
    Head(String),
    Conflict(Vec<String>),
}

const REBASE: [&str; 7] = [
    "-c",
    "rebase.backend=merge",
    "-c",
    "rebase.updateRefs=false",
    "-c",
    "rerere.enabled=false",
    "rebase",
];

fn run_rebase(git: &Git, dir: &Path, what: &str) -> Result<Out> {
    let mut args = REBASE.to_vec();
    args.push(what);
    git.try_run(dir, &args)
}

pub(crate) fn require_no_rebase(git: &Git, dir: &Path) -> Result<()> {
    if git.rebasing(dir)?.is_some() {
        bail!(
            "a rebase is in progress in {}; {RESOLVE_REBASE}",
            dir.display()
        );
    }
    Ok(())
}

fn require_own_rebase(git: &Git, wt: &WorktreeRow) -> Result<()> {
    if !WORKTREES_OPEN.iter().any(|s| s.as_str() == wt.status) {
        bail!("the worktree {} is {}", wt.path, wt.status);
    }
    let Some(branch) = git.rebasing(Path::new(&wt.path))? else {
        bail!("no rebase is in progress in {}", wt.path);
    };
    if branch != wt.branch {
        bail!(
            "{} rebases {branch}, not its recorded branch {}",
            wt.path,
            wt.branch
        );
    }
    Ok(())
}

fn stopped_files(git: &Git, dir: &Path) -> Result<Vec<String>> {
    match git.rebasing(dir)? {
        Some(_) => git.conflicts(dir),
        None => Ok(Vec::new()),
    }
}

pub fn land_rebase(git: &Git, wt: &WorktreeRow, run_branch: &str) -> Result<Rebased> {
    let dir = Path::new(&wt.path);
    let root = Path::new(&wt.repo_root);
    require_no_rebase(git, dir)?;
    require_landable(git, wt)?;
    require_clean(git, dir, false)?;
    let target = branch_head(git, root, run_branch)?;
    if !git.is_ancestor(dir, &target, "HEAD") {
        let out = run_rebase(git, dir, &target)?;
        if !out.ok {
            return stopped_or_undone(git, wt, run_branch, &out);
        }
    }
    let head = require_recorded_branch(git, wt)?;
    if !git.is_ancestor(root, &target, &head) {
        bail!("the rebased branch does not contain {run_branch}");
    }
    Ok(Rebased::Head(head))
}

fn stopped_or_undone(git: &Git, wt: &WorktreeRow, run_branch: &str, out: &Out) -> Result<Rebased> {
    let dir = Path::new(&wt.path);
    let files = stopped_files(git, dir)?;
    if !files.is_empty() {
        return Ok(Rebased::Conflict(files));
    }
    let _ = run_rebase(git, dir, "--abort");
    bail!(
        "the rebase of {} on {run_branch} failed, and nothing moved: {}\n{}",
        wt.branch,
        out.stdout,
        out.stderr
    )
}

pub fn rebase_continue(git: &Git, wt: &WorktreeRow, paths: &[String]) -> Result<Rebased> {
    let dir = Path::new(&wt.path);
    require_own_rebase(git, wt)?;
    git.stage_resolved(dir, paths)?;
    let out = run_rebase(git, dir, "--continue")?;
    let files = stopped_files(git, dir)?;
    if !files.is_empty() {
        return Ok(Rebased::Conflict(files));
    }
    if !out.ok {
        bail!(
            "the rebase did not continue: {}\n{}",
            out.stdout,
            out.stderr
        );
    }
    require_recorded_branch(git, wt).map(Rebased::Head)
}

pub fn rebase_abort(git: &Git, wt: &WorktreeRow) -> Result<String> {
    let dir = Path::new(&wt.path);
    require_own_rebase(git, wt)?;
    let out = run_rebase(git, dir, "--abort")?;
    if !out.ok {
        bail!("git rebase --abort: {}", out.stderr);
    }
    require_recorded_branch(git, wt)
}

pub(crate) fn landed_at(wt: &WorktreeRow, commit: &str) -> bool {
    is_landed(wt) && wt.landed_commit.as_deref() == Some(commit)
}

pub(crate) fn push_advanced(
    git: &Git,
    evidence_root: &Path,
    wt: &WorktreeRow,
    run_branch: &str,
    remote: &str,
) -> Result<Out> {
    let root = Path::new(&wt.repo_root);
    let stale = lock_stale_age(PUSH_BOUND * MAX_PUSH_TRIES);
    let _lock = broker_lock(git, evidence_root, wt, PUSH_LOCK, stale)?;
    for _ in 1..MAX_PUSH_TRIES {
        let tip = branch_head(git, root, run_branch)?;
        let out = git.push_branch(root, remote, run_branch)?;
        if out.ok || branch_head(git, root, run_branch)? == tip {
            return Ok(out);
        }
    }
    git.push_branch(root, remote, run_branch)
}

pub struct Advance<'a> {
    pub store: &'a Store,
    pub git: &'a Git,
    pub evidence_root: &'a Path,
    pub wt: &'a WorktreeRow,
    pub run_branch: &'a str,
    pub about: About<'a>,
}

pub fn land_advance(
    advance: &Advance<'_>,
    tested: &str,
    still_claimed: impl FnOnce() -> Result<()>,
) -> Result<String> {
    let Advance {
        store,
        git,
        evidence_root,
        wt,
        run_branch,
        about,
    } = advance;
    let root = Path::new(&wt.repo_root);
    let stale = lock_stale_age(CHECK_TIMEOUT);
    let _lock = broker_lock(git, evidence_root, wt, LAND_LOCK, stale)?;
    require_no_rebase(git, Path::new(&wt.path))?;
    let head = require_landable(git, wt)?;
    if tested != head {
        bail!("{tested} is not the head of {}, {head}", wt.branch);
    }
    let base = branch_head(git, root, run_branch)?;
    if !git.is_ancestor(root, &base, &head) {
        bail!("{head} is not a fast-forward of {run_branch} at {base}; rebase and check it again");
    }
    let branch = BranchMove::of(git, root, run_branch);
    still_claimed()?;
    match branch.run(&base, &head)? {
        Some(why) => bail!(why),
        None => {
            record_landed(store, wt, &head)?;
            let note = landed_note(wt, run_branch, &head);
            util::event(store.conn(), about, Actor::Worker, EventKind::Landed, &note)?;
        }
    }
    Ok(head)
}

fn landed_note(wt: &WorktreeRow, run_branch: &str, new: &str) -> String {
    format!(
        "{} landed on {run_branch} at {}",
        wt.branch,
        &new[..new.len().min(12)]
    )
}

fn red(
    store: &Store,
    cx: &Ctx<'_>,
    wt: &WorktreeRow,
    log: PathBuf,
    why: String,
    conflicts: &[String],
) -> Result<Outcome> {
    set_worktree(
        store.conn(),
        &wt.worktree_id,
        WorktreeStatus::Open,
        Some(&why),
    )?;
    let told = match conflicts {
        [] => why.clone(),
        files => format!("{why}; conflicts in: {}", files.join(", ")),
    };
    util::event(
        store.conn(),
        &about(cx),
        Actor::Worker,
        EventKind::LandRed,
        &told,
    )?;
    Ok(Outcome::fail("not landed", Some(log), &why))
}

fn record_landed(store: &Store, wt: &WorktreeRow, new: &str) -> Result<()> {
    store.conn().execute(
        &format!(
            "UPDATE worktrees SET status = {landed}, landed_commit = ?2, landed_at = ?3, reason = NULL
             WHERE worktree_id = ?1",
            landed = word(WorktreeStatus::Landed)
        ),
        params![wt.worktree_id, new, util::now()],
    )?;
    Ok(())
}

fn finish_landed(
    store: &Store,
    cx: &Ctx<'_>,
    wt: &WorktreeRow,
    run_branch: &str,
    new: &str,
    log: PathBuf,
) -> Result<Outcome> {
    let mut note = landed_note(wt, run_branch, new);
    match push_landed(cx, run_branch)? {
        Pushed::Failed(why) => {
            record_landed(store, wt, new)?;
            return Ok(Outcome::fail("landed, not pushed", Some(log), &why));
        }
        Pushed::Done(pushed) => note.push_str(&pushed),
    }
    record_landed(store, wt, new)?;
    util::event(
        store.conn(),
        &about(cx),
        Actor::Worker,
        EventKind::Landed,
        &note,
    )?;
    write_note_keeping_waits(&log, &note)?;
    Ok(Outcome::pass(new, Some(log), &note))
}

fn landed_outcome(new: &str, log: PathBuf, note: &str) -> Result<Outcome> {
    write_log(&log, &format!("{note}\n"))?;
    Ok(Outcome::pass(new, Some(log), note))
}

enum Pushed {
    Done(String),
    Failed(String),
}

fn push_landed(cx: &Ctx<'_>, run_branch: &str) -> Result<Pushed> {
    let Some(remote) = &cx.run.remote else {
        return Ok(Pushed::Done(String::new()));
    };
    let push = cx.tools.git.push_branch(&cx.root, remote, run_branch)?;
    Ok(if push.ok {
        Pushed::Done(format!("; pushed to {remote}"))
    } else {
        Pushed::Failed(push_failed(run_branch, remote, &push.stderr))
    })
}

pub(super) fn is_landed(wt: &WorktreeRow) -> bool {
    wt.status == WorktreeStatus::Landed.as_str()
        || wt.status == WorktreeStatus::CleanupFailed.as_str()
}

pub(crate) fn reopen_if_new_commits(
    store: &Store,
    git: &Git,
    root: &Path,
    wt: &WorktreeRow,
    run_branch: &str,
) -> Result<bool> {
    if !is_landed(wt) || worktree_ops::branch_tip(git, root, &wt.branch)?.is_none() {
        return Ok(false);
    }
    let new = git
        .commits_missing_from(root, &wt.branch, run_branch)
        .with_context(|| format!("listing the commits of {} after its land", wt.branch))?;
    if new.is_empty() {
        return Ok(false);
    }
    set_worktree(
        store.conn(),
        &wt.worktree_id,
        WorktreeStatus::Open,
        Some(&format!("{} commits after the land", new.len())),
    )?;
    Ok(true)
}

pub(super) fn refuse_commits_after_finish(
    store: &Store,
    git: &Git,
    worker: &Worker,
    task: &Task,
) -> Result<()> {
    let Some(late) = commits_after_finish(store, git, worker, task)? else {
        return Ok(());
    };
    let commits = if late.count == 1 { "commit" } else { "commits" };
    bail!(
        "{} is not finished: {} {commits} in the worktree {} did not land on {}. \
         Run horch ledger finish to land the work. \
         Only if the work truly cannot land: horch ledger done --unlanded \"<reason>\" \"<summary>\"",
        task.short(),
        late.count,
        late.worktree,
        late.run_branch
    );
}

pub(super) struct LateCommits {
    count: usize,
    worktree: String,
    run_branch: String,
}

pub(super) fn commits_after_finish(
    store: &Store,
    git: &Git,
    worker: &Worker,
    task: &Task,
) -> Result<Option<LateCommits>> {
    let conn = store.conn();
    let run = runs::get(conn, &task.run_id)?;
    let has_landed = run.steps()?.contains(&StepName::Land)
        && all_through(conn, &run, &task.task_id, &worker.worker_id)?;
    if !has_landed {
        return Ok(None);
    }
    let wt = if task.is_grouped_worktree() {
        group::landed_worktree(conn, &task.task_id)?
    } else {
        worktree_of(conn, &task.task_id)?
    };
    let is_held = |wt: &WorktreeRow| WORKTREES_HELD.iter().any(|s| s.as_str() == wt.status);
    let (Some(run_branch), Some(wt)) = (run.run_branch.as_deref(), wt.filter(is_held)) else {
        return Ok(None);
    };
    let root = Path::new(&run.project_root);
    let mut late = commits_after_land(git, root, &wt, run_branch)
        .with_context(|| format!("listing the commits of {} after its land", wt.branch))?;
    if task.is_grouped_worktree() {
        late = group::without_siblings(conn, git, root, task, late)?;
    }
    Ok((!late.is_empty()).then(|| LateCommits {
        count: late.len(),
        worktree: wt.path,
        run_branch: run_branch.to_string(),
    }))
}

fn commits_after_land(
    git: &Git,
    root: &Path,
    wt: &WorktreeRow,
    run_branch: &str,
) -> Result<Vec<String>> {
    if worktree_ops::branch_tip(git, root, &wt.branch)?.is_none() {
        return Ok(Vec::new());
    }
    let both_sides = format!("{run_branch}...{}", wt.branch);
    let landed = wt.landed_commit.as_deref().map(|c| format!("^{c}"));
    let mut args = vec!["rev-list", "--cherry-pick", "--right-only", &both_sides];
    args.extend(landed.as_deref());
    let late = git.run(root, &args)?;
    if late.is_empty() || adds_nothing(git, root, &wt.branch, run_branch)? {
        return Ok(Vec::new());
    }
    Ok(late.lines().map(str::to_string).collect())
}

fn adds_nothing(git: &Git, root: &Path, branch: &str, run_branch: &str) -> Result<bool> {
    let merged = git.try_run(root, &["merge-tree", "--write-tree", run_branch, branch])?;
    let tree = git.run(root, &["rev-parse", &format!("{run_branch}^{{tree}}")])?;
    Ok(merged.ok && merged.stdout.trim() == tree)
}

pub(super) fn remote_has(
    git: &Git,
    root: &Path,
    remote: &str,
    run_branch: &str,
    commit: &str,
) -> bool {
    let _ = git.try_network(root, &["fetch", remote, run_branch]);
    let remote_ref = format!("refs/remotes/{remote}/{run_branch}");
    git.rev(root, &remote_ref).is_ok() && git.is_ancestor(root, commit, &remote_ref)
}

fn land_again(
    store: &Store,
    cx: &Ctx<'_>,
    wt: &WorktreeRow,
    run_branch: &str,
    log: &Path,
) -> Result<Outcome> {
    let git = &cx.tools.git;
    let landed = wt.landed_commit.clone().unwrap_or_default();
    let Some(remote) = cx.run.remote.as_deref() else {
        return Ok(Outcome::pass(&landed, None, "already landed"));
    };
    if landed.is_empty() {
        return Ok(Outcome::pass(&landed, None, "already landed"));
    }
    if let Some(broker) = &cx.tools.broker {
        return push_again_by_broker(cx, broker, &landed, run_branch, log);
    }
    if remote_has(git, &cx.root, remote, run_branch, &landed) {
        return Ok(Outcome::pass(&landed, None, "already landed"));
    }
    write_log(log, "")?;
    let _lock = land_lock_noted(store, cx, log)?;
    let push = git.push_branch(&cx.root, remote, run_branch)?;
    if !push.ok {
        return Ok(Outcome::fail(
            "landed, not pushed",
            None,
            &format!(
                "push of {run_branch} to {remote} failed again: {}",
                push.stderr
            ),
        ));
    }
    let note = pushed_note(run_branch, remote, &landed);
    write_note_keeping_waits(log, &note)?;
    Ok(Outcome::pass(&landed, Some(log.to_path_buf()), &note))
}

fn pushed_note(run_branch: &str, remote: &str, landed: &str) -> String {
    format!("{run_branch} pushed to {remote}; it holds {landed}")
}

fn pushed_again(run_branch: &str, remote: &str, landed: &str, log: &Path) -> Result<Outcome> {
    let note = pushed_note(run_branch, remote, landed);
    write_log(log, &format!("{note}\n"))?;
    Ok(Outcome::pass(landed, Some(log.to_path_buf()), &note))
}

fn push_again_by_broker(
    cx: &Ctx<'_>,
    broker: &Broker,
    landed: &str,
    run_branch: &str,
    log: &Path,
) -> Result<Outcome> {
    let request = Request::LandAdvance {
        tested: landed.to_string(),
    };
    let reply = broker.send(&request)?;
    let remote = cx.run.remote.as_deref().unwrap_or_default();
    match pushed_by_broker(cx, run_branch, &reply) {
        Pushed::Failed(why) => Ok(Outcome::fail("landed, not pushed", None, &why)),
        Pushed::Done(_) => pushed_again(run_branch, remote, landed, log),
    }
}

fn land_shared(store: &mut Store, cx: &Ctx<'_>, run_branch: &str, log: &Path) -> Result<Outcome> {
    let git = &cx.tools.git;
    require_clean(git, &cx.root, true)?;
    if git.current_branch(&cx.root).as_deref() != Some(run_branch) {
        bail!("a shared-checkout task lands only when the checkout is on {run_branch}");
    }
    let head = git.rev(&cx.root, "HEAD")?;
    let start = super::shared_start(&cx.tools.evidence_root, &cx.task.task_id);
    if let Some(start) = &start {
        if &head == start || !git.is_ancestor(&cx.root, start, &head) {
            bail!(
                "{run_branch} has no commit since the claim (it started at {}). Commit your work on {run_branch}, then run horch ledger finish again",
                &start[..start.len().min(12)]
            );
        }
    }
    if let Some(remote) = &cx.run.remote {
        let push = git.push_branch(&cx.root, remote, run_branch)?;
        if !push.ok {
            return Ok(Outcome::fail("not pushed", None, &push.stderr));
        }
    }
    if let Some(start) = &start {
        let files = git.changed_files_without_merges(&cx.root, start, &head)?;
        record_changed_files(store, cx, &files)?;
    }
    write_log(log, &format!("{run_branch} at {head}\n"))?;
    Ok(Outcome::pass(
        &head,
        Some(log.to_path_buf()),
        "on the run branch",
    ))
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(all(test, unix))]
mod command_tests {
    use super::*;

    #[test]
    fn the_rebase_command_quotes_the_branch() {
        let why = rebase_conflict("a$(b)`c`d'e\nf", Path::new("/r"));
        let command = "git rebase 'a$(b)`c`d'\\''e\nf' in /r,";
        assert!(why.contains(command), "{why}");
    }
}
