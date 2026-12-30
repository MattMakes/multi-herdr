use std::io::{BufRead, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use sha2::{Digest as _, Sha256};

use super::npx_command;
use crate::digest::Digest;
use crate::fsx::{DirLock, DirLockGuard};
use crate::runtime::{process, RuntimeContext};

const INSTALL_TIMEOUT: Duration = Duration::from_secs(300);
const LOCK_WAIT: Duration = Duration::from_secs(330);
const POLL: Duration = Duration::from_millis(100);
const INSTALLER: &str = "@puppeteer/browsers@3.3.3";
const PACKAGE: &str = "chrome-headless-shell";
const VERSION: &str = "159.0.8154.112";
const CONTENT: &[&str] = &[
    "46aa03b284e0c29121d8c355f376756dadba3ec0a3ec9eb6508e44c35fc1f94a",
    "fe66c06652f1a0ec415eb627856d2405fd869e29b6aed21a8ab315816fbe84ec",
    "ddb574a90e3d106cdd6266c05fbc8947d6c3e4d5c4962be09155c24e1626834c",
    "091959a0010517b79f29faf149c7c5ffd4e1e38934bbdc440d95d9902853cd51",
    "3dd1bd12bb382783facbb2f97a716a70583ac03827f5748a3890dcede6e75fb4",
    "787cd6ad48794e7ba001cb4f5d5f1f50e768124272dd9120c01bfe0ea48217fc",
];
const SHELL: &str = if cfg!(windows) {
    "chrome-headless-shell.exe"
} else {
    "chrome-headless-shell"
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BinaryError {
    NotAFile { path: PathBuf },
    Install { why: String },
}

impl std::fmt::Display for BinaryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BinaryError::NotAFile { path } => write!(
                f,
                "HORCH_BROWSER_CHROME names {}, which is not a file; set HORCH_BROWSER_CHROME to a chrome-headless-shell binary, or unset it and run `horch browser binary`",
                path.display()
            ),
            BinaryError::Install { why } => write!(
                f,
                "cannot install chrome-headless-shell {VERSION}: {why}; set HORCH_BROWSER_CHROME to a chrome-headless-shell binary, or run `horch browser binary` again"
            ),
        }
    }
}

impl std::error::Error for BinaryError {}

pub fn binary(ctx: &RuntimeContext) -> Result<PathBuf> {
    match &ctx.bins.chrome {
        Some(path) if path.is_file() => Ok(path.clone()),
        Some(path) => Err(BinaryError::NotAFile { path: path.clone() }.into()),
        None => Installer::new(ctx, CONTENT).ensure(),
    }
}

struct Installer<'a> {
    ctx: &'a RuntimeContext,
    dir: PathBuf,
    content: &'a [&'a str],
}

impl<'a> Installer<'a> {
    fn new(ctx: &'a RuntimeContext, content: &'a [&'a str]) -> Self {
        Installer {
            ctx,
            dir: ctx.paths.data_root.join("browser-bin"),
            content,
        }
    }

    fn ensure(&self) -> Result<PathBuf> {
        let installed = self.home().join(SHELL);
        if installed.is_file() {
            return Ok(installed);
        }
        let ready = self.install(&installed);
        ready.map_err(|e| {
            BinaryError::Install {
                why: format!("{e:#}"),
            }
            .into()
        })
    }

    fn home(&self) -> PathBuf {
        self.dir.join(format!("{PACKAGE}-{VERSION}"))
    }

    fn staging(&self) -> PathBuf {
        self.dir.join("staging")
    }

    fn log(&self) -> PathBuf {
        self.dir.join("install.log")
    }

    fn lock(&self) -> Result<DirLockGuard> {
        Ok(DirLock::acquire(
            &self.dir, "install", LOCK_WAIT, LOCK_WAIT,
        )?)
    }

    fn install(&self, installed: &Path) -> Result<PathBuf> {
        let _lock = self.lock()?;
        if installed.is_file() {
            return Ok(installed.to_path_buf());
        }
        eprintln!(
            "horch: installing chrome-headless-shell into {} (up to {} s)",
            self.dir.display(),
            INSTALL_TIMEOUT.as_secs()
        );
        remove_tree(&self.staging())?;
        let moved = self.download().and_then(|folder| self.keep_pinned(&folder));
        let _ = remove_tree(&self.staging());
        moved.map(|()| installed.to_path_buf())
    }

    fn download(&self) -> Result<PathBuf> {
        let staging = self.staging();
        std::fs::create_dir_all(&staging)
            .with_context(|| format!("creating {}", staging.display()))?;
        let mut child = self.spawn(&staging)?;
        let stdout = child.stdout.take();
        let reader = std::thread::spawn(move || read_all(stdout));
        let status = self.wait(&mut child)?;
        let printed = reader.join().unwrap_or_default();
        let see_log = format!("see {}", self.log().display());
        if !status.success() {
            bail!("npx ended with {status}; {see_log}");
        }
        printed_folder(&printed, &staging)
            .with_context(|| format!("npx printed no binary path; {see_log}"))
    }

    fn keep_pinned(&self, folder: &Path) -> Result<()> {
        let found = tree_digest(folder)?;
        if !self.content.contains(&found.as_str()) {
            bail!("the downloaded files are not the pinned files (sha256 {found})");
        }
        let home = self.home();
        remove_tree(&home)?;
        std::fs::rename(folder, &home).with_context(|| format!("moving to {}", home.display()))
    }

    fn spawn(&self, staging: &Path) -> Result<Child> {
        let log = std::fs::File::create(self.log())
            .with_context(|| format!("creating {}", self.log().display()))?;
        let mut command = npx_command(self.ctx)?;
        command
            .args([INSTALLER, "install"])
            .arg(format!("{PACKAGE}@{VERSION}"))
            .arg("--path")
            .arg(staging)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(log);
        process::spawn_detached(&mut command)
            .with_context(|| format!("cannot start {}", command.get_program().display()))
    }

    fn wait(&self, child: &mut Child) -> Result<ExitStatus> {
        let deadline = Instant::now() + INSTALL_TIMEOUT;
        if let Some(status) =
            process::wait_until(child, deadline, POLL).context("waiting for npx")?
        {
            return Ok(status);
        }
        process::kill_group(child);
        let _ = child.wait();
        bail!(
            "npx did not finish in {} s; see {}",
            INSTALL_TIMEOUT.as_secs(),
            self.log().display()
        )
    }
}

fn read_all(stdout: Option<std::process::ChildStdout>) -> String {
    let mut text = String::new();
    if let Some(mut stdout) = stdout {
        let _ = stdout.read_to_string(&mut text);
    }
    text
}

fn printed_folder(printed: &str, staging: &Path) -> Option<PathBuf> {
    let staging = staging.canonicalize().ok()?;
    printed
        .lines()
        .filter_map(|line| line.strip_prefix(PACKAGE)?.strip_prefix('@'))
        .filter_map(|rest| rest.split_once(' '))
        .filter_map(|(_, path)| Path::new(path.trim()).canonicalize().ok())
        .filter(|path| path.is_file() && path.ends_with(SHELL))
        .filter_map(|path| path.parent().map(Path::to_path_buf))
        .find(|folder| folder.starts_with(&staging) && *folder != staging)
}

fn remove_tree(dir: &Path) -> Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).with_context(|| format!("removing {}", dir.display()))
        }
        _ => Ok(()),
    }
}

fn tree_digest(dir: &Path) -> Result<String> {
    let mut files = Vec::new();
    collect_files(dir, "", &mut files)?;
    files.sort();
    let mut tree = Sha256::new();
    for (name, path) in files {
        let content = file_digest(&path).with_context(|| format!("reading {}", path.display()))?;
        tree.update(format!("{name}\0{}\n", content.hex()));
    }
    Ok(Digest(tree.finalize().into()).hex())
}

fn collect_files(dir: &Path, prefix: &str, files: &mut Vec<(String, PathBuf)>) -> Result<()> {
    let list = std::fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))?;
    for entry in list {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name();
        let name = name
            .to_str()
            .with_context(|| format!("{} is not UTF-8", path.display()))?;
        let name = format!("{prefix}{name}");
        let kind = entry.file_type()?;
        if kind.is_dir() {
            collect_files(&path, &format!("{name}/"), files)?;
        } else if kind.is_file() {
            files.push((name, path));
        } else {
            bail!("{} is not a regular file", path.display());
        }
    }
    Ok(())
}

fn file_digest(path: &Path) -> std::io::Result<Digest> {
    let mut file = std::io::BufReader::with_capacity(64 * 1024, std::fs::File::open(path)?);
    let mut hash = Sha256::new();
    loop {
        let read = match file.fill_buf() {
            Ok([]) => return Ok(Digest(hash.finalize().into())),
            Ok(bytes) => {
                hash.update(bytes);
                bytes.len()
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => 0,
            Err(e) => return Err(e),
        };
        file.consume(read);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::runtime::MapEnv;
    use std::os::unix::fs::PermissionsExt;

    const TREE: &str = "1590a9cd690896c4ac9db2f7a8ff5b6b6e5652a2ffbd2763fbb1d978b5171730";
    const UNPACKED: &str = "chrome-headless-shell/mac_arm-1/chrome-headless-shell-mac-arm64";

    struct World {
        _tmp: tempfile::TempDir,
        root: PathBuf,
        ctx: RuntimeContext,
    }

    impl World {
        fn new(steps: &str) -> World {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path().canonicalize().unwrap();
            let at = |name: &str| root.join(name).to_string_lossy().into_owned();
            let env = MapEnv::new(&root)
                .with("HOME", &at("home"))
                .with("HORCH_STATE_DIR", &at("state"))
                .with("HORCH_DATA_DIR", &at("data"))
                .with("HORCH_BROWSER_MCP_NPX", &at("npx"));
            let script = format!(
                "#!/bin/sh\necho \"$*\" >> '{calls}'\npwd > '{folder}'\n\
                 out=\"$7/{UNPACKED}\"\nmkdir -p \"$out/lib\"\n\
                 printf '#!/bin/sh\\n' > \"$out/{SHELL}\"\nprintf data > \"$out/lib/data\"\n\
                 {steps}\necho \"{PACKAGE}@{VERSION} $out/{SHELL}\"\n",
                calls = at("calls"),
                folder = at("folder"),
            );
            let npx = root.join("npx");
            std::fs::write(&npx, script).unwrap();
            std::fs::set_permissions(&npx, std::fs::Permissions::from_mode(0o755)).unwrap();
            let ctx = RuntimeContext::from_env(&env).unwrap();
            World {
                _tmp: tmp,
                root,
                ctx,
            }
        }

        fn ensure(&self) -> Result<PathBuf> {
            Installer::new(&self.ctx, &[TREE]).ensure()
        }

        fn calls(&self) -> Vec<String> {
            let calls = std::fs::read_to_string(self.root.join("calls")).unwrap_or_default();
            calls.lines().map(str::to_string).collect()
        }

        fn left(&self) -> Vec<String> {
            let list = std::fs::read_dir(self.root.join("data/browser-bin")).unwrap();
            let mut names: Vec<String> = list
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }

        fn assert_refused(&self, why: &str) {
            let error = self.ensure().unwrap_err().to_string();
            assert!(error.contains(why), "{error}");
            assert_eq!(self.left(), ["install.log"]);
        }
    }

    #[test]
    fn a_pinned_install_is_kept_in_the_data_root_and_found_again() {
        let w = World::new(":");
        let bin = w.root.join("data/browser-bin");
        let expected = bin.join("chrome-headless-shell-159.0.8154.112/chrome-headless-shell");

        assert_eq!(w.ensure().unwrap(), expected);
        assert_eq!(w.ensure().unwrap(), expected);

        assert!(expected.with_file_name("lib").join("data").is_file());
        let call = format!(
            "-y --prefix={}/data/npx @puppeteer/browsers@3.3.3 install chrome-headless-shell@159.0.8154.112 --path {}/staging",
            w.root.display(),
            bin.display()
        );
        assert_eq!(w.calls(), [call]);
        assert_eq!(
            w.left(),
            ["chrome-headless-shell-159.0.8154.112", "install.log"]
        );
        let folder = std::fs::read_to_string(w.root.join("folder")).unwrap();
        assert_eq!(Path::new(folder.trim()), w.root.join("data/npx"));
    }

    #[test]
    fn two_callers_at_once_install_one_time() {
        let w = World::new("sleep 1");
        let found: Vec<PathBuf> = std::thread::scope(|s| {
            let callers = [(); 2].map(|()| s.spawn(|| w.ensure().unwrap()));
            callers.map(|c| c.join().unwrap()).to_vec()
        });
        assert_eq!(found[0], found[1]);
        assert_eq!(w.calls().len(), 1);
    }

    #[test]
    fn an_install_with_a_changed_or_an_added_file_is_refused() {
        World::new("printf x >> \"$out/lib/data\"").assert_refused("not the pinned files");
        World::new("printf x > \"$out/lib/more\"").assert_refused("not the pinned files");
    }

    #[test]
    fn an_install_with_a_link_is_refused() {
        World::new("ln -s data \"$out/lib/link\"").assert_refused("is not a regular file");
    }

    #[test]
    fn a_printed_path_outside_the_download_folder_is_refused() {
        let steps = "mkdir -p \"$7/../../other\"\ncp -R \"$out/\" \"$7/../../other/\"\nout=\"$7/../../other\"";
        World::new(steps).assert_refused("npx printed no binary path");
    }

    #[test]
    fn a_failed_npx_leaves_nothing_to_start() {
        World::new("exit 3").assert_refused("npx ended with exit status: 3");
    }
}
