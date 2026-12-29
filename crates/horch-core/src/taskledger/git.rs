use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use horch_marketplace::git::{GitOutput, GitRunner};

use super::store::assert_no_open_write;
use crate::digest::sha256_bytes;
use crate::fsx::{DirLock, DirLockGuard};
use crate::messaging::file_safe;
use crate::runtime::{process, EnvSource};
use crate::vcs::network::{self, STALL_KEYS};

const HARDENED_ENV: [&str; 10] = [
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "XDG_CONFIG_HOME",
    "GNUPGHOME",
    "SSH_AUTH_SOCK",
    "SYSTEMROOT",
    "USERPROFILE",
];

const HARDENED_FIXED_ENV: [(&str, &str); 4] = [
    ("GIT_EDITOR", "true"),
    ("GIT_TERMINAL_PROMPT", "0"),
    ("LC_ALL", "C"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

const HARDENED_CONFIG: [&str; 4] = [
    "core.editor=true",
    "core.fsmonitor=false",
    "protocol.allow=never",
    "submodule.recurse=false",
];

const REPOSITORY_ENV: [(&str, &str); 3] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_SYSTEM", "/dev/null"),
    ("GIT_ATTR_NOSYSTEM", "1"),
];

const REPOSITORY_CONFIG: [&str; 2] = ["core.attributesFile=/dev/null", "maintenance.auto=false"];

const USER_KEYS: &str = r"^((user|author|committer)\.(name|email)|core\.excludesfile)$";

const SUBMODULE_PATHS: [&str; 6] = [
    "config",
    "-z",
    "--file",
    ".gitmodules",
    "--get-regexp",
    r"^submodule\..*\.path$",
];

const PUSH_CONFIG: [&str; 4] = [
    "protocol.ext.allow=never",
    "protocol.file.allow=always",
    "protocol.https.allow=always",
    "protocol.ssh.allow=always",
];

const PUSH: [&str; 6] = [
    "push",
    "--no-verify",
    "--no-signed",
    "--no-follow-tags",
    "--recurse-submodules=no",
    "--",
];

const FETCH: [&str; 4] = ["fetch", "--no-recurse-submodules", "--no-auto-gc", "--"];

const LS_REMOTE: [&str; 2] = ["ls-remote", "--"];

const POINTER_LIMIT: u64 = 4096;

const SUBMODULE_MODE: &str = "160000 ";

const STAGED_DIFF: [&str; 11] = [
    "--literal-pathspecs",
    "diff",
    "--cached",
    "--unified=0",
    "--text",
    "--no-ext-diff",
    "--no-textconv",
    "--no-renames",
    "--no-color",
    "--no-prefix",
    "--",
];

const FILES_OF_OWN_COMMITS: [&str; 8] = [
    "log",
    "--first-parent",
    "--no-merges",
    "--no-show-signature",
    "--no-renames",
    "--name-only",
    "--format=",
    "-z",
];

const IGNORED_FILES: [&str; 6] = [
    "ls-files",
    "--others",
    "--ignored",
    "--exclude-standard",
    "-z",
    "--",
];

const DIFF_HEADER: &str = "diff --git ";

const CONFLICT_START: &str = "+<<<<<<<";

const CONFLICT_END: &str = "+>>>>>>>";

const LOCAL_LIMIT: Duration = Duration::from_secs(2 * 60);

const TERM_WAIT: Duration = Duration::from_secs(2);

const REAP_WAIT: Duration = Duration::from_secs(5);

const POLL: Duration = Duration::from_millis(10);

const COMMIT_LOCK_STALE_AFTER: Duration = Duration::from_secs(30 * 60);

const COMMIT_LOCK_WAIT: Duration = Duration::from_secs(2 * 60);

const STAGED_FILES: [&str; 5] = ["diff", "--cached", "--name-only", "--no-renames", "-z"];

#[cfg(test)]
thread_local! {
    pub(crate) static LIMIT: std::cell::Cell<Option<(&'static str, Duration)>> =
        const { std::cell::Cell::new(None) };
}

pub(crate) fn limit_of(args: &[&str]) -> Duration {
    #[cfg(test)]
    if let Some((_, limit)) = LIMIT
        .with(std::cell::Cell::get)
        .filter(|(word, _)| args.contains(word))
    {
        return limit;
    }
    match args.first() {
        Some(&("push" | "fetch" | "ls-remote")) => network::bound(args),
        _ => LOCAL_LIMIT,
    }
}

pub type Stop = Arc<AtomicBool>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pipe {
    Stdout,
    Stderr,
}

struct Running {
    child: Child,
    closed: mpsc::Receiver<(Pipe, Vec<u8>)>,
    stdout: Option<Vec<u8>>,
    stderr: Option<Vec<u8>>,
}

fn read_to_the_end(
    pipe: Pipe,
    source: Option<impl Read + Send + 'static>,
    closed: &mpsc::Sender<(Pipe, Vec<u8>)>,
) {
    let closed = closed.clone();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut source) = source {
            let _ = source.read_to_end(&mut bytes);
        }
        let _ = closed.send((pipe, bytes));
    });
}

impl Running {
    fn start(mut cmd: Command) -> std::io::Result<Running> {
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
        let mut child = cmd.spawn()?;
        let (sender, closed) = mpsc::channel();
        read_to_the_end(Pipe::Stdout, child.stdout.take(), &sender);
        read_to_the_end(Pipe::Stderr, child.stderr.take(), &sender);
        Ok(Running {
            child,
            closed,
            stdout: None,
            stderr: None,
        })
    }

    fn drained(&mut self) -> bool {
        if self.stdout.is_none() || self.stderr.is_none() {
            match self.closed.recv_timeout(POLL) {
                Ok((Pipe::Stdout, bytes)) => self.stdout = Some(bytes),
                Ok((Pipe::Stderr, bytes)) => self.stderr = Some(bytes),
                Err(_) => {}
            }
        }
        self.stdout.is_some() && self.stderr.is_some()
    }

    fn ended(&mut self) -> std::io::Result<Option<Out>> {
        if !self.drained() {
            return Ok(None);
        }
        let status = process::wait_until(&mut self.child, Instant::now() + POLL, POLL)?;
        Ok(status.map(|status| Out {
            ok: status.success(),
            stdout: text_of(self.stdout.take()),
            stderr: text_of(self.stderr.take()),
        }))
    }

    fn stop(&mut self) {
        terminate_group(&self.child);
        let until = Instant::now() + TERM_WAIT;
        while Instant::now() < until && !self.drained() {}
        process::kill_group(&mut self.child);
        let _ = process::wait_until(&mut self.child, Instant::now() + REAP_WAIT, POLL);
    }
}

fn text_of(bytes: Option<Vec<u8>>) -> String {
    let bytes = bytes.unwrap_or_default();
    String::from_utf8_lossy(&bytes).trim_end().to_string()
}

#[cfg(unix)]
fn terminate_group(child: &Child) {
    // SAFETY: killpg takes plain integers, and the child is not reaped yet.
    unsafe { libc::killpg(child.id() as libc::pid_t, libc::SIGTERM) };
}

#[cfg(not(unix))]
fn terminate_group(_child: &Child) {}

fn bounded(mut cmd: Command, args: &[&str], stop: &AtomicBool) -> Result<Out> {
    assert_no_open_write("git");
    let limit = limit_of(args);
    let name = || format!("git {}", args.join(" "));
    if stop.load(Ordering::SeqCst) {
        bail!("the broker stops, and {} did not run", name());
    }
    cmd.args(args);
    let mut running = Running::start(cmd).with_context(|| format!("running {}", name()))?;
    let end = Instant::now() + limit;
    loop {
        if let Some(out) = running.ended()? {
            return Ok(out);
        }
        let stops = stop.load(Ordering::SeqCst);
        if !stops && Instant::now() < end {
            continue;
        }
        let pid = running.child.id();
        running.stop();
        if stops {
            bail!("the broker stops, and it stopped {} (PID {pid})", name());
        }
        bail!(
            "{} ran past its limit of {} s, and horch stopped it (PID {pid})",
            name(),
            limit.as_secs()
        );
    }
}

#[derive(Debug, Clone)]
pub struct Git {
    runner: GitRunner,
    hardened: Option<Hardened>,
}

#[derive(Debug, Clone)]
struct Hardened {
    given_root: PathBuf,
    root: PathBuf,
    common: PathBuf,
    hooks: PathBuf,
    env: Vec<(&'static str, OsString)>,
    carried: Vec<String>,
    outside: Vec<(PathBuf, PathBuf)>,
    stop: Stop,
}

#[derive(Debug, Clone)]
pub struct Out {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

impl Out {
    fn refused(stderr: String) -> Out {
        Out {
            ok: false,
            stdout: String::new(),
            stderr,
        }
    }

    fn accepted(self, dir: &Path, args: &[&str]) -> Result<String> {
        if !self.ok {
            bail!(
                "git {} failed in {}: {}",
                args.join(" "),
                dir.display(),
                if self.stderr.is_empty() {
                    &self.stdout
                } else {
                    &self.stderr
                }
            );
        }
        Ok(self.stdout)
    }
}

struct Place {
    git_dir: PathBuf,
    work_tree: PathBuf,
}

pub(crate) fn read_pointer(path: &Path) -> Result<String> {
    let meta =
        std::fs::symlink_metadata(path).with_context(|| format!("reading {}", path.display()))?;
    if !meta.is_file() {
        bail!("{} is not a plain file", path.display());
    }
    let mut text = String::new();
    std::fs::File::open(path)?
        .take(POINTER_LIMIT)
        .read_to_string(&mut text)
        .with_context(|| format!("reading {}", path.display()))?;
    Ok(text.trim_end().to_string())
}

pub fn git_folder(root: &Path) -> Result<PathBuf> {
    let real = root
        .canonicalize()
        .with_context(|| format!("resolving {}", root.display()))?;
    let dot = real.join(".git");
    if std::fs::symlink_metadata(&dot).is_ok_and(|m| m.is_dir()) {
        return Ok(dot);
    }
    let text = read_pointer(&dot)?;
    let named = text
        .strip_prefix("gitdir: ")
        .and_then(|target| real.join(target).canonicalize().ok());
    named
        .filter(|folder| folder.is_dir() && !folder.join("commondir").exists())
        .with_context(|| format!("{} is not a main checkout", root.display()))
}

fn names_dot_git_of(pointer: &Path, work_tree: &Path) -> bool {
    pointer.file_name().is_some_and(|n| n == ".git")
        && pointer
            .parent()
            .and_then(|p| p.canonicalize().ok())
            .is_some_and(|p| p == work_tree)
}

fn config_pairs(listed: &str) -> Vec<String> {
    listed
        .split('\0')
        .filter_map(|entry| entry.split_once('\n'))
        .map(|(key, value)| format!("{key}={value}"))
        .collect()
}

pub fn submodule_git_folder(bin: &Path, root: &Path) -> Result<Option<PathBuf>> {
    let around = root.ancestors().skip(1);
    let Some(outer) = around.into_iter().find(|dir| dir.join(".git").exists()) else {
        return Ok(None);
    };
    if !outer.join(".gitmodules").is_file() {
        return Ok(None);
    }
    let Ok(outer_folder) = git_folder(outer) else {
        return Ok(None);
    };
    let is_certain = outer_folder == outer.join(".git")
        || submodule_git_folder(bin, outer)?.as_ref() == Some(&outer_folder);
    if !is_certain {
        return Ok(None);
    }
    let Some(name) = submodule_name(bin, outer, root)? else {
        return Ok(None);
    };
    let modules = outer_folder.join("modules");
    let folder = modules.join(name).canonicalize().ok();
    Ok(folder.filter(|folder| folder.starts_with(&modules)))
}

fn submodule_name(bin: &Path, outer: &Path, root: &Path) -> Result<Option<String>> {
    let listed = Git::new(bin).try_run(outer, &SUBMODULE_PATHS)?;
    if !listed.ok && !listed.stderr.is_empty() {
        bail!("git config failed: {}", listed.stderr);
    }
    let mut entries = listed.stdout.split('\0');
    Ok(entries.find_map(|entry| {
        let (key, path) = entry.split_once('\n')?;
        let name = key.strip_prefix("submodule.")?.strip_suffix(".path")?;
        (outer.join(path) == root).then(|| name.to_string())
    }))
}

impl Hardened {
    fn new(
        bin: &Path,
        root: &Path,
        common: PathBuf,
        hooks: &Path,
        env: &dyn EnvSource,
        stop: Stop,
    ) -> Result<Hardened> {
        let mut made = Hardened::with_the_repository_only(root, common, hooks, env)?;
        made.stop = stop;
        made.require_own_work_tree(bin)?;
        made.carried = made.user_values(bin)?;
        Ok(made)
    }

    fn with_the_repository_only(
        root: &Path,
        common: PathBuf,
        hooks: &Path,
        env: &dyn EnvSource,
    ) -> Result<Hardened> {
        crate::fsx::ensure_private_dir(hooks)?;
        Ok(Hardened {
            given_root: root.to_path_buf(),
            root: root.canonicalize()?,
            common,
            hooks: hooks.to_path_buf(),
            env: HARDENED_ENV
                .iter()
                .filter_map(|k| env.var_os(k).map(|v| (*k, v)))
                .collect(),
            carried: Vec::new(),
            outside: Vec::new(),
            stop: Stop::default(),
        })
    }

    fn main(&self) -> Place {
        Place {
            git_dir: self.common.clone(),
            work_tree: self.root.clone(),
        }
    }

    fn require_own_work_tree(&self, bin: &Path) -> Result<()> {
        if self.common == self.root.join(".git") {
            return Ok(());
        }
        let args = ["config", "--get", "core.worktree"];
        let named = self.spawn(self.command(bin, &self.main())?, &args)?;
        if !named.ok && !named.stderr.is_empty() {
            bail!("git config failed: {}", named.stderr);
        }
        if named.ok {
            let work_tree = self.common.join(&named.stdout).canonicalize().ok();
            if work_tree.as_ref() != Some(&self.root) {
                bail!("{} names another work tree", self.common.display());
            }
        } else if submodule_git_folder(bin, &self.root)?.is_some() {
            bail!(
                "{} is the git folder of a submodule and names no work tree",
                self.common.display()
            );
        }
        Ok(())
    }

    fn user_values(&self, bin: &Path) -> Result<Vec<String>> {
        let args = ["config", "-z", "--get-regexp", USER_KEYS];
        let listed = self.spawn(self.user_command(bin, &self.main())?, &args)?;
        if !listed.ok && !listed.stderr.is_empty() {
            bail!("git config failed: {}", listed.stderr);
        }
        Ok(config_pairs(&listed.stdout))
    }

    fn expected(&self, dir: &Path) -> Option<PathBuf> {
        let project = [&self.given_root, &self.root].map(|given| (given, &self.root));
        let outside = self.outside.iter();
        let outside = outside.map(|(given, real)| [(given, real), (real, real)]);
        project
            .into_iter()
            .chain(outside.flatten())
            .find_map(|(given, real)| Some(real.join(dir.strip_prefix(given).ok()?)))
    }

    fn place(&self, dir: &Path) -> Result<Place> {
        let expected = self
            .expected(dir)
            .with_context(|| format!("{} is outside {}", dir.display(), self.root.display()))?;
        let real = dir
            .canonicalize()
            .with_context(|| format!("resolving {}", dir.display()))?;
        if real != expected {
            bail!("{} goes through a symlink", dir.display());
        }
        let git_dir = if real == self.root {
            self.common.clone()
        } else {
            self.admin(&real)?
        };
        Ok(Place {
            git_dir,
            work_tree: real,
        })
    }

    fn admin(&self, work_tree: &Path) -> Result<PathBuf> {
        let folder = self.common.join("worktrees");
        let mut named = Vec::new();
        for entry in std::fs::read_dir(&folder).into_iter().flatten() {
            let admin = entry?.path();
            let pointer = read_pointer(&admin.join("gitdir")).unwrap_or_default();
            if names_dot_git_of(&admin.join(pointer), work_tree) {
                named.push(admin);
            }
        }
        let [admin] = named.as_slice() else {
            bail!(
                "{} is not a worktree of {}",
                work_tree.display(),
                self.root.display()
            );
        };
        let common = admin.join(read_pointer(&admin.join("commondir"))?);
        if common.canonicalize()? != self.common {
            bail!("{} does not use {}", admin.display(), self.common.display());
        }
        self.require_back_pointer(work_tree, admin)?;
        Ok(admin.clone())
    }

    fn require_back_pointer(&self, work_tree: &Path, admin: &Path) -> Result<()> {
        let dot = work_tree.join(".git");
        let text = read_pointer(&dot)?;
        let target = text
            .strip_prefix("gitdir: ")
            .and_then(|t| work_tree.join(t).canonicalize().ok());
        if target.as_deref() != Some(admin.canonicalize()?.as_path()) {
            bail!("{} does not point at {}", dot.display(), admin.display());
        }
        Ok(())
    }

    fn require_empty_hooks(&self) -> Result<()> {
        let mut entries = std::fs::read_dir(&self.hooks)
            .with_context(|| format!("reading {}", self.hooks.display()))?;
        if entries.next().is_some() {
            bail!("the hooks folder {} is not empty", self.hooks.display());
        }
        Ok(())
    }

    fn command(&self, bin: &Path, place: &Place) -> Result<Command> {
        let mut cmd = self.user_command(bin, place)?;
        cmd.envs(REPOSITORY_ENV);
        let carried = self.carried.iter().map(String::as_str);
        for config in REPOSITORY_CONFIG.into_iter().chain(carried) {
            cmd.arg("-c").arg(config);
        }
        Ok(cmd)
    }

    fn require_own_common_folder(&self) -> Result<()> {
        let named = self.common.join("commondir");
        if std::fs::symlink_metadata(&named).is_ok() {
            bail!(
                "{} names another git folder. Only a linked worktree has this file, so horch runs \
                 no git here until the operator removes it",
                named.display()
            );
        }
        Ok(())
    }

    fn user_command(&self, bin: &Path, place: &Place) -> Result<Command> {
        self.require_empty_hooks()?;
        self.require_own_common_folder()?;
        let mut cmd = Command::new(bin);
        cmd.current_dir(&place.work_tree)
            .env_clear()
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .envs(HARDENED_FIXED_ENV)
            .env("GIT_COMMON_DIR", &self.common);
        cmd.arg(joined("--git-dir=", &place.git_dir))
            .arg(joined("--work-tree=", &place.work_tree))
            .arg("-c")
            .arg(joined("core.hooksPath=", &self.hooks));
        for config in HARDENED_CONFIG {
            cmd.arg("-c").arg(config);
        }
        Ok(cmd)
    }

    fn spawn(&self, cmd: Command, args: &[&str]) -> Result<Out> {
        bounded(cmd, args, &self.stop)
    }

    fn has_submodule(&self, bin: &Path, place: &Place) -> Result<bool> {
        let index = self.spawn(self.command(bin, place)?, &["ls-files", "--stage"])?;
        if !index.ok {
            bail!("git ls-files failed: {}", index.stderr);
        }
        Ok(names_submodule(&index.stdout))
    }

    fn output(&self, bin: &Path, dir: &Path, args: &[&str]) -> Result<Out> {
        let place = self.place(dir)?;
        if place.work_tree != self.root && self.has_submodule(bin, &place)? {
            bail!(
                "{} has a submodule in its index, and the hardened runner refuses submodules",
                dir.display()
            );
        }
        self.spawn(self.command(bin, &place)?, args)
    }

    fn push(&self, bin: &Path, dir: &Path, remote: &str, branch: &str) -> Result<Out> {
        let refs = format!("refs/heads/{branch}:refs/heads/{branch}");
        self.with_remote(bin, dir, &["--push"], remote, &PUSH, &refs)
    }

    fn read_remote(&self, bin: &Path, dir: &Path, args: &[&str]) -> Result<Out> {
        let command: &[&str] = match args.first() {
            Some(&"fetch") => &FETCH,
            Some(&"ls-remote") => &LS_REMOTE,
            _ => &[],
        };
        match args {
            [_, remote, rf] if !command.is_empty() => {
                self.with_remote(bin, dir, &[], remote, command, rf)
            }
            _ => Ok(Out::refused(format!(
                "the hardened runner does not run git {}",
                args.join(" ")
            ))),
        }
    }

    fn with_remote(
        &self,
        bin: &Path,
        dir: &Path,
        direction: &[&str],
        remote: &str,
        command: &[&str],
        refs: &str,
    ) -> Result<Out> {
        let place = self.place(dir)?;
        if remote.is_empty() || remote.starts_with('-') {
            return Ok(Out::refused(format!("{remote:?} is not a remote name")));
        }
        let mut cmd = self.user_command(bin, &place)?;
        let get_url = [&["remote", "get-url"], direction, &[remote]].concat();
        let named = self.spawn(self.user_command(bin, &place)?, &get_url)?;
        if !named.ok {
            return Ok(named);
        }
        let configured = self.spawn(
            self.user_command(bin, &place)?,
            &["config", "--get-regexp", STALL_KEYS],
        )?;
        for config in network::stall_config(&configured.stdout) {
            cmd.arg("-c").arg(config);
        }
        for config in PUSH_CONFIG {
            cmd.arg("-c").arg(config);
        }
        self.spawn(cmd, &[command, &[remote, refs]].concat())
    }

    fn undo_submodules(&self, bin: &Path, dir: &Path) -> Result<()> {
        let place = self.place(dir)?;
        if !self.has_submodule(bin, &place)? {
            return Ok(());
        }
        let undone = self.spawn(self.command(bin, &place)?, &["read-tree", "HEAD"])?;
        if !undone.ok {
            bail!("git read-tree failed: {}", undone.stderr);
        }
        bail!("a path is a nested repository, and the broker commits no submodule")
    }

    fn remove(&self, dir: &Path) -> Result<Out> {
        let place = self.place(dir)?;
        if place.work_tree == self.root {
            bail!("{} is the main checkout", dir.display());
        }
        if place.git_dir.join("locked").exists() {
            return Ok(Out::refused(format!("{} is locked", dir.display())));
        }
        for folder in [&place.work_tree, &place.git_dir] {
            std::fs::remove_dir_all(folder)
                .with_context(|| format!("removing {}", folder.display()))?;
        }
        Ok(Out {
            ok: true,
            stdout: String::new(),
            stderr: String::new(),
        })
    }
}

struct ScratchIndex<'a> {
    hardened: &'a Hardened,
    bin: &'a Path,
    place: Place,
    file: PathBuf,
}

impl ScratchIndex<'_> {
    fn write_tree(&self, head: &str, paths: &[String], allowed_own: &[String]) -> Result<String> {
        self.run(&["read-tree", head])?;
        let mut add = vec!["--literal-pathspecs", "add", "-A", "--"];
        add.extend(paths.iter().map(String::as_str));
        self.run(&add)?;
        if names_submodule(&self.run(&["ls-files", "--stage"])?) {
            bail!("a path is a nested repository, and the broker commits no submodule");
        }
        self.require_owned_changes(head, allowed_own)?;
        self.run(&["write-tree"])
    }

    fn require_owned_changes(&self, head: &str, allowed_own: &[String]) -> Result<()> {
        let mut diff = STAGED_FILES.to_vec();
        diff.extend([head, "--"]);
        let staged = nul_separated(&self.run(&diff)?);
        if staged.is_empty() {
            bail!("the paths have no change to commit");
        }
        if let Some(file) = staged.iter().find(|f| !is_covered(f, allowed_own)) {
            bail!("the commit would hold {file}, which is outside Own");
        }
        Ok(())
    }

    fn run(&self, args: &[&str]) -> Result<String> {
        let mut cmd = self.hardened.command(self.bin, &self.place)?;
        cmd.env("GIT_INDEX_FILE", &self.file);
        let out = self.hardened.spawn(cmd, args)?;
        out.accepted(&self.place.work_tree, args)
    }

    fn remove_files(&self) {
        let _ = std::fs::remove_file(&self.file);
        let _ = std::fs::remove_file(self.file.with_extension("lock"));
    }
}

impl Drop for ScratchIndex<'_> {
    fn drop(&mut self) {
        self.remove_files();
    }
}

fn commit_lock(evidence_root: &Path, dir: &Path) -> Result<DirLockGuard> {
    let work_tree = dir
        .canonicalize()
        .with_context(|| format!("resolving {}", dir.display()))?;
    let key = sha256_bytes(work_tree.to_string_lossy().as_bytes()).hex();
    let name = format!("wt-commit-{}", &key[..16]);
    DirLock::acquire(
        &evidence_root.join("locks"),
        &name,
        COMMIT_LOCK_STALE_AFTER,
        COMMIT_LOCK_WAIT,
    )
    .with_context(|| format!("waiting for another commit in {}", work_tree.display()))
}

pub(crate) fn is_covered(path: &str, own: &[String]) -> bool {
    own.iter().any(|owned| {
        path.strip_prefix(owned.trim_end_matches('/'))
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

fn names_submodule(staged: &str) -> bool {
    staged.lines().any(|l| l.starts_with(SUBMODULE_MODE))
}

fn nul_separated(listed: &str) -> Vec<String> {
    listed
        .split('\0')
        .filter(|f| !f.is_empty())
        .map(str::to_string)
        .collect()
}

fn network_out(ran: Result<GitOutput>) -> Result<Out> {
    let out = match ran {
        Ok(out) => out,
        Err(e) => return Ok(Out::refused(e.downcast::<network::Timeout>()?.to_string())),
    };
    Ok(Out {
        ok: out.status == 0,
        stdout: String::from_utf8_lossy(&out.stdout).trim_end().to_string(),
        stderr: String::from_utf8_lossy(&out.stderr).trim_end().to_string(),
    })
}

fn has_marker(file_diff: &str, marker: &str) -> bool {
    file_diff
        .lines()
        .filter_map(|line| line.strip_prefix(marker))
        .any(|rest| rest.is_empty() || rest.starts_with([' ', '\r']))
}

fn file_with_conflict(diff: &str) -> Option<&str> {
    let left = diff
        .split(&format!("\n{DIFF_HEADER}"))
        .find(|file| has_marker(file, CONFLICT_START) && has_marker(file, CONFLICT_END))?;
    let both_names = left.lines().next()?.trim_start_matches(DIFF_HEADER);
    both_names.get(..both_names.len() / 2)
}

fn joined(flag: &str, path: &Path) -> OsString {
    let mut arg = OsString::from(flag);
    arg.push(path);
    arg
}

impl Git {
    pub fn new(bin: impl Into<PathBuf>) -> Git {
        Git {
            runner: GitRunner::new(bin),
            hardened: None,
        }
    }

    pub(super) fn runner(&self) -> &GitRunner {
        &self.runner
    }

    pub fn hardened(
        bin: impl Into<PathBuf>,
        root: &Path,
        hooks: &Path,
        env: &dyn EnvSource,
        stop: Stop,
    ) -> Result<Git> {
        let folder = git_folder(root)?;
        if folder.parent() != Some(root.canonicalize()?.as_path()) {
            bail!("{} is not a main checkout", root.display());
        }
        Git::hardened_in(bin, root, &folder, hooks, env, stop)
    }

    pub fn hardened_in(
        bin: impl Into<PathBuf>,
        root: &Path,
        recorded: &Path,
        hooks: &Path,
        env: &dyn EnvSource,
        stop: Stop,
    ) -> Result<Git> {
        let common = git_folder(root)?;
        if common != recorded {
            bail!(
                "{} does not use the recorded git folder {}",
                root.display(),
                recorded.display()
            );
        }
        let runner = GitRunner::new(bin);
        let hardened = Hardened::new(runner.bin(), root, common, hooks, env, stop)?;
        Ok(Git {
            runner,
            hardened: Some(hardened),
        })
    }

    pub fn with_outside(mut self, folder: &Path) -> Result<Git> {
        let plain = std::fs::symlink_metadata(folder).is_ok_and(|m| m.is_dir());
        if !plain {
            bail!("{} is not a plain folder", folder.display());
        }
        if let Some(h) = &mut self.hardened {
            h.outside
                .push((folder.to_path_buf(), folder.canonicalize()?));
        }
        Ok(self)
    }

    pub(crate) fn require_running(&self) -> Result<()> {
        let stop = self.hardened.as_ref().map(|h| &h.stop);
        if stop.is_some_and(|s| s.load(Ordering::SeqCst)) {
            bail!("the broker stops");
        }
        Ok(())
    }

    pub fn try_run(&self, dir: &Path, args: &[&str]) -> Result<Out> {
        assert_no_open_write("git");
        debug_assert!(
            !args
                .iter()
                .any(|a| *a == "--force" || *a == "-D" || *a == "-f"),
            "the task ledger never forces git"
        );
        if let Some(h) = &self.hardened {
            return h.output(self.runner.bin(), dir, args);
        }
        let out = self.runner.output(dir, args).with_context(|| {
            format!("running {} {}", self.runner.bin().display(), args.join(" "))
        })?;
        Ok(Out {
            ok: out.status == 0,
            stdout: String::from_utf8_lossy(&out.stdout).trim_end().to_string(),
            stderr: String::from_utf8_lossy(&out.stderr).trim_end().to_string(),
        })
    }

    pub fn try_network(&self, dir: &Path, args: &[&str]) -> Result<Out> {
        assert_no_open_write("git over the network");
        if let Some(h) = &self.hardened {
            return h.read_remote(self.runner.bin(), dir, args);
        }
        network_out(network::output(self.runner.bin(), dir, args))
    }

    pub fn push_branch(&self, root: &Path, remote: &str, branch: &str) -> Result<Out> {
        match &self.hardened {
            Some(h) => h.push(self.runner.bin(), root, remote, branch),
            None => self.try_network(root, &["push", remote, &format!("{branch}:{branch}")]),
        }
    }

    pub fn run(&self, dir: &Path, args: &[&str]) -> Result<String> {
        self.try_run(dir, args)?.accepted(dir, args)
    }

    pub fn commit_paths(&self, dir: &Path, message: &str, paths: &[String]) -> Result<String> {
        self.add(dir, paths)?;
        if let Some(h) = &self.hardened {
            h.undo_submodules(self.runner.bin(), dir)?;
        }
        self.run(dir, &["commit", "--quiet", &format!("--message={message}")])?;
        self.rev(dir, "HEAD")
    }

    pub fn commit_paths_isolated(
        &self,
        dir: &Path,
        evidence_root: &Path,
        worker_id: &str,
        message: &str,
        paths: &[String],
        allowed_own: &[String],
    ) -> Result<String> {
        let _lock = commit_lock(evidence_root, dir)?;
        let index = self.scratch_index(dir, worker_id)?;
        index.remove_files();
        let head = self.rev(dir, "HEAD")?;
        let tree = index.write_tree(&head, paths, allowed_own)?;
        let new = index.run(&["commit-tree", &tree, "-p", &head, "-m", message])?;
        self.stage_as_in(dir, &new, paths)?;
        if let Err(moved) = self.run(dir, &["update-ref", "HEAD", &new, &head]) {
            self.stage_as_in(dir, "HEAD", paths)
                .with_context(|| format!("{moved:#}"))?;
            return Err(moved);
        }
        Ok(new)
    }

    fn scratch_index(&self, dir: &Path, worker_id: &str) -> Result<ScratchIndex<'_>> {
        let hardened = self
            .hardened
            .as_ref()
            .context("an isolated commit needs the hardened git runner")?;
        let name = format!("horch-index-{}", file_safe(worker_id));
        Ok(ScratchIndex {
            hardened,
            bin: self.runner.bin(),
            place: hardened.place(dir)?,
            file: self.git_path(dir, &name)?,
        })
    }

    fn stage_as_in(&self, dir: &Path, commit: &str, paths: &[String]) -> Result<()> {
        let mut reset = vec!["--literal-pathspecs", "reset", "--quiet", commit, "--"];
        reset.extend(paths.iter().map(String::as_str));
        self.run(dir, &reset).map(|_| ())
    }

    pub fn rebasing(&self, dir: &Path) -> Result<Option<String>> {
        let state = self.git_path(dir, "rebase-merge")?;
        if std::fs::symlink_metadata(&state).is_err() {
            return Ok(None);
        }
        let head = read_pointer(&state.join("head-name"))?;
        let branch = head.strip_prefix("refs/heads/").unwrap_or(&head);
        Ok(Some(branch.to_string()))
    }

    pub fn conflicts(&self, dir: &Path) -> Result<Vec<String>> {
        self.listed(dir, &["diff", "--name-only", "--diff-filter=U", "-z"])
    }

    pub fn changed_files_range(&self, dir: &Path, from: &str, to: &str) -> Result<Vec<String>> {
        let range = format!("{from}..{to}");
        let args = ["diff", "--name-only", "--no-renames", "-z", &range, "--"];
        self.listed(dir, &args)
    }

    pub fn changed_files_without_merges(
        &self,
        dir: &Path,
        from: &str,
        to: &str,
    ) -> Result<Vec<String>> {
        let range = format!("{from}..{to}");
        let mut args = FILES_OF_OWN_COMMITS.to_vec();
        args.extend([range.as_str(), "--"]);
        self.listed(dir, &args)
    }

    pub fn ignored_files_under(&self, dir: &Path, folder: &str) -> Result<Vec<String>> {
        let mut args = IGNORED_FILES.to_vec();
        args.push(folder);
        self.listed(dir, &args)
    }

    fn listed(&self, dir: &Path, args: &[&str]) -> Result<Vec<String>> {
        self.run(dir, args).map(|out| nul_separated(&out))
    }

    pub fn stage_resolved(&self, dir: &Path, paths: &[String]) -> Result<()> {
        let index = self.git_path(dir, "index")?;
        let before = std::fs::read(&index)
            .with_context(|| format!("reading the index {}", index.display()))?;
        let staged = self.stage_without_markers(dir, paths);
        if staged.is_err() {
            std::fs::write(&index, before)
                .with_context(|| format!("restoring the index {}", index.display()))?;
        }
        staged
    }

    fn stage_without_markers(&self, dir: &Path, paths: &[String]) -> Result<()> {
        self.add(dir, paths)?;
        let mut diff = STAGED_DIFF.to_vec();
        diff.extend(paths.iter().map(String::as_str));
        let out = self.run(dir, &diff)?;
        if let Some(file) = file_with_conflict(&out) {
            bail!("a conflict marker is left in {file}; remove it, then continue again");
        }
        Ok(())
    }

    fn add(&self, dir: &Path, paths: &[String]) -> Result<()> {
        let mut add = vec!["--literal-pathspecs", "add", "--"];
        add.extend(paths.iter().map(String::as_str));
        self.run(dir, &add).map(|_| ())
    }

    fn git_path(&self, dir: &Path, name: &str) -> Result<PathBuf> {
        let args = ["rev-parse", "--path-format=absolute", "--git-path", name];
        self.run(dir, &args).map(PathBuf::from)
    }

    pub fn remove_worktree(&self, root: &Path, path: &str) -> Result<Out> {
        let Some(h) = &self.hardened else {
            return self.try_run(root, &["worktree", "remove", path]);
        };
        let dir = Path::new(path);
        let dirty = self.dirty(dir)?;
        if let Some(first) = dirty.first() {
            return Ok(Out::refused(format!(
                "{path} has uncommitted or untracked files, e.g. {}",
                first.trim()
            )));
        }
        h.remove(dir)
    }

    pub fn main_root(&self, dir: &Path) -> Option<PathBuf> {
        let common = self.repository_path(dir, "--git-common-dir")?;
        let root = if common.file_name().is_some_and(|n| n == ".git") {
            common.parent()?.to_path_buf()
        } else {
            self.main_root_away_from_its_git_dir(&common, dir)?
        };
        Some(root.canonicalize().unwrap_or(root))
    }

    fn main_root_away_from_its_git_dir(&self, common: &Path, dir: &Path) -> Option<PathBuf> {
        let work_tree = |dir: &Path| self.repository_path(dir, "--show-toplevel");
        if let Some(submodule) = work_tree(common) {
            return Some(submodule);
        }
        if self.is_bare(common) {
            return Some(common.to_path_buf());
        }
        let holder_of_fleet_worktree = dir
            .ancestors()
            .filter(|folder| folder.file_name().is_some_and(|n| n == ".worktrees"))
            .filter_map(Path::parent)
            .find(|folder| self.repository_path(folder, "--git-dir").as_deref() == Some(common));
        work_tree(holder_of_fleet_worktree.unwrap_or(dir))
    }

    fn repository_path(&self, dir: &Path, which: &str) -> Option<PathBuf> {
        self.try_run(dir, &["rev-parse", "--path-format=absolute", which])
            .ok()
            .filter(|o| o.ok && !o.stdout.trim().is_empty())
            .map(|o| PathBuf::from(o.stdout.trim()))
    }

    fn is_bare(&self, git_dir: &Path) -> bool {
        self.try_run(git_dir, &["rev-parse", "--is-bare-repository"])
            .is_ok_and(|o| o.ok && o.stdout.trim() == "true")
    }

    pub fn current_branch(&self, dir: &Path) -> Option<String> {
        self.try_run(dir, &["symbolic-ref", "--quiet", "--short", "HEAD"])
            .ok()
            .filter(|o| o.ok && !o.stdout.is_empty())
            .map(|o| o.stdout)
    }

    pub fn branch_exists(&self, dir: &Path, name: &str) -> bool {
        self.try_run(
            dir,
            &[
                "show-ref",
                "--verify",
                "--quiet",
                &format!("refs/heads/{name}"),
            ],
        )
        .map(|o| o.ok)
        .unwrap_or(false)
    }

    pub fn has_remote(&self, dir: &Path, remote: &str) -> bool {
        self.try_run(dir, &["remote", "get-url", remote])
            .map(|o| o.ok)
            .unwrap_or(false)
    }

    pub fn rev(&self, dir: &Path, rev: &str) -> Result<String> {
        self.run(
            dir,
            &["rev-parse", "--verify", &format!("{rev}^{{commit}}")],
        )
    }

    pub fn tree(&self, dir: &Path) -> Result<String> {
        self.run(dir, &["rev-parse", "--verify", "HEAD^{tree}"])
    }

    pub fn is_ancestor(&self, dir: &Path, ancestor: &str, of: &str) -> bool {
        self.try_run(dir, &["merge-base", "--is-ancestor", ancestor, of])
            .map(|o| o.ok)
            .unwrap_or(false)
    }

    pub fn dirty(&self, dir: &Path) -> Result<Vec<String>> {
        let out = self.run(dir, &["status", "--porcelain", "--untracked-files=all"])?;
        Ok(out
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.to_string())
            .collect())
    }

    pub fn dirty_tracked(&self, dir: &Path) -> Result<Vec<String>> {
        let out = self.run(dir, &["status", "--porcelain", "--untracked-files=no"])?;
        Ok(out
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.to_string())
            .collect())
    }

    pub fn stashes_on(&self, dir: &Path, branch: &str) -> Result<Vec<String>> {
        let out = self.run(dir, &["stash", "list"])?;
        let needle_on = format!("On {branch}:");
        let needle_wip = format!("WIP on {branch}:");
        Ok(out
            .lines()
            .filter(|l| l.contains(&needle_on) || l.contains(&needle_wip))
            .map(|l| l.to_string())
            .collect())
    }

    pub fn commits_missing_from(
        &self,
        dir: &Path,
        branch: &str,
        base: &str,
    ) -> Result<Vec<String>> {
        let out = self.run(dir, &["rev-list", &format!("{base}..{branch}")])?;
        Ok(out.lines().map(|l| l.to_string()).collect())
    }
}

pub fn dir_bytes(path: &Path) -> u64 {
    fn walk(p: &Path) -> u64 {
        let Ok(meta) = std::fs::symlink_metadata(p) else {
            return 0;
        };
        if meta.is_dir() {
            std::fs::read_dir(p)
                .map(|rd| rd.flatten().map(|e| walk(&e.path())).sum())
                .unwrap_or(0)
        } else {
            meta.len()
        }
    }
    assert_no_open_write("the walk of a folder");
    walk(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::MapEnv;
    use std::os::unix::fs::{symlink, PermissionsExt};
    use std::process::Command;

    const CHILD: &str = "BROKER_GIT_CHILD";

    struct World {
        _tmp: tempfile::TempDir,
        top: PathBuf,
        root: PathBuf,
        wt: PathBuf,
        plain: Git,
        hard: Git,
    }

    fn env() -> MapEnv {
        env_of("/nonexistent")
    }

    fn env_of(home: &str) -> MapEnv {
        MapEnv::default()
            .with("PATH", &std::env::var("PATH").unwrap())
            .with("HOME", home)
    }

    fn hardened(root: &Path, top: &Path, env: &dyn EnvSource) -> Result<Git> {
        Git::hardened("git", root, &top.join("hooks"), env, Stop::default())
    }

    fn set_identity(git: &Git, dir: &Path) {
        for (k, v) in [
            ("user.name", "t"),
            ("user.email", "t@example.com"),
            ("commit.gpgsign", "false"),
        ] {
            git.run(dir, &["config", k, v]).unwrap();
        }
    }

    fn world() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path().canonicalize().unwrap();
        let root = top.join("repo");
        let wt = root.join(".worktrees").join("T1-x");
        std::fs::create_dir(&root).unwrap();
        let plain = Git::new("git");
        plain.run(&root, &["init", "-q", "-b", "main"]).unwrap();
        set_identity(&plain, &root);
        std::fs::write(root.join("README.md"), "x\n").unwrap();
        plain.run(&root, &["add", "README.md"]).unwrap();
        plain.run(&root, &["commit", "-q", "-m", "init"]).unwrap();
        let path = wt.to_string_lossy().into_owned();
        plain
            .run(&root, &["worktree", "add", "-q", "-b", "feat", &path])
            .unwrap();
        let hard = hardened(&root, &top, &env()).unwrap();
        World {
            _tmp: tmp,
            top,
            root,
            wt,
            plain,
            hard,
        }
    }

    fn script(path: &Path, marker: &Path) {
        std::fs::write(
            path,
            format!("#!/bin/sh\ntouch '{}'\ncat\n", marker.display()),
        )
        .unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn nested_repo(w: &World, marker: &Path) {
        let sub = w.wt.join("sub");
        std::fs::create_dir(&sub).unwrap();
        let filter = w.top.join("filter");
        script(&filter, marker);
        w.plain.run(&sub, &["init", "-q"]).unwrap();
        set_identity(&w.plain, &sub);
        std::fs::write(sub.join(".gitattributes"), "* filter=evil\n").unwrap();
        std::fs::write(sub.join("f"), "x\n").unwrap();
        w.plain.run(&sub, &["add", "."]).unwrap();
        w.plain.run(&sub, &["commit", "-q", "-m", "s"]).unwrap();
        w.plain
            .run(
                &sub,
                &["config", "filter.evil.clean", &filter.to_string_lossy()],
            )
            .unwrap();
        std::fs::write(sub.join("f"), "longer text\n").unwrap();
        let _ = std::fs::remove_file(marker);
    }

    fn refusal(git: &Git, dir: &Path) -> String {
        format!(
            "{:#}",
            git.run(dir, &["status", "--porcelain"]).unwrap_err()
        )
    }

    struct Home {
        path: PathBuf,
        marker: PathBuf,
        program: String,
        git: Git,
    }

    impl Home {
        fn of(w: &World) -> Home {
            let path = w.top.join("home");
            std::fs::create_dir(&path).unwrap();
            let marker = w.top.join("marker");
            let program = w.top.join("program");
            script(&program, &marker);
            let env = env_of(&path.to_string_lossy());
            Home {
                git: hardened(&w.root, &w.top, &env).unwrap(),
                path,
                marker,
                program: program.to_string_lossy().into_owned(),
            }
        }

        fn set(&self, w: &World, key: &str, value: &str) {
            let file = self.path.join(".gitconfig");
            let args = ["config", "--file", &file.to_string_lossy(), key, value];
            w.plain.run(&w.top, &args).unwrap();
        }

        fn ran(&self) -> bool {
            self.marker.exists()
        }
    }

    fn select(w: &World, attributes: &str) {
        std::fs::write(w.wt.join(".gitattributes"), attributes).unwrap();
        w.plain.run(&w.wt, &["add", ".gitattributes"]).unwrap();
        w.plain.run(&w.wt, &["commit", "-qm", "attr"]).unwrap();
    }

    #[test]
    fn a_filter_of_the_user_does_not_run() {
        let w = world();
        let home = Home::of(&w);
        for key in ["filter.x.clean", "filter.x.smudge", "filter.x.process"] {
            home.set(&w, key, &home.program);
        }
        select(&w, "* filter=x\n");
        std::fs::write(w.wt.join("a.txt"), "a\n").unwrap();
        std::fs::write(w.wt.join("README.md"), "y\n").unwrap();

        home.git.dirty(&w.wt).unwrap();
        home.git
            .commit_paths(&w.wt, "m", &["a.txt".to_string()])
            .unwrap();
        home.git
            .stage_resolved(&w.wt, &["README.md".to_string()])
            .unwrap();
        let path = w.root.join(".worktrees/T2-y");
        let at = path.to_string_lossy();
        let args = ["worktree", "add", "-q", "-b", "y", &at, "feat"];
        home.git.run(&w.root, &args).unwrap();

        assert!(!home.ran());
        assert_eq!(std::fs::read(path.join("a.txt")).unwrap(), b"a\n");
    }

    #[test]
    fn an_attributes_file_of_the_user_selects_no_driver() {
        let w = world();
        let home = Home::of(&w);
        let program = home.program.clone();
        w.plain
            .run(&w.root, &["config", "filter.x.clean", &program])
            .unwrap();
        let folder = home.path.join(".config/git");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("attributes"), "* filter=x\n").unwrap();
        std::fs::write(w.wt.join("a.txt"), "a\n").unwrap();

        home.git
            .commit_paths(&w.wt, "m", &["a.txt".to_string()])
            .unwrap();

        assert!(!home.ran());
    }

    #[test]
    fn a_diff_program_of_the_user_does_not_run() {
        let w = world();
        let home = Home::of(&w);
        for key in ["diff.x.textconv", "diff.x.command", "diff.external"] {
            home.set(&w, key, &home.program);
        }
        select(&w, "* diff=x\n");
        std::fs::write(w.wt.join("README.md"), "y\n").unwrap();

        home.git.run(&w.wt, &["diff"]).unwrap();
        home.git
            .stage_resolved(&w.wt, &["README.md".to_string()])
            .unwrap();

        assert!(!home.ran());
    }

    #[test]
    fn a_merge_driver_of_the_user_does_not_run_in_a_rebase() {
        let w = world();
        let home = Home::of(&w);
        home.set(&w, "merge.x.driver", &home.program);
        home.set(&w, "merge.default", "x");
        select(&w, "* merge=x\n");
        std::fs::write(w.wt.join("README.md"), "theirs\n").unwrap();
        w.plain.run(&w.wt, &["commit", "-qam", "t"]).unwrap();
        std::fs::write(w.root.join("README.md"), "ours\n").unwrap();
        w.plain.run(&w.root, &["commit", "-qam", "o"]).unwrap();

        let out = home.git.try_run(&w.wt, &["rebase", "main"]).unwrap();

        assert!(!out.ok);
        assert_eq!(home.git.conflicts(&w.wt).unwrap(), ["README.md"]);
        assert!(!home.ran());
    }

    #[test]
    fn a_signing_program_of_the_user_does_not_run() {
        let w = world();
        let home = Home::of(&w);
        w.plain
            .run(&w.root, &["config", "--unset", "commit.gpgsign"])
            .unwrap();
        home.set(&w, "commit.gpgsign", "true");
        home.set(&w, "gpg.program", &home.program);
        std::fs::write(w.wt.join("a.txt"), "a\n").unwrap();

        home.git
            .commit_paths(&w.wt, "m", &["a.txt".to_string()])
            .unwrap();

        assert!(!home.ran());
    }

    fn author(w: &World, home: &Home) -> String {
        std::fs::write(w.wt.join("a.txt"), "a\n").unwrap();
        let env = env_of(&home.path.to_string_lossy());
        let git = hardened(&w.root, &w.top, &env).unwrap();
        git.commit_paths(&w.wt, "m", &["a.txt".to_string()])
            .unwrap();
        let format = "--format=%an <%ae> %cn <%ce>";
        git.run(&w.wt, &["log", "-1", format]).unwrap()
    }

    fn unset_identity(w: &World) {
        for key in ["user.name", "user.email"] {
            w.plain.run(&w.root, &["config", "--unset", key]).unwrap();
        }
    }

    #[test]
    fn the_identity_of_the_user_makes_the_commit() {
        let w = world();
        let home = Home::of(&w);
        unset_identity(&w);
        home.set(&w, "user.name", "Ann = B");
        home.set(&w, "user.email", "ann@example.com");

        let by = author(&w, &home);

        assert_eq!(by, "Ann = B <ann@example.com> Ann = B <ann@example.com>");
    }

    #[test]
    fn the_identity_that_the_user_includes_for_the_repository_makes_the_commit() {
        let w = world();
        let home = Home::of(&w);
        unset_identity(&w);
        home.set(&w, "user.name", "Ann");
        home.set(&w, "user.email", "ann@example.com");
        let work = "[user]\n\temail = work@example.com\n[committer]\n\tname = C\n";
        std::fs::write(home.path.join("work"), work).unwrap();
        let only = format!("includeIf.gitdir:{}/.path", w.root.display());
        home.set(&w, &only, "~/work");

        let by = author(&w, &home);

        assert_eq!(by, "Ann <work@example.com> C <work@example.com>");
    }

    #[test]
    fn the_identity_of_the_repository_wins() {
        let w = world();
        let home = Home::of(&w);
        home.set(&w, "user.name", "Ann");
        home.set(&w, "user.email", "ann@example.com");

        let by = author(&w, &home);

        assert_eq!(by, "t <t@example.com> t <t@example.com>");
    }

    #[test]
    fn the_ignore_file_of_the_user_still_hides_files() {
        let w = world();
        let home = Home::of(&w);
        home.set(&w, "core.excludesFile", "~/ignored");
        std::fs::write(home.path.join("ignored"), "*.swp\n").unwrap();
        std::fs::write(w.wt.join("a.swp"), "a\n").unwrap();
        let env = env_of(&home.path.to_string_lossy());
        let git = hardened(&w.root, &w.top, &env).unwrap();

        assert!(git.dirty(&w.wt).unwrap().is_empty());
    }

    #[test]
    fn a_push_uses_the_transport_setup_of_the_user() {
        let w = world();
        let home = Home::of(&w);
        let remote = bare(&w, "remote.git");
        add_remote(&w, "origin", "short:remote.git");
        let long = format!("url.{}/.insteadOf", w.top.display());
        home.set(&w, &long, "short:");

        let out = home.git.push_branch(&w.root, "origin", "feat").unwrap();

        assert!(out.ok, "{}", out.stderr);
        assert_eq!(refs(&w, &remote).lines().count(), 1);
    }

    #[test]
    fn a_pre_commit_hook_leaves_no_marker() {
        let w = world();
        let marker = w.top.join("marker");
        let hooks = w.root.join(".git").join("hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        for hook in ["pre-commit", "post-commit", "commit-msg"] {
            script(&hooks.join(hook), &marker);
        }
        std::fs::write(w.wt.join("a.txt"), "a\n").unwrap();

        let commit = w
            .hard
            .commit_paths(&w.wt, "a change", &["a.txt".to_string()])
            .unwrap();

        assert_eq!(commit, w.plain.rev(&w.root, "feat").unwrap());
        assert!(!marker.exists());
    }

    #[test]
    fn a_hooks_folder_with_a_file_is_refused() {
        let w = world();
        script(&w.top.join("hooks").join("pre-commit"), &w.top.join("m"));

        let why = refusal(&w.hard, &w.wt);

        assert!(why.contains("is not empty"), "{why}");
    }

    #[test]
    fn a_forged_git_file_is_refused_and_runs_nothing() {
        let w = world();
        let marker = w.top.join("marker");
        let monitor = w.top.join("monitor");
        script(&monitor, &marker);
        let forged = w.wt.join("forged");
        std::fs::create_dir(&forged).unwrap();
        w.plain.run(&forged, &["init", "-q"]).unwrap();
        w.plain
            .run(
                &forged,
                &["config", "core.fsmonitor", &monitor.to_string_lossy()],
            )
            .unwrap();
        let pointer = format!("gitdir: {}\n", forged.join(".git").display());
        std::fs::write(w.wt.join(".git"), pointer).unwrap();

        let why = refusal(&w.hard, &w.wt);

        assert!(why.contains("does not point at"), "{why}");
        assert!(!marker.exists());
    }

    #[test]
    fn a_git_file_that_is_a_symlink_is_refused() {
        let w = world();
        let dot = w.wt.join(".git");
        std::fs::rename(&dot, w.top.join("moved")).unwrap();
        symlink(w.top.join("moved"), &dot).unwrap();

        let why = refusal(&w.hard, &w.wt);

        assert!(why.contains("is not a plain file"), "{why}");
    }

    #[test]
    fn a_folder_that_is_not_a_recorded_worktree_is_refused() {
        let w = world();
        let other = w.root.join(".worktrees").join("T2-y");
        std::fs::create_dir(&other).unwrap();
        std::fs::copy(w.wt.join(".git"), other.join(".git")).unwrap();

        let why = refusal(&w.hard, &other);

        assert!(why.contains("is not a worktree of"), "{why}");
        assert!(refusal(&w.hard, &w.top).contains("is outside"));
    }

    #[test]
    fn a_worktree_folder_that_is_a_symlink_is_refused() {
        let w = world();
        let private = w.top.join("private");
        std::fs::rename(&w.wt, &private).unwrap();
        symlink(&private, &w.wt).unwrap();

        let why = refusal(&w.hard, &w.wt);

        assert!(why.contains("goes through a symlink"), "{why}");
    }

    fn outside_worktree(w: &World, name: &str) -> PathBuf {
        let path = w.top.join("outside").join(name);
        w.plain
            .run(
                &w.root,
                &["worktree", "add", "-q", "-b", name, &path.to_string_lossy()],
            )
            .unwrap();
        path
    }

    #[test]
    fn a_worktree_in_the_outside_root_of_the_pane_is_open_and_another_outside_folder_is_not() {
        let w = world();
        let mine = outside_worktree(&w, "mine");
        let folder = w.top.join("outside");
        let git = w.hard.clone().with_outside(&folder).unwrap();

        git.run(&mine, &["status", "--porcelain"]).unwrap();
        git.run(&w.wt, &["status", "--porcelain"]).unwrap();
        assert!(refusal(&w.hard, &mine).contains("is outside"));
        assert!(refusal(&git, &w.top).contains("is outside"));
        assert!(refusal(&git, &folder).contains("is not a worktree of"));
    }

    #[test]
    fn a_symlink_in_the_outside_root_is_refused() {
        let w = world();
        let root = w.top.join("outside");
        outside_worktree(&w, "mine");
        let git = w.hard.clone().with_outside(&root).unwrap();
        for (link, target) in [("to-main", &w.root), ("to-other", &w.wt)] {
            symlink(target, root.join(link)).unwrap();

            let why = refusal(&git, &root.join(link));

            assert!(why.contains("goes through a symlink"), "{why}");
        }
    }

    #[test]
    fn an_outside_root_that_is_a_symlink_is_refused() {
        let w = world();
        let link = w.top.join("link");
        symlink(&w.root, &link).unwrap();

        let made = w.hard.clone().with_outside(&link);

        assert!(made.is_err());
    }

    #[test]
    fn a_main_checkout_without_a_git_folder_is_refused() {
        let w = world();

        let made = hardened(&w.wt, &w.top, &env());

        assert!(made.is_err());
    }

    #[test]
    fn a_nested_repository_is_not_committed_and_runs_nothing() {
        let w = world();
        let marker = w.top.join("marker");
        nested_repo(&w, &marker);

        let refused = w
            .hard
            .commit_paths(&w.wt, "sub", &["sub".to_string()])
            .unwrap_err();

        assert!(format!("{refused:#}").contains("submodule"), "{refused:#}");
        assert!(!marker.exists());
        let staged = w.hard.run(&w.wt, &["ls-files", "--stage"]).unwrap();
        assert!(!staged.contains("160000"), "{staged}");
    }

    #[test]
    fn a_worktree_with_a_submodule_in_its_index_is_refused_and_runs_nothing() {
        let w = world();
        let marker = w.top.join("marker");
        nested_repo(&w, &marker);
        w.plain.run(&w.wt, &["add", "--", "sub"]).unwrap();
        let _ = std::fs::remove_file(&marker);

        let why = refusal(&w.hard, &w.wt);

        assert!(why.contains("submodule"), "{why}");
        assert!(!marker.exists());
    }

    #[test]
    fn a_path_is_never_a_pattern() {
        let w = world();
        std::fs::write(w.wt.join("a.txt"), "a\n").unwrap();

        for pattern in ["*.txt", ":(glob)**", ":/"] {
            let refused = w.hard.commit_paths(&w.wt, "m", &[pattern.to_string()]);
            assert!(refused.is_err(), "{pattern}");
        }
        assert_eq!(w.hard.dirty(&w.wt).unwrap(), ["?? a.txt"]);
    }

    #[test]
    fn a_message_is_never_an_option() {
        let w = world();
        std::fs::write(w.wt.join("a.txt"), "a\n").unwrap();

        w.hard
            .commit_paths(&w.wt, "--amend", &["a.txt".to_string()])
            .unwrap();

        let log = w.plain.run(&w.wt, &["log", "--format=%s"]).unwrap();
        assert_eq!(log, "--amend\ninit");
    }

    #[test]
    fn a_deleted_path_is_committed() {
        let w = world();
        std::fs::remove_file(w.wt.join("README.md")).unwrap();

        w.hard
            .commit_paths(&w.wt, "gone", &["README.md".to_string()])
            .unwrap();

        assert!(w.hard.dirty(&w.wt).unwrap().is_empty());
        assert!(w.root.join("README.md").exists());
    }

    #[test]
    fn a_network_command_other_than_a_read_of_1_ref_is_refused() {
        let w = world();
        for args in [
            &["fetch", "origin"][..],
            &["push", "origin", "feat"],
            &["fetch", "--all", "origin", "feat"],
        ] {
            let out = w.hard.try_network(&w.root, args).unwrap();

            assert!(!out.ok);
            assert!(out.stderr.contains("does not run"), "{}", out.stderr);
        }
    }

    #[test]
    fn a_ref_of_a_named_remote_is_read_and_no_hook_runs() {
        let w = world();
        let remote = bare(&w, "remote.git");
        add_remote(&w, "origin", &remote.to_string_lossy());
        assert!(w.hard.push_branch(&w.root, "origin", "feat").unwrap().ok);
        let tracking = "refs/remotes/origin/feat";
        w.plain
            .run(&w.root, &["update-ref", "-d", tracking])
            .unwrap();
        let marker = w.top.join("marker");
        let hooks = w.root.join(".git/hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        script(&hooks.join("reference-transaction"), &marker);

        let read = |args: &[&str]| w.hard.try_network(&w.root, args).unwrap();
        let listed = read(&["ls-remote", "origin", "refs/heads/feat"]);
        let fetched = read(&["fetch", "origin", "feat"]);

        let head = w.plain.rev(&w.root, "feat").unwrap();
        assert_eq!(listed.stdout, format!("{head}\trefs/heads/feat"));
        assert!(fetched.ok, "{}", fetched.stderr);
        assert_eq!(w.hard.rev(&w.root, tracking).unwrap(), head);
        assert!(!marker.exists());
    }

    #[test]
    fn a_read_goes_only_to_a_remote_that_the_repository_names() {
        let w = world();
        let remote = bare(&w, "remote.git");
        let marker = w.top.join("marker");
        let program = format!("--upload-pack=touch {}", marker.display());
        for name in [&remote.to_string_lossy(), "", "absent", program.as_str()] {
            for command in ["fetch", "ls-remote"] {
                let out = w.hard.try_network(&w.root, &[command, name, "feat"]);
                assert!(!out.unwrap().ok, "{command} {name}");
            }
        }
        assert!(!marker.exists());
    }

    fn bare(w: &World, name: &str) -> PathBuf {
        let path = w.top.join(name);
        w.plain
            .run(&w.top, &["init", "-q", "--bare", name])
            .unwrap();
        path
    }

    fn add_remote(w: &World, name: &str, url: &str) {
        w.plain.run(&w.root, &["remote", "add", name, url]).unwrap();
    }

    fn refs(w: &World, repo: &Path) -> String {
        w.plain.run(repo, &["for-each-ref"]).unwrap()
    }

    #[test]
    fn a_push_moves_1_branch_of_its_remote_and_runs_no_hook() {
        let w = world();
        let remote = bare(&w, "remote.git");
        add_remote(&w, "origin", &remote.to_string_lossy());
        let marker = w.top.join("marker");
        let hooks = w.root.join(".git/hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        script(&hooks.join("pre-push"), &marker);

        let out = w.hard.push_branch(&w.root, "origin", "feat").unwrap();

        assert!(out.ok, "{}", out.stderr);
        let head = w.plain.rev(&w.root, "feat").unwrap();
        assert_eq!(w.plain.rev(&remote, "refs/heads/feat").unwrap(), head);
        assert_eq!(refs(&w, &remote).lines().count(), 1);
        let tracking = w.plain.rev(&w.root, "refs/remotes/origin/feat").unwrap();
        assert_eq!(tracking, head);
        assert!(!marker.exists());
    }

    #[test]
    fn a_push_goes_only_to_a_remote_that_the_repository_names() {
        let w = world();
        let remote = bare(&w, "remote.git");
        let marker = w.top.join("marker");
        let run = format!("touch {}", marker.display());
        for name in [
            String::new(),
            "absent".into(),
            remote.to_string_lossy().into_owned(),
            format!("--receive-pack={run}"),
            format!("ext::{}", run.replace(' ', "% ")),
        ] {
            let pushed = w.hard.push_branch(&w.root, &name, "feat");

            assert!(!pushed.is_ok_and(|o| o.ok), "{name}");
        }
        assert_eq!(refs(&w, &remote), "");
        assert!(!marker.exists());
    }

    #[test]
    fn a_push_to_a_remote_that_runs_a_command_is_refused() {
        let w = world();
        let marker = w.top.join("marker");
        add_remote(&w, "evil", &format!("ext::touch {}", marker.display()));
        w.plain
            .run(&w.root, &["config", "protocol.ext.allow", "always"])
            .unwrap();

        let out = w.hard.push_branch(&w.root, "evil", "feat").unwrap();

        assert!(!out.ok);
        assert!(out.stderr.contains("'ext' not allowed"), "{}", out.stderr);
        assert!(!marker.exists());
    }

    #[test]
    fn a_failed_push_gives_the_text_of_git() {
        let w = world();
        add_remote(&w, "origin", "/nonexistent/remote.git");

        let out = w.hard.push_branch(&w.root, "origin", "feat").unwrap();

        assert!(!out.ok);
        assert!(out.stderr.contains("/nonexistent/remote.git"));
    }

    #[test]
    fn remove_worktree_removes_a_clean_one_and_keeps_a_dirty_one() {
        let w = world();
        let path = w.wt.to_string_lossy().into_owned();
        std::fs::write(w.wt.join("a.txt"), "a\n").unwrap();
        assert!(!w.hard.remove_worktree(&w.root, &path).unwrap().ok);
        assert!(w.wt.join("a.txt").exists());

        std::fs::remove_file(w.wt.join("a.txt")).unwrap();
        assert!(w.hard.remove_worktree(&w.root, &path).unwrap().ok);

        assert!(!w.wt.exists());
        let list = w.plain.run(&w.root, &["worktree", "list"]).unwrap();
        assert_eq!(list.lines().count(), 1, "{list}");
        w.plain.run(&w.root, &["branch", "-d", "feat"]).unwrap();
    }

    #[test]
    fn remove_worktree_keeps_a_locked_one() {
        let w = world();
        let path = w.wt.to_string_lossy().into_owned();
        w.plain.run(&w.root, &["worktree", "lock", &path]).unwrap();

        assert!(!w.hard.remove_worktree(&w.root, &path).unwrap().ok);

        assert!(w.wt.exists());
    }

    #[test]
    fn a_git_dir_in_the_callers_environment_is_ignored() {
        let w = world();
        let decoy = w.top.join("decoy.git");
        w.plain
            .run(&w.top, &["init", "-q", "--bare", "decoy.git"])
            .unwrap();
        let out = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "taskledger::git::tests::child_reads_the_worktree_head",
                "--ignored",
                "--test-threads=1",
            ])
            .env(CHILD, &w.top)
            .env("GIT_DIR", &decoy)
            .env("GIT_COMMON_DIR", &decoy)
            .env("GIT_EXEC_PATH", &decoy)
            .env("GIT_AUTHOR_NAME", "forged")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains("1 passed"), "{stdout}");
    }

    #[test]
    #[ignore = "a child of a_git_dir_in_the_callers_environment_is_ignored"]
    fn child_reads_the_worktree_head() {
        let top = PathBuf::from(std::env::var_os(CHILD).unwrap());
        let root = top.join("repo");
        let wt = root.join(".worktrees").join("T1-x");
        let process = crate::runtime::ProcessEnv;
        let hard = hardened(&root, &top, &process).unwrap();
        std::fs::write(wt.join("a.txt"), "a\n").unwrap();
        hard.commit_paths(&wt, "m", &["a.txt".to_string()]).unwrap();
        assert_eq!(hard.current_branch(&wt).as_deref(), Some("feat"));
        let author = hard.run(&wt, &["log", "-1", "--format=%an"]).unwrap();
        assert_eq!(author, "t");
    }

    fn add_worktree(git: &Git, checkout: &Path, path: &Path) {
        let path = path.to_str().unwrap();
        let args = ["worktree", "add", "-q", "--detach", path];
        git.run(checkout, &args).unwrap();
    }

    fn submodule(w: &World) -> PathBuf {
        let outer = w.top.join("outer");
        std::fs::create_dir(&outer).unwrap();
        w.plain.run(&outer, &["init", "-q"]).unwrap();
        let from = w.root.to_str().unwrap();
        let allow = "protocol.file.allow=always";
        let args = ["-c", allow, "submodule", "add", "-q", from, "app"];
        w.plain.run(&outer, &args).unwrap();
        outer.join("app")
    }

    fn separate_git_dir(w: &World) -> PathBuf {
        let store = format!("--separate-git-dir={}", w.top.join("store.git").display());
        let args = ["clone", "-q", &store, "repo", "separate"];
        w.plain.run(&w.top, &args).unwrap();
        w.top.join("separate")
    }

    #[test]
    fn the_main_root_of_a_linked_worktree_is_the_main_checkout() {
        let w = world();
        assert_eq!(w.plain.main_root(&w.wt), Some(w.root));
    }

    #[test]
    fn the_main_root_of_a_submodule_is_its_work_tree() {
        let w = world();
        let app = submodule(&w);
        let linked = w.top.join("linked");
        add_worktree(&w.plain, &app, &linked);
        assert_eq!(w.plain.main_root(&app), Some(app.clone()));
        assert_eq!(w.plain.main_root(&linked), Some(app));
    }

    #[test]
    fn the_main_root_with_a_separate_git_dir_is_the_checkout() {
        let w = world();
        let checkout = separate_git_dir(&w);
        let fleet = checkout.join(".worktrees").join("T1-y");
        add_worktree(&w.plain, &checkout, &fleet);
        assert_eq!(w.plain.main_root(&checkout), Some(checkout.clone()));
        assert_eq!(w.plain.main_root(&fleet), Some(checkout));
    }

    #[test]
    fn an_outside_worktree_of_a_separate_git_dir_is_its_own_main_root() {
        let w = world();
        let linked = w.top.join("linked");
        add_worktree(&w.plain, &separate_git_dir(&w), &linked);
        assert_eq!(w.plain.main_root(&linked), Some(linked));
    }

    #[test]
    fn the_main_root_of_a_bare_repository_is_its_folder() {
        let w = world();
        let args = ["clone", "-q", "--bare", "repo", "bare.git"];
        w.plain.run(&w.top, &args).unwrap();
        let bare = w.top.join("bare.git");
        let linked = w.top.join("linked");
        add_worktree(&w.plain, &bare, &linked);
        assert_eq!(w.plain.main_root(&bare), Some(bare.clone()));
        assert_eq!(w.plain.main_root(&linked), Some(bare));
    }

    const POINTER_LAYOUTS: [fn(&World) -> PathBuf; 2] = [submodule, separate_git_dir];

    fn hardened_in(w: &World, root: &Path, recorded: &Path) -> Result<Git> {
        let hooks = w.top.join("hooks");
        Git::hardened_in("git", root, recorded, &hooks, &env(), Stop::default())
    }

    fn point_at(work_tree: &Path, folder: &Path) {
        let pointer = format!("gitdir: {}\n", folder.display());
        std::fs::write(work_tree.join(".git"), pointer).unwrap();
    }

    fn nested_submodule(w: &World, app: &Path) -> PathBuf {
        let from = w.root.to_str().unwrap();
        let allow = "protocol.file.allow=always";
        let args = ["-c", allow, "submodule", "add", "-q", from, "lib"];
        w.plain.run(app, &args).unwrap();
        app.join("lib")
    }

    #[test]
    fn a_pointer_without_a_recorded_git_folder_is_refused() {
        let w = world();
        for layout in POINTER_LAYOUTS {
            let made = hardened(&layout(&w), &w.top, &env());

            let why = made.err().unwrap().to_string();
            assert!(why.contains("is not a main checkout"), "{why}");
        }
    }

    #[test]
    fn a_linked_worktree_is_not_a_main_checkout_with_a_recorded_git_folder() {
        let w = world();
        let own = w.root.join(".git").join("worktrees").join("T1-x");

        let made = hardened_in(&w, &w.wt, &own);

        let why = made.err().unwrap().to_string();
        assert!(why.contains("is not a main checkout"), "{why}");
    }

    #[test]
    fn a_checkout_with_its_recorded_git_folder_and_its_linked_worktree_are_open() {
        let w = world();
        for layout in POINTER_LAYOUTS {
            let checkout = layout(&w);
            let linked = checkout.join(".worktrees").join("T1-y");
            add_worktree(&w.plain, &checkout, &linked);
            let git = hardened_in(&w, &checkout, &git_folder(&checkout).unwrap()).unwrap();

            for dir in [&checkout, &linked] {
                let top = git.run(dir, &["rev-parse", "--show-toplevel"]).unwrap();
                assert_eq!(Path::new(&top), dir);
            }
        }
    }

    #[test]
    fn a_checkout_and_its_linked_worktree_use_only_the_recorded_git_folder() {
        let w = world();
        for checkout in [submodule(&w), separate_git_dir(&w), w.root.clone()] {
            set_identity(&w.plain, &checkout);
            let linked = checkout.join(".worktrees").join("T1-y");
            add_worktree(&w.plain, &checkout, &linked);
            let folder = git_folder(&checkout).unwrap();
            let git = hardened_in(&w, &checkout, &folder).unwrap();
            std::fs::write(checkout.join("new.txt"), "new\n").unwrap();
            git.commit_paths(&checkout, "m", &["new.txt".to_string()])
                .unwrap();
            let hard = git.hardened.as_ref().unwrap();
            for dir in [&checkout, &linked] {
                let place = hard.place(dir).unwrap();
                let command = hard.command(Path::new("git"), &place).unwrap();
                let named = command.get_envs().find(|(key, _)| *key == "GIT_COMMON_DIR");
                assert_eq!(named.unwrap().1, Some(folder.as_os_str()));
            }

            std::fs::write(folder.join("commondir"), ".\n").unwrap();
            for dir in [&checkout, &linked] {
                let why = refusal(&git, dir);
                assert!(why.contains("names another git folder"), "{why}");
            }
        }
    }

    #[test]
    fn a_forged_pointer_in_a_checkout_or_in_its_linked_worktree_is_refused() {
        let w = world();
        for layout in POINTER_LAYOUTS {
            let checkout = layout(&w);
            let linked = checkout.join(".worktrees").join("T1-y");
            add_worktree(&w.plain, &checkout, &linked);
            let recorded = git_folder(&checkout).unwrap();
            let git = hardened_in(&w, &checkout, &recorded).unwrap();

            point_at(&linked, &w.root.join(".git"));
            let why = refusal(&git, &linked);
            assert!(why.contains("does not point at"), "{why}");

            point_at(&checkout, &w.root.join(".git"));
            let made = hardened_in(&w, &checkout, &recorded);
            let why = made.err().unwrap().to_string();
            assert!(why.contains("the recorded git folder"), "{why}");
        }
    }

    #[test]
    fn the_super_project_names_the_git_folder_of_a_submodule_and_of_a_nested_one() {
        let w = world();
        let app = submodule(&w);
        let lib = nested_submodule(&w, &app);
        let named = |root: &Path| submodule_git_folder(Path::new("git"), root).unwrap();

        let modules = w.top.join("outer").join(".git").join("modules");
        assert_eq!(named(&app), Some(modules.join("app")));
        assert_eq!(named(&lib), Some(modules.join("app/modules/lib")));
        assert_eq!(named(&separate_git_dir(&w)), None);
    }

    #[test]
    fn a_submodule_name_that_leaves_the_folder_of_the_submodules_names_no_git_folder() {
        let w = world();
        let app = submodule(&w);
        let listed = "[submodule \"../../../repo/.git\"]\n\tpath = app\n";
        std::fs::write(w.top.join("outer").join(".gitmodules"), listed).unwrap();

        let named = submodule_git_folder(Path::new("git"), &app).unwrap();

        assert_eq!(named, None);
    }

    #[test]
    fn a_super_project_whose_own_pointer_changed_names_no_git_folder() {
        let w = world();
        let app = submodule(&w);
        let lib = nested_submodule(&w, &app);
        let forged = w.top.join("forged.git");
        std::fs::create_dir_all(forged.join("modules").join("lib")).unwrap();
        point_at(&app, &forged);

        let named = submodule_git_folder(Path::new("git"), &lib).unwrap();

        assert_eq!(named, None);
    }
}
