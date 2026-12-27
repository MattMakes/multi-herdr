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

pub const FIXED_CONFIG: [&str; 3] = [
    "core.hooksPath=/dev/null",
    "maintenance.auto=false",
    "gc.auto=0",
];

pub fn harden(cmd: &mut Command) {
    for (k, v) in FIXED_ENV {
        cmd.env(k, v);
    }
    for k in FORBIDDEN_ENV {
        cmd.env_remove(k);
    }
    scrub_repo_env(cmd);
}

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
}

#[derive(Debug)]
pub enum GitError {
    NoDir,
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
        harden(&mut cmd);
        let at = std::path::absolute(dir).map_err(|source| GitError::Spawn {
            bin: self.bin.clone(),
            source,
        })?;
        if let Some(limit) = search_limit(&at)? {
            cmd.env("GIT_CEILING_DIRECTORIES", limit);
        }
        cmd.arg("-C").arg(at);
        for c in FIXED_CONFIG {
            cmd.arg("-c").arg(c);
        }
        cmd.args(args);
        let out = cmd.output().map_err(|source| GitError::Spawn {
            bin: self.bin.clone(),
            source,
        })?;
        Ok(GitOutput {
            status: out.status.code().unwrap_or(-1),
            stdout: out.stdout,
            stderr: out.stderr,
        })
    }

    pub fn run(&self, dir: &Path, args: &[&str]) -> Result<GitOutput, GitError> {
        let out = self.output(dir, args)?;
        if out.status != 0 {
            return Err(GitError::Failed {
                args: args.iter().map(|a| (*a).to_owned()).collect(),
                status: out.status,
                stderr: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            });
        }
        Ok(out)
    }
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
        std::fs::write(&late, "#!/bin/sh\nrm -f .git\nexec git \"$@\"\n").unwrap();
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
