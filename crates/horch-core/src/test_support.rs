use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

use crate::taskledger::git::Git;
use crate::taskledger::store::Store;

const HORCH_DIES: &str = "horch_dies() { \
    kill -9 $PPID; while kill -0 $PPID 2>/dev/null; do sleep 0.01; done; exit 1; }";

pub(crate) fn mkfifo(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let made = std::process::Command::new("mkfifo")
        .arg(path)
        .status()
        .unwrap();
    assert!(made.success());
}

pub(crate) fn write_warmed(path: &Path, script: &str, args: &[&str]) -> std::process::Output {
    std::fs::write(path, script).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    for _ in 0..100 {
        match std::process::Command::new(path).args(args).output() {
            Ok(out) => return out,
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => panic!("warm {}: {e}", path.display()),
        }
    }
    panic!("{} stayed busy", path.display());
}

pub(crate) fn git_wrapper(top: &Path, on: &str, does: &str) -> Git {
    let bin = top.join("git-wrapper");
    let script = format!(
        "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n{HORCH_DIES}\n\
         case \" $* \" in {on}) {does} ;; esac\nexec git \"$@\"\n"
    );
    let warmed = write_warmed(&bin, &script, &["warm"]);
    assert!(warmed.status.success(), "warming {} failed", bin.display());
    Git::new(bin)
}

fn wait_for(file: &Path) {
    let end = Instant::now() + Duration::from_secs(60);
    while !file.exists() {
        assert!(Instant::now() < end, "{} never came", file.display());
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub(crate) fn while_git_waits<T, R: Send>(
    top: &Path,
    on: &str,
    command: impl FnOnce(&Git) -> R + Send,
    meanwhile: impl FnOnce() -> T,
) -> (T, R) {
    let (started, go) = (top.join("started"), top.join("go"));
    let waits = format!(
        ": > '{}'; n=0; while [ ! -e '{}' ] && [ $n -lt 6000 ]; do sleep 0.01; n=$((n+1)); done",
        started.display(),
        go.display()
    );
    let slow = git_wrapper(top, on, &waits);
    std::thread::scope(|scope| {
        let slow_command = scope.spawn(move || command(&slow));
        wait_for(&started);
        let seen = meanwhile();
        std::fs::write(&go, "").unwrap();
        (seen, slow_command.join().unwrap())
    })
}

pub(crate) fn another_writer(ledger: &Path) -> anyhow::Result<()> {
    let mut other = Store::open(ledger)?;
    other.conn().busy_timeout(Duration::from_secs(1))?;
    other.immediate(|_| Ok(()))
}

pub(crate) fn assert_child_is_killed(test: &str, env: &[(&str, &std::ffi::OsStr)]) {
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--ignored", "--test-threads=1"])
        .envs(env.iter().copied())
        .output()
        .unwrap();
    let signal = std::os::unix::process::ExitStatusExt::signal(&out.status);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(signal, Some(libc::SIGKILL), "{env:?}: {stdout}");
}
