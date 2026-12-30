mod left_behind;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection};

pub(crate) use left_behind::LeftBehind;
pub use left_behind::WithCancelled;

use super::clean_copy::{judge_copy, CopyOf, Source};
use super::reuse::PassedCheck;
use super::{
    check, land, pr, record, record_output, steps_of, through, Attempt, Completed, Ctx, Outcome,
    Ran, Tools, WorktreeRow, WORKTREE_COLUMNS,
};
use crate::fsx::{DirLock, DirLockGuard, FsxError};
use crate::taskledger::git::{is_covered, Git};
use crate::taskledger::model::{
    Actor, EventKind, FileMode, GroupMemberStatus, StepName, StepStatus, TaskStatus,
};
use crate::taskledger::runs::{self, Run};
use crate::taskledger::sql_words::{self, word};
use crate::taskledger::store::{optional, Store};
use crate::taskledger::tasks::{self, Task};
use crate::taskledger::util::{self, About};
use crate::taskledger::workers::{self, Worker};
use crate::workspace::paneshell::shell_word;

const CLOSE_STEPS: [StepName; 4] = [
    StepName::Recheck,
    StepName::Land,
    StepName::Pr,
    StepName::Cleanup,
];

const CLOSE_LOCK_WAIT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq)]
pub struct GroupLand {
    pub group: String,
    pub landed_commit: Option<String>,
    pub members: Vec<String>,
    pub cleanup: Option<String>,
    pub hooks: Vec<String>,
}

#[derive(Debug)]
pub struct GroupStopped {
    pub step: String,
    pub message: String,
    pub hooks: Vec<String>,
}

impl std::fmt::Display for GroupStopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for GroupStopped {}

pub fn land_group(
    store: &mut Store,
    tools: &Tools,
    run_id: &str,
    group: &str,
    consent: &WithCancelled,
) -> Result<GroupLand> {
    close(
        store,
        tools,
        run_id,
        group,
        consent,
        &PassedCheck::default(),
    )
}

fn close(
    store: &mut Store,
    tools: &Tools,
    run_id: &str,
    group: &str,
    consent: &WithCancelled,
    passed_check: &PassedCheck,
) -> Result<GroupLand> {
    let _lock = close_lock(tools, run_id, group)?;
    let run = runs::get(store.conn(), run_id)?;
    let members = group_members(store.conn(), run_id, group)?;
    let (task, worker) = closer(store.conn(), &run, group, &members)?;
    consent.require_reason()?;
    LeftBehind::of(store.conn(), &tools.git, &run, group)?.require_consent(
        store.conn(),
        &task,
        consent,
    )?;
    let landing = with_closer(members, &task.task_id);
    let mut attempt = Attempt::of(store, tools, worker, task, passed_check)?;
    attempt.task = with_group_check(&attempt, &landing)?;
    reopen_deferred_steps(store, &attempt)?;
    attempt.reopen_after_land(store)?;
    let ran = attempt.run_steps(store, is_close_step)?;
    if let Some(step) = ran.stopped_at {
        let (message, hooks) = (ran.message, ran.hooks);
        return Err(GroupStopped {
            step,
            message,
            hooks,
        }
        .into());
    }
    mark_group_landed(store, &attempt, &landing)?;
    let hooks = [ran.hooks, attempt.run_post_finish(store)?].concat();
    Ok(GroupLand {
        hooks,
        ..group_land(store.conn(), &attempt, group, &landing)?
    })
}

fn close_lock(tools: &Tools, run_id: &str, group: &str) -> Result<DirLockGuard> {
    let dir = tools.evidence_root.join("locks");
    let name = format!("group-close-{run_id}-{group}");
    match DirLock::acquire(&dir, &name, check::MAX_CHECK_TIMEOUT, CLOSE_LOCK_WAIT) {
        Err(FsxError::LockTimeout { .. }) => {
            bail!("another horch lands group {group} now; wait until it ends")
        }
        lock => Ok(lock?),
    }
}

fn closer(
    conn: &Connection,
    run: &Run,
    group: &str,
    members: &[GroupMember],
) -> Result<(Task, Worker)> {
    let open: Vec<&GroupMember> = members.iter().filter(|m| !m.is_settled()).collect();
    if let [last] = open.as_slice() {
        if let Some(worker) = finished_worker(conn, run, last)? {
            return Ok((last.task.clone(), worker));
        }
    }
    if !open.is_empty() {
        bail!(still_open(group, &open));
    }
    let ready = members.iter().rfind(|m| m.is_ready());
    let ready = ready.with_context(|| format!("group {group} has no finished task to land"))?;
    let worker = workers::get(conn, ready.worker_id()?)?;
    Ok((ready.task.clone(), worker))
}

fn still_open(group: &str, open: &[&GroupMember]) -> String {
    let open: Vec<String> = open
        .iter()
        .map(|m| format!("{} ({})", m.task.short(), m.task.status))
        .collect();
    format!("group {group} still has open tasks: {}", open.join(", "))
}

pub(crate) fn closing_worktree(conn: &Connection, run: &Run, task: &Task) -> Result<WorktreeRow> {
    let group = group_of(task)?;
    let members = group_members(conn, &run.run_id, group)?;
    let (closer, _) = closer(conn, run, group, &members)?;
    if closer.task_id != task.task_id {
        bail!("{} closes group {group}", closer.short());
    }
    joined_worktree(conn, task)
}

pub(crate) fn rebasing_worktree(conn: &Connection, run: &Run, task: &Task) -> Result<WorktreeRow> {
    let group = group_of(task)?;
    let members = group_members(conn, &run.run_id, group)?;
    let is_open = |m: &&GroupMember| m.task.task_id != task.task_id && !m.is_settled();
    let open: Vec<&GroupMember> = members.iter().filter(is_open).collect();
    if !open.is_empty() {
        bail!(still_open(group, &open));
    }
    joined_worktree(conn, task)
}

pub(crate) fn waits_for_no_task(conn: &Connection, run_id: &str, group: &str) -> Result<bool> {
    let members = group_members(conn, run_id, group)?;
    Ok(members.iter().any(GroupMember::is_ready) && members.iter().all(GroupMember::is_settled))
}

pub(crate) struct Unlanded {
    pub group: String,
    pub finished: Vec<String>,
}

impl Unlanded {
    pub(crate) fn command(&self) -> String {
        format!("horch ledger group land {}", shell_word(&self.group))
    }
}

pub(crate) fn with_no_open_task(conn: &Connection, run_id: &str) -> Result<Vec<Unlanded>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT DISTINCT worktree_group FROM tasks
          WHERE run_id = ?1 AND worktree_group IS NOT NULL AND status = {landing}
          ORDER BY worktree_group",
        landing = word(TaskStatus::Landing)
    ))?;
    let groups = stmt
        .query_map([run_id], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    let mut unlanded = Vec::new();
    for group in groups {
        if waits_for_no_task(conn, run_id, &group)? {
            let members = group_members(conn, run_id, &group)?;
            let finished = members.iter().filter(|m| m.is_ready());
            unlanded.push(Unlanded {
                finished: finished.map(|m| m.task.short()).collect(),
                group,
            });
        }
    }
    Ok(unlanded)
}

pub(crate) fn is_ready_to_land(conn: &Connection, task: &Task) -> Result<bool> {
    Ok(task.status == TaskStatus::Landing.as_str()
        && is_ready(task, membership(conn, &task.task_id)?.as_ref()))
}

fn joined_worktree(conn: &Connection, task: &Task) -> Result<WorktreeRow> {
    let joined = membership(conn, &task.task_id)?.map(|m| m.worktree);
    joined.with_context(|| format!("{} did not join the shared worktree", task.short()))
}

fn finished_worker(conn: &Connection, run: &Run, member: &GroupMember) -> Result<Option<Worker>> {
    let (Some(_), Some(worker)) = (&member.membership, &member.task.current_worker_id) else {
        return Ok(None);
    };
    let steps = steps_of(conn, &member.task.task_id, worker)?;
    let is_done = |name: &StepName| {
        let step = steps.iter().find(|s| s.name == name.as_str());
        step.is_some_and(|s| through(&s.status))
    };
    let names = run.steps()?;
    if names.iter().filter(|n| !is_close_step(**n)).all(is_done) && !steps.is_empty() {
        return Ok(Some(workers::get(conn, worker)?));
    }
    Ok(None)
}

fn with_closer(members: Vec<GroupMember>, closer: &str) -> Vec<GroupMember> {
    members
        .into_iter()
        .filter(|m| m.is_ready() || m.task.task_id == closer)
        .collect()
}

fn with_group_check(attempt: &Attempt<'_>, landing: &[GroupMember]) -> Result<Task> {
    let default = attempt.default_check.as_deref();
    let mut checks: Vec<&str> = Vec::new();
    for member in landing {
        if let Some(check) = check::check_of(&member.task, default)? {
            if !checks.contains(&check) {
                checks.push(check);
            }
        }
    }
    let check = match checks.as_slice() {
        [] => None,
        [only] => Some(only.to_string()),
        many => {
            let many: Vec<String> = many.iter().map(|c| format!("({c})")).collect();
            Some(many.join(" && "))
        }
    };
    Ok(Task {
        check_none: check.is_none(),
        land_check: check,
        ..attempt.task.clone()
    })
}

fn group_land(
    conn: &Connection,
    attempt: &Attempt<'_>,
    group: &str,
    landing: &[GroupMember],
) -> Result<GroupLand> {
    let worktree = membership(conn, &attempt.task.task_id)?.map(|m| m.worktree);
    let steps = steps_of(conn, &attempt.task.task_id, &attempt.w.worker_id)?;
    let cleanup = steps
        .into_iter()
        .find(|s| s.name == StepName::Cleanup.as_str())
        .and_then(|s| s.note);
    Ok(GroupLand {
        group: group.to_string(),
        landed_commit: worktree.and_then(|w| w.landed_commit),
        members: landing.iter().map(|m| m.task.short()).collect(),
        cleanup,
        hooks: Vec::new(),
    })
}

pub(super) fn is_close_step(name: StepName) -> bool {
    CLOSE_STEPS.contains(&name)
}

pub(super) fn leave_or_close(store: &mut Store, attempt: &Attempt<'_>) -> Result<Ran> {
    let mut ran = Ran::default();
    if let Some(wt) = &attempt.wt {
        let (conn, git) = (store.conn(), &attempt.tools.git);
        let work = MemberWork::load(conn, git, &attempt.run, &attempt.task, wt)?;
        let dir = Path::new(&wt.path);
        if let Some(why) = uncommitted_own(git, dir, &attempt.task, &work.own)? {
            bail!(why);
        }
        if let Some((seq, refused)) = missing_note(store, attempt, &work)? {
            let name = StepName::Pr;
            record(store, &attempt.task, &attempt.w, seq, name, &refused)?;
            ran.add(&attempt.task, name, refused);
            return Ok(ran);
        }
    }
    if mark_member_ready(store, attempt)? {
        return Ok(ran);
    }
    let group = group_of(&attempt.task)?;
    let run_id = &attempt.run.run_id;
    let nobody = WithCancelled::default();
    match close(
        store,
        attempt.tools,
        run_id,
        group,
        &nobody,
        attempt.passed_check,
    ) {
        Ok(landed) => ran.hooks = landed.hooks,
        Err(e) => {
            let stopped = e.downcast::<GroupStopped>()?;
            ran.stopped_at = Some(stopped.step);
            ran.message = stopped.message;
            ran.hooks = stopped.hooks;
        }
    }
    Ok(ran)
}

fn missing_note(
    store: &Store,
    attempt: &Attempt<'_>,
    work: &MemberWork,
) -> Result<Option<(i64, Outcome)>> {
    let step = attempt.names.iter().position(|n| *n == StepName::Pr);
    let (Some(at), Some(_)) = (step, &attempt.run.remote) else {
        return Ok(None);
    };
    if work.commits.is_empty() {
        return Ok(None);
    }
    let evidence = &attempt.tools.evidence_root;
    let note = pr::section_note(store, evidence, &attempt.w, &attempt.task)?;
    Ok(note.err().map(|refused| (at as i64 + 1, refused)))
}

fn group_of(task: &Task) -> Result<&str> {
    let group = task.worktree_group.as_deref();
    group.with_context(|| format!("{} names no worktree group", task.short()))
}

#[derive(Debug, Clone)]
pub(super) struct Membership {
    pub worktree: WorktreeRow,
    worker_id: Option<String>,
    status: String,
}

pub(super) fn membership(conn: &Connection, task_id: &str) -> Result<Option<Membership>> {
    optional(conn.query_row(
        &format!(
            "SELECT {WORKTREE_COLUMNS}, member_worker, member_status FROM (
                SELECT w.*, m.worker_id AS member_worker, m.member_status, w.rowid AS age
                FROM worktree_group_tasks m JOIN worktrees w ON w.worktree_id = m.worktree_id
                WHERE m.task_id = ?1)
             ORDER BY created_at DESC, age DESC LIMIT 1"
        ),
        [task_id],
        |r| {
            Ok(Membership {
                worktree: WorktreeRow::from_row(r)?,
                worker_id: r.get("member_worker")?,
                status: r.get("member_status")?,
            })
        },
    ))
}

impl Membership {
    fn is(&self, status: GroupMemberStatus) -> bool {
        self.status == status.as_str()
    }
}

struct GroupMember {
    task: Task,
    membership: Option<Membership>,
    own: Vec<String>,
    recorded: BTreeSet<String>,
}

fn group_members(conn: &Connection, run_id: &str, group: &str) -> Result<Vec<GroupMember>> {
    let mut stmt = conn.prepare(
        "SELECT task_id FROM tasks WHERE run_id = ?1 AND worktree_group = ?2 ORDER BY seq",
    )?;
    let ids = stmt
        .query_map([run_id, group], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    ids.iter()
        .map(|id| {
            Ok(GroupMember {
                task: tasks::get(conn, id)?,
                membership: membership(conn, id)?,
                own: tasks::files(conn, id, FileMode::Own)?,
                recorded: commits_for_task(conn, id)?,
            })
        })
        .collect()
}

fn commits_for_task(conn: &Connection, task_id: &str) -> Result<BTreeSet<String>> {
    let mut stmt = conn.prepare("SELECT commit_sha FROM task_commits WHERE task_id = ?1")?;
    let rows = stmt
        .query_map([task_id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

fn all_other_members_settled(members: &[GroupMember], task_id: &str) -> bool {
    members
        .iter()
        .all(|m| m.task.task_id == task_id || m.is_settled())
}

impl GroupMember {
    fn is_ready(&self) -> bool {
        is_ready(&self.task, self.membership.as_ref())
    }

    fn is_settled(&self) -> bool {
        let ended = |s: &TaskStatus| s.as_str() == self.task.status;
        self.is_ready() || sql_words::TASKS_ENDED.iter().any(ended)
    }

    fn worker_id(&self) -> Result<&str> {
        let recorded = self
            .membership
            .as_ref()
            .and_then(|m| m.worker_id.as_deref());
        let worker = self.task.current_worker_id.as_deref().or(recorded);
        worker.with_context(|| format!("{} has no recorded worker", self.task.short()))
    }

    fn covers(&self, commit: &BranchCommit) -> bool {
        self.membership.is_some() && commit.paths.iter().all(|p| is_covered(p, &self.own))
    }
}

fn is_ready(task: &Task, membership: Option<&Membership>) -> bool {
    task.status == TaskStatus::Landing.as_str()
        && task.current_worker_id.is_none()
        && membership.is_some_and(|m| m.is(GroupMemberStatus::Ready))
}

struct BranchCommit {
    sha: String,
    paths: Vec<String>,
}

fn branch_commits(git: &Git, dir: &Path, run_branch: &str) -> Result<Vec<BranchCommit>> {
    let range = format!("{run_branch}..HEAD");
    let shas = git.run(dir, &["rev-list", "--reverse", "--no-merges", &range])?;
    shas.lines()
        .map(|sha| {
            Ok(BranchCommit {
                sha: sha.to_string(),
                paths: touched_paths(git, dir, sha)?,
            })
        })
        .collect()
}

fn touched_paths(git: &Git, dir: &Path, sha: &str) -> Result<Vec<String>> {
    let args = [
        "diff-tree",
        "--no-commit-id",
        "--name-only",
        "--no-renames",
        "-r",
        "-z",
        sha,
    ];
    let paths = git.run(dir, &args)?;
    Ok(paths
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect())
}

fn author<'m>(commit: &BranchCommit, members: &'m [GroupMember]) -> Option<&'m Task> {
    let recorded = members.iter().find(|m| m.recorded.contains(&commit.sha));
    let author = recorded.or_else(|| members.iter().rfind(|m| m.covers(commit)));
    author.map(|m| &m.task)
}

fn files_of<'c>(commits: impl IntoIterator<Item = &'c BranchCommit>) -> Vec<String> {
    let files: BTreeSet<&String> = commits.into_iter().flat_map(|c| &c.paths).collect();
    files.into_iter().cloned().collect()
}

#[derive(Debug, Clone)]
pub enum Part {
    Alone,
    Member(MemberWork),
    Close(Vec<ClosingMember>),
}

#[derive(Debug, Clone)]
pub struct ClosingMember {
    pub(super) task: Task,
    pub(super) worker_id: String,
    pub(super) files: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct MemberWork {
    own: Vec<String>,
    commits: Vec<String>,
    outside: Vec<(String, String)>,
    siblings: Vec<String>,
    pub(super) base: String,
    pub(super) files: Vec<String>,
    tree: String,
}

impl Part {
    pub(super) fn member(
        conn: &Connection,
        git: &Git,
        run: &Run,
        task: &Task,
        wt: Option<&WorktreeRow>,
    ) -> Result<Part> {
        match wt.filter(|_| task.is_grouped_worktree()) {
            Some(wt) => MemberWork::load(conn, git, run, task, wt).map(Part::Member),
            None => Ok(Part::Alone),
        }
    }

    pub(super) fn close(
        conn: &Connection,
        git: &Git,
        run: &Run,
        closer: &Task,
        wt: Option<&WorktreeRow>,
    ) -> Result<Part> {
        let members = group_members(conn, &run.run_id, group_of(closer)?)?;
        let commits = match wt.filter(|w| Path::new(&w.path).exists()) {
            Some(wt) => branch_commits(git, Path::new(&wt.path), run_branch(run)?)?,
            None => Vec::new(),
        };
        let files = |task: &Task| {
            let is_mine = |c: &&BranchCommit| {
                author(c, &members).is_some_and(|by| by.task_id == task.task_id)
            };
            files_of(commits.iter().filter(is_mine))
        };
        let closing = members
            .iter()
            .filter(|m| m.is_ready() || m.task.task_id == closer.task_id)
            .map(|m| {
                Ok(ClosingMember {
                    task: m.task.clone(),
                    worker_id: m.worker_id()?.to_string(),
                    files: files(&m.task),
                })
            })
            .collect::<Result<_>>()?;
        Ok(Part::Close(closing))
    }

    pub(super) fn tree(&self, git: &Git, dir: &Path) -> Result<String> {
        match self {
            Part::Member(work) => Ok(work.tree.clone()),
            Part::Alone | Part::Close(_) => git.tree(dir),
        }
    }

    pub(super) fn files(&self) -> &[String] {
        match self {
            Part::Member(work) => &work.files,
            Part::Alone | Part::Close(_) => &[],
        }
    }
}

fn run_branch(run: &Run) -> Result<&str> {
    run.run_branch
        .as_deref()
        .context("the run has no run branch")
}

impl MemberWork {
    pub(crate) fn load(
        conn: &Connection,
        git: &Git,
        run: &Run,
        task: &Task,
        wt: &WorktreeRow,
    ) -> Result<MemberWork> {
        let dir = Path::new(&wt.path);
        let members = group_members(conn, &run.run_id, group_of(task)?)?;
        let own = tasks::files(conn, &task.task_id, FileMode::Own)?;
        let do_not_touch = tasks::files(conn, &task.task_id, FileMode::DoNotTouch)?;
        let mut mine = Vec::new();
        let mut siblings = Vec::new();
        let mut outside = Vec::new();
        for commit in branch_commits(git, dir, run_branch(run)?)? {
            let by = author(&commit, &members);
            if let Some(sibling) = by.filter(|by| by.task_id != task.task_id) {
                siblings.push(format!("{} ({})", commit.sha, sibling.short()));
                continue;
            }
            let is_allowed = |p: &String| is_covered(p, &own) && !is_covered(p, &do_not_touch);
            if let Some(path) = commit.paths.iter().find(|p| !is_allowed(p)) {
                outside.push((commit.sha.clone(), path.clone()));
            }
            mine.push(commit);
        }
        let (base, last) = match (mine.first(), mine.last()) {
            (Some(first), Some(last)) => (format!("{}^", first.sha), last.sha.as_str()),
            _ => ("HEAD".to_string(), "HEAD"),
        };
        Ok(MemberWork {
            tree: git.run(dir, &["rev-parse", "--verify", &format!("{last}^{{tree}}")])?,
            files: files_of(&mine),
            commits: mine.iter().map(|c| c.sha.clone()).collect(),
            base,
            own,
            outside,
            siblings,
        })
    }

    pub(crate) fn source(
        &self,
        git: &Git,
        run: &Run,
        dir: &Path,
        of: CopyOf,
    ) -> Result<Source<'_>> {
        Ok(match of {
            CopyOf::Head => Source {
                commit: git.rev(dir, "HEAD")?,
                picks: &[],
            },
            CopyOf::OwnCommits => Source {
                commit: git.run(dir, &["merge-base", run_branch(run)?, "HEAD"])?,
                picks: &self.commits,
            },
        })
    }
}

pub(super) fn check(cx: &Ctx<'_>, work: &MemberWork) -> Result<Outcome> {
    if cx.tools.broker.is_some() {
        land::require_no_rebase(&cx.tools.git, &cx.dir)?;
    }
    match own_verify(cx, work)? {
        Some(refused) => Ok(refused),
        None => run_grouped_check(cx, work),
    }
}

fn own_verify(cx: &Ctx<'_>, work: &MemberWork) -> Result<Option<Outcome>> {
    let short = cx.task.short();
    let refuse = |verdict: &str, note: String| Ok(Some(Outcome::fail(verdict, None, &note)));
    if work.own.is_empty() {
        return refuse(
            "no Own list",
            format!("{short} shares a worktree and has no Own list; ask the orchestrator for one"),
        );
    }
    if let Some((sha, path)) = work.outside.first() {
        return refuse(
            "outside Own",
            format!(
                "commit {sha} changes {path}, which {short} does not own ({} of its commits do this). \
                 Send a QUESTION: to the orchestrator: {} allows it",
                work.outside.len(),
                own_command(&short, path)
            ),
        );
    }
    match uncommitted_own(&cx.tools.git, &cx.dir, cx.task, &work.own)? {
        Some(why) => refuse("not committed", why),
        None => Ok(None),
    }
}

fn own_command(task: &str, path: &str) -> String {
    let path = shell_word(path);
    format!("horch ledger task-own add {task} {path} --reason \"<why>\"")
}

fn uncommitted_own(git: &Git, dir: &Path, task: &Task, own: &[String]) -> Result<Option<String>> {
    let own: Vec<String> = own.iter().map(|p| literal(p)).collect();
    let dirty = changes_in(git, dir, &own)?;
    Ok(dirty.first().map(|file| {
        format!(
            "{} has {} uncommitted Own files, e.g. {}. Commit your work, then run horch ledger finish again",
            task.short(),
            dirty.len(),
            file.trim()
        )
    }))
}

pub(super) fn literal(path: &str) -> String {
    format!(":(literal){path}")
}

fn changes_in(git: &Git, dir: &Path, pathspecs: &[String]) -> Result<Vec<String>> {
    let mut args = vec!["status", "--porcelain", "--untracked-files=all", "--"];
    args.extend(pathspecs.iter().map(String::as_str));
    let out = git.run(dir, &args)?;
    Ok(out.lines().map(str::to_string).collect())
}

fn changes_of_siblings(cx: &Ctx<'_>, work: &MemberWork) -> Result<Vec<String>> {
    let mut pathspecs = vec![".".to_string()];
    pathspecs.extend(work.own.iter().map(|p| format!(":(exclude,literal){p}")));
    changes_in(&cx.tools.git, &cx.dir, &pathspecs)
}

fn run_grouped_check(cx: &Ctx<'_>, work: &MemberWork) -> Result<Outcome> {
    let cmd = match check::checked_command(cx) {
        Ok(cmd) => cmd,
        Err(outcome) => return Ok(*outcome),
    };
    let tree = Some(work.tree.clone());
    let log = |what: &str| cx.evidence_dir.join(format!("{}-check{what}.log", cx.seq));
    let in_place = log("");
    let shared = check::check_in(cx, &cx.dir, &in_place)?;
    if shared.is_green() {
        return Ok(check::check_outcome(cmd, in_place, shared).judged(tree));
    }
    let clean = log("-clean-head");
    let on_clean_head = |dir: &Path| check::check_in(cx, dir, &clean);
    let outcome = match on_clean_copy(cx, work, on_clean_head)? {
        Some((alone, sibling)) if alone.is_green() => Outcome::pass(
            "exit 0",
            Some(clean),
            &format!(
                "`{cmd}` passed on a clean copy of HEAD. In the shared worktree it fails with uncommitted changes of other tasks, e.g. {}",
                sibling.trim()
            ),
        ),
        Some((alone, _)) => blamed(cx, work, check::check_outcome(cmd, clean, alone))?,
        None => blamed(cx, work, check::check_outcome(cmd, in_place, shared))?,
    };
    Ok(outcome.judged(tree))
}

pub(super) fn on_clean_copy<T>(
    cx: &Ctx<'_>,
    work: &MemberWork,
    judge: impl FnOnce(&Path) -> Result<T>,
) -> Result<Option<(T, String)>> {
    let Some(sibling) = changes_of_siblings(cx, work)?.into_iter().next() else {
        return Ok(None);
    };
    let source = work.source(&cx.tools.git, cx.run, &cx.dir, CopyOf::Head)?;
    let judged = judge_copy(cx, CopyOf::Head, &source, judge)?;
    Ok(judged.map(|judged| (judged, sibling)))
}

fn blamed(cx: &Ctx<'_>, work: &MemberWork, red: Outcome) -> Result<Outcome> {
    if work.siblings.is_empty() || !passes_alone(cx, work)? {
        return Ok(red);
    }
    let plural = if work.siblings.len() == 1 { "" } else { "s" };
    Ok(Outcome {
        note: format!(
            "{} passes on base; failure comes from sibling commit{plural} {}. {}",
            cx.task.short(),
            work.siblings.join(", "),
            red.note
        ),
        ..red
    })
}

fn passes_alone(cx: &Ctx<'_>, work: &MemberWork) -> Result<bool> {
    let of = CopyOf::OwnCommits;
    let source = work.source(&cx.tools.git, cx.run, &cx.dir, of)?;
    let log = cx.evidence_dir.join(format!("{}-check-alone.log", cx.seq));
    let alone = judge_copy(cx, of, &source, |dir| check::check_in(cx, dir, &log))?;
    Ok(alone.is_some_and(|result| result.is_green()))
}

fn mark_member_ready(store: &mut Store, attempt: &Attempt<'_>) -> Result<bool> {
    let task = &attempt.task;
    let worker = &attempt.w.worker_id;
    let group = group_of(task)?;
    store.immediate(|tx| {
        super::held_task(tx, worker)?;
        let members = group_members(tx, &task.run_id, group)?;
        if all_other_members_settled(&members, &task.task_id) {
            return Ok(false);
        }
        tx.execute(
            &format!(
                "UPDATE task_steps SET status = {not_applicable}, verdict = 'not applicable',
                    note = ?3, ended_at = ?4
                 WHERE task_id = ?1 AND worker_id = ?2 AND name IN ({close})",
                not_applicable = word(StepStatus::NotApplicable),
                close = sql_words::list(&CLOSE_STEPS)
            ),
            params![
                task.task_id,
                worker,
                format!("deferred to group close for group {group}"),
                util::now()
            ],
        )?;
        tx.execute(
            &format!(
                "UPDATE worktree_group_tasks SET member_status = {ready}, ready_at = ?2
                 WHERE task_id = ?1 AND member_status = {active}",
                ready = word(GroupMemberStatus::Ready),
                active = word(GroupMemberStatus::Active)
            ),
            params![task.task_id, util::now()],
        )?;
        tx.execute(
            "UPDATE tasks SET current_worker_id = NULL, updated_at = ?2 WHERE task_id = ?1",
            params![task.task_id, util::now()],
        )?;
        let text = format!(
            "{} is ready. Group {group} lands when its last task finishes.",
            task.short()
        );
        event(tx, task, worker, EventKind::Progress, &text)?;
        Ok(true)
    })
}

fn event(tx: &Connection, task: &Task, worker: &str, kind: EventKind, text: &str) -> Result<()> {
    let about = About {
        run: Some(&task.run_id),
        task: Some(&task.task_id),
        worker: Some(worker),
    };
    util::event(tx, &about, Actor::Worker, kind, text)
}

fn reopen_deferred_steps(store: &mut Store, attempt: &Attempt<'_>) -> Result<()> {
    store.immediate(|tx| {
        tx.execute(
            &format!(
                "UPDATE task_steps SET status = {pending}
                 WHERE task_id = ?1 AND worker_id = ?2 AND status = {not_applicable}
                   AND name IN ({close})",
                pending = word(StepStatus::Pending),
                not_applicable = word(StepStatus::NotApplicable),
                close = sql_words::list(&CLOSE_STEPS)
            ),
            params![attempt.task.task_id, attempt.w.worker_id],
        )?;
        Ok(())
    })
}

fn mark_group_landed(
    store: &mut Store,
    attempt: &Attempt<'_>,
    landing: &[GroupMember],
) -> Result<()> {
    let group = group_of(&attempt.task)?;
    let worktree_id = attempt.membership.as_ref().map(|m| &m.worktree.worktree_id);
    store.immediate(|tx| {
        for member in landing {
            mark_member_landed(tx, member, group)?;
        }
        tx.execute(
            &format!(
                "UPDATE worktree_group_tasks SET member_status = {cancelled}
                 WHERE worktree_id = ?1 AND task_id IN
                    (SELECT task_id FROM tasks WHERE status = {task_cancelled})",
                cancelled = word(GroupMemberStatus::Cancelled),
                task_cancelled = word(TaskStatus::Cancelled)
            ),
            params![worktree_id],
        )?;
        Ok(())
    })
}

fn mark_member_landed(tx: &Connection, member: &GroupMember, group: &str) -> Result<()> {
    let task = &member.task;
    let worker = member.worker_id()?;
    let text = format!("{} landed with group {group}", task.short());
    let ended = tx.execute(
        &format!(
            "UPDATE tasks SET status = {done}, summary = COALESCE(summary, ?2), held_reason = NULL,
                current_worker_id = ?3, updated_at = ?4, finished_at = ?4
             WHERE task_id = ?1 AND status = {landing}",
            done = word(TaskStatus::Done),
            landing = word(TaskStatus::Landing)
        ),
        params![task.task_id, text, worker, util::now()],
    )?;
    if ended == 0 {
        return Ok(());
    }
    tx.execute(
        &format!(
            "UPDATE worktree_group_tasks SET member_status = {landed} WHERE task_id = ?1",
            landed = word(GroupMemberStatus::Landed)
        ),
        [&task.task_id],
    )?;
    event(tx, task, worker, EventKind::Done, &text)
}

pub(super) fn landed_worktree(conn: &Connection, task_id: &str) -> Result<Option<WorktreeRow>> {
    let landed = membership(conn, task_id)?.filter(|m| m.is(GroupMemberStatus::Landed));
    Ok(landed.map(|m| m.worktree))
}

pub(super) fn without_siblings(
    conn: &Connection,
    git: &Git,
    root: &Path,
    task: &Task,
    commits: Vec<String>,
) -> Result<Vec<String>> {
    let members = group_members(conn, &task.run_id, group_of(task)?)?;
    let mut mine = Vec::new();
    for sha in commits {
        let paths = touched_paths(git, root, &sha)?;
        let commit = BranchCommit { sha, paths };
        if author(&commit, &members).is_none_or(|by| by.task_id == task.task_id) {
            mine.push(commit.sha);
        }
    }
    Ok(mine)
}

pub(super) fn reopen_landed_member(store: &mut Store, worker: &Worker, task: &Task) -> Result<()> {
    store.immediate(|tx| {
        tx.execute(
            &format!(
                "UPDATE tasks SET status = {landing}, current_worker_id = ?2, updated_at = ?3,
                    finished_at = NULL
                 WHERE task_id = ?1 AND status = {done}",
                landing = word(TaskStatus::Landing),
                done = word(TaskStatus::Done)
            ),
            params![task.task_id, worker.worker_id, util::now()],
        )?;
        tx.execute(
            &format!(
                "UPDATE worktree_group_tasks SET member_status = {active}, ready_at = NULL
                 WHERE task_id = ?1 AND member_status = {landed}",
                active = word(GroupMemberStatus::Active),
                landed = word(GroupMemberStatus::Landed)
            ),
            [&task.task_id],
        )?;
        let text = format!("{} has new commits after its group landed", task.short());
        event(tx, task, &worker.worker_id, EventKind::Note, &text)
    })
}

pub(super) fn settled_member(conn: &Connection, worker_id: &str) -> Result<Option<(Worker, Task)>> {
    let worker = workers::get(conn, worker_id)?;
    let Some(task_id) = &worker.task_id else {
        return Ok(None);
    };
    let task = tasks::get(conn, task_id)?;
    if !task.is_grouped_worktree() {
        return Ok(None);
    }
    let membership = membership(conn, task_id)?;
    let is_landed = |m: &Membership| m.is(GroupMemberStatus::Landed);
    let is_mine = |m: &Membership| m.worker_id.as_deref() == Some(worker_id);
    let is_settled =
        is_ready(&task, membership.as_ref()) || membership.as_ref().is_some_and(is_landed);
    Ok((is_settled && membership.as_ref().is_some_and(is_mine)).then_some((worker, task)))
}

pub(super) fn complete_member(
    store: &mut Store,
    (worker, task): (&Worker, &Task),
    summary: &str,
    unlanded: Option<&str>,
    outputs: &[PathBuf],
) -> Result<Completed> {
    let short = task.short();
    if unlanded.is_some() {
        bail!(
            "{short} is finished: the land of group {} takes it. Run horch ledger done \"<summary>\" without --unlanded",
            group_of(task)?
        );
    }
    super::require_summary(summary)?;
    store.immediate(|tx| {
        tx.execute(
            "UPDATE tasks SET summary = ?2, updated_at = ?3 WHERE task_id = ?1",
            params![task.task_id, summary, util::now()],
        )?;
        super::end_worker(tx, &worker.worker_id, summary, "done")?;
        let text = format!("{short} report: {summary}");
        event(tx, task, &worker.worker_id, EventKind::Note, &text)?;
        for output in outputs {
            record_output(tx, task, &worker.worker_id, output)?;
        }
        Ok(Completed {
            task: short,
            task_id: task.task_id.clone(),
            run_id: task.run_id.clone(),
            review: false,
            unlanded: false,
            reviews_in_for: None,
            already: false,
        })
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn the_own_command_quotes_the_path() {
        assert_eq!(
            own_command("T-1", "a $(b) `c`/d'e\nf"),
            "horch ledger task-own add T-1 'a $(b) `c`/d'\\''e\nf' --reason \"<why>\""
        );
    }
}
