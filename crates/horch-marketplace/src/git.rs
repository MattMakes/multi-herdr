use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const FORBIDDEN_ENV: [&str; 1] = ["ANTHROPIC_API_KEY"];

pub const REPO_ENV: [&str; 18] = [
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_CEILING_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_CONFIG",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_PARAMETERS",
    "GIT_DIR",
    "GIT_GRAFT_FILE",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_INTERNAL_SUPER_PREFIX",
    "GIT_NAMESPACE",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_OBJECT_DIRECTORY",
    "GIT_PREFIX",
    "GIT_REPLACE_REF_BASE",
    "GIT_SHALLOW_FILE",
    "GIT_WORK_TREE",
];

const REPO_ENV_NUMBERED: [&str; 2] = ["GIT_CONFIG_KEY_", "GIT_CONFIG_VALUE_"];

pub fn scrub_repo_env(cmd: &mut Command) {
    for k in REPO_ENV {
        cmd.env_remove(k);
    }
    let numbered: Vec<OsString> = std::env::vars_os()
        .map(|(k, _)| k)
        .chain(cmd.get_envs().map(|(k, _)| k.to_os_string()))
        .filter(|k| {
            k.to_str()
                .is_some_and(|k| REPO_ENV_NUMBERED.iter().any(|p| k.starts_with(p)))
        })
        .collect();
    for k in numbered {
        cmd.env_remove(k);
    }
}

const FIXED_ENV: [(&str, &str); 3] = [
    ("GIT_TERMINAL_PROMPT", "0"),
    ("LC_ALL", "C"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

const FIXED_CONFIG: [(&str, &str); 6] = [
    ("core.hooksPath", "/dev/null"),
    ("core.fsmonitor", "false"),
    ("maintenance.auto", "false"),
    ("gc.auto", "0"),
    ("protocol.ext.allow", "never"),
    ("submodule.recurse", "false"),
];

const COMMANDS_THAT_READ_NESTED_REPOSITORIES: [&str; 4] = ["status", "diff", "add", "commit"];

const COMMANDS_THAT_WRITE_FILES: [&str; 7] = [
    "checkout",
    "checkout-index",
    "cherry-pick",
    "merge",
    "rebase",
    "reset",
    "switch",
];

const GIT_LFS_LINES: [(&str, &str); 5] = [
    ("filter.lfs.clean", "git-lfs clean -- %f"),
    ("filter.lfs.smudge", "git-lfs smudge -- %f"),
    ("filter.lfs.smudge", "git-lfs smudge --skip -- %f"),
    ("filter.lfs.process", "git-lfs filter-process"),
    ("filter.lfs.process", "git-lfs filter-process --skip"),
];

const TEXT_MERGE: &str = "git merge-file --marker-size=%L -L ours -L base -L theirs %A %O %B";

const NO_OUTPUT: &str = "true";

const GIT_PROXY: &str = "GIT_PROXY_COMMAND";

pub type ConfigPair = (String, String);

struct ProgramKey {
    group: String,
    without_the_repository: ConfigPair,
}

fn program_key(key: &str) -> Option<ProgramKey> {
    let (section, rest) = key.split_once('.')?;
    let (subsection, name) = match rest.rsplit_once('.') {
        Some((subsection, name)) => (Some(subsection), name),
        None => (None, rest),
    };
    let program = |group: &str, key: &str, value: &str| {
        Some(ProgramKey {
            group: group.to_owned(),
            without_the_repository: (key.to_owned(), value.to_owned()),
        })
    };
    let same_key = |value: &str| program(key, key, value);
    match (section, subsection, name) {
        ("core", None, "sshcommand") => same_key("ssh"),
        ("core", None, "askpass") => same_key(""),
        ("core", None, "alternaterefscommand") => same_key(NO_OUTPUT),
        ("core" | "sequence", None, "editor") => same_key(NO_OUTPUT),
        ("credential", _, "helper") => program("credential", "credential.helper", ""),
        ("filter", Some(_), "clean" | "smudge" | "process") => same_key(""),
        ("merge", Some(_), "driver") => same_key(TEXT_MERGE),
        ("gpg", Some("x509"), "program") => same_key("gpgsm"),
        ("gpg", Some("ssh"), "program") => same_key("ssh-keygen"),
        ("gpg", Some("ssh"), "defaultkeycommand") => same_key(NO_OUTPUT),
        ("gpg", _, "program") => program("gpg", key, "gpg"),
        ("hook", Some(hook), "command" | "event") => {
            program(&format!("hook.{hook}"), &format!("hook.{hook}.event"), "")
        }
        ("lfs", _, "standalonetransferagent") => same_key(""),
        ("lfs", Some(part), "path") if part.starts_with("customtransfer.") => same_key(""),
        ("lfs", Some(part), "clean" | "smudge") if part.starts_with("extension.") => same_key(""),
        _ => None,
    }
}

fn filter_name(key: &str) -> Option<&str> {
    let (name, part) = key.strip_prefix("filter.")?.rsplit_once('.')?;
    matches!(part, "clean" | "smudge" | "process").then_some(name)
}

fn first_value_wins(key: &str) -> Option<FirstValueWins> {
    match key.rsplit_once('.')? {
        ("core", "gitproxy") => Some(FirstValueWins::GitProxy),
        (remote, "uploadpack") if remote.starts_with("remote.") => Some(FirstValueWins::UploadPack),
        (remote, "receivepack") if remote.starts_with("remote.") => {
            Some(FirstValueWins::ReceivePack)
        }
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FirstValueWins {
    GitProxy,
    UploadPack,
    ReceivePack,
}

#[derive(Default)]
struct Overrides {
    pairs: Vec<ConfigPair>,
    not_overridable: Vec<FirstValueWins>,
    stopped_filters: BTreeSet<String>,
}

impl Overrides {
    fn add(&mut self, more: Overrides) {
        self.pairs.extend(more.pairs);
        self.not_overridable.extend(more.not_overridable);
        self.stopped_filters.extend(more.stopped_filters);
    }

    fn has(&self, setting: FirstValueWins) -> bool {
        self.not_overridable.contains(&setting)
    }

    fn apply(&self, command: &mut Command) {
        if self.has(FirstValueWins::GitProxy) && std::env::var_os(GIT_PROXY).is_none() {
            command.env(GIT_PROXY, "");
        }
        if self.has(FirstValueWins::UploadPack) {
            command.env("GIT_NO_LAZY_FETCH", "1");
        }
        if !self.pairs.is_empty() {
            command.env("GIT_CONFIG_COUNT", self.pairs.len().to_string());
        }
        for (n, (key, value)) in self.pairs.iter().enumerate() {
            command.env(format!("GIT_CONFIG_KEY_{n}"), key);
            command.env(format!("GIT_CONFIG_VALUE_{n}"), value);
        }
    }
}

struct ConfigEntry {
    from_the_operator: bool,
    key: String,
    value: String,
}

fn config_entries(listed: &[u8]) -> Vec<ConfigEntry> {
    let listed = String::from_utf8_lossy(listed);
    let mut fields = listed.split('\0');
    let mut entries = Vec::new();
    while let (Some(scope), Some(entry)) = (fields.next(), fields.next()) {
        if scope == "command" {
            continue;
        }
        let (key, value) = entry.split_once('\n').unwrap_or((entry, ""));
        entries.push(ConfigEntry {
            from_the_operator: matches!(scope, "global" | "system"),
            key: key.to_owned(),
            value: value.to_owned(),
        });
    }
    entries
}

impl ConfigEntry {
    fn is_accepted_from_a_repository(&self) -> bool {
        let is_no_filter = self.value.is_empty() && filter_name(&self.key).is_some();
        is_no_filter || GIT_LFS_LINES.contains(&(&self.key, &self.value))
    }
}

fn overrides(entries: &[ConfigEntry]) -> Result<Overrides, GitError> {
    let (operator, repository): (Vec<_>, Vec<_>) =
        entries.iter().partition(|e| e.from_the_operator);
    let mut groups = BTreeSet::new();
    let mut found = Overrides::default();
    for entry in repository {
        found.not_overridable.extend(first_value_wins(&entry.key));
        if entry.is_accepted_from_a_repository() {
            continue;
        }
        if let Some(program) = program_key(&entry.key) {
            require_text(&entry.key)?;
            groups.insert(program.group);
            found.pairs.push(program.without_the_repository);
            let stopped =
                filter_name(&entry.key).filter(|_| !operator.iter().any(|o| o.key == entry.key));
            found.stopped_filters.extend(stopped.map(str::to_owned));
        }
    }
    for entry in operator {
        if program_key(&entry.key).is_some_and(|k| groups.contains(&k.group)) {
            found.pairs.push((entry.key.clone(), entry.value.clone()));
        }
    }
    for name in &found.stopped_filters {
        let stop = (format!("filter.{name}.required"), "true".to_owned());
        found.pairs.push(stop);
    }
    Ok(found)
}

fn fixed_pairs() -> Vec<ConfigPair> {
    let owned = |(key, value): (&str, &str)| (key.to_owned(), value.to_owned());
    FIXED_CONFIG.map(owned).to_vec()
}

fn require_text(name: &str) -> Result<(), GitError> {
    if name.contains(char::REPLACEMENT_CHARACTER) {
        return Err(GitError::NotUtf8 {
            name: name.to_owned(),
        });
    }
    Ok(())
}

fn submodule_paths(index: &str) -> impl Iterator<Item = &str> {
    index
        .split('\0')
        .filter_map(|entry| entry.strip_prefix(SUBMODULE_MODE)?.split_once('\t'))
        .map(|(_, path)| path)
}

fn local_path(url: &str) -> Option<&str> {
    if let Some(path) = url.strip_prefix("file://") {
        return Some(path);
    }
    let before_colon = url.split(':').next().unwrap_or(url);
    (before_colon.len() == url.len() || before_colon.contains('/')).then_some(url)
}

fn git_dir_of_local_remote(dir: &Path, path: &str) -> Option<PathBuf> {
    if path.contains('%') || path.starts_with('~') {
        return None;
    }
    let path = path.trim_end_matches('/');
    ["/.git", "", ".git/.git", ".git"]
        .into_iter()
        .map(|suffix| dir.join(format!("{path}{suffix}")))
        .find(|candidate| candidate.is_file() || candidate.join("HEAD").is_file())
}

fn first_hook(folder: &Path) -> Option<PathBuf> {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|hook| hook.path())
        .filter(|hook| hook.extension().is_none_or(|e| e != "sample"))
        .min()
}

fn receive_pack_with(pairs: &[ConfigPair]) -> String {
    let quoted = |text: &str| format!("'{}'", text.replace('\'', r"'\''"));
    let mut command = format!("GIT_CONFIG_COUNT={}", pairs.len());
    for (n, (key, value)) in pairs.iter().enumerate() {
        command += &format!(
            " GIT_CONFIG_KEY_{n}={} GIT_CONFIG_VALUE_{n}={}",
            quoted(key),
            quoted(value)
        );
    }
    command + " git receive-pack"
}

fn subcommand_at(args: &[String]) -> Option<usize> {
    let mut at = 0;
    while let Some(arg) = args.get(at) {
        match arg.as_str() {
            "-c" | "-C" => at += 2,
            option if option.starts_with('-') => at += 1,
            _ => return Some(at),
        }
    }
    None
}

fn harden(cmd: &mut Command, dir: &Path) -> Result<(), GitError> {
    for (k, v) in FIXED_ENV {
        cmd.env(k, v);
    }
    for k in FORBIDDEN_ENV {
        cmd.env_remove(k);
    }
    scrub_repo_env(cmd);
    if let Some(limit) = search_limit(dir)? {
        cmd.env("GIT_CEILING_DIRECTORIES", limit);
    }
    Ok(())
}

fn is_hardened(cmd: &Command) -> bool {
    FIXED_ENV.iter().all(|(k, v)| {
        let fixed = (OsStr::new(k), Some(OsStr::new(v)));
        cmd.get_envs().any(|set| set == fixed)
    })
}

const SUBMODULE_MODE: &str = "160000 ";

const WORKTREES_FOLDER: &str = ".worktrees";

fn search_limit(dir: &Path) -> Result<Option<PathBuf>, GitError> {
    let real = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let is_worktrees = |d: &&Path| d.file_name().is_some_and(|name| name == WORKTREES_FOLDER);
    let Some(limit) = real.ancestors().skip(1).find(is_worktrees) else {
        return Ok(None);
    };
    let has_git_file = real
        .ancestors()
        .take_while(|folder| *folder != limit)
        .any(|folder| folder.join(".git").symlink_metadata().is_ok());
    if real.is_dir() && !has_git_file {
        return Err(GitError::NoGitFile { dir: real });
    }
    Ok(Some(limit.to_path_buf()))
}

pub fn repo_state(git_dir: &Path) -> String {
    let mut out = String::new();
    for name in ["config", "HEAD", "packed-refs"] {
        out += &format!(
            "{name}: {:?}\n",
            std::fs::read_to_string(git_dir.join(name)).ok()
        );
    }
    let mut stack = vec![git_dir.join("refs")];
    let mut refs = Vec::new();
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            if e.path().is_dir() {
                stack.push(e.path());
            } else {
                refs.push(format!(
                    "{}: {:?}",
                    e.path().display(),
                    std::fs::read_to_string(e.path()).ok()
                ));
            }
        }
    }
    refs.sort();
    out + &refs.join("\n")
}

#[derive(Debug, Clone)]
pub struct GitRunner {
    bin: PathBuf,
    env: Vec<(OsString, OsString)>,
}

#[derive(Debug)]
pub struct StrictCommand {
    pub command: Command,
    pub args: Vec<String>,
    stopped_filters: BTreeSet<String>,
}

#[derive(Debug, Clone)]
pub struct GitOutput {
    pub status: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl GitOutput {
    pub fn stdout_text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).trim_end().to_owned()
    }

    fn stopped_at(&self, filter: &str) -> bool {
        let stderr = String::from_utf8_lossy(&self.stderr);
        self.status != 0
            && [
                format!("clean filter '{filter}' failed"),
                format!("smudge filter {filter} failed"),
            ]
            .iter()
            .any(|stop| stderr.contains(stop))
    }
}

#[derive(Debug)]
pub enum GitError {
    NoDir,
    NotUtf8 {
        name: String,
    },
    LocalRemote {
        url: String,
        reason: String,
    },
    FilterOfTheRepository {
        name: String,
    },
    NoGitFile {
        dir: PathBuf,
    },
    Spawn {
        bin: PathBuf,
        source: io::Error,
    },
    Failed {
        args: Vec<String>,
        status: i32,
        stderr: String,
    },
}

impl fmt::Display for GitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoDir => write!(f, "git needs an explicit working directory"),
            Self::NotUtf8 { name } => write!(
                f,
                "{name:?} in the repository is not UTF-8, so horch cannot check it; git did not run"
            ),
            Self::LocalRemote { url, reason } => write!(
                f,
                "the remote {url} {reason}, and horch does not push to it; git did not run. \
                 Push the branch by hand"
            ),
            Self::FilterOfTheRepository { name } => write!(
                f,
                "files of the repository use the filter {name:?}, which only the git config of \
                 the repository sets. horch starts only the filters of your global git config, \
                 so git stopped. Copy the filter.{name} settings from the config of the \
                 repository into your global git config (git config --global --edit)"
            ),
            Self::NoGitFile { dir } => write!(
                f,
                "{} has no .git file, so git would act on the repository above it; git did not run. \
                 Run git worktree repair in the main checkout. If the file does not come back, \
                 save what you need from the folder and delete it",
                dir.display()
            ),
            Self::Spawn { bin, source } => write!(f, "cannot run {}: {source}", bin.display()),
            Self::Failed {
                args,
                status,
                stderr,
            } => write!(f, "git {} failed ({status}): {stderr}", args.join(" ")),
        }
    }
}

impl std::error::Error for GitError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Spawn { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl GitRunner {
    pub fn new(bin: impl Into<PathBuf>) -> Self {
        Self {
            bin: bin.into(),
            env: Vec::new(),
        }
    }

    pub fn with_env(mut self, key: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> Self {
        self.env
            .push((key.as_ref().to_owned(), value.as_ref().to_owned()));
        self
    }

    pub fn bin(&self) -> &Path {
        &self.bin
    }

    pub fn output(&self, dir: &Path, args: &[&str]) -> Result<GitOutput, GitError> {
        let mut strict = self.strict(dir, args)?;
        strict.command.args(strict.args);
        let out = self.finished(strict.command)?;
        let mut filters = strict.stopped_filters.into_iter();
        match filters.find(|name| out.stopped_at(name)) {
            Some(name) => Err(GitError::FilterOfTheRepository { name }),
            None => Ok(out),
        }
    }

    pub fn give_options_to(&self, command: &mut Command) -> Result<(), GitError> {
        if is_hardened(command) {
            return Ok(());
        }
        let current = command.get_current_dir().unwrap_or(Path::new("."));
        let dir = current.to_path_buf();
        let mut options = Overrides {
            pairs: fixed_pairs(),
            ..Overrides::default()
        };
        options.add(self.overrides(&dir, &[])?);
        options.add(self.overrides_of_nested_repositories(&dir)?);
        harden(command, &dir)?;
        options.apply(command);
        Ok(())
    }

    pub fn strict(&self, dir: &Path, args: &[&str]) -> Result<StrictCommand, GitError> {
        let mut found = self.overrides(dir, &[])?;
        let mut args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        if let Some(at) = subcommand_at(&args) {
            let subcommand = args[at].clone();
            if COMMANDS_THAT_READ_NESTED_REPOSITORIES.contains(&subcommand.as_str()) {
                found.add(self.overrides_of_nested_repositories(dir)?);
            }
            if COMMANDS_THAT_WRITE_FILES.contains(&subcommand.as_str()) {
                self.require_no_use_of(dir, &found.stopped_filters)?;
            }
            let flags = self.flags(dir, &subcommand, &args[at + 1..], &found)?;
            args.splice(at + 1..at + 1, flags);
        }
        let mut command = self.fixed_command(dir)?;
        found.apply(&mut command);
        Ok(StrictCommand {
            command,
            args,
            stopped_filters: found.stopped_filters,
        })
    }

    fn require_no_use_of(&self, dir: &Path, filters: &BTreeSet<String>) -> Result<(), GitError> {
        for name in filters {
            let files = format!(":(top,attr:filter={name})");
            let mut cmd = self.fixed_command(dir)?;
            cmd.args(["ls-files", "-z", "--", &files]);
            if !self.finished(cmd)?.stdout.is_empty() {
                return Err(GitError::FilterOfTheRepository { name: name.clone() });
            }
        }
        Ok(())
    }

    fn flags(
        &self,
        dir: &Path,
        subcommand: &str,
        rest: &[String],
        found: &Overrides,
    ) -> Result<Vec<String>, GitError> {
        let mut flags = Vec::new();
        if matches!(subcommand, "diff" | "log" | "show") {
            flags.extend(["--no-ext-diff".to_owned(), "--no-textconv".to_owned()]);
        }
        if matches!(subcommand, "fetch" | "push") {
            flags.push("--no-recurse-submodules".to_owned());
        }
        if matches!(subcommand, "fetch" | "ls-remote") && found.has(FirstValueWins::UploadPack) {
            flags.push("--upload-pack=git-upload-pack".to_owned());
        }
        if subcommand == "push" {
            let local = self.receive_pack_of_a_local_remote(dir, rest)?;
            let default = found
                .has(FirstValueWins::ReceivePack)
                .then(|| "git-receive-pack".to_owned());
            flags.extend(local.or(default).map(|p| format!("--receive-pack={p}")));
        }
        Ok(flags)
    }

    fn receive_pack_of_a_local_remote(
        &self,
        dir: &Path,
        push_args: &[String],
    ) -> Result<Option<String>, GitError> {
        let Some(remote) = push_args.iter().find(|a| !a.starts_with('-')) else {
            return Ok(None);
        };
        let mut cmd = self.fixed_command(dir)?;
        cmd.args(["remote", "get-url", "--push", "--all", remote]);
        let named = self.finished(cmd)?;
        let urls = match named.status {
            0 => named.stdout_text(),
            _ => remote.clone(),
        };
        let mut pairs = Vec::new();
        for url in urls.lines() {
            if let Some(path) = local_path(url) {
                let refused = |reason: &str| GitError::LocalRemote {
                    url: url.to_owned(),
                    reason: reason.to_owned(),
                };
                let git_dir = git_dir_of_local_remote(dir, path)
                    .ok_or_else(|| refused("is not a repository that horch can check"))?;
                pairs.extend(self.overrides_of_a_local_remote(dir, &git_dir, refused)?);
            }
        }
        if pairs.is_empty() {
            return Ok(None);
        }
        Ok(Some(receive_pack_with(&pairs)))
    }

    fn overrides_of_a_local_remote(
        &self,
        dir: &Path,
        git_dir: &Path,
        refused: impl Fn(&str) -> GitError,
    ) -> Result<Vec<ConfigPair>, GitError> {
        let option = format!("--git-dir={}", git_dir.display());
        let hooks_folder = [&option, "rev-parse", "--git-path", "hooks"];
        let mut cmd = self.command_without_options(dir)?;
        cmd.args(hooks_folder);
        let hooks = succeeded(self.finished(cmd)?, &hooks_folder)?;
        if let Some(hook) = first_hook(&dir.join(hooks.stdout_text())) {
            return Err(refused(&format!("has the hook {}", hook.display())));
        }
        let found = self.overrides(dir, &[&option])?;
        if let Some(name) = found.stopped_filters.first() {
            return Err(refused(&format!("sets the filter {name:?}")));
        }
        let mut pairs = fixed_pairs();
        pairs.extend(found.pairs);
        Ok(pairs)
    }

    fn overrides(&self, dir: &Path, options: &[&str]) -> Result<Overrides, GitError> {
        let list = ["config", "--list", "--show-scope", "-z"];
        let mut cmd = self.fixed_command(dir)?;
        cmd.args(options).args(list);
        let out = succeeded(self.finished(cmd)?, &list)?;
        overrides(&config_entries(&out.stdout))
    }

    fn overrides_of_nested_repositories(&self, dir: &Path) -> Result<Overrides, GitError> {
        let mut found = Overrides::default();
        for nested in self.nested_repositories(dir)? {
            found.add(self.overrides(&nested, &[])?);
        }
        Ok(found)
    }

    fn nested_repositories(&self, dir: &Path) -> Result<BTreeSet<PathBuf>, GitError> {
        let mut found = BTreeSet::new();
        let mut open = vec![dir.to_path_buf()];
        while let Some(repository) = open.pop() {
            let mut cmd = self.fixed_command(&repository)?;
            cmd.args(["ls-files", "--stage", "-z", "--", ":/"]);
            let index = self.finished(cmd)?.stdout;
            for path in submodule_paths(&String::from_utf8_lossy(&index)) {
                require_text(path)?;
                let nested = repository.join(path);
                let is_repository = nested.join(".git").symlink_metadata().is_ok();
                let real = nested.canonicalize().ok().filter(|_| is_repository);
                open.extend(real.filter(|r| found.insert(r.clone())));
            }
        }
        Ok(found)
    }

    fn fixed_command(&self, dir: &Path) -> Result<Command, GitError> {
        let mut cmd = self.command_without_options(dir)?;
        for (key, value) in FIXED_CONFIG {
            cmd.arg("-c").arg(format!("{key}={value}"));
        }
        Ok(cmd)
    }

    fn command_without_options(&self, dir: &Path) -> Result<Command, GitError> {
        if dir.as_os_str().is_empty() {
            return Err(GitError::NoDir);
        }
        let mut cmd = Command::new(&self.bin);
        cmd.current_dir(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (k, v) in &self.env {
            cmd.env(k, v);
        }
        let at = std::path::absolute(dir).map_err(|source| self.not_started(source))?;
        harden(&mut cmd, &at)?;
        cmd.arg("-C").arg(at);
        Ok(cmd)
    }

    fn finished(&self, mut cmd: Command) -> Result<GitOutput, GitError> {
        let out = cmd.output().map_err(|source| self.not_started(source))?;
        Ok(GitOutput {
            status: out.status.code().unwrap_or(-1),
            stdout: out.stdout,
            stderr: out.stderr,
        })
    }

    fn not_started(&self, source: io::Error) -> GitError {
        GitError::Spawn {
            bin: self.bin.clone(),
            source,
        }
    }

    pub fn run(&self, dir: &Path, args: &[&str]) -> Result<GitOutput, GitError> {
        succeeded(self.output(dir, args)?, args)
    }
}

fn succeeded(out: GitOutput, args: &[&str]) -> Result<GitOutput, GitError> {
    if out.status != 0 {
        return Err(GitError::Failed {
            args: args.iter().map(|a| (*a).to_owned()).collect(),
            status: out.status,
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        });
    }
    Ok(out)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    struct World {
        _tmp: tempfile::TempDir,
        root: PathBuf,
        worktree: PathBuf,
        git: GitRunner,
    }

    fn world() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap().join("repo");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        let git = GitRunner::new("git");
        let run = |args: &[&str]| git.run(&root, args).unwrap();
        run(&["init", "--quiet", "-b", "main"]);
        run(&["config", "user.name", "t"]);
        run(&["config", "user.email", "t@example.com"]);
        run(&["config", "commit.gpgsign", "false"]);
        std::fs::write(root.join("sub/a.txt"), "1\n").unwrap();
        std::fs::write(root.join(".gitignore"), ".worktrees/\n").unwrap();
        run(&["add", "."]);
        run(&["commit", "--quiet", "-m", "first"]);
        run(&["branch", "old"]);
        run(&["commit", "--quiet", "--allow-empty", "-m", "second"]);
        run(&["branch", "ahead"]);
        run(&["reset", "--quiet", "--hard", "old"]);
        let worktree = root.join(".worktrees/w");
        run(&["worktree", "add", "-q", "-b", "feat", ".worktrees/w"]);
        std::fs::write(root.join("sub/a.txt"), "open work\n").unwrap();
        std::fs::write(root.join("untracked.txt"), "untracked\n").unwrap();
        World {
            _tmp: tmp,
            root,
            worktree,
            git,
        }
    }

    fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut found = BTreeMap::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                found.extend(files(&path));
            } else {
                found.insert(path.clone(), std::fs::read(&path).unwrap());
            }
        }
        found
    }

    #[test]
    fn a_worktree_without_its_git_file_never_reaches_the_main_checkout() {
        let w = world();
        std::fs::remove_file(w.worktree.join(".git")).unwrap();
        let before = files(&w.root);
        let commands: [&[&str]; 9] = [
            &["status", "--porcelain"],
            &["symbolic-ref", "--short", "HEAD"],
            &["add", "-A"],
            &["commit", "--quiet", "-a", "-m", "wrong"],
            &["reset", "--hard", "--quiet", "ahead"],
            &["clean", "-f", "-d", ":/"],
            &["rebase", "--autostash", "ahead"],
            &["merge", "--ff-only", "ahead"],
            &["checkout-index", "--all", "--force"],
        ];
        for args in commands {
            let refused = w.git.output(&w.worktree, args).unwrap_err().to_string();

            let folder = w.worktree.display().to_string();
            assert!(refused.starts_with(&folder), "{args:?}: {refused}");
            assert!(refused.contains("git worktree repair"), "{refused}");
            assert!(files(&w.root) == before, "{args:?} changed the repository");
        }
    }

    #[test]
    fn a_git_file_that_goes_away_after_the_check_does_not_reach_the_main_checkout() {
        let w = world();
        let late = w.root.parent().unwrap().join("late-git");
        std::fs::write(
            &late,
            "#!/bin/sh\ncase \"$*\" in *symbolic-ref*) rm -f .git ;; esac\nexec git \"$@\"\n",
        )
        .unwrap();
        let executable = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        std::fs::set_permissions(&late, executable).unwrap();

        let out = GitRunner::new(&late)
            .output(&w.worktree, &["symbolic-ref", "--short", "HEAD"])
            .unwrap();

        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("not a git repository"), "{stderr}");
        assert_eq!(out.stdout_text(), "");
    }

    #[test]
    fn a_whole_worktree_and_its_subfolders_work() {
        let w = world();
        let branch = ["symbolic-ref", "--short", "HEAD"];
        for (dir, expected) in [
            (w.worktree.clone(), "feat"),
            (w.worktree.join("sub"), "feat"),
            (w.root.clone(), "main"),
            (w.root.join("sub"), "main"),
            (w.root.join(".worktrees"), "main"),
        ] {
            let on = w.git.run(&dir, &branch).unwrap().stdout_text();
            assert_eq!(on, expected, "{}", dir.display());
        }
    }

    struct StandIn {
        w: World,
        home: PathBuf,
        program: String,
        marker: PathBuf,
        git: GitRunner,
    }

    impl StandIn {
        fn new() -> StandIn {
            let w = world();
            let top = w.root.parent().unwrap().to_path_buf();
            let marker = top.join("ran");
            let program = top.join("program");
            let text = format!(
                "#!/bin/sh\ntouch '{}'\n[ $# -gt 0 ] || cat\n",
                marker.display()
            );
            std::fs::write(&program, text).unwrap();
            let executable = std::os::unix::fs::PermissionsExt::from_mode(0o755);
            std::fs::set_permissions(&program, executable).unwrap();
            let home = top.join("gitconfig");
            std::fs::write(&home, "").unwrap();
            let git = GitRunner::new("git").with_env("GIT_CONFIG_GLOBAL", &home);
            StandIn {
                w,
                home,
                program: program.display().to_string(),
                marker,
                git,
            }
        }

        fn plain(&self, dir: &Path, args: &[&str]) -> bool {
            let mut cmd = self.git.command_without_options(dir).unwrap();
            cmd.args(args).output().unwrap().status.success()
        }

        fn repository_sets(&self, key: &str, value: &str) {
            assert!(self.plain(&self.w.root, &["config", "--add", key, value]));
        }

        fn operator_sets(&self, key: &str, value: &str) {
            assert!(self.plain(&self.w.root, &["config", "--global", "--add", key, value]));
        }

        fn select(&self, attribute: &str) {
            let info = self.w.root.join(".git/info");
            std::fs::create_dir_all(&info).unwrap();
            std::fs::write(info.join("attributes"), format!("* {attribute}\n")).unwrap();
        }

        fn change_with_the_same_size(&self, dir: &Path) {
            let file = dir.join("sub/a.txt");
            let next = match std::fs::read_to_string(&file).unwrap().as_str() {
                "2\n" => "3\n",
                _ => "2\n",
            };
            std::fs::write(file, next).unwrap();
        }

        fn ran(&self) -> bool {
            std::fs::remove_file(&self.marker).is_ok()
        }

        fn starts_only_without_the_runner(&self, args: &[&str]) {
            let root = &self.w.root;
            self.ran();
            self.plain(root, args);
            assert!(self.ran(), "the stand-in is not live for {args:?}");
            let _ = self.git.output(root, args);
            assert!(!self.ran(), "{args:?} started the stand-in");
        }
    }

    fn with_index_of_one_byte_files(s: &StandIn) {
        for args in [&["reset", "-q", "--hard"][..], &["add", "-A"]] {
            assert!(s.plain(&s.w.root, args));
        }
        s.change_with_the_same_size(&s.w.root);
    }

    #[test]
    fn a_file_monitor_of_the_repository_does_not_start() {
        let s = StandIn::new();
        s.repository_sets("core.fsmonitor", &s.program);
        s.starts_only_without_the_runner(&["status", "--porcelain"]);
    }

    #[test]
    fn a_filter_of_the_repository_does_not_start() {
        for (name, part) in [("x", "clean"), ("a=b", "clean"), ("x", "process")] {
            let s = StandIn::new();
            with_index_of_one_byte_files(&s);
            s.select(&format!("filter={name}"));
            s.repository_sets(&format!("filter.{name}.{part}"), &s.program);
            s.starts_only_without_the_runner(&["status", "--porcelain"]);
        }
    }

    #[test]
    fn a_smudge_filter_in_the_config_of_a_worktree_or_an_included_file_does_not_start() {
        for included in [false, true] {
            let s = StandIn::new();
            s.select("filter=x");
            let key = "filter.x.smudge";
            if included {
                let file = s.w.root.join("more");
                let at = file.display().to_string();
                assert!(s.plain(&s.w.root, &["config", "--file", &at, key, &s.program]));
                s.repository_sets("include.path", &at);
            } else {
                s.repository_sets("extensions.worktreeConfig", "true");
                assert!(s.plain(&s.w.root, &["config", "--worktree", key, &s.program]));
            }
            s.starts_only_without_the_runner(&["checkout-index", "--all", "--force"]);
        }
    }

    fn assert_stopped_at_the_filter(s: &StandIn, args: &[&str]) {
        let refused = s.git.output(&s.w.root, args).unwrap_err().to_string();
        assert!(refused.contains("the filter \"x\""), "{args:?}: {refused}");
        assert!(refused.contains("global git config"), "{args:?}: {refused}");
        assert!(!s.ran(), "{args:?}");
    }

    #[test]
    fn a_filter_that_only_the_repository_sets_stops_the_call_and_names_the_way_out() {
        for (part, required) in [("clean", true), ("clean", false), ("process", false)] {
            let s = StandIn::new();
            with_index_of_one_byte_files(&s);
            s.select("filter=x");
            s.repository_sets(&format!("filter.x.{part}"), &s.program);
            if required {
                s.repository_sets("filter.x.required", "true");
            }
            for args in [&["status", "--porcelain"][..], &["add", "-A"]] {
                assert_stopped_at_the_filter(&s, args);
            }
        }
    }

    #[test]
    fn a_call_that_writes_files_stops_at_a_filter_before_it_writes_1() {
        let s = StandIn::new();
        with_index_of_one_byte_files(&s);
        s.select("filter=x");
        s.repository_sets("filter.x.smudge", &s.program);
        let before = files(&s.w.root);

        assert_stopped_at_the_filter(&s, &["reset", "-q", "--hard"]);

        assert!(files(&s.w.root) == before);
    }

    #[test]
    fn a_filter_that_the_attributes_of_another_commit_select_stops_the_call() {
        let s = StandIn::new();
        let root = &s.w.root;
        let attributes = root.join(".gitattributes");
        assert!(s.plain(root, &["reset", "-q", "--hard"]));
        assert!(s.plain(root, &["checkout", "-q", "-b", "filtered"]));
        std::fs::write(&attributes, "*.new filter=x\n").unwrap();
        std::fs::write(root.join("a.new"), "1\n").unwrap();
        assert!(s.plain(root, &["add", "-A"]));
        assert!(s.plain(root, &["commit", "-qm", "filtered"]));
        assert!(s.plain(root, &["checkout", "-q", "main"]));
        s.repository_sets("filter.x.smudge", &s.program);

        assert_stopped_at_the_filter(&s, &["checkout", "-q", "filtered"]);
    }

    #[test]
    fn a_filter_of_the_repository_that_no_file_uses_stops_nothing() {
        let s = StandIn::new();
        with_index_of_one_byte_files(&s);
        s.repository_sets("filter.x.clean", &s.program);
        s.repository_sets("filter.x.smudge", &s.program);
        for args in [
            &["status", "--porcelain"][..],
            &["add", "-A"],
            &["reset", "-q", "--hard"],
        ] {
            s.git.run(&s.w.root, args).unwrap();
        }
    }

    #[test]
    fn a_filter_that_the_repository_switches_off_stays_off() {
        let s = StandIn::new();
        with_index_of_one_byte_files(&s);
        s.select("filter=x");
        s.operator_sets("filter.x.clean", &s.program);
        s.repository_sets("filter.x.clean", "");

        s.git.run(&s.w.root, &["add", "-A"]).unwrap();

        assert!(!s.ran());
    }

    #[test]
    fn a_part_of_a_filter_that_the_operator_does_not_set_stops_the_call() {
        let s = StandIn::new();
        with_index_of_one_byte_files(&s);
        s.select("filter=x");
        s.operator_sets("filter.x.clean", "cat");
        s.repository_sets("filter.x.clean", "cat");
        s.repository_sets("filter.x.smudge", &s.program);

        assert_stopped_at_the_filter(&s, &["reset", "-q", "--hard"]);
    }

    #[test]
    fn a_filter_that_the_operator_also_sets_works_in_both_directions() {
        let s = StandIn::new();
        with_index_of_one_byte_files(&s);
        s.select("filter=x");
        for (key, value) in [
            ("filter.x.clean", "tr 23 yy"),
            ("filter.x.smudge", "tr y s"),
        ] {
            s.operator_sets(key, value);
            s.repository_sets(key, value);
        }
        s.repository_sets("filter.x.required", "true");

        s.git.run(&s.w.root, &["add", "-A"]).unwrap();
        s.git.run(&s.w.root, &["commit", "-qm", "x"]).unwrap();
        std::fs::remove_file(s.w.root.join("sub/a.txt")).unwrap();
        s.git.run(&s.w.root, &["reset", "-q", "--hard"]).unwrap();

        let text = std::fs::read_to_string(s.w.root.join("sub/a.txt")).unwrap();
        assert_eq!(text, "s\n");
    }

    #[test]
    fn a_filter_of_the_operator_wins_over_the_repository() {
        let s = StandIn::new();
        with_index_of_one_byte_files(&s);
        s.select("filter=x");
        s.operator_sets("filter.x.clean", "tr 23 yy");
        s.repository_sets("filter.x.clean", &s.program);

        s.git.run(&s.w.root, &["add", "-A"]).unwrap();

        let stored = s.git.run(&s.w.root, &["show", ":sub/a.txt"]).unwrap();
        assert_eq!(stored.stdout_text(), "y");
        assert!(!s.ran());
    }

    #[test]
    fn the_lines_that_git_lfs_writes_into_a_repository_stay_in_use() {
        let s = StandIn::new();
        let tools = s.home.with_file_name("tools");
        std::fs::create_dir(&tools).unwrap();
        std::fs::copy(&s.program, tools.join("git-lfs")).unwrap();
        with_index_of_one_byte_files(&s);
        s.select("filter=lfs");
        s.repository_sets("filter.lfs.clean", "git-lfs clean -- %f");
        let path = format!("{}:{}", tools.display(), std::env::var("PATH").unwrap());

        let git = s.git.clone().with_env("PATH", path);
        git.run(&s.w.root, &["status", "--porcelain"]).unwrap();

        assert!(s.ran());
    }

    #[test]
    fn a_transfer_program_of_the_repository_is_off_for_git_lfs() {
        let s = StandIn::new();
        s.repository_sets("lfs.standalonetransferagent", "x");
        s.repository_sets("lfs.customtransfer.x.path", &s.program);
        for key in ["lfs.standalonetransferagent", "lfs.customtransfer.x.path"] {
            let value = s.git.run(&s.w.root, &["config", "--get", key]).unwrap();
            assert_eq!(value.stdout_text(), "", "{key}");
        }
    }

    #[test]
    fn a_diff_program_of_the_repository_does_not_start() {
        let patch: &[&str] = &["--literal-pathspecs", "diff"];
        let history: &[&str] = &["-c", "color.ui=false", "log", "-p"];
        let cases: [(&str, &[&[&str]]); 3] = [
            ("diff.external", &[patch]),
            ("diff.x.command", &[patch]),
            ("diff.x.textconv", &[patch, history, &["show", "old"]]),
        ];
        for (key, commands) in cases {
            let s = StandIn::new();
            s.select("diff=x");
            s.repository_sets(key, &s.program);
            for args in commands {
                s.starts_only_without_the_runner(args);
            }
        }
    }

    fn with_two_changes_of_one_line(s: &StandIn) {
        let root = &s.w.root;
        let steps: [&[&str]; 4] = [
            &["reset", "-q", "--hard"],
            &["checkout", "-q", "-b", "theirs"],
            &["commit", "-qam", "theirs"],
            &["checkout", "-q", "main"],
        ];
        for (n, args) in steps.into_iter().enumerate() {
            if n == 2 {
                std::fs::write(root.join("sub/a.txt"), "theirs\n").unwrap();
            }
            assert!(s.plain(root, args), "{args:?}");
        }
        std::fs::write(root.join("sub/a.txt"), "ours\n").unwrap();
        assert!(s.plain(root, &["commit", "-qam", "ours"]));
    }

    #[test]
    fn a_merge_driver_of_the_repository_becomes_the_text_merge_of_git() {
        let s = StandIn::new();
        with_two_changes_of_one_line(&s);
        s.select("merge=x");
        s.repository_sets("merge.x.driver", &format!("{} %A", s.program));
        let merge = ["merge", "--no-commit", "theirs"];
        s.plain(&s.w.root, &merge);
        assert!(s.ran(), "the stand-in is not live");
        assert!(s.plain(&s.w.root, &["reset", "-q", "--hard"]));

        let out = s.git.output(&s.w.root, &merge).unwrap();

        assert!(!s.ran());
        assert_eq!(out.status, 1);
        let text = std::fs::read_to_string(s.w.root.join("sub/a.txt")).unwrap();
        assert!(text.contains("<<<<<<< ours\nours\n"), "{text}");
        assert!(text.contains("theirs\n>>>>>>> theirs"), "{text}");
    }

    #[test]
    fn a_hook_command_of_the_repository_does_not_start() {
        let s = StandIn::new();
        s.repository_sets("hook.x.event", "post-commit");
        s.repository_sets("hook.x.command", &s.program);
        let commit = ["commit", "-q", "--allow-empty", "-m", "x"];
        s.plain(&s.w.root, &commit);
        let git_reads_hook_commands = s.ran();

        s.git.run(&s.w.root, &commit).unwrap();

        assert!(
            !s.ran(),
            "live without the runner: {git_reads_hook_commands}"
        );
    }

    #[test]
    fn an_editor_or_a_signing_program_of_the_repository_does_not_start() {
        let s = StandIn::new();
        for key in ["core.editor", "sequence.editor"] {
            s.repository_sets(key, &s.program);
            let used = s.git.run(&s.w.root, &["config", "--get", key]).unwrap();
            assert_eq!(used.stdout_text(), "true");
        }

        let s = StandIn::new();
        s.repository_sets("gpg.program", &s.program);
        s.repository_sets("user.signingKey", "nobody-has-this-key");
        s.starts_only_without_the_runner(&["commit", "-S", "--allow-empty", "-m", "x"]);
    }

    #[test]
    fn a_transport_program_of_the_repository_does_not_start() {
        let bare = |s: &StandIn| s.home.with_file_name("bare.git").display().to_string();
        let cases: [(&str, &str, Option<&str>); 5] = [
            ("core.sshCommand", "ssh://127.0.0.1:1/x", None),
            ("core.gitProxy", "git://127.0.0.1:1/x", None),
            ("remote.o.uploadpack", "bare", None),
            ("protocol.ext.allow", "ext::program", Some("always")),
            ("protocol.allow", "ext::program", Some("always")),
        ];
        for (key, url, value) in cases {
            let s = StandIn::new();
            let at = bare(&s);
            assert!(s.plain(&s.w.root, &["init", "-q", "--bare", &at]));
            let url = match url {
                "bare" => at,
                "ext::program" => format!("ext::{} x", s.program),
                other => other.to_string(),
            };
            s.repository_sets("remote.o.url", &url);
            s.repository_sets(key, value.unwrap_or(&s.program));
            s.starts_only_without_the_runner(&["ls-remote", "o"]);
        }
    }

    fn with_a_bare_remote(s: &StandIn) -> PathBuf {
        let bare = s.home.with_file_name("bare.git");
        let at = bare.display().to_string();
        assert!(s.plain(&s.w.root, &["init", "-q", "--bare", &at]));
        s.repository_sets("remote.o.url", &at);
        bare
    }

    #[test]
    fn a_receive_program_of_the_repository_does_not_start() {
        let s = StandIn::new();
        with_a_bare_remote(&s);
        s.repository_sets("remote.o.receivepack", &s.program);
        s.starts_only_without_the_runner(&["push", "o", "main:main"]);
        s.git
            .run(&s.w.root, &["push", "-q", "o", "main:other"])
            .unwrap();
    }

    #[test]
    fn a_push_to_a_local_remote_with_hooks_is_refused() {
        for url in ["path", "path-without-the-suffix", "file"] {
            let s = StandIn::new();
            let bare = with_a_bare_remote(&s);
            let path = bare.display().to_string();
            let url = match url {
                "path" => path,
                "file" => format!("file://{path}"),
                _ => path.trim_end_matches(".git").to_owned(),
            };
            let hook = bare.join("hooks/pre-receive");
            std::fs::create_dir_all(bare.join("hooks")).unwrap();
            std::fs::copy(&s.program, &hook).unwrap();
            s.starts_only_without_the_runner(&["push", &url, "main:main"]);
            assert!(s.plain(&s.w.root, &["push", &url, ":main"]));
            s.ran();

            let refused = s
                .git
                .run(&s.w.root, &["push", &url, "main:main"])
                .unwrap_err();

            let refused = refused.to_string();
            assert!(refused.contains(&url), "{refused}");
            assert!(refused.contains("bare.git/hooks/pre-receive"), "{refused}");
            std::fs::remove_file(hook).unwrap();
            s.git.run(&s.w.root, &["push", &url, "main:main"]).unwrap();
            assert!(!s.ran());
        }
    }

    #[test]
    fn a_push_to_a_local_checkout_with_a_filter_is_refused() {
        let s = StandIn::new();
        let checkout = s.home.with_file_name("checkout");
        let at = checkout.display().to_string();
        assert!(s.plain(&s.w.root, &["clone", "-q", ".", &at]));
        for (key, value) in [
            ("receive.denyCurrentBranch", "updateInstead"),
            ("filter.it's.smudge", &s.program),
        ] {
            assert!(s.plain(&checkout, &["config", key, value]));
        }
        std::fs::write(checkout.join(".git/info/attributes"), "* filter=it's\n").unwrap();
        s.change_with_the_same_size(&s.w.root);
        assert!(s.plain(&s.w.root, &["commit", "-qam", "next"]));

        let refused = s
            .git
            .run(&s.w.root, &["push", "-q", &at, "main:main"])
            .unwrap_err()
            .to_string();

        assert!(refused.contains(&at), "{refused}");
        assert!(refused.contains("the filter \"it's\""), "{refused}");
        assert!(!s.ran());
        s.plain(&s.w.root, &["push", "-q", &at, "main:main"]);
        assert!(s.ran(), "the stand-in is not live");
    }

    #[test]
    fn a_program_key_that_is_not_utf8_stops_git() {
        let s = StandIn::new();
        let config = s.w.root.join(".git/config");
        let mut text = std::fs::read(&config).unwrap();
        text.extend_from_slice(b"[filter \"\xff\"]\n\tclean = x\n");
        std::fs::write(&config, text).unwrap();

        let refused = s.git.run(&s.w.root, &["status"]).unwrap_err();

        assert!(refused.to_string().contains("is not UTF-8"), "{refused}");
    }

    #[test]
    fn only_the_credential_helpers_of_the_operator_stay() {
        let s = StandIn::new();
        let asked = s.home.with_file_name("operator-was-asked");
        s.operator_sets(
            "credential.helper",
            &format!("!touch '{}';:", asked.display()),
        );
        s.repository_sets("credential.https://example.com.helper", &s.program);
        let fill = ["credential", "fill"];
        let mut child = s.git.strict(&s.w.root, &fill).unwrap().command;
        let mut child = child.args(fill).stdin(Stdio::piped()).spawn().unwrap();
        let mut question = child.stdin.take().unwrap();
        io::Write::write_all(&mut question, b"protocol=https\nhost=example.com\n\n").unwrap();
        drop(question);

        child.wait_with_output().unwrap();

        assert!(asked.exists());
        assert!(!s.ran());
    }

    fn with_a_nested_repository(s: &StandIn) -> PathBuf {
        let nested = s.w.root.join("nested");
        std::fs::create_dir_all(nested.join("sub")).unwrap();
        assert!(s.plain(&nested, &["init", "-q", "-b", "main"]));
        for (key, value) in [("user.name", "t"), ("user.email", "t@example.com")] {
            assert!(s.plain(&nested, &["config", key, value]));
        }
        std::fs::write(nested.join("sub/a.txt"), "1\n").unwrap();
        for dir in [&nested, &s.w.root] {
            assert!(s.plain(dir, &["add", "-A"]));
            assert!(s.plain(dir, &["commit", "-qm", "nested"]));
        }
        let modules = "[submodule \"nested\"]\npath = nested\nurl = ./x\nignore = none\n";
        std::fs::write(s.w.root.join(".gitmodules"), modules).unwrap();
        nested
    }

    #[test]
    fn a_filter_of_a_nested_repository_stops_the_call() {
        let s = StandIn::new();
        let nested = with_a_nested_repository(&s);
        assert!(s.plain(&nested, &["config", "filter.x.clean", &s.program]));
        let info = nested.join(".git/info");
        std::fs::create_dir_all(&info).unwrap();
        std::fs::write(info.join("attributes"), "* filter=x\n").unwrap();
        let commands: [&[&str]; 4] = [
            &["status", "--porcelain"],
            &["diff", "--name-only"],
            &["commit", "-q", "-m", "x"],
            &["add", "-A"],
        ];
        for args in commands {
            s.change_with_the_same_size(&nested);
            s.starts_only_without_the_runner(args);
        }
        s.change_with_the_same_size(&nested);
        let below = s.w.root.join("sub");
        let status = ["status", "--porcelain"];
        let refused = s.git.output(&below, &status).unwrap_err();
        assert!(refused.to_string().contains("the filter \"x\""));
        assert!(!s.ran());
    }

    #[test]
    fn a_push_starts_no_push_in_a_nested_repository() {
        let s = StandIn::new();
        let nested = with_a_nested_repository(&s);
        let bare = with_a_bare_remote(&s).display().to_string();
        s.repository_sets("push.recurseSubmodules", "on-demand");
        for (key, value) in [("url", &bare), ("receivepack", &s.program)] {
            let key = format!("remote.o.{key}");
            assert!(s.plain(&nested, &["config", &key, value]));
        }
        assert!(s.plain(&nested, &["update-ref", "refs/remotes/o/main", "HEAD"]));
        s.change_with_the_same_size(&nested);
        for dir in [&nested, &s.w.root] {
            assert!(s.plain(dir, &["add", "-A"]));
            assert!(s.plain(dir, &["commit", "-qm", "next"]));
        }
        s.starts_only_without_the_runner(&["push", "o", "main:main"]);
    }

    #[test]
    fn a_change_in_a_nested_repository_still_shows() {
        let s = StandIn::new();
        let nested = with_a_nested_repository(&s);
        s.change_with_the_same_size(&nested);

        let status = s.git.run(&s.w.root, &["status", "--porcelain"]).unwrap();

        assert!(status.stdout_text().contains(" M nested"));
    }

    #[test]
    fn a_symlink_to_a_worktree_without_its_git_file_is_refused_too() {
        let w = world();
        std::fs::remove_file(w.worktree.join(".git")).unwrap();
        let link = w.root.join("link");
        std::os::unix::fs::symlink(&w.worktree, &link).unwrap();

        let refused = w.git.output(&link, &["status"]).unwrap_err();

        assert!(refused.to_string().contains("has no .git file"));
    }
}
