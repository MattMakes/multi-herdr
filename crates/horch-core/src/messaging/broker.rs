mod commands;

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use anyhow::{anyhow, bail, Context, Result};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::private;
use crate::digest::sha256_bytes;
use crate::fsx;
use crate::harness::launch;
use crate::roster::{HorchAccess, Teammate};
use crate::runtime::{EnvSource, ProcessEnv, RuntimeContext};
use crate::taskledger::finish::clean_copy::{CopyOf, Place};
use crate::taskledger::finish::group::{self as finish_group, MemberWork};
use crate::taskledger::finish::land::{self, Advance, Rebased};
use crate::taskledger::finish::{self, cleanup, WorktreeRow};
use crate::taskledger::git::{self, Git, Stop};
use crate::taskledger::group;
use crate::taskledger::model::{FileMode, StepStatus, TaskStatus, WorkerKind, WorktreeStatus};
use crate::taskledger::runs::{self, Run};
use crate::taskledger::sql_words::{word, TASKS_ENDED, WORKTREES_LANDED};
use crate::taskledger::store::Store;
use crate::taskledger::tasks::{self, Task};
use crate::taskledger::util::About;
use crate::taskledger::workers;
use crate::taskledger::worktree_ops::{self, valid_name};
use crate::vcs::outside_root::{self, PaneRoots};

pub use commands::{runs_in_the_parent, Commands, PaneExecutor, SentFile, MAX_FILE};

pub const ENV: &str = "HORCH_BROKER_SOCKET";

pub const PARENT_ENV: &str = "HORCH_BROKER_PARENT";

pub const PANE_ENV: [&str; 2] = [ENV, PARENT_ENV];

pub const MAX_REQUEST: usize = super::report::MAX_REQUEST;

const MAX_LINE: usize = 8 * 1024 * 1024;

const MAX_TEXT: usize = 4096;

const MAX_PATHS: usize = 1000;

const GIT_FOLDER_RECORDS: &str = "git-folders";

fn socket_path(state_root: &Path, record_id: &str) -> Option<PathBuf> {
    let mut root = state_root.file_name()?.to_os_string();
    root.push("-broker");
    let socket = format!("{}.sock", super::file_safe(record_id));
    Some(state_root.with_file_name(root).join(socket))
}

pub fn hooks_dir(socket: &Path) -> Option<PathBuf> {
    socket.parent().map(|root| root.join("hooks"))
}

pub fn worktree_root(socket: &Path) -> Option<PathBuf> {
    let folder = socket.parent()?;
    let state = folder.file_name()?.to_str()?.strip_suffix("-broker")?;
    if state.is_empty() {
        return None;
    }
    outside_root::of_record(&folder.with_file_name(state), socket.file_stem()?.to_str()?)
}

pub fn socket_for(
    state_root: &Path,
    teammate: &Teammate,
    worker_id: Option<&str>,
    record_id: &str,
) -> Option<PathBuf> {
    let ledger_worker = worker_id.is_some_and(|id| !id.is_empty());
    let full = teammate.horch_access == HorchAccess::Full;
    (cfg!(unix) && ledger_worker && full && launch::sandbox_opens_a_socket(teammate))
        .then(|| socket_path(state_root, record_id))
        .flatten()
}

#[cfg(unix)]
pub fn serve(
    path: PathBuf,
    identity: Identity,
    exec: Box<dyn Executor>,
) -> Result<super::report::Server> {
    exec.before_the_worker_starts(&identity)?;
    super::report::Server::serve(
        path,
        MAX_LINE,
        Box::new(move |line, stop| {
            let reply = match line {
                Ok(line) => handle_until(&line, &identity, exec.as_ref(), stop),
                Err(e) => Reply::refused(format!("reading the request: {e}")),
            };
            serde_json::to_string(&reply).unwrap_or_default()
        }),
    )
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verb", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    WorktreeNew {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<String>,
    },
    WorktreeDrop {
        name: String,
        reason: String,
        keep_branch: bool,
    },
    Commit {
        message: String,
        paths: Vec<String>,
    },
    LandRebase {},
    RebaseContinue {
        paths: Vec<String>,
    },
    RebaseAbort {},
    LandAdvance {
        tested: String,
    },
    WorktreeRemove {},
    CleanCopyNew {
        of: CopyOf,
    },
    CleanCopyRemove {},
    Horch {
        args: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        files: Vec<SentFile>,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub conflict: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub landed: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pushed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stdout: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stderr: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub worker_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claim {
    pub owner: Option<String>,
    pub status: String,
    pub worktree: Option<PathBuf>,
}

pub trait Executor: Send + Sync {
    fn claim(&self, identity: &Identity) -> Result<Claim>;
    fn run(&self, identity: &Identity, request: &Request, stop: &Stop) -> Result<Reply>;

    fn horch(&self, _args: &[String], _files: &[SentFile]) -> Result<Reply> {
        bail!("this broker runs no horch command")
    }

    fn before_the_worker_starts(&self, _identity: &Identity) -> Result<()> {
        Ok(())
    }
}

impl Reply {
    fn refused(error: impl Into<String>) -> Reply {
        Reply {
            error: Some(error.into()),
            ..Reply::default()
        }
    }

    fn done() -> Reply {
        Reply {
            ok: true,
            ..Reply::default()
        }
    }

    fn rebased(rebased: Rebased) -> Reply {
        match rebased {
            Rebased::Head(head) => Reply {
                head: Some(head),
                ..Reply::done()
            },
            Rebased::Conflict(files) => Reply {
                conflict: true,
                files,
                ..Reply::done()
            },
        }
    }

    pub fn accepted(self) -> Result<Reply> {
        match self.error {
            None if self.ok => Ok(self),
            Some(why) if why.starts_with(UNKNOWN_TO_AN_OLDER_PARENT) => {
                Err(NoAnswer::OlderParent.into())
            }
            error => bail!("{}", error.unwrap_or_else(|| "refused".into())),
        }
    }
}

fn request_line(request: &Request) -> Result<Vec<u8>> {
    let line = serde_json::to_vec(request)?;
    let most = line_limit(request);
    if line.len() > most {
        bail!("the request is over {most} bytes; send fewer paths or a shorter text");
    }
    Ok(line)
}

fn line_limit(request: &Request) -> usize {
    match request {
        Request::Horch { .. } => MAX_LINE,
        _ => MAX_REQUEST,
    }
}

pub fn run_here(request: &Request, identity: &Identity, exec: &dyn Executor) -> Result<Reply> {
    handle(&request_line(request)?, identity, exec).accepted()
}

const UNKNOWN_TO_AN_OLDER_PARENT: &str = "not a broker request (unknown variant `horch`";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoAnswer {
    NotThere,
    Ended,
    OlderParent,
}

impl std::fmt::Display for NoAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            NoAnswer::NotThere => {
                "the parent process of this pane does not answer, and nothing ran. Run the \
                 command 1 more time. If it fails again, end your turn"
            }
            NoAnswer::Ended => {
                "the parent process of this pane ended before it answered, so the command can \
                 have run in part. End your turn"
            }
            NoAnswer::OlderParent => {
                "the parent process of this pane is an older horch that runs no command for it"
            }
        })
    }
}

impl std::error::Error for NoAnswer {}

#[cfg(not(unix))]
pub fn send(_socket: &Path, _request: &Request) -> Result<Reply> {
    bail!("the broker socket needs a Unix host")
}

#[cfg(unix)]
pub fn send(socket: &Path, request: &Request) -> Result<Reply> {
    use std::io::{BufRead, BufReader, Write};

    let mut line = request_line(request)?;
    line.push(b'\n');
    let mut stream = std::os::unix::net::UnixStream::connect(socket)
        .with_context(|| format!("connecting to the broker socket {}", socket.display()))
        .context(NoAnswer::NotThere)?;
    stream
        .write_all(&line)
        .context("sending the broker request")?;
    let mut answer = String::new();
    let read = BufReader::new(stream).read_line(&mut answer);
    if read.context(NoAnswer::Ended)? == 0 {
        return Err(NoAnswer::Ended.into());
    }
    let reply: Reply = serde_json::from_str(&answer).context("reading the broker answer")?;
    reply.accepted()
}

pub fn handle(line: &[u8], identity: &Identity, exec: &dyn Executor) -> Reply {
    handle_until(line, identity, exec, &Stop::default())
}

fn handle_until(line: &[u8], identity: &Identity, exec: &dyn Executor, stop: &Stop) -> Reply {
    answer(line, identity, exec, stop).unwrap_or_else(|e| Reply::refused(format!("{e:#}")))
}

fn answer(line: &[u8], identity: &Identity, exec: &dyn Executor, stop: &Stop) -> Result<Reply> {
    let request = serde_json::from_slice::<Request>(line);
    let most = request.as_ref().map_or(MAX_REQUEST, line_limit);
    if line.len() > most {
        bail!("the request is over {most} bytes");
    }
    let request = request.map_err(|e| anyhow!("not a broker request ({e})"))?;
    if let Request::Horch { args, files } = &request {
        commands::check(args, files)?;
        return exec.horch(args, files);
    }
    let claim = exec.claim(identity)?;
    require_owner(identity, &claim)?;
    check_fields(&request, &claim)?;
    exec.run(identity, &request, stop)
}

fn require_owner(identity: &Identity, claim: &Claim) -> Result<()> {
    require_active(&identity.worker_id, claim.owner.as_deref(), &claim.status)
}

fn require_active(worker_id: &str, owner: Option<&str>, status: &str) -> Result<()> {
    if owner != Some(worker_id) {
        bail!("this worker no longer owns its task; stop work and end your turn");
    }
    let status = TaskStatus::parse(status)?;
    if TASKS_ENDED.contains(&status) {
        bail!("the task of this worker is {status}; stop work and end your turn");
    }
    Ok(())
}

fn check_fields(request: &Request, claim: &Claim) -> Result<()> {
    match request {
        Request::WorktreeNew { name, from } => {
            valid_name(name)?;
            from.as_deref().map_or(Ok(()), check_from)
        }
        Request::WorktreeDrop { name, reason, .. } => {
            valid_name(name)?;
            check_text("reason", reason)
        }
        Request::Commit { message, paths } => {
            check_text("message", message)?;
            check_paths(claim, paths)
        }
        Request::RebaseContinue { paths } => check_paths(claim, paths),
        Request::LandAdvance { tested } => check_commit_id(tested),
        Request::LandRebase {}
        | Request::RebaseAbort {}
        | Request::WorktreeRemove {}
        | Request::CleanCopyNew { .. }
        | Request::CleanCopyRemove {} => Ok(()),
        Request::Horch { args, files } => commands::check(args, files),
    }
}

fn check_from(from: &str) -> Result<()> {
    if from.is_empty() || from.starts_with('-') || from.contains(char::is_control) {
        bail!("invalid base ref");
    }
    Ok(())
}

fn check_text(field: &str, text: &str) -> Result<()> {
    if text.trim().is_empty() || text.len() > MAX_TEXT || text.contains('\0') {
        bail!("the {field} must have text, at most {MAX_TEXT} bytes and no NUL");
    }
    Ok(())
}

fn check_commit_id(tested: &str) -> Result<()> {
    let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    if !matches!(tested.len(), 40 | 64) || !tested.bytes().all(hex) {
        bail!("tested must be a full commit id");
    }
    Ok(())
}

fn check_paths(claim: &Claim, paths: &[String]) -> Result<()> {
    let worktree = claim
        .worktree
        .as_deref()
        .context("this task has no worktree; run horch ledger worktree new first")?;
    if paths.is_empty() || paths.len() > MAX_PATHS {
        bail!("this request takes 1 to {MAX_PATHS} paths");
    }
    paths.iter().try_for_each(|p| check_path(worktree, p))
}

fn check_path(worktree: &Path, path: &str) -> Result<()> {
    if path.is_empty() || path.starts_with('-') || path.contains('\0') {
        bail!("the path {path:?} is empty, starts with - or has a NUL");
    }
    for part in Path::new(path).components() {
        match part {
            Component::CurDir => {}
            Component::Normal(name) if !name.eq_ignore_ascii_case(".git") => {}
            _ => bail!("the path {path:?} must be relative, with no .. and no .git part"),
        }
    }
    let root = worktree
        .canonicalize()
        .with_context(|| format!("resolving {}", worktree.display()))?;
    if !resolved(&root.join(path))
        .with_context(|| format!("resolving the path {path:?}"))?
        .starts_with(&root)
    {
        bail!("the path {path:?} leaves the worktree");
    }
    Ok(())
}

fn plain_path(path: &str) -> Result<String> {
    if path.contains(['*', '?']) {
        bail!("the path {path:?} has a wildcard; name each file or folder");
    }
    let parts: Vec<&str> = path
        .split('/')
        .filter(|part| !matches!(*part, "" | "."))
        .collect();
    if parts.is_empty() {
        return Ok(".".into());
    }
    Ok(parts.join("/"))
}

fn resolved(path: &Path) -> Result<PathBuf> {
    let existing = path
        .ancestors()
        .find(|p| std::fs::symlink_metadata(p).is_ok())
        .context("no part of the path exists")?;
    Ok(existing.canonicalize()?)
}

pub struct LedgerExecutor {
    pub ledger: PathBuf,
    pub git: PathBuf,
    pub evidence_root: PathBuf,
    pub hooks: PathBuf,
    pub worktrees: Option<PaneRoots>,
    pub env: Arc<dyn EnvSource + Send + Sync>,
}

impl std::fmt::Debug for LedgerExecutor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LedgerExecutor")
            .field("ledger", &self.ledger)
            .field("worktrees", &self.worktrees)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
pub enum Broker {
    Socket(PathBuf),
    Here(Arc<LedgerExecutor>, Identity),
}

impl Broker {
    pub fn send(&self, request: &Request) -> Result<Reply> {
        match self {
            Broker::Socket(socket) => send(socket, request),
            Broker::Here(exec, identity) => run_here(request, identity, exec.as_ref()),
        }
    }
}

impl LedgerExecutor {
    pub fn of_pane(
        ctx: &RuntimeContext,
        socket: &Path,
        group: Option<PathBuf>,
    ) -> Result<LedgerExecutor> {
        let own = worktree_root(socket).context("the broker socket has no worktree root")?;
        let ledger = ctx.paths.ledger_db.clone();
        Ok(LedgerExecutor {
            git: ctx.bins.harness.git.clone(),
            evidence_root: ledger.with_file_name("evidence"),
            hooks: hooks_dir(socket).context("the broker socket has no folder")?,
            worktrees: Some(PaneRoots { own, group }),
            env: Arc::new(ProcessEnv),
            ledger,
        })
    }

    fn git_folder_record(&self, root: &Path) -> PathBuf {
        let name = sha256_bytes(runs::root_key(root).as_bytes()).hex();
        self.hooks.with_file_name(GIT_FOLDER_RECORDS).join(name)
    }

    fn git_in(&self, root: &Path, folder: &Path, stop: &Stop) -> Result<Git> {
        let env = self.env.as_ref();
        Git::hardened_in(&self.git, root, folder, &self.hooks, env, stop.clone())
    }

    fn git_of(&self, root: &Path, stop: &Stop) -> Result<Git> {
        if self.worktrees.is_none() {
            let env = self.env.as_ref();
            return Git::hardened(&self.git, root, &self.hooks, env, stop.clone());
        }
        let record = self.git_folder_record(root);
        let recorded = recorded_git_folder(&record).with_context(|| {
            format!(
                "horch has no record of the git folder of {} from before its workers ran, so the \
                 broker does not use it; the operator writes the path of that folder to {}",
                root.display(),
                record.display()
            )
        })?;
        self.git_in(root, &recorded, stop)
    }

    fn git_of_task(&self, held: &Held<'_>, stop: &Stop) -> Result<Git> {
        let mut git = self.git_of(Path::new(&held.run.project_root), stop)?;
        for folder in held.outside() {
            open_outside(&folder)?;
            git = git.with_outside(&folder)?;
        }
        Ok(git)
    }

    pub fn git_for(&self, identity: &Identity) -> Result<Git> {
        self.git_of_task(&Held::open(self, identity)?, &Stop::default())
    }

    fn certain_git_folder(&self, conn: &Connection, root: &Path) -> Result<PathBuf> {
        let root = root.canonicalize()?;
        let folder = git::git_folder(&root)?;
        let certain = match git::submodule_git_folder(&self.git, &root)? {
            Some(named) => folder == named,
            None => folder == root.join(".git") || !a_worker_ran_around(conn, &root)?,
        };
        if !certain {
            bail!("an earlier worker can have changed the git folder");
        }
        self.git_in(&root, &folder, &Stop::default())?;
        Ok(folder)
    }
}

fn recorded_git_folder(record: &Path) -> Result<PathBuf> {
    let folder = record.parent().context("the record has no folder")?;
    private::check_shared(folder)?;
    git::read_pointer(record).map(PathBuf::from)
}

fn a_worker_ran_around(conn: &Connection, root: &Path) -> Result<bool> {
    let sql = format!(
        "SELECT DISTINCT p.root FROM workers w
         JOIN runs r ON r.run_id = w.run_id
         JOIN projects p ON p.project_id = r.project_id
         WHERE w.kind = {worker} AND (w.agent_pid IS NOT NULL OR w.claimed_at IS NOT NULL)",
        worker = word(WorkerKind::Worker)
    );
    let mut projects = conn.prepare(&sql)?;
    let roots = projects.query_map([], |row| row.get::<_, String>(0))?;
    let roots = roots.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(roots.iter().any(|project| root.starts_with(project)))
}

struct Held<'a> {
    exec: &'a LedgerExecutor,
    store: Store,
    worker_id: String,
    run: Run,
    task: Task,
    worktree: Option<WorktreeRow>,
    shared_worktree: Option<WorktreeRow>,
}

impl Executor for LedgerExecutor {
    fn claim(&self, identity: &Identity) -> Result<Claim> {
        Ok(Held::open(self, identity)?.claim())
    }

    fn before_the_worker_starts(&self, identity: &Identity) -> Result<()> {
        let store = Store::open(&self.ledger)?;
        let worker = workers::find(store.conn(), &identity.worker_id)?;
        let Some(run_id) = worker.and_then(|worker| worker.run_id) else {
            return Ok(());
        };
        let root = PathBuf::from(runs::get(store.conn(), &run_id)?.project_root);
        let record = self.git_folder_record(&root);
        let records = record.parent().context("the record has no folder")?;
        private::ensure_dir(records)?;
        private::check_shared(records)?;
        if std::fs::symlink_metadata(&record).is_ok() {
            return Ok(());
        }
        if let Ok(folder) = self.certain_git_folder(store.conn(), &root) {
            let path = folder.to_str().context("the git folder is not UTF-8")?;
            fsx::create_immutable(&record, path.as_bytes(), fsx::PRIVATE_FILE)?;
        }
        Ok(())
    }

    fn run(&self, identity: &Identity, request: &Request, stop: &Stop) -> Result<Reply> {
        let mut held = Held::open(self, identity)?;
        require_owner(identity, &held.claim())?;
        let git = self.git_of_task(&held, stop)?;
        match request {
            Request::WorktreeNew { name, from } => held.create(&git, name, from.as_deref()),
            Request::WorktreeDrop {
                name,
                reason,
                keep_branch,
            } => held.drop_named(&git, name, reason, *keep_branch),
            Request::Commit { message, paths } => held.commit(&git, message, paths),
            Request::LandRebase {} => held.rebase(&git),
            Request::RebaseContinue { paths } => held.rebase_continue(&git, paths),
            Request::RebaseAbort {} => held.rebase_abort(&git),
            Request::LandAdvance { tested } => held.advance(&git, tested),
            Request::WorktreeRemove {} => held.remove(&git),
            Request::CleanCopyNew { of } => held.copy_new(&git, *of),
            Request::CleanCopyRemove {} => held.copy_remove(&git),
            Request::Horch { args, files } => self.horch(args, files),
        }
    }
}

impl<'a> Held<'a> {
    fn open(exec: &'a LedgerExecutor, identity: &Identity) -> Result<Held<'a>> {
        let store = Store::open(&exec.ledger)?;
        let worker = workers::get(store.conn(), &identity.worker_id)?;
        let task_id = worker
            .task_id
            .context("this worker holds no task: run horch ledger claim first")?;
        let task = tasks::get(store.conn(), &task_id)?;
        let run = runs::get(store.conn(), &task.run_id)?;
        let worktree = finish::worktree_of(store.conn(), &task_id)?;
        let shared_worktree = if task.is_grouped_worktree() {
            group::member_worktree_for_worker(store.conn(), &task_id)?
        } else {
            None
        };
        Ok(Held {
            exec,
            store,
            worker_id: identity.worker_id.clone(),
            run,
            task,
            worktree,
            shared_worktree,
        })
    }

    fn outside(&self) -> Vec<PathBuf> {
        if let Some(roots) = &self.exec.worktrees {
            return roots.folders();
        }
        let recorded = self.workplace().and_then(|wt| {
            let path = Path::new(&wt.path);
            outside_root::name(path)?;
            path.parent().map(Path::to_path_buf)
        });
        recorded.into_iter().collect()
    }

    fn claim(&self) -> Claim {
        Claim {
            owner: self.task.current_worker_id.clone(),
            status: self.task.status.clone(),
            worktree: self.workplace().map(|w| PathBuf::from(&w.path)),
        }
    }

    fn still_claimed(&self) -> Result<()> {
        let now = tasks::get(self.store.conn(), &self.task.task_id)?;
        require_active(
            &self.worker_id,
            now.current_worker_id.as_deref(),
            &now.status,
        )?;
        if now.attempts != self.task.attempts {
            bail!("the task of this worker is in another attempt; stop work and end your turn");
        }
        Ok(())
    }

    fn workplace(&self) -> Option<&WorktreeRow> {
        self.shared_worktree.as_ref().or(self.worktree.as_ref())
    }

    fn own(&self) -> Result<WorktreeRow> {
        let own = self.worktree.clone();
        own.context("this task has no worktree")
    }

    fn landing(&self) -> Result<WorktreeRow> {
        if self.task.is_grouped_worktree() {
            return finish_group::closing_worktree(self.store.conn(), &self.run, &self.task);
        }
        self.own()
    }

    fn rebasing(&self) -> Result<WorktreeRow> {
        if self.task.is_grouped_worktree() {
            return finish_group::rebasing_worktree(self.store.conn(), &self.run, &self.task);
        }
        self.own()
    }

    fn run_branch(&self) -> Result<&str> {
        self.run
            .run_branch
            .as_deref()
            .context("the run has no run branch")
    }

    fn create(&mut self, git: &Git, name: &str, from: Option<&str>) -> Result<Reply> {
        require_plain_folder(&Path::new(&self.run.project_root).join(".worktrees"))?;
        let wt = worktree_ops::create(
            &mut self.store,
            git,
            &self.worker_id,
            name,
            from,
            false,
            self.exec.worktrees.as_ref(),
        )?;
        Ok(Reply {
            path: Some(wt.path),
            branch: Some(wt.branch),
            base: Some(wt.base),
            ..Reply::done()
        })
    }

    fn drop_named(
        &mut self,
        git: &Git,
        name: &str,
        reason: &str,
        keep_branch: bool,
    ) -> Result<Reply> {
        let wt = worktree_ops::find(&self.store, &self.run.run_id, name)?;
        if wt.worker_id.as_deref() != Some(self.worker_id.as_str()) {
            bail!("the worktree {name} belongs to another worker");
        }
        let dropped = worktree_ops::drop_worktree(
            &mut self.store,
            git,
            &self.run.run_id,
            &wt.worktree_id,
            reason,
            keep_branch,
        )?;
        Ok(Reply {
            status: Some(dropped.status),
            ..Reply::done()
        })
    }

    fn commit(&mut self, git: &Git, message: &str, paths: &[String]) -> Result<Reply> {
        let wt = self.workplace().context("this task has no worktree")?;
        if wt.status != WorktreeStatus::Open.as_str() {
            bail!("the worktree {} is {}", wt.path, wt.status);
        }
        land::require_no_rebase(git, Path::new(&wt.path))?;
        land::require_recorded_branch(git, wt)?;
        let dir = Path::new(&wt.path);
        let commit = if self.shared_worktree.is_some() {
            self.commit_owned(git, dir, message, paths)?
        } else {
            git.commit_paths(dir, message, paths)?
        };
        let task_id = &self.task.task_id;
        group::record_task_commit(&mut self.store, task_id, &self.worker_id, &commit)
            .with_context(|| format!("commit {commit} exists, but the ledger did not record it"))?;
        Ok(Reply {
            commit: Some(commit),
            ..Reply::done()
        })
    }

    fn commit_owned(
        &self,
        git: &Git,
        dir: &Path,
        message: &str,
        paths: &[String],
    ) -> Result<String> {
        let conn = self.store.conn();
        let paths = paths
            .iter()
            .map(|p| plain_path(p))
            .collect::<Result<Vec<_>>>()?;
        let own = tasks::files(conn, &self.task.task_id, FileMode::Own)?;
        group::require_owned(conn, &self.task, &own, &paths)?;
        let evidence_root = &self.exec.evidence_root;
        git.commit_paths_isolated(dir, evidence_root, &self.worker_id, message, &paths, &own)
    }

    fn rebase(&self, git: &Git) -> Result<Reply> {
        land::land_rebase(git, &self.landing()?, self.run_branch()?).map(Reply::rebased)
    }

    fn rebase_continue(&self, git: &Git, paths: &[String]) -> Result<Reply> {
        land::rebase_continue(git, &self.rebasing()?, paths).map(Reply::rebased)
    }

    fn rebase_abort(&self, git: &Git) -> Result<Reply> {
        land::rebase_abort(git, &self.rebasing()?).map(|head| Reply::rebased(Rebased::Head(head)))
    }

    fn advance(&self, git: &Git, tested: &str) -> Result<Reply> {
        let wt = &self.landing()?;
        if !land::landed_at(wt, tested) {
            let advance = Advance {
                store: &self.store,
                git,
                evidence_root: &self.exec.evidence_root,
                wt,
                run_branch: self.run_branch()?,
                about: About {
                    run: Some(&self.run.run_id),
                    task: Some(&self.task.task_id),
                    worker: Some(&self.worker_id),
                },
            };
            land::land_advance(&advance, tested, || self.still_claimed())?;
        }
        let pushed = self.push(git, wt);
        Ok(Reply {
            landed: Some(tested.to_string()),
            pushed: pushed.as_ref().map(Result::is_ok),
            push_error: pushed.and_then(Result::err),
            ..Reply::done()
        })
    }

    fn push(&self, git: &Git, wt: &WorktreeRow) -> Option<Result<(), String>> {
        let remote = self.run.remote.as_deref()?;
        let evidence_root = &self.exec.evidence_root;
        let pushed = self
            .run_branch()
            .and_then(|b| land::push_advanced(git, evidence_root, wt, b, remote));
        Some(match pushed {
            Ok(out) if out.ok => Ok(()),
            Ok(out) => Err(out.stderr),
            Err(e) => Err(format!("{e:#}")),
        })
    }

    fn remove(&self, git: &Git) -> Result<Reply> {
        let wt = &self.landing()?;
        let landed = WORKTREES_LANDED.iter().any(|s| s.as_str() == wt.status);
        let run_branch = self.run.run_branch.as_deref();
        if !landed && !(wt.group_name.is_some() && land::has_nothing_to_land(git, wt, run_branch)?)
        {
            bail!("the worktree {} did not land; it is {}", wt.path, wt.status);
        }
        let remote = self.run.remote.as_deref();
        let outcome = cleanup::remove(&self.store, git, wt, self.run_branch()?, remote)?;
        if outcome.status != StepStatus::Passed {
            bail!(outcome.note);
        }
        Ok(Reply::done())
    }

    fn copy_place(&self, git: &Git) -> Result<Place<'_>> {
        let root = Path::new(&self.run.project_root);
        let evidence_root = &self.exec.evidence_root;
        Place::of(
            git,
            root,
            evidence_root,
            &self.task.task_id,
            &self.worker_id,
        )
    }

    fn copy_new(&self, git: &Git, of: CopyOf) -> Result<Reply> {
        let shared = self.shared_worktree.as_ref();
        let wt = shared.context("this task has no shared worktree")?;
        let work = MemberWork::load(self.store.conn(), git, &self.run, &self.task, wt)?;
        let source = work.source(git, &self.run, Path::new(&wt.path), of)?;
        let made = self.copy_place(git)?.make(&source)?;
        Ok(Reply {
            conflict: made.is_none(),
            path: made.map(|dir| dir.to_string_lossy().into_owned()),
            ..Reply::done()
        })
    }

    fn copy_remove(&self, git: &Git) -> Result<Reply> {
        self.copy_place(git)?.remove();
        Ok(Reply::done())
    }
}

pub fn open_outside(folder: &Path) -> Result<()> {
    let top = folder.parent().context("the outside root has no folder")?;
    crate::fsx::ensure_private_dir(top)?;
    require_plain_folder(folder)?;
    Ok(crate::fsx::ensure_private_dir(folder)?)
}

fn require_plain_folder(path: &Path) -> Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if !meta.is_dir() => bail!("{} is not a plain folder", path.display()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod ledger_tests {
    use super::tests::{send_line, short_tmp};
    use super::*;
    use crate::runtime::MapEnv;
    use crate::taskledger::finish::locks;
    use crate::taskledger::model::Actor;
    use crate::taskledger::runs::NewRun;
    use crate::taskledger::tasks::NewTask;
    use crate::taskledger::workers::NewWorker;
    use serde_json::json;
    use std::time::{Duration, Instant};

    const RUN_BRANCH: &str = "fleet/r1";

    const OUTSIDE: &str = "horch-worktrees/0a1b2c3d";

    struct World {
        _tmp: tempfile::TempDir,
        top: PathBuf,
        root: PathBuf,
        git: Git,
        run: Run,
        store: Store,
        exec: LedgerExecutor,
        me: Identity,
    }

    fn set_identity(git: &Git, root: &Path) {
        for (k, v) in [
            ("user.name", "t"),
            ("user.email", "t@example.com"),
            ("commit.gpgsign", "false"),
        ] {
            git.run(root, &["config", k, v]).unwrap();
        }
    }

    fn make_repo(git: &Git, root: &Path) {
        std::fs::create_dir(root).unwrap();
        git.run(root, &["init", "-q", "-b", "main"]).unwrap();
        set_identity(git, root);
        std::fs::write(root.join("README.md"), "x\n").unwrap();
        std::fs::write(root.join(".gitignore"), ".worktrees/\n").unwrap();
        git.run(root, &["add", "."]).unwrap();
        git.run(root, &["commit", "-q", "-m", "init"]).unwrap();
        git.run(root, &["branch", RUN_BRANCH]).unwrap();
    }

    fn make_run(store: &mut Store, root: &Path) -> Run {
        store
            .immediate(|tx| {
                runs::create(
                    tx,
                    root,
                    &NewRun {
                        slug: "r1".into(),
                        base_branch: Some("main".into()),
                        run_branch: Some(RUN_BRANCH.into()),
                        ..Default::default()
                    },
                )
            })
            .unwrap()
    }

    fn insert_worker(store: &mut Store, run: &Run, role: &str) -> Identity {
        let worker_id = store
            .immediate(|tx| {
                tasks::add(
                    tx,
                    run,
                    &NewTask::work("feature", &format!("{role}.md"), "opus"),
                    Actor::Orchestrator,
                )?;
                workers::insert(
                    tx,
                    &NewWorker {
                        run_id: run.run_id.clone(),
                        persona: "opus".into(),
                        role: Some(role.into()),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        Identity { worker_id }
    }

    fn claim_task(store: &mut Store, worker: &Identity) {
        let id = &worker.worker_id;
        store
            .immediate(|tx| {
                workers::supervisor_started(tx, id, 4242, Some(1))?;
                workers::agent_started(tx, id, 4243, Some(2))?;
                tasks::claim(tx, id)
            })
            .unwrap();
    }

    fn add_worker(store: &mut Store, run: &Run, role: &str) -> Identity {
        let worker = insert_worker(store, run, role);
        claim_task(store, &worker);
        worker
    }

    fn start_worker(store: &mut Store, run: &Run, exec: &LedgerExecutor, role: &str) -> Identity {
        let worker = insert_worker(store, run, role);
        exec.before_the_worker_starts(&worker).unwrap();
        claim_task(store, &worker);
        worker
    }

    fn world() -> World {
        world_in(plain_checkout)
    }

    fn world_in(layout: Layout) -> World {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path().canonicalize().unwrap();
        let git = Git::new("git");
        let root = layout(&top, &git);
        let ledger = top.join("ledger.sqlite3");
        let mut store = Store::open(&ledger).unwrap();
        let run = make_run(&mut store, &root);
        let env = MapEnv::default()
            .with("PATH", &std::env::var("PATH").unwrap())
            .with("HOME", &top.join("home").to_string_lossy());
        let exec = LedgerExecutor {
            ledger,
            git: "git".into(),
            evidence_root: top.join("evidence"),
            hooks: top.join("hooks"),
            worktrees: Some(top.join(OUTSIDE).into()),
            env: Arc::new(env),
        };
        let me = start_worker(&mut store, &run, &exec, "opus-1");
        World {
            _tmp: tmp,
            top,
            root,
            git,
            run,
            store,
            exec,
            me,
        }
    }

    impl World {
        fn ask_as(&self, who: &Identity, v: serde_json::Value) -> Reply {
            handle(&serde_json::to_vec(&v).unwrap(), who, &self.exec)
        }

        fn ok(&self, v: serde_json::Value) -> Reply {
            let reply = self.ask_as(&self.me, v.clone());
            assert!(reply.ok, "{v}: {reply:?}");
            reply
        }

        fn refusal(&self, v: serde_json::Value) -> String {
            let reply = self.ask_as(&self.me, v.clone());
            assert!(!reply.ok, "{v}: {reply:?}");
            reply.error.unwrap()
        }

        fn open(&self) -> PathBuf {
            let reply = self.ok(json!({"verb": "worktree_new", "name": "feat"}));
            PathBuf::from(reply.path.unwrap())
        }

        fn commit(&self, wt: &Path, file: &str) -> String {
            std::fs::write(wt.join(file), format!("{file}\n")).unwrap();
            let v = json!({"verb": "commit", "message": file, "paths": [file]});
            self.ok(v).commit.unwrap()
        }

        fn row(&self) -> Option<WorktreeRow> {
            finish::worktree_of(self.store.conn(), &self.task_id()).unwrap()
        }

        fn task_id(&self) -> String {
            workers::get(self.store.conn(), &self.me.worker_id)
                .unwrap()
                .task_id
                .unwrap()
        }

        fn head_of(&self, branch: &str) -> String {
            self.git.rev(&self.root, branch).unwrap()
        }
    }

    #[test]
    fn a_worker_makes_commits_lands_and_removes_its_worktree() {
        let w = world();
        let made = w.ok(json!({"verb": "worktree_new", "name": "feat"}));
        let wt = PathBuf::from(made.path.unwrap());
        assert_eq!(wt, w.top.join(OUTSIDE).join("T1-feat"));
        assert_eq!(made.branch.as_deref(), Some("fleet/r1-T1-feat"));
        assert_eq!(made.base.as_deref(), Some(RUN_BRANCH));

        let commit = w.commit(&wt, "a.txt");
        assert_eq!(w.head_of("fleet/r1-T1-feat"), commit);
        let head = w.ok(json!({"verb": "land_rebase"})).head.unwrap();
        assert_eq!(head, commit);
        let landed = w.ok(json!({"verb": "land_advance", "tested": head}));
        assert_eq!(landed.landed.as_deref(), Some(commit.as_str()));
        assert_eq!(w.head_of(RUN_BRANCH), commit);

        assert_eq!(w.ok(json!({"verb": "worktree_remove"})), Reply::done());
        assert!(!wt.exists());
        assert!(!w.git.branch_exists(&w.root, "fleet/r1-T1-feat"));
        assert_eq!(w.row(), None);
    }

    impl World {
        fn set_remote(&self, name: &str) {
            self.store
                .conn()
                .execute("UPDATE runs SET remote = ?1", [name])
                .unwrap();
        }

        fn remote(&self) -> PathBuf {
            let path = self.top.join("remote.git");
            let args = ["init", "-q", "--bare", "remote.git"];
            self.git.run(&self.top, &args).unwrap();
            self.point_origin_at("add", &path);
            self.set_remote("origin");
            path
        }

        fn point_origin_at(&self, how: &str, path: &Path) {
            let args = ["remote", how, "origin", &path.to_string_lossy()];
            self.git.run(&self.root, &args).unwrap();
        }

        fn land(&self, wt: &Path) -> Reply {
            let tested = self.commit(wt, "a.txt");
            let reply = self.ok(json!({"verb": "land_advance", "tested": tested}));
            assert_eq!(reply.landed.as_deref(), Some(tested.as_str()));
            assert_eq!(self.head_of(RUN_BRANCH), tested);
            reply
        }
    }

    #[test]
    fn a_land_pushes_the_run_branch_and_the_worktree_goes_away() {
        let w = world();
        let remote = w.remote();
        let wt = w.open();

        let reply = w.land(&wt);

        assert_eq!((reply.pushed, reply.push_error), (Some(true), None));
        let there = w.git.rev(&remote, &format!("refs/heads/{RUN_BRANCH}"));
        assert_eq!(there.unwrap(), w.head_of(RUN_BRANCH));
        w.ok(json!({"verb": "worktree_remove"}));
        assert!(!wt.exists());
    }

    #[test]
    fn a_failed_push_keeps_the_land_and_the_next_land_advance_pushes() {
        let w = world();
        let remote = w.remote();
        w.point_origin_at("set-url", Path::new("/nonexistent/remote.git"));
        let wt = w.open();

        let reply = w.land(&wt);

        assert_eq!(reply.pushed, Some(false));
        let why = reply.push_error.unwrap();
        assert!(why.contains("/nonexistent/remote.git"), "{why}");
        assert_eq!(w.row().unwrap().status, "landed");
        let kept = w.refusal(json!({"verb": "worktree_remove"}));
        assert!(kept.contains("does not have"), "{kept}");

        w.point_origin_at("set-url", &remote);
        let tested = w.head_of(RUN_BRANCH);
        let again = w.ok(json!({"verb": "land_advance", "tested": tested}));
        assert_eq!(again.pushed, Some(true));
        w.ok(json!({"verb": "worktree_remove"}));
    }

    #[test]
    fn a_remote_in_the_ledger_that_the_repository_does_not_name_gets_no_push() {
        let w = world();
        let remote = w.remote();
        let marker = w.top.join("marker");
        for forged in [
            remote.to_string_lossy().into_owned(),
            format!("--receive-pack=touch {}", marker.display()),
        ] {
            w.set_remote(&forged);
            let w2 = w.row().map(|r| PathBuf::from(r.path));
            let wt = w2.unwrap_or_else(|| w.open());
            std::fs::write(wt.join("a.txt"), &forged).unwrap();
            let v = json!({"verb": "commit", "message": "m", "paths": ["a.txt"]});
            let tested = w.ok(v).commit.unwrap();

            let reply = w.ok(json!({"verb": "land_advance", "tested": tested}));

            assert_eq!(reply.pushed, Some(false), "{forged}");
            assert_eq!(w.head_of(RUN_BRANCH), tested);
            w.store
                .conn()
                .execute("UPDATE worktrees SET status = 'open'", [])
                .unwrap();
        }
        assert_eq!(w.git.run(&remote, &["for-each-ref"]).unwrap(), "");
        assert!(!marker.exists());
    }

    #[test]
    fn a_run_without_a_remote_gets_no_push() {
        let w = world();
        let wt = w.open();

        let reply = w.land(&wt);

        assert_eq!((reply.pushed, reply.push_error), (None, None));
    }

    fn write(wt: &Path, file: &str, text: &str) {
        std::fs::write(wt.join(file), text).unwrap();
    }

    struct Stopped {
        w: World,
        wt: PathBuf,
        tip: String,
        base: String,
        reply: Reply,
    }

    impl Stopped {
        fn at(files: &[&str], commits: &[&[&str]]) -> Stopped {
            Stopped::in_world(world(), files, commits)
        }

        fn in_world(w: World, files: &[&str], commits: &[&[&str]]) -> Stopped {
            let wt = w.open();
            for paths in commits {
                for file in *paths {
                    write(&wt, file, &format!("{} of the worker\n", paths.len()));
                }
                let v = json!({"verb": "commit", "message": "change", "paths": paths});
                w.ok(v);
            }
            w.git.run(&w.root, &["switch", "-q", RUN_BRANCH]).unwrap();
            for file in files {
                write(&w.root, file, "base\n");
            }
            w.git.run(&w.root, &["add", "."]).unwrap();
            w.git.run(&w.root, &["commit", "-q", "-m", "b"]).unwrap();
            let tip = w.head_of("fleet/r1-T1-feat");
            let base = w.head_of(RUN_BRANCH);
            let reply = w.ok(json!({"verb": "land_rebase"}));
            Stopped {
                w,
                wt,
                tip,
                base,
                reply,
            }
        }

        fn one() -> Stopped {
            Stopped::at(&["a.txt"], &[&["a.txt"]])
        }

        fn next(&self, paths: &[&str]) -> serde_json::Value {
            json!({"verb": "rebase_continue", "paths": paths})
        }

        fn conflicts(&self) -> Vec<String> {
            self.w.git.conflicts(&self.wt).unwrap()
        }
    }

    fn assert_stopped(reply: &Reply, files: &[&str]) {
        assert!(reply.ok && reply.conflict, "{reply:?}");
        assert_eq!(reply.files, files);
        assert_eq!(reply.head, None);
    }

    #[test]
    fn a_conflict_stops_the_rebase_and_lists_the_files() {
        let s = Stopped::at(&["a.txt", "b.txt"], &[&["a.txt", "b.txt", "c.txt"]]);

        assert_stopped(&s.reply, &["a.txt", "b.txt"]);
        let text = std::fs::read_to_string(s.wt.join("a.txt")).unwrap();
        assert!(text.contains("<<<<<<<"), "{text}");
        assert_eq!(s.w.head_of("fleet/r1-T1-feat"), s.tip);
        assert_eq!(s.w.head_of(RUN_BRANCH), s.base);
        assert_eq!(s.w.row().unwrap().status, "open");
    }

    #[test]
    fn a_resolved_rebase_continues_to_a_head_that_lands() {
        let s = Stopped::one();
        write(&s.wt, "a.txt", "both\n");

        let head = s.w.ok(s.next(&["a.txt"])).head.unwrap();

        assert_eq!(s.w.head_of("fleet/r1-T1-feat"), head);
        assert!(s.w.git.is_ancestor(&s.w.root, &s.base, &head));
        assert_eq!(s.w.ok(json!({"verb": "land_rebase"})).head.unwrap(), head);
        s.w.ok(json!({"verb": "land_advance", "tested": head}));
        assert_eq!(s.w.head_of(RUN_BRANCH), head);
    }

    #[test]
    fn continue_stops_again_at_the_next_commit_with_a_conflict() {
        let s = Stopped::at(&["a.txt", "b.txt"], &[&["a.txt"], &["b.txt"]]);
        assert_stopped(&s.reply, &["a.txt"]);
        write(&s.wt, "a.txt", "both\n");

        assert_stopped(&s.w.ok(s.next(&["a.txt"])), &["b.txt"]);

        write(&s.wt, "b.txt", "both\n");
        assert!(s.w.ok(s.next(&["b.txt"])).head.is_some());
    }

    #[test]
    fn continue_names_the_files_that_still_have_a_conflict() {
        let s = Stopped::at(&["a.txt", "b.txt"], &[&["a.txt", "b.txt"]]);
        write(&s.wt, "a.txt", "both\n");

        assert_stopped(&s.w.ok(s.next(&["a.txt"])), &["b.txt"]);
    }

    #[test]
    fn continue_with_a_conflict_marker_left_is_refused() {
        let s = Stopped::one();

        let why = s.w.refusal(s.next(&["a.txt"]));

        assert!(why.contains("conflict marker"), "{why}");
        assert_eq!(s.conflicts(), ["a.txt"]);
        write(&s.wt, "a.txt", "both \n");
        assert!(s.w.ok(s.next(&["a.txt"])).head.is_some());
    }

    #[test]
    fn continue_accepts_text_that_is_only_like_a_conflict_marker() {
        for text in [
            "Title\n=======\nboth\n",
            "<<<<<<< quoted\nboth\n",
            "both\n>>>>>>> quoted\n",
            "<<<<<<<< 8\n>>>>>>>> 8\n",
        ] {
            let s = Stopped::one();
            write(&s.wt, "a.txt", text);

            assert!(s.w.ok(s.next(&["a.txt"])).head.is_some(), "{text}");
        }
    }

    #[test]
    fn continue_accepts_1_marker_in_each_of_2_files() {
        let s = Stopped::at(&["a.txt", "b.txt"], &[&["a.txt", "b.txt"]]);
        write(&s.wt, "a.txt", "<<<<<<< quoted\n");
        write(&s.wt, "b.txt", ">>>>>>> quoted\n");

        assert!(s.w.ok(s.next(&["a.txt", "b.txt"])).head.is_some());
    }

    #[test]
    fn continue_refuses_a_conflict_in_a_file_that_git_reads_as_binary() {
        let s = Stopped::one();
        write(&s.wt, ".gitattributes", "*.txt -diff\n");

        let why = s.w.refusal(s.next(&["a.txt", ".gitattributes"]));

        assert!(why.contains("conflict marker is left in a.txt"), "{why}");
        assert_eq!(s.conflicts(), ["a.txt"]);
    }

    #[test]
    fn continue_with_a_nested_repository_is_refused_and_keeps_the_conflict() {
        let s = Stopped::one();
        let sub = s.wt.join("sub");
        std::fs::create_dir(&sub).unwrap();
        s.w.git.run(&sub, &["init", "-q"]).unwrap();
        let id = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
        let commit = ["commit", "-q", "--allow-empty", "-m", "s"];
        s.w.git.run(&sub, &[&id[..], &commit[..]].concat()).unwrap();

        let why = s.w.refusal(s.next(&["sub"]));

        assert!(why.contains("submodule"), "{why}");
        assert_eq!(s.conflicts(), ["a.txt"]);
        std::fs::remove_dir_all(&sub).unwrap();
        write(&s.wt, "a.txt", "both\n");
        assert!(s.w.ok(s.next(&["a.txt"])).head.is_some());
    }

    #[test]
    fn no_hook_and_no_editor_runs_during_continue() {
        let s = Stopped::one();
        let marker = s.w.top.join("marker");
        let script = s.w.top.join("script");
        std::fs::write(
            &script,
            format!("#!/bin/sh\ntouch '{}'\n", marker.display()),
        )
        .unwrap();
        crate::runtime::process::make_executable(&script).unwrap();
        let hooks = s.w.root.join(".git/hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        for hook in [
            "pre-commit",
            "post-commit",
            "commit-msg",
            "prepare-commit-msg",
            "post-checkout",
            "post-rewrite",
            "pre-rebase",
        ] {
            std::fs::copy(&script, hooks.join(hook)).unwrap();
        }
        let editor = script.to_string_lossy().into_owned();
        for key in ["core.editor", "sequence.editor"] {
            s.w.git.run(&s.w.root, &["config", key, &editor]).unwrap();
        }
        write(&s.wt, "a.txt", "both\n");

        s.w.ok(s.next(&["a.txt"]));

        assert!(!marker.exists());
    }

    fn program(w: &World, name: &str, body: &str) -> String {
        let path = w.top.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        crate::runtime::process::make_executable(&path).unwrap();
        path.to_string_lossy().into_owned()
    }

    fn user_drivers(w: &World, program: &str) {
        let home = w.top.join("home");
        std::fs::create_dir(&home).unwrap();
        let file = home.join(".gitconfig").to_string_lossy().into_owned();
        for key in [
            "filter.x.clean",
            "filter.x.smudge",
            "diff.x.textconv",
            "diff.x.command",
            "diff.external",
            "merge.x.driver",
        ] {
            let args = ["config", "--file", &file, key, program];
            w.git.run(&w.top, &args).unwrap();
        }
    }

    #[test]
    fn no_driver_of_the_user_runs_in_a_rebase_that_stops_and_continues() {
        let w = world();
        let marker = w.top.join("marker");
        let driver = program(&w, "driver", &format!("touch '{}'; cat", marker.display()));
        user_drivers(&w, &driver);
        let attributes = "* filter=x diff=x merge=x\n";
        write(&w.root, ".gitattributes", attributes);
        w.git.run(&w.root, &["add", "."]).unwrap();
        w.git.run(&w.root, &["commit", "-q", "-m", "attr"]).unwrap();
        let run_ref = format!("refs/heads/{RUN_BRANCH}");
        w.git
            .run(&w.root, &["update-ref", &run_ref, "HEAD"])
            .unwrap();
        let s = Stopped::in_world(w, &["a.txt"], &[&["a.txt"]]);
        assert_stopped(&s.reply, &["a.txt"]);
        assert!(s.w.refusal(s.next(&["a.txt"])).contains("conflict marker"));
        write(&s.wt, "a.txt", "both\n");

        assert!(s.w.ok(s.next(&["a.txt"])).head.is_some());

        assert!(!marker.exists());
    }

    #[test]
    fn abort_puts_the_branch_back_at_its_old_tip() {
        let s = Stopped::one();
        write(&s.wt, "a.txt", "half done\n");

        let reply = s.w.ok(json!({"verb": "rebase_abort"}));

        assert_eq!(reply.head.as_deref(), Some(s.tip.as_str()));
        assert_eq!(s.w.head_of("fleet/r1-T1-feat"), s.tip);
        assert!(s.w.git.dirty(&s.wt).unwrap().is_empty());
        assert_eq!(
            s.w.git.current_branch(&s.wt).as_deref(),
            Some("fleet/r1-T1-feat")
        );
    }

    #[test]
    fn a_stopped_rebase_refuses_commit_land_advance_and_land_rebase() {
        let s = Stopped::one();
        write(&s.wt, "a.txt", "both\n");
        for v in [
            json!({"verb": "commit", "message": "m", "paths": ["a.txt"]}),
            json!({"verb": "land_advance", "tested": s.tip}),
            json!({"verb": "land_rebase"}),
        ] {
            let why = s.w.refusal(v);
            assert!(why.contains("a rebase is in progress"), "{why}");
        }
        assert_eq!(s.w.head_of(RUN_BRANCH), s.base);
        assert_eq!(s.conflicts(), ["a.txt"]);
    }

    #[test]
    fn continue_and_abort_without_a_rebase_are_refused() {
        let w = world();
        let wt = w.open();
        w.commit(&wt, "a.txt");
        for v in [
            json!({"verb": "rebase_continue", "paths": ["a.txt"]}),
            json!({"verb": "rebase_abort"}),
        ] {
            let why = w.refusal(v);
            assert!(why.contains("no rebase is in progress"), "{why}");
        }
    }

    #[test]
    fn continue_and_abort_refuse_a_rebase_of_another_branch() {
        let s = Stopped::one();
        s.w.store
            .conn()
            .execute("UPDATE worktrees SET branch = 'fleet/r1-T1-other'", [])
            .unwrap();
        write(&s.wt, "a.txt", "both\n");
        for v in [s.next(&["a.txt"]), json!({"verb": "rebase_abort"})] {
            let why = s.w.refusal(v);
            assert!(why.contains("not its recorded branch"), "{why}");
        }
        assert_eq!(s.conflicts(), ["a.txt"]);
    }

    #[test]
    fn worktree_new_starts_at_a_ref_that_resolves() {
        let w = world();
        let why = w.refusal(json!({"verb": "worktree_new", "name": "x", "from": "no-such-ref"}));
        assert!(why.contains("no-such-ref"), "{why}");
        assert_eq!(w.row(), None);

        let made = w.ok(json!({"verb": "worktree_new", "name": "x", "from": "main"}));

        assert_eq!(made.base.as_deref(), Some("main"));
    }

    #[test]
    fn worktree_new_refuses_a_worktrees_folder_that_is_a_symlink() {
        let w = world();
        let outside = w.top.join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, w.root.join(".worktrees")).unwrap();

        let why = w.refusal(json!({"verb": "worktree_new", "name": "x"}));

        assert!(why.contains("not a plain folder"), "{why}");
        assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);
        assert!(!w.git.branch_exists(&w.root, "fleet/r1-T1-x"));
    }

    #[test]
    fn worktree_new_with_a_from_ref_makes_the_worktree_in_the_root_of_the_pane() {
        let w = world();
        let made = w.ok(json!({"verb": "worktree_new", "name": "x", "from": "main"}));
        assert_eq!(made.path, Some(outside_path(&w, "T1-x")));
    }

    #[test]
    fn worktree_new_refuses_a_name_that_a_link_in_the_root_of_the_pane_takes() {
        for from in [None, Some("main")] {
            let w = world();
            let target = w.top.join("target");
            let root = w.top.join(OUTSIDE);
            std::fs::create_dir_all(&root).unwrap();
            std::os::unix::fs::symlink(&target, root.join("T1-x")).unwrap();

            let why = w.refusal(json!({"verb": "worktree_new", "name": "x", "from": from}));

            assert!(why.contains("exists"), "{why}");
            assert!(!target.exists());
            assert!(!w.git.branch_exists(&w.root, "fleet/r1-T1-x"));
        }
    }

    #[test]
    fn worktree_new_refuses_a_root_of_the_pane_that_is_a_symlink() {
        let w = world();
        let target = w.top.join("target");
        std::fs::create_dir(&target).unwrap();
        let root = w.top.join(OUTSIDE);
        std::fs::create_dir_all(root.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&target, &root).unwrap();

        let why = w.refusal(json!({"verb": "worktree_new", "name": "x"}));

        assert!(why.contains("not a plain folder"), "{why}");
        assert_eq!(std::fs::read_dir(&target).unwrap().count(), 0);
    }

    fn outside_path(w: &World, name: &str) -> String {
        let path = w.top.join(OUTSIDE).join(name);
        path.to_string_lossy().into_owned()
    }

    fn earlier_attempt(w: &mut World, at: Option<&Path>) -> PathBuf {
        if let Some(root) = at {
            std::fs::create_dir_all(root).unwrap();
        }
        let id = w.me.worker_id.clone();
        let at = at.map(|root| PaneRoots::from(root.to_path_buf()));
        let made =
            worktree_ops::create(&mut w.store, &w.git, &id, "feat", None, false, at.as_ref());
        let wt = PathBuf::from(made.unwrap().path);
        std::fs::write(wt.join("left.txt"), "left\n").unwrap();
        wt
    }

    #[test]
    fn worktree_new_moves_the_worktree_of_an_earlier_attempt_into_the_root_of_the_pane() {
        let other = "horch-worktrees/ffffffff";
        for (at, from) in [(None, None), (Some(other), None), (None, Some(RUN_BRANCH))] {
            let mut w = world();
            let at = at.map(|a| w.top.join(a));
            let old = earlier_attempt(&mut w, at.as_deref());

            let reply = w.ok(json!({"verb": "worktree_new", "name": "any", "from": from}));

            let new = PathBuf::from(reply.path.unwrap());
            assert_eq!(new, PathBuf::from(outside_path(&w, "T1-feat")));
            assert!(!old.exists());
            assert_eq!(
                std::fs::read_to_string(new.join("left.txt")).unwrap(),
                "left\n"
            );
            assert_eq!(w.row().unwrap().path, outside_path(&w, "T1-feat"));
            let commit = w.commit(&new, "left.txt");
            assert_eq!(w.head_of("fleet/r1-T1-feat"), commit);
        }
    }

    #[test]
    fn worktree_new_again_keeps_the_worktree_in_its_place() {
        let w = world();
        let first = w.open();
        assert_eq!(w.open(), first);
        assert!(first.join("README.md").is_file());
    }

    #[test]
    fn a_move_that_cannot_run_changes_nothing() {
        let mut w = world();
        let old = earlier_attempt(&mut w, None);
        std::fs::create_dir_all(outside_path(&w, "T1-feat")).unwrap();

        let why = w.refusal(json!({"verb": "worktree_new", "name": "any"}));

        assert!(why.contains("exists"), "{why}");
        assert!(old.join("left.txt").is_file());
        assert_eq!(w.row().unwrap().path, old.to_string_lossy());
    }

    #[test]
    fn a_worktree_outside_the_project_of_another_pane_is_refused_until_it_is_moved() {
        let mut w = world();
        let other = w.top.join("horch-worktrees/ffffffff");
        earlier_attempt(&mut w, Some(&other));
        let commit = json!({"verb": "commit", "message": "m", "paths": ["left.txt"]});

        assert!(w.refusal(commit).contains("is outside"));
    }

    #[test]
    fn a_worker_without_a_broker_commits_in_a_worktree_outside_the_project() {
        let mut w = world();
        let other = w.top.join("horch-worktrees/ffffffff");
        let wt = earlier_attempt(&mut w, Some(&other));
        w.exec.worktrees = None;
        w.commit(&wt, "left.txt");
    }

    #[test]
    fn a_worker_drops_its_own_worktree() {
        let w = world();
        let wt = w.open();
        let v = json!({"verb": "worktree_drop", "name": "T1-feat", "reason": "r", "keep_branch": false});

        let reply = w.ok(v);

        assert_eq!(reply.status.as_deref(), Some("abandoned"));
        assert!(!wt.exists());
        assert!(!w.git.branch_exists(&w.root, "fleet/r1-T1-feat"));
    }

    #[test]
    fn a_worker_cannot_drop_the_worktree_of_another_worker() {
        let mut w = world();
        let wt = w.open();
        let other = add_worker(&mut w.store, &w.run, "opus-2");
        let v =
            json!({"verb": "worktree_drop", "name": "T1-feat", "reason": "r", "keep_branch": true});

        let reply = w.ask_as(&other, v);

        assert!(reply.error.unwrap().contains("another worker"));
        assert!(wt.exists());
        assert_eq!(w.row().unwrap().status, "open");
    }

    #[test]
    fn land_advance_never_moves_the_branch_a_worktree_started_from() {
        let w = world();
        let main = w.head_of("main");
        let v = json!({"verb": "worktree_new", "name": "feat", "from": "main"});
        let wt = PathBuf::from(w.ok(v).path.unwrap());
        let commit = w.commit(&wt, "a.txt");

        w.ok(json!({"verb": "land_advance", "tested": commit}));

        assert_eq!(w.head_of("main"), main);
        assert_eq!(w.head_of(RUN_BRANCH), commit);
    }

    #[test]
    fn a_land_without_a_worktree_is_refused() {
        let w = world();
        for v in [
            json!({"verb": "land_rebase"}),
            json!({"verb": "land_advance", "tested": "0".repeat(40)}),
            json!({"verb": "worktree_remove"}),
        ] {
            let why = w.refusal(v);
            assert!(why.contains("no worktree"), "{why}");
        }
    }

    #[test]
    fn worktree_remove_keeps_a_worktree_that_did_not_land() {
        let w = world();
        let wt = w.open();

        let why = w.refusal(json!({"verb": "worktree_remove"}));

        assert!(why.contains("did not land"), "{why}");
        assert!(wt.exists());
    }

    #[test]
    fn worktree_remove_keeps_a_worktree_with_uncommitted_files() {
        let w = world();
        let wt = w.open();
        let head = w.commit(&wt, "a.txt");
        w.ok(json!({"verb": "land_advance", "tested": head}));
        std::fs::write(wt.join("later.txt"), "x").unwrap();

        let why = w.refusal(json!({"verb": "worktree_remove"}));

        assert!(why.contains("the worktree stays"), "{why}");
        assert!(wt.join("later.txt").exists());
    }

    #[test]
    fn commit_needs_an_open_worktree_on_its_recorded_branch() {
        let w = world();
        let wt = w.open();
        w.git.run(&wt, &["switch", "-q", "-c", "other"]).unwrap();
        std::fs::write(wt.join("a.txt"), "a\n").unwrap();
        let v = json!({"verb": "commit", "message": "m", "paths": ["a.txt"]});
        let why = w.refusal(v.clone());
        assert!(why.contains("not its recorded branch"), "{why}");

        w.git
            .run(&wt, &["switch", "-q", "fleet/r1-T1-feat"])
            .unwrap();
        let head = w.ok(v).commit.unwrap();
        w.ok(json!({"verb": "land_advance", "tested": head}));
        std::fs::write(wt.join("b.txt"), "b\n").unwrap();
        let why = w.refusal(json!({"verb": "commit", "message": "m", "paths": ["b.txt"]}));
        assert!(why.contains("is landed"), "{why}");
    }

    #[test]
    fn a_forged_git_file_stops_every_verb_that_uses_the_worktree() {
        let w = world();
        let wt = w.open();
        let forged = wt.join("forged");
        std::fs::create_dir(&forged).unwrap();
        w.git.run(&forged, &["init", "-q"]).unwrap();
        let pointer = format!("gitdir: {}\n", forged.join(".git").display());
        std::fs::write(wt.join(".git"), pointer).unwrap();
        for v in [
            json!({"verb": "commit", "message": "m", "paths": ["README.md"]}),
            json!({"verb": "land_rebase"}),
            json!({"verb": "land_advance", "tested": w.head_of(RUN_BRANCH)}),
            json!({"verb": "worktree_drop", "name": "T1-feat", "reason": "r", "keep_branch": true}),
        ] {
            w.refusal(v);
        }
        assert!(wt.exists());
        assert_eq!(w.row().unwrap().status, "open");
    }

    #[test]
    fn a_worker_whose_task_moved_on_or_ended_is_refused() {
        let w = world();
        let wt = w.open();
        std::fs::write(wt.join("a.txt"), "a\n").unwrap();
        let set = |sql: &str| {
            w.store.conn().execute(sql, [w.task_id()]).unwrap();
        };
        let v = json!({"verb": "commit", "message": "m", "paths": ["a.txt"]});

        set("UPDATE tasks SET status = 'done' WHERE task_id = ?1");
        assert!(w.refusal(v.clone()).contains("is done"));
        set("UPDATE tasks SET status = 'running', current_worker_id = NULL WHERE task_id = ?1");
        assert!(w.refusal(v).contains("no longer owns"));

        assert_eq!(w.head_of("fleet/r1-T1-feat"), w.head_of(RUN_BRANCH));
    }

    #[test]
    fn a_worker_with_no_row_is_refused() {
        let w = world();
        let nobody = Identity {
            worker_id: "nobody".into(),
        };

        let reply = w.ask_as(&nobody, json!({"verb": "land_rebase"}));

        assert!(reply.error.unwrap().contains("no worker nobody"));
    }

    const SOON: Duration = Duration::from_secs(45);

    const SHORT: Duration = Duration::from_secs(5);

    const SAFETY: Duration = Duration::from_secs(120);

    fn came(path: &Path, ended: impl Fn() -> bool) -> bool {
        let until = Instant::now() + SAFETY;
        while !path.exists() && !ended() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        path.exists()
    }

    fn wait_for(path: &Path) {
        assert!(came(path, || false), "{} never came", path.display());
    }

    fn waits_on(lock: &Path, ended: impl Fn() -> bool) -> bool {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let holder = lock.join("holder");
        std::fs::remove_file(&holder).unwrap();
        let made = std::process::Command::new("mkfifo").arg(&holder).status();
        assert!(made.unwrap().success());
        let until = Instant::now() + SAFETY;
        let mut open = std::fs::OpenOptions::new();
        open.write(true).custom_flags(libc::O_NONBLOCK);
        loop {
            if let Ok(mut reader_waits) = open.open(&holder) {
                let plain = lock.join("holder.plain");
                std::fs::write(&plain, "a test\n").unwrap();
                std::fs::rename(&plain, &holder).unwrap();
                reader_waits.write_all(b"a test\n").unwrap();
                return true;
            }
            if ended() || Instant::now() >= until {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn pid_in(top: &Path) -> u32 {
        let text = std::fs::read_to_string(top.join("pid")).unwrap();
        text.trim().parse().unwrap()
    }

    fn assert_stopped_early(top: &Path) {
        let pid = pid_in(top);
        assert!(!top.join("ended").exists());
        let until = Instant::now() + SOON;
        while crate::procid::start_time(pid).is_some() {
            assert!(Instant::now() < until, "process {pid} still runs");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    impl World {
        fn git_that(&mut self, word: &str, body: &str) {
            let top = self.top.display().to_string();
            let body = body.replace("TOP", &top);
            let script = format!(
                "for a in \"$@\"; do\n[ \"$a\" = '{word}' ] && {{\n{body}\n}}\ndone\nexec git \"$@\""
            );
            self.exec.git = program(self, "fake-git", &script).into();
        }

        fn at(&self, name: &str) -> PathBuf {
            self.top.join(name)
        }

        fn touch(&self, name: &str) {
            std::fs::write(self.at(name), "").unwrap();
        }

        fn run_branch_gets(&self, commit: &str, ended: impl Fn() -> bool) -> bool {
            let until = Instant::now() + SAFETY;
            while self.head_of(RUN_BRANCH) != commit && !ended() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
            }
            self.head_of(RUN_BRANCH) == commit
        }
    }

    const BLOCK: &str = "touch 'TOP/blocked'
while [ ! -e 'TOP/go' ]; do sleep 0.02; done";

    const START: &str = "sleep 120 & echo $! > 'TOP/pid.new'; mv 'TOP/pid.new' 'TOP/pid'";

    fn sleep() -> String {
        format!("{START}; wait; touch 'TOP/ended'")
    }

    struct Limit;

    impl Limit {
        fn of(word: &'static str) -> Limit {
            crate::taskledger::git::LIMIT.with(|l| l.set(Some((word, SHORT))));
            Limit
        }
    }

    impl Drop for Limit {
        fn drop(&mut self) {
            crate::taskledger::git::LIMIT.with(|l| l.set(None));
        }
    }

    fn slow_commit(body: &str) -> (World, String) {
        let mut w = world();
        let wt = w.open();
        write(&wt, "a.txt", "a\n");
        w.git_that("commit", body);
        let _limit = Limit::of("commit");
        let v = json!({"verb": "commit", "message": "m", "paths": ["a.txt"]});
        let why = w.refusal(v);
        (w, why)
    }

    #[test]
    fn a_request_with_a_slow_git_ends_inside_the_limit_and_stops_the_git() {
        let (w, why) = slow_commit(&sleep());

        assert!(why.contains("ran past its limit of 5 s"), "{why}");
        assert!(why.contains("git commit "), "{why}");
        assert_stopped_early(&w.top);
        assert_eq!(w.head_of("fleet/r1-T1-feat"), w.head_of(RUN_BRANCH));
    }

    #[test]
    fn a_git_that_ignores_the_first_signal_is_stopped() {
        let (w, why) = slow_commit(&format!("trap '' TERM; {}", sleep()));

        assert!(why.contains("ran past its limit"), "{why}");
        assert!(why.contains("git commit "), "{why}");
        assert_stopped_early(&w.top);
    }

    #[test]
    fn a_process_that_leaves_the_group_of_git_does_not_hold_the_request() {
        let (w, why) = slow_commit(&format!("bash <<'BASH'\nset -m; {START}\nBASH\nexit 0"));

        let pid = pid_in(&w.top);
        let still_runs = crate::procid::start_time(pid).is_some();
        let killed = std::process::Command::new("kill")
            .arg(pid.to_string())
            .status();
        assert!(still_runs && killed.unwrap().success());
        assert!(why.contains("ran past its limit"), "{why}");
        assert!(why.contains("git commit "), "{why}");
    }

    #[test]
    fn a_stopped_git_leaves_no_index_lock() {
        let body = "exec git -c filter.x.clean=\"touch 'TOP/started'; sleep 120\" \"$@\"";
        let mut w = world();
        let wt = w.open();
        write(&wt, ".gitattributes", "*.slow filter=x\n");
        write(&wt, "a.slow", "a\n");
        w.git_that("add", body);
        let limit = Limit::of("add");
        let v = json!({"verb": "commit", "message": "m", "paths": [".gitattributes", "a.slow"]});
        let why = w.refusal(v);
        assert!(why.contains("ran past its limit"), "{why}");
        assert!(w.at("started").exists());
        drop(limit);

        w.exec.git = "git".into();

        w.commit(&wt, "b.txt");
    }

    #[test]
    fn a_slow_push_ends_inside_the_limit_and_keeps_the_land() {
        let mut w = world();
        w.remote();
        let wt = w.open();
        w.git_that("push", &sleep());
        let _limit = Limit::of("push");

        let reply = w.land(&wt);

        assert_eq!(reply.pushed, Some(false));
        let why = reply.push_error.unwrap();
        assert!(why.contains("ran past its limit of 5 s"), "{why}");
        assert_stopped_early(&w.top);
    }

    #[test]
    fn a_push_has_the_long_limit_and_another_git_has_2_minutes() {
        use crate::taskledger::git::limit_of;
        let push = ["push", "origin"];
        assert_eq!(limit_of(&push), crate::vcs::network::PUSH_BOUND);
        assert_eq!(limit_of(&["commit"]), Duration::from_secs(120));
    }

    fn revoked_while_it_waits(revoke: impl FnOnce(&mut World)) -> String {
        let mut w = world();
        let wt = w.open();
        let tested = w.commit(&wt, "a.txt");
        let before = w.head_of(RUN_BRANCH);
        let held = locks::repo_land_lock(&w.exec.evidence_root, &w.root, "a test").unwrap();
        let me = w.me.clone();
        let exec = LedgerExecutor {
            ledger: w.exec.ledger.clone(),
            git: w.exec.git.clone(),
            evidence_root: w.exec.evidence_root.clone(),
            hooks: w.exec.hooks.clone(),
            worktrees: w.exec.worktrees.clone(),
            env: w.exec.env.clone(),
        };
        let asked = std::thread::spawn(move || handle(&advance_line(&tested), &me, &exec));
        if !waits_on(held.path(), || asked.is_finished()) {
            drop(held);
            panic!("the land never waited for the lock: {:?}", asked.join());
        }
        revoke(&mut w);
        drop(held);
        let reply = asked.join().unwrap();
        assert_eq!(w.head_of(RUN_BRANCH), before);
        reply.error.unwrap()
    }

    #[test]
    fn a_task_that_is_cancelled_while_its_land_waits_does_not_land() {
        let why = revoked_while_it_waits(|w| {
            let task = tasks::get(w.store.conn(), &w.task_id()).unwrap();
            w.store
                .immediate(|tx| tasks::cancel(tx, &task, "a test"))
                .unwrap();
        });

        assert!(why.contains("no longer owns"), "{why}");
    }

    #[test]
    fn a_task_that_another_worker_gets_while_its_land_waits_does_not_land() {
        let why = revoked_while_it_waits(|w| {
            let other = add_worker(&mut w.store, &w.run, "opus-2");
            let sql = "UPDATE tasks SET current_worker_id = ?2 WHERE task_id = ?1";
            let args = [w.task_id(), other.worker_id];
            w.store.conn().execute(sql, args).unwrap();
        });

        assert!(why.contains("no longer owns"), "{why}");
    }

    #[test]
    fn a_task_that_is_done_while_its_land_waits_does_not_land() {
        let why = revoked_while_it_waits(|w| {
            let sql = "UPDATE tasks SET status = 'done' WHERE task_id = ?1";
            w.store.conn().execute(sql, [w.task_id()]).unwrap();
        });

        assert!(why.contains("is done"), "{why}");
    }

    #[test]
    fn a_new_attempt_of_the_same_worker_does_not_take_over_a_land_that_waits() {
        let why = revoked_while_it_waits(|w| {
            let sql = "UPDATE tasks SET attempts = attempts + 1 WHERE task_id = ?1";
            w.store.conn().execute(sql, [w.task_id()]).unwrap();
        });

        assert!(why.contains("another attempt"), "{why}");
    }

    #[test]
    fn a_claim_that_ends_during_the_checks_under_the_lock_stops_the_land() {
        let mut w = world();
        let wt = w.open();
        let tested = w.commit(&wt, "a.txt");
        let before = w.head_of(RUN_BRANCH);
        w.git_that("merge-base", BLOCK);
        let (exec, me) = (&w.exec, &w.me);
        let reply = std::thread::scope(|s| {
            let asked = s.spawn(|| handle(&advance_line(&tested), me, exec));
            if !came(&w.at("blocked"), || asked.is_finished()) {
                w.touch("go");
                panic!("blocked never came: {:?}", asked.join());
            }
            let sql = "UPDATE tasks SET current_worker_id = NULL";
            w.store.conn().execute(sql, []).unwrap();
            w.touch("go");
            asked.join().unwrap()
        });

        assert!(reply.error.unwrap().contains("no longer owns"));
        assert_eq!(w.head_of(RUN_BRANCH), before);
    }

    fn second_worker_after(w: &mut World, first: &str) -> (Identity, String) {
        let other = add_worker(&mut w.store, &w.run, "opus-2");
        let v = json!({"verb": "worktree_new", "name": "two", "from": first});
        let wt = PathBuf::from(w.ask_as(&other, v).path.unwrap());
        write(&wt, "b.txt", "b\n");
        let v = json!({"verb": "commit", "message": "m", "paths": ["b.txt"]});
        let commit = w.ask_as(&other, v).commit.unwrap();
        (other, commit)
    }

    fn advance_line(tested: &str) -> Vec<u8> {
        serde_json::to_vec(&json!({"verb": "land_advance", "tested": tested})).unwrap()
    }

    #[test]
    fn a_second_land_is_not_delayed_by_a_slow_push_and_the_remote_gets_the_last_tip() {
        let mut w = world();
        let remote = w.remote();
        let wt = w.open();
        let first = w.commit(&wt, "a.txt");
        let (other, second) = second_worker_after(&mut w, &first);
        w.git_that("push", BLOCK);
        let (exec, me, other) = (&w.exec, &w.me, &other);
        let (a, moved, b) = std::thread::scope(|s| {
            let a = s.spawn(|| handle(&advance_line(&first), me, exec));
            if !came(&w.at("blocked"), || a.is_finished()) {
                w.touch("go");
                panic!("blocked never came: {:?}", a.join());
            }
            let b = s.spawn(|| handle(&advance_line(&second), other, exec));
            let moved = w.run_branch_gets(&second, || b.is_finished());
            w.touch("go");
            (a.join().unwrap(), moved, b.join().unwrap())
        });
        assert!(moved, "the second land waits for the push");

        assert_eq!((a.pushed, a.push_error), (Some(true), None));
        assert_eq!((b.pushed, b.push_error), (Some(true), None));
        let there = w.git.rev(&remote, &format!("refs/heads/{RUN_BRANCH}"));
        assert_eq!(there.unwrap(), second);
    }

    #[test]
    fn a_push_that_loses_to_a_later_land_pushes_the_new_tip() {
        let mut w = world();
        let remote = w.remote();
        let wt = w.open();
        let first = w.commit(&wt, "a.txt");
        let moved = format!(
            "if [ ! -e 'TOP/once' ]; then
touch 'TOP/once'
cd '{root}'
new=$(git commit-tree -p {RUN_BRANCH} -m later '{RUN_BRANCH}^{{tree}}')
git update-ref refs/heads/{RUN_BRANCH} $new
echo rejected >&2
exit 1
fi",
            root = w.root.display()
        );
        w.git_that("push", &moved);

        let reply = w.ok(json!({"verb": "land_advance", "tested": first}));

        assert_eq!((reply.pushed, reply.push_error), (Some(true), None));
        let there = w.git.rev(&remote, &format!("refs/heads/{RUN_BRANCH}"));
        assert_eq!(there.unwrap(), w.head_of(RUN_BRANCH));
        assert_ne!(w.head_of(RUN_BRANCH), first);
    }

    fn shut_down_during(
        w: World,
        line: Vec<u8>,
        ready: impl FnOnce(&Path),
    ) -> (String, tempfile::TempDir) {
        let state = short_tmp();
        let path = socket_path(&state.path().join("state"), "r1").unwrap();
        let server = serve(path.clone(), w.me.clone(), Box::new(w.exec)).unwrap();
        let asked = std::thread::spawn(move || send_line(&path, &line));
        ready(&w.top);
        drop(server);
        (asked.join().unwrap().error.unwrap(), w._tmp)
    }

    #[test]
    fn the_shutdown_stops_a_slow_git_and_returns_in_a_bounded_time() {
        let mut w = world();
        let wt = w.open();
        write(&wt, "a.txt", "a\n");
        w.git_that("commit", &sleep());
        let v = json!({"verb": "commit", "message": "m", "paths": ["a.txt"]});
        let line = serde_json::to_vec(&v).unwrap();

        let (why, top) = shut_down_during(w, line, |top| wait_for(&top.join("pid")));

        assert!(why.contains("the broker stops"), "{why}");
        assert_stopped_early(top.path());
    }

    #[test]
    fn the_shutdown_ends_a_wait_for_the_land_lock() {
        let w = world();
        let wt = w.open();
        let tested = w.commit(&wt, "a.txt");
        let held = locks::repo_land_lock(&w.exec.evidence_root, &w.root, "a test").unwrap();
        let before = w.head_of(RUN_BRANCH);
        let (root, git) = (w.root.clone(), w.git.clone());
        let lock = held.path().to_path_buf();

        let (why, _top) = shut_down_during(w, advance_line(&tested), |_| {
            assert!(
                waits_on(&lock, || false),
                "the land never waited for the lock"
            );
        });

        assert!(why.contains("the broker stops"), "{why}");
        assert_eq!(git.rev(&root, RUN_BRANCH).unwrap(), before);
        drop(held);
    }

    #[test]
    fn a_served_socket_answers_a_valid_and_a_refused_request_of_a_real_ledger() {
        let w = world();
        let state = short_tmp();
        let path = socket_path(&state.path().join("state"), "r1").unwrap();
        let made_at = w.top.join(OUTSIDE).join("T1-feat/README.md");
        let _server = serve(path.clone(), w.me.clone(), Box::new(w.exec)).unwrap();

        let made = send_line(&path, br#"{"verb": "worktree_new", "name": "feat"}"#);
        let refused = send_line(&path, br#"{"verb": "worktree_new", "name": "../x"}"#);

        assert_eq!(made.branch.as_deref(), Some("fleet/r1-T1-feat"), "{made:?}");
        assert!(made_at.is_file());
        assert!(!w.root.join(".worktrees").exists());
        assert!(!refused.ok && refused.error.is_some(), "{refused:?}");
        assert!(!w.root.join("x").exists());
    }

    type Layout = fn(&Path, &Git) -> PathBuf;

    const POINTER_LAYOUTS: [Layout; 2] = [submodule, separate_git_folder];

    const COMMIT: &str = r#"{"verb": "commit", "message": "m", "paths": ["README.md"]}"#;

    fn plain_checkout(top: &Path, git: &Git) -> PathBuf {
        let root = top.join("repo");
        make_repo(git, &root);
        root
    }

    fn with_run_branch(git: &Git, root: PathBuf) -> PathBuf {
        set_identity(git, &root);
        git.run(&root, &["branch", RUN_BRANCH]).unwrap();
        root
    }

    fn submodule(top: &Path, git: &Git) -> PathBuf {
        let (source, outer) = (top.join("source"), top.join("outer"));
        make_repo(git, &source);
        make_repo(git, &outer);
        let source = source.to_string_lossy();
        let allow = "protocol.file.allow=always";
        let args = ["-c", allow, "submodule", "add", "-q", &source, "app"];
        git.run(&outer, &args).unwrap();
        with_run_branch(git, outer.join("app"))
    }

    fn separate_git_folder(top: &Path, git: &Git) -> PathBuf {
        make_repo(git, &top.join("source"));
        let store = format!("--separate-git-dir={}", top.join("store.git").display());
        git.run(top, &["clone", "-q", &store, "source", "separate"])
            .unwrap();
        with_run_branch(git, top.join("separate"))
    }

    struct Forged {
        folder: PathBuf,
        marker: PathBuf,
    }

    impl World {
        fn forged(&self) -> Forged {
            let (folder, marker) = (self.top.join("forged.git"), self.top.join("marker"));
            let source = self.root.to_string_lossy().into_owned();
            let bare = folder.to_string_lossy().into_owned();
            let clone = ["clone", "-q", "--bare", &source, &bare];
            self.git.run(&self.top, &clone).unwrap();
            let monitor = program(self, "monitor", &format!("touch '{}'", marker.display()));
            for (key, value) in [
                ("core.bare", "false"),
                ("core.worktree", &source),
                ("core.fsmonitor", &monitor),
                ("filter.forged.clean", &monitor),
            ] {
                self.git.run(&folder, &["config", key, value]).unwrap();
            }
            Forged { folder, marker }
        }

        fn point_at(&self, work_tree: &Path, folder: &Path) {
            let pointer = format!("gitdir: {}\n", folder.display());
            std::fs::write(work_tree.join(".git"), pointer).unwrap();
        }

        fn record(&self) -> PathBuf {
            self.exec.git_folder_record(&self.root)
        }

        fn git_folder(&self) -> PathBuf {
            crate::taskledger::git::git_folder(&self.root).unwrap()
        }

        fn next_worker(&mut self) -> Identity {
            start_worker(&mut self.store, &self.run, &self.exec, "opus-2")
        }

        fn forget_the_record(&self) {
            std::fs::remove_file(self.record()).unwrap();
        }

        fn new_worktree_of(&self, who: &Identity) -> Reply {
            self.ask_as(who, json!({"verb": "worktree_new", "name": "next"}))
        }

        fn assert_refused_for(&self, who: &Identity, reason: &str) {
            let reply = self.new_worktree_of(who);
            let why = reply.error.unwrap_or_default();
            assert!(why.contains(reason), "{}: {why}", self.root.display());
            assert_eq!(reply.path, None);
        }
    }

    #[test]
    fn a_worker_in_a_submodule_or_with_a_separate_git_folder_commits_and_lands() {
        for layout in POINTER_LAYOUTS {
            let w = world_in(layout);
            let wt = w.open();

            let commit = w.commit(&wt, "a.txt");
            assert_eq!(
                w.ok(json!({"verb": "land_rebase"})).head,
                Some(commit.clone())
            );
            w.ok(json!({"verb": "land_advance", "tested": commit}));
            w.ok(json!({"verb": "worktree_remove"}));

            assert_eq!(w.head_of(RUN_BRANCH), commit);
            assert!(!wt.exists());
        }
    }

    #[test]
    fn a_checkout_whose_git_pointer_changed_after_the_start_is_refused_and_runs_nothing() {
        for layout in POINTER_LAYOUTS {
            let w = world_in(layout);
            let wt = w.open();
            let before = w.head_of(RUN_BRANCH);
            let genuine = w.git_folder();
            let forged = w.forged();
            w.point_at(&w.root, &forged.folder);

            for verb in [COMMIT, r#"{"verb": "land_rebase"}"#] {
                let why = w.refusal(serde_json::from_str(verb).unwrap());
                assert!(why.contains("the recorded git folder"), "{why}");
            }

            assert!(!forged.marker.exists());
            w.point_at(&w.root, &genuine);
            assert_eq!(w.head_of(RUN_BRANCH), before);
            w.commit(&wt, "a.txt");
        }
    }

    #[test]
    fn a_git_folder_put_in_the_place_of_the_pointer_is_refused() {
        for layout in POINTER_LAYOUTS {
            let w = world_in(layout);
            w.open();
            let forged = w.forged();
            std::fs::remove_file(w.root.join(".git")).unwrap();
            std::fs::rename(&forged.folder, w.root.join(".git")).unwrap();

            let why = w.refusal(serde_json::from_str(COMMIT).unwrap());

            assert!(why.contains("the recorded git folder"), "{why}");
            assert!(!forged.marker.exists());
        }
    }

    #[test]
    fn a_forged_pointer_in_a_linked_worktree_of_each_layout_is_refused() {
        for layout in POINTER_LAYOUTS {
            let w = world_in(layout);
            let wt = w.open();
            let forged = w.forged();
            w.point_at(&wt, &forged.folder);

            let why = w.refusal(serde_json::from_str(COMMIT).unwrap());

            assert!(why.contains("does not point at"), "{why}");
            assert!(!forged.marker.exists());
        }
    }

    #[test]
    fn a_later_worker_keeps_the_first_record_and_a_changed_pointer_stays_refused() {
        for layout in POINTER_LAYOUTS {
            let mut w = world_in(layout);
            let first = std::fs::read(w.record()).unwrap();
            w.point_at(&w.root, &w.forged().folder);

            let next = w.next_worker();

            assert_eq!(std::fs::read(w.record()).unwrap(), first);
            w.assert_refused_for(&next, "the recorded git folder");
        }
    }

    #[test]
    fn after_an_earlier_worker_the_first_record_of_a_submodule_is_the_folder_its_super_project_names(
    ) {
        let mut w = world_in(submodule);
        w.forget_the_record();
        let genuine = w.git_folder();
        w.point_at(&w.root, &w.forged().folder);
        let after_a_change = w.next_worker();
        w.assert_refused_for(&after_a_change, "has no record");
        assert!(!w.record().exists());

        w.point_at(&w.root, &genuine);
        let after_the_repair = start_worker(&mut w.store, &w.run, &w.exec, "opus-3");

        assert!(w.new_worktree_of(&after_the_repair).ok);
    }

    #[test]
    fn after_an_earlier_worker_a_separate_git_folder_needs_the_record_of_the_operator() {
        let mut w = world_in(separate_git_folder);
        w.forget_the_record();

        let next = w.next_worker();

        w.assert_refused_for(&next, "has no record");
        w.assert_refused_for(&next, &w.record().to_string_lossy());
        let folder = format!("{}\n", w.git_folder().display());
        std::fs::write(w.record(), folder).unwrap();
        assert!(w.new_worktree_of(&next).ok);
    }

    #[test]
    fn a_worker_of_a_project_around_a_checkout_counts_as_an_earlier_worker_of_it() {
        let w = world();
        let ran = |root: PathBuf| a_worker_ran_around(w.store.conn(), &root).unwrap();

        assert!(ran(w.root.join("inner")));
        assert!(!ran(w.top.join("repo-2")));
        assert!(!ran(w.top.clone()));
    }

    #[test]
    fn a_record_that_is_missing_or_not_a_plain_file_is_refused_in_each_layout() {
        for layout in [plain_checkout, submodule, separate_git_folder] {
            let w = world_in(layout);
            let kept = w.top.join("kept");
            std::fs::rename(w.record(), &kept).unwrap();
            w.assert_refused_for(&w.me, "has no record");

            std::os::unix::fs::symlink(&kept, w.record()).unwrap();
            w.assert_refused_for(&w.me, "is not a plain file");
        }
    }

    #[test]
    fn a_folder_of_records_that_is_a_link_is_refused() {
        let w = world();
        let folder = w.record().parent().unwrap().to_path_buf();
        let moved = w.top.join("moved");
        std::fs::rename(&folder, &moved).unwrap();
        std::os::unix::fs::symlink(&moved, &folder).unwrap();

        w.assert_refused_for(&w.me, "is a link");
        assert!(w.exec.before_the_worker_starts(&w.me).is_err());
    }

    #[test]
    fn a_submodule_whose_git_folder_names_no_work_tree_is_refused() {
        let w = world_in(submodule);
        let unset = ["config", "--unset", "core.worktree"];
        w.git.run(&w.git_folder(), &unset).unwrap();

        w.assert_refused_for(&w.me, "names no work tree");
    }

    #[test]
    fn a_git_folder_that_names_another_work_tree_is_refused() {
        for layout in POINTER_LAYOUTS {
            let w = world_in(layout);
            let other = w.top.join("source");
            let set = ["config", "core.worktree", &other.to_string_lossy()];
            w.git.run(&w.git_folder(), &set).unwrap();

            w.assert_refused_for(&w.me, "names another work tree");
        }
    }

    #[test]
    fn no_sandbox_of_a_harness_can_write_the_records() {
        let state = Path::new("/state/horch");
        let socket = socket_path(state, "r1").unwrap();
        let mut w = world();
        w.exec.hooks = hooks_dir(&socket).unwrap();
        let record = w.record();

        assert!(record.starts_with(socket.parent().unwrap()));
        assert!(!record.starts_with(state));
        let codex = crate::harness::codex::sandbox_args(state, &w.root).join("\n");
        let mut quoted = codex.split('"').skip(1).step_by(2);
        assert!(quoted.any(|path| path == "/state/horch"), "{codex}");
        let opened = quoted.find(|path| path.starts_with('/') && record.starts_with(path));
        assert_eq!(opened, None, "{codex}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::HarnessKind;
    use crate::roster::PermissionMode;
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::fs::{symlink, PermissionsExt};
    use std::os::unix::net::UnixStream;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;

    pub(super) fn short_tmp() -> tempfile::TempDir {
        tempfile::Builder::new()
            .tempdir_in("/tmp")
            .or_else(|_| tempfile::tempdir())
            .unwrap()
    }

    pub(super) fn send_line(path: &Path, line: &[u8]) -> Reply {
        let mut stream = UnixStream::connect(path).unwrap();
        stream.write_all(line).unwrap();
        match stream.write_all(b"\n") {
            Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => {}
            sent => sent.unwrap(),
        }
        let mut reply = String::new();
        BufReader::new(stream).read_line(&mut reply).unwrap();
        serde_json::from_str(&reply).unwrap()
    }

    impl<T: Executor> Executor for Arc<T> {
        fn claim(&self, identity: &Identity) -> Result<Claim> {
            (**self).claim(identity)
        }

        fn run(&self, identity: &Identity, request: &Request, stop: &Stop) -> Result<Reply> {
            (**self).run(identity, request, stop)
        }
    }

    struct Fake {
        claim: Claim,
        ran: Mutex<Vec<Request>>,
        fail: Option<&'static str>,
    }

    impl Executor for Fake {
        fn claim(&self, _identity: &Identity) -> Result<Claim> {
            Ok(self.claim.clone())
        }

        fn run(&self, _identity: &Identity, request: &Request, _stop: &Stop) -> Result<Reply> {
            self.ran.lock().unwrap().push(request.clone());
            match self.fail {
                Some(why) => bail!(why),
                None => Ok(Reply {
                    ok: true,
                    head: Some("abc".into()),
                    ..Reply::default()
                }),
            }
        }
    }

    impl Fake {
        fn ran(&self) -> usize {
            self.ran.lock().unwrap().len()
        }
    }

    fn fake(worktree: &Path) -> Fake {
        Fake {
            claim: Claim {
                owner: Some("w1".into()),
                status: "running".into(),
                worktree: Some(worktree.to_path_buf()),
            },
            ran: Mutex::new(Vec::new()),
            fail: None,
        }
    }

    fn me() -> Identity {
        Identity {
            worker_id: "w1".into(),
        }
    }

    fn ask(exec: &Fake, v: &serde_json::Value) -> Reply {
        handle(&serde_json::to_vec(v).unwrap(), &me(), exec)
    }

    fn refused(v: serde_json::Value, text: &str) {
        let tmp = tempfile::tempdir().unwrap();
        let exec = fake(tmp.path());
        let reply = ask(&exec, &v);
        assert!(!reply.ok, "{v}");
        let error = reply.error.unwrap();
        assert!(error.contains(text), "{v}: {error}");
        assert_eq!(exec.ran(), 0, "{v}: a refused request runs nothing");
    }

    fn commit(paths: &[&str]) -> serde_json::Value {
        serde_json::json!({"verb": "commit", "message": "m", "paths": paths})
    }

    const ID: &str = "0123456789abcdef0123456789abcdef01234567";

    fn every_verb() -> Vec<serde_json::Value> {
        vec![
            serde_json::json!({"verb": "worktree_new", "name": "feat"}),
            serde_json::json!({"verb": "worktree_new", "name": "feat", "from": "main"}),
            serde_json::json!({"verb": "worktree_drop", "name": "feat", "reason": "r", "keep_branch": true}),
            commit(&["a.txt", "dir/b c.txt"]),
            serde_json::json!({"verb": "land_rebase"}),
            serde_json::json!({"verb": "rebase_continue", "paths": ["a.txt"]}),
            serde_json::json!({"verb": "rebase_abort"}),
            serde_json::json!({"verb": "land_advance", "tested": ID}),
            serde_json::json!({"verb": "worktree_remove"}),
            serde_json::json!({"verb": "clean_copy_new", "of": "head"}),
            serde_json::json!({"verb": "clean_copy_new", "of": "own_commits"}),
            serde_json::json!({"verb": "clean_copy_remove"}),
        ]
    }

    fn resume(paths: &[&str]) -> serde_json::Value {
        serde_json::json!({"verb": "rebase_continue", "paths": paths})
    }

    #[test]
    fn rebase_continue_has_the_path_rules_of_commit() {
        refused(resume(&[]), "1 to 1000 paths");
        refused(resume(&vec!["a"; 1001]), "1 to 1000 paths");
        for path in [
            "",
            "..",
            "../x",
            "/etc/passwd",
            "-A",
            ".git/config",
            "a\u{0}",
        ] {
            refused(resume(&["ok.txt", path]), "path");
        }
        let tmp = tempfile::tempdir().unwrap();
        let wt = tmp.path().join("wt");
        std::fs::create_dir(&wt).unwrap();
        symlink(tmp.path(), wt.join("out")).unwrap();
        let exec = fake(&wt);
        assert!(!ask(&exec, &resume(&["out/x"])).ok);
        assert_eq!(exec.ran(), 0);
    }

    #[test]
    fn send_gives_the_reply_of_the_parent() {
        let tmp = short_tmp();
        let path = socket_path(&tmp.path().join("state"), "r1").unwrap();
        let exec = Arc::new(fake(tmp.path()));
        let _server = serve(path.clone(), me(), Box::new(exec.clone())).unwrap();

        let reply = send(&path, &Request::LandRebase {}).unwrap();

        assert_eq!(reply.head.as_deref(), Some("abc"));
        assert_eq!(*exec.ran.lock().unwrap(), [Request::LandRebase {}]);
    }

    #[test]
    fn send_fails_with_the_error_of_the_parent() {
        let tmp = short_tmp();
        let path = socket_path(&tmp.path().join("state"), "r1").unwrap();
        let mut exec = fake(tmp.path());
        exec.fail = Some("the ledger is locked");
        let _server = serve(path.clone(), me(), Box::new(exec)).unwrap();

        let why = send(&path, &Request::LandRebase {}).unwrap_err();

        assert_eq!(why.to_string(), "the ledger is locked");
    }

    #[test]
    fn send_refuses_a_request_over_the_size_limit_and_connects_to_nothing() {
        let request = Request::Commit {
            message: "x".repeat(MAX_REQUEST),
            paths: vec!["a".into()],
        };

        let why = send(Path::new("/nonexistent/r1.sock"), &request).unwrap_err();

        assert!(why.to_string().contains("over 16384 bytes"), "{why}");
        let why = send(Path::new("/nonexistent/r1.sock"), &Request::LandRebase {}).unwrap_err();
        assert!(format!("{why:#}").contains("/nonexistent/r1.sock"));
    }

    #[test]
    fn each_verb_runs_once() {
        let tmp = tempfile::tempdir().unwrap();
        let exec = fake(tmp.path());
        for v in every_verb() {
            let reply = ask(&exec, &v);
            assert!(reply.ok, "{v}: {reply:?}");
        }
        let ran: Vec<_> = exec
            .ran
            .lock()
            .unwrap()
            .iter()
            .map(|r| serde_json::to_value(r).unwrap())
            .collect();
        assert_eq!(ran, every_verb());
    }

    #[test]
    fn a_reply_holds_only_its_own_fields() {
        let tmp = tempfile::tempdir().unwrap();
        let reply = ask(
            &fake(tmp.path()),
            &serde_json::json!({"verb": "land_rebase"}),
        );
        assert_eq!(
            serde_json::to_string(&reply).unwrap(),
            r#"{"ok":true,"head":"abc"}"#
        );
        let more = r#"{"ok":true,"extra":1}"#;
        assert!(serde_json::from_str::<Reply>(more).is_err());
    }

    #[test]
    fn an_oversize_request_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let exec = fake(tmp.path());
        let mut line = br#"{"verb": "land_rebase"}"#.to_vec();
        line.resize(MAX_REQUEST, b' ');
        assert!(handle(&line, &me(), &exec).ok);
        line.push(b' ');

        let reply = handle(&line, &me(), &exec);

        assert!(reply.error.unwrap().contains("over 16384 bytes"));
        assert_eq!(exec.ran(), 1);
    }

    #[test]
    fn a_line_that_is_not_one_json_object_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let exec = fake(tmp.path());
        for line in [
            &b""[..],
            b"land_rebase",
            b"[]",
            b"\xff\xfe",
            br#"{"verb": "land_rebase"} {"verb": "land_rebase"}"#,
            br#"{"verb": "land_rebase", "verb": "worktree_remove"}"#,
        ] {
            let reply = handle(line, &me(), &exec);
            assert!(!reply.ok, "{}", String::from_utf8_lossy(line));
        }
        assert_eq!(exec.ran(), 0);
    }

    #[test]
    fn an_unknown_verb_is_refused() {
        for verb in ["pr", "land", "Commit", "", "worktree-new"] {
            refused(serde_json::json!({"verb": verb}), "not a broker request");
        }
        refused(serde_json::json!({"name": "x"}), "not a broker request");
    }

    #[test]
    fn an_unknown_field_is_refused_for_every_verb() {
        for mut v in every_verb() {
            v["worker_id"] = "w2".into();
            refused(v, "not a broker request");
        }
    }

    #[test]
    fn a_missing_field_or_a_wrong_type_is_refused() {
        for v in [
            serde_json::json!({"verb": "worktree_new"}),
            serde_json::json!({"verb": "worktree_drop", "name": "x", "reason": "r"}),
            serde_json::json!({"verb": "commit", "message": "m"}),
            serde_json::json!({"verb": "commit", "message": "m", "paths": "a"}),
            serde_json::json!({"verb": "land_advance"}),
            serde_json::json!({"verb": "land_advance", "tested": 1}),
        ] {
            refused(v, "not a broker request");
        }
    }

    #[test]
    fn a_name_outside_the_name_rule_is_refused() {
        let long = "x".repeat(61);
        for name in ["", "a/b", "..", "a b", "a\n", "é", long.as_str()] {
            let text = "1 to 60 letters";
            refused(
                serde_json::json!({"verb": "worktree_new", "name": name}),
                text,
            );
            refused(
                serde_json::json!({"verb": "worktree_drop", "name": name, "reason": "r", "keep_branch": false}),
                text,
            );
        }
    }

    #[test]
    fn a_from_that_is_an_option_or_has_a_control_character_is_refused() {
        for from in ["", "-b", "--exec=x", "main\nx", "main\rx", "main\u{0}"] {
            refused(
                serde_json::json!({"verb": "worktree_new", "name": "x", "from": from}),
                "invalid base ref",
            );
        }
    }

    #[test]
    fn a_drop_reason_must_have_text() {
        for reason in ["", "  ", "a\u{0}b"] {
            refused(
                serde_json::json!({"verb": "worktree_drop", "name": "x", "reason": reason, "keep_branch": false}),
                "reason",
            );
        }
    }

    #[test]
    fn a_commit_message_outside_the_message_rule_is_refused() {
        let long = "x".repeat(4097);
        for message in ["", " \n\t", "a\u{0}b", long.as_str()] {
            refused(
                serde_json::json!({"verb": "commit", "message": message, "paths": ["a"]}),
                "message",
            );
        }
        let tmp = tempfile::tempdir().unwrap();
        let exec = fake(tmp.path());
        let v = serde_json::json!({"verb": "commit", "message": "x".repeat(4096), "paths": ["a"]});
        assert!(ask(&exec, &v).ok);
    }

    #[test]
    fn a_commit_takes_1_to_1000_paths() {
        refused(commit(&[]), "1 to 1000 paths");
        refused(commit(&vec!["a"; 1001]), "1 to 1000 paths");
        let tmp = tempfile::tempdir().unwrap();
        assert!(ask(&fake(tmp.path()), &commit(&vec!["a"; 1000])).ok);
    }

    #[test]
    fn a_tested_value_that_is_not_a_full_commit_id_is_refused() {
        let upper = ID.to_uppercase();
        for tested in ["", "HEAD", "--help", &ID[..39], upper.as_str()] {
            refused(
                serde_json::json!({"verb": "land_advance", "tested": tested}),
                "commit id",
            );
        }
    }

    #[test]
    fn a_worker_that_does_not_own_its_task_is_refused() {
        for owner in [None, Some("w2".to_string())] {
            let tmp = tempfile::tempdir().unwrap();
            let mut exec = fake(tmp.path());
            exec.claim.owner = owner;
            for v in every_verb() {
                let reply = ask(&exec, &v);
                assert!(reply.error.unwrap().contains("no longer owns"), "{v}");
            }
            assert_eq!(exec.ran(), 0);
        }
    }

    #[test]
    fn a_task_that_ended_is_refused() {
        for status in ["done", "cancelled", "no such status"] {
            let tmp = tempfile::tempdir().unwrap();
            let mut exec = fake(tmp.path());
            exec.claim.status = status.into();
            for v in every_verb() {
                let reply = ask(&exec, &v);
                assert!(reply.error.unwrap().contains(status), "{v}");
            }
            assert_eq!(exec.ran(), 0);
        }
    }

    #[test]
    fn a_commit_without_a_worktree_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let mut exec = fake(tmp.path());
        exec.claim.worktree = None;

        let reply = ask(&exec, &commit(&["a"]));

        assert!(reply.error.unwrap().contains("no worktree"));
        assert_eq!(exec.ran(), 0);
    }

    #[test]
    fn an_executor_error_reaches_the_client() {
        let tmp = tempfile::tempdir().unwrap();
        let mut exec = fake(tmp.path());
        exec.fail = Some("the ledger is locked");

        let reply = ask(&exec, &serde_json::json!({"verb": "land_rebase"}));

        assert!(!reply.ok);
        assert_eq!(reply.error.as_deref(), Some("the ledger is locked"));
    }

    #[test]
    fn a_path_that_names_a_place_outside_the_worktree_is_refused() {
        for path in [
            "",
            "..",
            "../x",
            "a/../../x",
            "a/..",
            "/etc/passwd",
            "-A",
            "--all",
            "a\u{0}",
        ] {
            refused(commit(&["ok.txt", path]), "path");
        }
    }

    #[test]
    fn a_path_into_a_git_folder_is_refused() {
        for path in [
            ".git",
            ".git/",
            ".git/config",
            "./.git/config",
            ".GIT/config",
            "sub/.git/config",
        ] {
            refused(commit(&[path]), "path");
        }
        let tmp = tempfile::tempdir().unwrap();
        for path in [".gitignore", ".github/x", "a.git", "new/dir/file"] {
            check_path(tmp.path(), path).unwrap();
        }
    }

    #[test]
    fn a_symlink_that_leaves_the_worktree_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let wt = tmp.path().join("wt");
        std::fs::create_dir(&wt).unwrap();
        std::fs::write(tmp.path().join("secret"), "s").unwrap();
        symlink(tmp.path(), wt.join("out")).unwrap();
        symlink("../secret", wt.join("file")).unwrap();
        symlink("../absent", wt.join("dangling")).unwrap();
        symlink("loop", wt.join("loop")).unwrap();
        std::fs::write(wt.join("real"), "r").unwrap();
        symlink("real", wt.join("inside")).unwrap();

        for path in [
            "out",
            "out/secret",
            "out/absent/x",
            "file",
            "dangling",
            "loop",
        ] {
            let exec = fake(&wt);
            let reply = ask(&exec, &commit(&["real", path]));
            assert!(!reply.ok, "{path}");
            assert_eq!(exec.ran(), 0, "{path}");
        }
        assert!(ask(&fake(&wt), &commit(&["real", "inside", "gone/x"])).ok);
    }

    #[test]
    fn the_broker_root_is_a_sibling_of_the_state_root() {
        let path = |state: &str, record: &str| socket_path(Path::new(state), record);
        assert_eq!(
            path("/home/op/.local/state/horch", "r1"),
            Some(PathBuf::from("/home/op/.local/state/horch-broker/r1.sock"))
        );
        assert_eq!(
            path("/scratch/state", "../x"),
            Some(PathBuf::from("/scratch/state-broker/___x.sock"))
        );
        assert_eq!(path("/", "r1"), None);
        assert_eq!(
            hooks_dir(Path::new("/scratch/state-broker/r1.sock")),
            Some(PathBuf::from("/scratch/state-broker/hooks"))
        );
    }

    #[test]
    fn the_worktree_root_of_a_pane_is_a_sibling_of_the_state_root() {
        let root = worktree_root(Path::new("/s/horch-broker/r1.sock"));
        assert_eq!(root, outside_root::of_record(Path::new("/s/horch"), "r1"));
        let other = worktree_root(Path::new("/s/horch-broker/r2.sock"));
        assert!(root.is_some() && other.is_some());
        assert_ne!(root, other);
        assert_eq!(worktree_root(Path::new("/s/horch/r1.sock")), None);
        assert_eq!(worktree_root(Path::new("/s/-broker/r1.sock")), None);
    }

    fn sandboxed_claude() -> Teammate {
        Teammate {
            agent: HarnessKind::Claude,
            sandbox: Some(serde_json::Map::new()),
            ..Teammate::default()
        }
    }

    fn gets_a_broker(teammate: &Teammate, worker_id: Option<&str>) -> bool {
        socket_for(Path::new("/s/horch"), teammate, worker_id, "r1").is_some()
    }

    #[test]
    fn a_broker_needs_a_ledger_worker_a_sandbox_and_full_access() {
        let claude = sandboxed_claude();
        assert_eq!(
            socket_for(Path::new("/s/horch"), &claude, Some("w1"), "r1"),
            Some(PathBuf::from("/s/horch-broker/r1.sock"))
        );
        assert!(!gets_a_broker(&claude, None));
        assert!(!gets_a_broker(&claude, Some("")));
        let mut report = sandboxed_claude();
        report.horch_access = HorchAccess::Report;
        assert!(!gets_a_broker(&report, Some("w1")));
        let mut open = sandboxed_claude();
        open.sandbox = None;
        assert!(!gets_a_broker(&open, Some("w1")));
    }

    #[test]
    fn only_claude_gets_a_broker() {
        let agy = |mode, args: &[&str]| Teammate {
            agent: HarnessKind::Antigravity,
            permission_mode: mode,
            args: args.iter().map(|a| a.to_string()).collect(),
            sandbox: Some(serde_json::Map::new()),
            ..Teammate::default()
        };
        let auto = agy(Some(PermissionMode::Auto), &[]);
        assert!(!gets_a_broker(&auto, Some("w1")));
        assert!(!gets_a_broker(&agy(None, &["--sandbox"]), Some("w1")));
        assert!(!gets_a_broker(&agy(None, &[]), Some("w1")));
        let codex = Teammate {
            agent: HarnessKind::Codex,
            args: vec!["--sandbox".into(), "workspace-write".into()],
            ..Teammate::default()
        };
        assert!(!gets_a_broker(&codex, Some("w1")));
    }

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn the_served_socket_is_private_and_goes_away_with_the_server() {
        let tmp = short_tmp();
        let path = socket_path(&tmp.path().join("state"), "r1").unwrap();
        let root = path.parent().unwrap();
        std::fs::create_dir(root).unwrap();
        std::fs::set_permissions(root, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(&path, "stale").unwrap();

        let server = serve(path.clone(), me(), Box::new(fake(tmp.path()))).unwrap();

        assert_eq!(server.path(), path);
        assert_eq!(mode(root), 0o700);
        assert_eq!(mode(&path), 0o600);
        drop(server);
        assert!(!path.exists());
    }

    #[test]
    fn the_drop_of_a_broker_returns_when_its_socket_file_is_gone() {
        let tmp = short_tmp();
        let path = socket_path(&tmp.path().join("state"), "r1").unwrap();
        let server = serve(path.clone(), me(), Box::new(fake(tmp.path()))).unwrap();
        std::fs::remove_file(&path).unwrap();
        let (done, dropped) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            drop(server);
            let _ = done.send(());
        });
        dropped
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("the drop did not return");
    }

    #[test]
    fn a_broker_socket_path_over_the_limit_is_refused_by_name() {
        let tmp = short_tmp();
        let path = socket_path(&tmp.path().join("s".repeat(100)), "r1").unwrap();
        let err = serve(path.clone(), me(), Box::new(fake(tmp.path()))).err();
        let text = format!("{:#}", err.unwrap());
        assert!(text.contains(&path.display().to_string()), "{text}");
        assert!(text.contains("103 bytes"), "{text}");
    }

    #[test]
    fn a_served_socket_refuses_an_oversize_line_and_runs_nothing() {
        let tmp = short_tmp();
        let path = socket_path(&tmp.path().join("state"), "r1").unwrap();
        let exec = Arc::new(fake(tmp.path()));
        let _server = serve(path.clone(), me(), Box::new(exec.clone())).unwrap();

        let long = " ".repeat(MAX_REQUEST + 1);
        let reply = send_line(&path, long.as_bytes());

        assert!(reply.error.unwrap().contains("over 16384 bytes"));
        assert_eq!(exec.ran(), 0);
        assert!(send_line(&path, br#"{"verb": "land_rebase"}"#).ok);
        assert_eq!(exec.ran(), 1);
    }

    struct Slow {
        busy: AtomicBool,
        overlapped: AtomicBool,
    }

    impl Executor for Slow {
        fn claim(&self, _identity: &Identity) -> Result<Claim> {
            Ok(fake(Path::new("/wt")).claim)
        }

        fn run(&self, _identity: &Identity, _request: &Request, _stop: &Stop) -> Result<Reply> {
            if self.busy.swap(true, Ordering::SeqCst) {
                self.overlapped.store(true, Ordering::SeqCst);
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
            self.busy.store(false, Ordering::SeqCst);
            Ok(Reply::done())
        }
    }

    #[test]
    fn the_server_runs_1_request_at_a_time() {
        let tmp = short_tmp();
        let path = socket_path(&tmp.path().join("state"), "r1").unwrap();
        let exec = Arc::new(Slow {
            busy: AtomicBool::new(false),
            overlapped: AtomicBool::new(false),
        });
        let _server = serve(path.clone(), me(), Box::new(exec.clone())).unwrap();

        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| assert!(send_line(&path, br#"{"verb": "land_rebase"}"#).ok));
            }
        });

        assert!(!exec.overlapped.load(Ordering::SeqCst));
    }
}
