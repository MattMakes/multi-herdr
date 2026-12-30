#![cfg(unix)]

use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::{Arc, Mutex};

use horch_e2e::harness::{fixtures, wait_for_or, Harness};
use horch_e2e::{all_launch_files, launch_files};

const TERMINAL_LINE_BYTES: usize = 1024;

#[test]
fn a_worker_starts_in_a_pane_whose_shell_reads_late() {
    for shell in shells() {
        let h = fleet("long-worker", "default");
        let typed = spawn_worker(&h);
        assert_eq!(launch_files_of_workspace(&h, &typed).len(), 1);
        let pane = LatePane::open(&h, &typed, shell);
        pane.start_shell();
        let screen = pane.wait_for_end();
        assert_eq!(h.calls_of("claude").len(), 1, "{shell}: {screen}");
        assert_eq!(
            launch_files_of_workspace(&h, &typed),
            Vec::<PathBuf>::new(),
            "{shell}"
        );
    }
}

#[test]
fn an_orchestrator_starts_in_a_pane_whose_shell_reads_late() {
    let h = fleet("long-fleet", "default");
    let project = h.project.to_string_lossy().into_owned();
    let fleet = h.run(&["fleet", "opus", "--no-update", "--cwd", &project]);
    succeed(&fleet);
    let typed = typed_in_fleet(&h, &fleet);
    assert_eq!(launch_files_of_workspace(&h, &typed).len(), 1);
    let pane = LatePane::open(&h, &typed, "/bin/sh");
    pane.start_shell();
    let screen = pane.wait_for_end();
    assert_eq!(h.calls_of("claude").len(), 1, "{screen}");
    assert_eq!(launch_files_of_workspace(&h, &typed), Vec::<PathBuf>::new());
}

#[test]
fn each_pane_host_records_the_command_that_its_launch_file_holds() {
    for backend in ["herdr", "hc"] {
        let h = fleet("long-read", "default");
        let project = h.project.to_string_lossy().into_owned();
        succeed(&h.run(&[
            "--backend",
            backend,
            "fleet",
            "opus",
            "--no-update",
            "--cwd",
            &project,
        ]));
        let filed = filed_launches(&h);
        assert_eq!(filed.len(), 1, "{backend}: {filed:?}");
        assert_eq!(recorded_launches(&h), filed, "{backend}");
        let typed = typed_launches(&h);
        assert!(
            matches!(typed.as_slice(), [line] if line.contains("/.launch-")),
            "{backend}: {typed:?}"
        );
    }
}

#[test]
fn a_changed_launch_file_starts_nothing() {
    let h = fleet("long-changed", "default");
    let typed = spawn_worker(&h);
    let files = launch_files_of_workspace(&h, &typed);
    let [file] = files.as_slice() else {
        panic!("1 launch file: {files:?}");
    };
    let mark = h.root.join("started");
    std::fs::write(file, format!(": > '{}'", mark.display())).unwrap();
    let pane = LatePane::open(&h, &typed, "/bin/sh");
    pane.start_shell();
    let screen = pane.wait_for_end();
    assert!(!mark.exists(), "{screen}");
    assert!(h.calls_of("claude").is_empty(), "{screen}");
    assert!(screen.contains("nothing starts"), "{screen}");
}

#[test]
fn the_collector_and_the_smoke_test_type_lines_that_a_terminal_keeps() {
    for args in [&["telemetry", "ensure"][..], &["smoke", "messaging"][..]] {
        let h = fleet("long-others", "default");
        h.run(args);
        let lines = typed_lines(&h);
        assert!(!lines.is_empty(), "{args:?} typed nothing");
        for line in lines {
            assert!(line.typed.len() < TERMINAL_LINE_BYTES, "{args:?}: {line:?}");
        }
    }
}

fn shells() -> impl Iterator<Item = &'static str> {
    ["/bin/sh", "/bin/zsh"]
        .into_iter()
        .filter(|shell| Path::new(shell).exists())
}

fn fleet(name: &str, scenario: &str) -> Harness {
    let mut h = Harness::new(name).with_git();
    let deep: PathBuf = (0..3).map(|_| "é".repeat(120)).collect();
    let data = h.root.join(deep);
    h.set("HORCH_DATA_DIR", data.to_string_lossy());
    h.set(
        "HORCH_LEDGER_DB",
        h.root.join("ledger.sqlite3").to_string_lossy(),
    );
    h.set(
        "HORCH_QUOTA_FILE",
        fixtures().join("quota/all-ok.json").to_string_lossy(),
    );
    h.set("HORCH_NOW", "2026-09-28T18:00:00Z");
    h.set("HORCH_NO_WAKE", "1").set("HORCH_NO_WATCHDOG", "1");
    h.set("HORCH_FAKE_SCENARIO", scenario);
    h.seed_workspaces(&[("w1", "long", 1)]);
    h
}

#[derive(Debug)]
struct Typed {
    pane: String,
    typed: String,
}

fn spawn_worker(h: &Harness) -> Typed {
    let mut spawn = h.horch(&["spawn", "sonnet", "--from-pane", "w1:p1", "--no-tile"]);
    succeed(&spawn.env("HORCH_WORKSPACE_ID", "w1").output().unwrap());
    typed_lines(h).pop().expect("a pane command")
}

fn succeed(out: &Output) {
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn typed_in_fleet(h: &Harness, fleet: &Output) -> Typed {
    let said = String::from_utf8_lossy(&fleet.stdout).into_owned();
    let (_, rest) = said.split_once("Fleet workspace ").expect("a workspace id");
    let root = format!("{}:p1", rest.split_whitespace().next().unwrap());
    let mut lines = typed_lines(h).into_iter();
    lines
        .find(|line| line.pane == root)
        .expect("a fleet command")
}

fn typed_lines(h: &Harness) -> Vec<Typed> {
    let typed = |call: serde_json::Value| {
        Some(Typed {
            pane: call["argv"][2].as_str()?.to_string(),
            typed: call["typed"].as_str()?.to_string(),
        })
    };
    h.calls_of("herdr").into_iter().filter_map(typed).collect()
}

fn launch_files_of_workspace(h: &Harness, typed: &Typed) -> Vec<PathBuf> {
    let (workspace, _) = typed.pane.split_once(':').unwrap();
    let registry = h.state.join(format!("herdr-orchestration-{workspace}"));
    launch_files(&registry)
}

fn recorded_launches(h: &Harness) -> Vec<String> {
    launch_calls(h)
        .iter()
        .map(|call| last_word(call).to_string())
        .collect()
}

fn typed_launches(h: &Harness) -> Vec<String> {
    launch_calls(h)
        .iter()
        .filter_map(|call| call["typed"].as_str().map(str::to_string))
        .collect()
}

fn launch_calls(h: &Harness) -> Vec<serde_json::Value> {
    let calls = h.calls_of("herdr").into_iter().chain(h.hc_calls());
    calls
        .filter(|call| last_word(call).contains("pane-launch"))
        .collect()
}

fn last_word(call: &serde_json::Value) -> &str {
    let last = call["argv"].as_array().and_then(|argv| argv.last());
    last.and_then(serde_json::Value::as_str).unwrap_or_default()
}

fn filed_launches(h: &Harness) -> Vec<String> {
    all_launch_files(&h.state)
        .iter()
        .map(|file| std::fs::read_to_string(file).unwrap())
        .filter(|command| command.contains("pane-launch"))
        .collect()
}

struct LatePane {
    shell: Mutex<Child>,
    gate: PathBuf,
    screen: Arc<Mutex<Vec<u8>>>,
    _keyboard: File,
}

impl LatePane {
    fn open(h: &Harness, line: &Typed, shell: &str) -> LatePane {
        let gate = h.root.join("shell-may-start");
        let _ = std::fs::remove_file(&gate);
        let (keyboard, terminal) = pseudo_terminal();
        let mut keyboard = File::from(keyboard);
        let mut command = Command::new("/bin/sh");
        h.seal(&mut command);
        command
            .args([
                "-c",
                "until [ -e \"$1\" ]; do /bin/sleep 0.05; done; exec \"$2\" -i",
            ])
            .arg("late")
            .args([gate.as_os_str(), shell.as_ref()])
            .env("HERDR_PANE_ID", &line.pane)
            .env_remove("HORCH_STATE_DIR")
            .env_remove("HORCH_DATA_DIR")
            .stdin(Stdio::from(terminal.try_clone().unwrap()))
            .stdout(Stdio::from(terminal.try_clone().unwrap()))
            .stderr(Stdio::from(terminal));
        own_the_terminal(&mut command);
        let shell = Mutex::new(command.spawn().unwrap());
        drop(command);
        let screen = read_screen(keyboard.try_clone().unwrap());
        keyboard
            .write_all(format!("{}\r", line.typed).as_bytes())
            .unwrap();
        LatePane {
            shell,
            gate,
            screen,
            _keyboard: keyboard,
        }
    }

    fn start_shell(&self) {
        std::fs::write(&self.gate, "").unwrap();
    }

    fn wait_for_end(&self) -> String {
        let ended = || self.shell.lock().unwrap().try_wait().unwrap();
        wait_for_or("the end of the pane", ended, || self.text());
        self.text()
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.screen.lock().unwrap()).into_owned()
    }
}

impl Drop for LatePane {
    fn drop(&mut self) {
        let mut shell = self.shell.lock().unwrap();
        let _ = shell.kill();
        let _ = shell.wait();
    }
}

fn pseudo_terminal() -> (OwnedFd, OwnedFd) {
    let (mut keyboard, mut terminal) = (-1, -1);
    // SAFETY: both pointers name live integers, and openpty accepts null for the other 3.
    let opened = unsafe {
        libc::openpty(
            &mut keyboard,
            &mut terminal,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    assert_eq!(opened, 0, "{}", std::io::Error::last_os_error());
    // SAFETY: openpty succeeded, so both descriptors are open and nobody else owns them.
    unsafe {
        (
            OwnedFd::from_raw_fd(keyboard),
            OwnedFd::from_raw_fd(terminal),
        )
    }
}

fn own_the_terminal(command: &mut Command) {
    // SAFETY: setsid and ioctl are async-signal-safe, and the closure allocates nothing.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

fn read_screen(mut keyboard: File) -> Arc<Mutex<Vec<u8>>> {
    let screen = Arc::new(Mutex::new(Vec::new()));
    let shared = Arc::clone(&screen);
    std::thread::spawn(move || {
        let mut chunk = [0; 4096];
        while let Ok(n @ 1..) = keyboard.read(&mut chunk) {
            shared.lock().unwrap().extend_from_slice(&chunk[..n]);
        }
    });
    screen
}
