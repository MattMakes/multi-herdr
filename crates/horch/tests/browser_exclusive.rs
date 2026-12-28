#![cfg(unix)]

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::json;

const FREE_FOR_EACH_PROCESS_AHEAD: Duration = Duration::from_secs(5);
const LIMIT: Duration = Duration::from_secs(120);
const LIMIT_REACHED: i32 = 124;

struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("home")).unwrap();
        World { _tmp: tmp, root }
    }

    fn lock(&self) -> PathBuf {
        self.root.join("state/browser/exclusive.lock")
    }

    fn file(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.file(name)).unwrap_or_default()
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = self.program(env!("CARGO_BIN_EXE_horch"));
        command.args(["browser", "run-exclusive"]).args(args);
        command
    }

    fn caller(&self, script: &str) -> Command {
        let mut command = self.program("/bin/sh");
        command.args(["-c", script, env!("CARGO_BIN_EXE_horch")]);
        command
    }

    fn program(&self, bin: &str) -> Command {
        let mut command = Command::new(bin);
        command
            .current_dir(&self.root)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", self.root.join("home"))
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("HORCH_STATE_DIR", self.root.join("state"))
            .env("HORCH_LEDGER_DB", self.root.join("ledger.db"))
            .env("HORCH_PROJECT_DIR", &self.root)
            .env("HORCH_NO_WATCHDOG", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    fn start(&self, args: &[&str]) -> Running {
        Running::of(self.command(args).stdin(Stdio::piped()))
    }

    fn start_shell(&self, script: &str) -> Running {
        self.start(&["--", "/bin/sh", "-c", script])
    }

    fn start_with_term_and_int_blocked(&self, args: &[&str]) -> Running {
        let mut command = self.command(args);
        command.stdin(Stdio::piped());
        // SAFETY: the closure calls only sigemptyset, sigaddset and pthread_sigmask, which are async-signal-safe.
        unsafe {
            std::os::unix::process::CommandExt::pre_exec(&mut command, || {
                let mut blocked = std::mem::MaybeUninit::<libc::sigset_t>::uninit();
                libc::sigemptyset(blocked.as_mut_ptr());
                libc::sigaddset(blocked.as_mut_ptr(), libc::SIGTERM);
                libc::sigaddset(blocked.as_mut_ptr(), libc::SIGINT);
                libc::pthread_sigmask(libc::SIG_BLOCK, blocked.as_ptr(), std::ptr::null_mut());
                Ok(())
            });
        }
        Running::of(&mut command)
    }

    fn hold(&self) -> Running {
        let mut holder = self.start(&["--hold"]);
        assert_eq!(holder.line(), "ACQUIRED\n");
        holder
    }

    fn queued(&self) -> usize {
        let queue = std::fs::read_dir(self.root.join("state/browser/exclusive.queue"));
        queue.into_iter().flatten().count()
    }

    fn start_in_line(&self, script: &str) -> Running {
        let place = self.queued() + 1;
        let run = self.start_shell(script);
        until(|| self.queued() == place, "the command waits in line");
        run
    }

    fn owner_pid(&self) -> Option<u64> {
        self.pid_in("owner")
    }

    fn command_pid(&self) -> u64 {
        let mut pid = None;
        until(
            || {
                pid = self.pid_in("command");
                pid.is_some()
            },
            "the lock names the command",
        );
        pid.unwrap()
    }

    fn pid_in(&self, record: &str) -> Option<u64> {
        let raw = std::fs::read(self.lock().join(record)).ok()?;
        let record: serde_json::Value = serde_json::from_slice(&raw).ok()?;
        record["pid"].as_u64()
    }
}

struct Running {
    child: Child,
    lines: Receiver<String>,
}

impl Running {
    fn of(command: &mut Command) -> Running {
        let mut child = command.spawn().unwrap();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let (sender, lines) = channel();
        std::thread::spawn(move || loop {
            let mut line = String::new();
            let read = stdout.read_line(&mut line).unwrap_or(0);
            if read == 0 || sender.send(line).is_err() {
                return;
            }
        });
        Running { child, lines }
    }

    fn line(&mut self) -> String {
        self.lines.recv_timeout(LIMIT).expect("a line on stdout")
    }

    fn close_stdin(&mut self) {
        drop(self.child.stdin.take());
    }

    fn signal(&self, signal: libc::c_int) {
        let pid = libc::pid_t::try_from(self.child.id()).unwrap();
        // SAFETY: kill takes plain integers; the pid is an unreaped child of this test.
        assert_eq!(unsafe { libc::kill(pid, signal) }, 0);
    }

    fn assert_waits(&mut self) {
        let window = Instant::now() + Duration::from_millis(400);
        while Instant::now() < window {
            assert_eq!(self.child.try_wait().unwrap(), None, "it must wait");
            assert!(self.lines.try_recv().is_err(), "it must wait silently");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn wait(&mut self) -> ExitStatus {
        let mut status = None;
        until(
            || {
                status = self.child.try_wait().unwrap();
                status.is_some()
            },
            "the process ends",
        );
        status.unwrap()
    }

    fn assert_exits(&mut self, code: i32) -> String {
        let status = self.wait();
        let mut stderr = String::new();
        let mut pipe = self.child.stderr.take().unwrap();
        pipe.read_to_string(&mut stderr).unwrap();
        assert_eq!(status.code(), Some(code), "{status}: {stderr}");
        stderr
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.close_stdin();
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn until(mut done: impl FnMut() -> bool, what: &str) {
    let deadline = Instant::now() + LIMIT;
    while !done() {
        assert!(Instant::now() < deadline, "too late: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn is_running(pid: libc::pid_t) -> bool {
    // SAFETY: signal 0 only checks that the process exists.
    unsafe { libc::kill(pid, 0) == 0 }
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn concurrent_commands_run_one_at_a_time() {
    let w = World::new();
    let script = "echo start >> order; sleep 0.3; echo end >> order; exit 7";

    let mut runs: Vec<Running> = (0..3).map(|_| w.start_shell(script)).collect();
    for run in &mut runs {
        run.assert_exits(7);
    }

    assert_eq!(w.read("order"), "start\nend\n".repeat(3));
    assert!(!w.lock().exists());
}

#[test]
fn waiting_commands_run_in_the_order_they_came() {
    let w = World::new();
    let mut holder = w.hold();
    let mut waiting: Vec<Running> = (0..6)
        .map(|n| w.start_in_line(&format!("echo {n} $(date +%s) >> order")))
        .collect();

    let released = unix_seconds();
    holder.close_stdin();
    for run in &mut waiting {
        run.assert_exits(0);
    }

    assert_order_of_the_line(&w.read("order"), released, 6);
}

fn unix_seconds() -> u64 {
    let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH);
    since_epoch.unwrap().as_secs()
}

fn assert_order_of_the_line(order: &str, released: u64, waiters: u32) {
    let mut waiting: BTreeSet<u32> = (0..waiters).collect();
    let mut free_since = released;
    for run in order.lines() {
        let (number, at) = run.split_once(' ').expect("a number and a time");
        let (number, at): (u32, u64) = (number.parse().unwrap(), at.parse().unwrap());
        let ahead = waiting.range(..number).count() as u64;
        let needed = ahead * FREE_FOR_EACH_PROCESS_AHEAD.as_secs();
        assert!(
            needed == 0 || at >= free_since + needed,
            "command {number} passed {ahead} earlier ones {} s after the lock was free:\n{order}",
            at.saturating_sub(free_since)
        );
        assert!(waiting.remove(&number), "command {number} ran 2 times");
        free_since = at;
    }
    assert!(waiting.is_empty(), "did not run: {waiting:?}\n{order}");
}

#[test]
fn a_waiting_command_that_ends_does_not_block_the_next_one() {
    for signal in [libc::SIGKILL, libc::SIGTERM] {
        let w = World::new();
        let mut holder = w.hold();
        let mut first = w.start_in_line("echo first >> order");
        let mut second = w.start_in_line("echo second >> order");

        first.signal(signal);
        first.wait();
        holder.close_stdin();

        second.assert_exits(0);
        assert_eq!(w.read("order"), "second\n");
        assert_eq!(w.queued(), 0);
    }
}

#[test]
fn a_suspended_waiting_command_does_not_block_the_next_one() {
    let w = World::new();
    let mut holder = w.hold();
    let mut first = w.start_in_line("echo first >> order");
    let mut second = w.start_in_line("echo second >> order");

    first.signal(libc::SIGSTOP);
    holder.close_stdin();
    second.assert_exits(0);
    first.signal(libc::SIGCONT);

    first.assert_exits(0);
    assert_eq!(w.read("order"), "second\nfirst\n");
}

#[test]
fn a_command_gets_the_stdio_of_its_caller() {
    let w = World::new();
    let input = w.file("input");
    std::fs::write(&input, "hello\n").unwrap();

    let out = w
        .command(&["--", "/bin/sh", "-c", "cat; echo problem >&2"])
        .stdin(std::fs::File::open(&input).unwrap())
        .output()
        .unwrap();

    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "hello\n");
    assert_eq!(stderr(&out), "problem\n");
}

#[test]
fn a_command_that_a_signal_killed_exits_with_128_plus_the_signal() {
    let w = World::new();
    let out = w.run(&["--", "/bin/sh", "-c", "kill -KILL $$"]);
    assert_eq!(out.status.code(), Some(137), "{}", stderr(&out));
    assert!(!w.lock().exists());
}

#[test]
fn a_command_that_cannot_start_releases_the_lock() {
    let w = World::new();
    let out = w.run(&["--", "/nowhere/chrome"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("/nowhere/chrome"), "{}", stderr(&out));
    assert!(!w.lock().exists());
}

#[test]
fn it_needs_a_command_or_hold_and_not_both() {
    let w = World::new();
    for args in [&[][..], &["--"], &["--hold", "--", "true"]] {
        let out = w.run(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", stderr(&out));
        assert!(!stderr(&out).contains("unrecognized"), "{}", stderr(&out));
        assert!(!w.lock().exists());
    }
}

#[test]
fn a_limit_of_0_seconds_is_refused() {
    let w = World::new();
    let out = w.run(&["--limit", "0", "--", "true"]);
    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
    let said = stderr(&out);
    assert!(said.contains("invalid value '0' for '--limit"), "{said}");
}

#[test]
fn signals_reach_the_command_and_its_children() {
    for (signal, name) in [(libc::SIGTERM, "TERM"), (libc::SIGINT, "INT")] {
        let w = World::new();
        let mut run = w.start_shell(&format!(
            "trap 'echo parent >> got; exit 9' {name}; \
             /bin/sh -c 'trap \"echo child >> got; exit 0\" {name}; \
             echo ready; while :; do sleep 0.05; done'; exit 1"
        ));
        assert_eq!(run.line(), "ready\n");

        run.signal(signal);

        run.assert_exits(9);
        assert_eq!(w.read("got"), "child\nparent\n");
        assert!(!w.lock().exists());
    }
}

#[test]
fn the_lock_stays_until_a_command_that_got_sigterm_ends() {
    let w = World::new();
    let mut first = w.start_shell(
        "trap 'echo stopping; while [ ! -e go ]; do sleep 0.02; done; exit 0' TERM; \
         echo ready; while :; do sleep 0.02; done",
    );
    assert_eq!(first.line(), "ready\n");
    first.signal(libc::SIGTERM);
    assert_eq!(first.line(), "stopping\n");

    let mut second = w.start(&["--hold"]);
    second.assert_waits();
    std::fs::write(w.file("go"), "").unwrap();

    first.assert_exits(0);
    assert_eq!(second.line(), "ACQUIRED\n");
}

#[test]
fn hold_keeps_other_callers_out_until_its_stdin_closes() {
    let w = World::new();
    let mut first = w.hold();
    let mut second = w.start(&["--hold"]);
    second.assert_waits();

    first.close_stdin();
    assert_eq!(second.line(), "ACQUIRED\n");
    first.assert_exits(0);

    let mut third = w.start_shell("echo ran");
    third.assert_waits();
    second.close_stdin();
    assert_eq!(third.line(), "ran\n");
    second.assert_exits(0);
    third.assert_exits(0);
    assert!(!w.lock().exists());
}

#[test]
fn hold_releases_when_its_caller_is_killed() {
    let w = World::new();
    let script = "mkfifo pipe; \"$0\" browser run-exclusive --hold < pipe & \
                  exec 3> pipe; while :; do sleep 0.05; done";
    let mut caller = Running::of(&mut w.caller(script));
    assert_eq!(caller.line(), "ACQUIRED\n");
    assert!(w.lock().exists());

    caller.signal(libc::SIGKILL);
    caller.wait();

    until(|| !w.lock().exists(), "the lock is released");
}

#[test]
fn a_signal_ends_a_hold_and_releases_the_lock() {
    for signal in [libc::SIGTERM, libc::SIGINT] {
        let w = World::new();
        let mut holder = w.hold();
        holder.signal(signal);
        holder.assert_exits(0);
        assert!(!w.lock().exists());
    }
}

#[test]
fn a_signal_ends_a_caller_that_waits() {
    let w = World::new();
    let holder = w.hold();
    for (signal, code) in [(libc::SIGTERM, 143), (libc::SIGINT, 130)] {
        let mut hold = w.start_with_term_and_int_blocked(&["--hold"]);
        let mut run =
            w.start_with_term_and_int_blocked(&["--", "/bin/sh", "-c", "echo ran >> ran"]);
        hold.assert_waits();
        run.assert_waits();
        hold.signal(signal);
        run.signal(signal);
        hold.assert_exits(code);
        run.assert_exits(code);
    }
    assert_eq!(w.read("ran"), "");
    assert_eq!(w.owner_pid(), Some(u64::from(holder.child.id())));
}

#[test]
fn a_hold_that_waits_ends_when_its_stdin_closes() {
    let w = World::new();
    let holder = w.hold();
    let mut second = w.start(&["--hold"]);
    second.assert_waits();

    second.close_stdin();

    second.assert_exits(1);
    assert!(second.lines.recv_timeout(LIMIT).is_err(), "no ACQUIRED");
    assert_eq!(w.owner_pid(), Some(u64::from(holder.child.id())));
}

#[test]
fn a_killed_holder_does_not_keep_the_lock() {
    let w = World::new();
    let mut first = w.hold();
    first.signal(libc::SIGKILL);
    first.wait();
    assert!(w.lock().exists());

    let mut second = w.start_shell("echo ran");

    assert_eq!(second.line(), "ran\n");
    second.assert_exits(0);
    assert!(!w.lock().exists());
}

#[test]
fn a_command_whose_killed_holder_left_it_running_keeps_others_out() {
    let w = World::new();
    let mut first = w.start_shell(
        "echo start >> order; echo ready; \
         for i in $(seq 600); do [ -e go ] && break; sleep 0.05; done; echo end >> order",
    );
    assert_eq!(first.line(), "ready\n");
    until(
        || w.lock().join("command").exists(),
        "the lock names the command",
    );
    first.signal(libc::SIGKILL);
    first.wait();

    let mut second = w.start_shell("echo second >> order");
    second.assert_waits();
    std::fs::write(w.file("go"), "").unwrap();

    second.assert_exits(0);
    assert_eq!(w.read("order"), "start\nend\nsecond\n");
}

#[test]
fn a_lock_whose_pid_now_names_another_process_is_broken() {
    let w = World::new();
    let first = w.hold();
    let owner = w.lock().join("owner");
    let mut record: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&owner).unwrap()).unwrap();
    record["pid"] = json!(std::process::id());
    std::fs::write(&owner, record.to_string()).unwrap();

    let mut second = w.hold();

    assert_eq!(w.owner_pid(), Some(u64::from(second.child.id())));
    drop(first);
    assert_eq!(w.owner_pid(), Some(u64::from(second.child.id())));
    second.close_stdin();
    second.assert_exits(0);
}

#[test]
fn a_command_runs_with_the_held_marker() {
    let w = World::new();
    let out = w.run(&["--", "/bin/sh", "-c", "echo \"$HORCH_EXCLUSIVE_HELD\""]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "1\n");
}

fn assert_refused(mut run: Running) {
    let status = run.wait();
    let mut text = String::new();
    let mut pipe = run.child.stderr.take().unwrap();
    pipe.read_to_string(&mut text).unwrap();
    assert_eq!(status.code(), Some(2), "{text}");
    assert_eq!(text.lines().count(), 1, "{text}");
    assert!(text.contains("already runs under"), "{text}");
    assert!(text.contains("remove the inner"), "{text}");
}

#[test]
fn a_call_under_the_marker_fails_at_once_without_the_lock() {
    let w = World::new();
    let holder = w.hold();
    for args in [&["--hold"][..], &["--", "/bin/sh", "-c", "echo ran >> ran"]] {
        let mut command = w.command(args);
        command
            .env("HORCH_EXCLUSIVE_HELD", "1")
            .stdin(Stdio::piped());
        assert_refused(Running::of(&mut command));
    }
    assert_eq!(w.read("ran"), "");
    assert_eq!(w.owner_pid(), Some(u64::from(holder.child.id())));
}

#[test]
fn a_nested_call_fails_at_once() {
    let w = World::new();
    let horch = env!("CARGO_BIN_EXE_horch");
    assert_refused(w.start(&["--", horch, "browser", "run-exclusive", "--", "true"]));
    assert!(!w.lock().exists());
}

#[test]
fn an_old_lock_of_a_live_holder_is_not_broken() {
    let w = World::new();
    let mut first = w.hold();
    let long_ago = std::time::SystemTime::now() - Duration::from_secs(30 * 24 * 3600);
    std::fs::File::open(w.lock())
        .unwrap()
        .set_modified(long_ago)
        .unwrap();

    let mut second = w.start(&["--hold"]);
    second.assert_waits();

    first.close_stdin();
    first.assert_exits(0);
    assert_eq!(second.line(), "ACQUIRED\n");
}

#[test]
fn a_command_that_never_ends_gives_the_lock_to_the_next_one_at_its_limit() {
    let w = World::new();
    let hang = "echo ready; while :; do sleep 0.05; done";
    let mut hung = w.start(&["--limit", "5", "--", "/bin/sh", "-c", hang]);
    assert_eq!(hung.line(), "ready\n");
    let command = w.command_pid();
    let mut next = w.start_shell("echo ran");
    next.assert_waits();

    assert_eq!(next.line(), "ran\n");
    next.assert_exits(0);

    let said = hung.assert_exits(LIMIT_REACHED);
    assert_eq!(said.lines().count(), 1, "{said}");
    for part in [
        "limit of 5 s",
        &format!("pid {command}"),
        "/bin/sh -c echo ready",
        "--limit <seconds>",
    ] {
        assert!(said.contains(part), "no {part:?} in: {said}");
    }
}

#[test]
fn a_command_at_its_limit_can_stop_its_own_work_first() {
    let w = World::new();
    let mut run = w.start(&[
        "--limit",
        "3",
        "--",
        "/bin/sh",
        "-c",
        "trap 'echo stopped >> got; exit 0' TERM; while :; do sleep 0.05; done",
    ]);

    run.assert_exits(LIMIT_REACHED);

    assert_eq!(w.read("got"), "stopped\n");
    assert!(!w.lock().exists());
}

#[test]
fn a_child_that_ignores_sigterm_does_not_outlive_the_limit() {
    let w = World::new();
    let mut run = w.start(&[
        "--limit",
        "3",
        "--",
        "/bin/sh",
        "-c",
        "/bin/sh -c 'trap \"\" TERM; echo $$; while :; do sleep 0.05; done' & \
         trap 'exit 0' TERM; while :; do sleep 0.05; done",
    ]);
    let child: libc::pid_t = run.line().trim().parse().unwrap();

    run.assert_exits(LIMIT_REACHED);

    until(|| !is_running(child), "the child of the command ends");
    assert!(!w.lock().exists());
}

#[test]
fn the_limit_counts_no_time_in_line() {
    let w = World::new();
    let mut holder = w.hold();
    let mut run = w.start(&["--limit", "3", "--", "/bin/sh", "-c", "echo ran"]);
    until(|| w.queued() == 1, "the command waits in line");
    std::thread::sleep(Duration::from_millis(3200));

    holder.close_stdin();

    assert_eq!(run.line(), "ran\n");
    run.assert_exits(0);
}

#[test]
fn a_hold_with_a_limit_releases_the_lock_and_tells_its_caller() {
    let w = World::new();
    let mut holder = w.start(&["--hold", "--limit", "1"]);
    assert_eq!(holder.line(), "ACQUIRED\n");

    let said = holder.assert_exits(LIMIT_REACHED);

    assert!(said.contains("limit of 1 s"), "{said}");
    assert!(
        said.contains(&format!("pid {}", std::process::id())),
        "{said}"
    );
    assert!(said.contains("--hold --limit <seconds>"), "{said}");
    assert!(!w.lock().exists());
}

#[test]
fn a_waiting_command_names_the_worker_and_the_command_that_hold_the_lock() {
    let w = World::new();
    let script = "echo ready; while [ ! -e go ]; do sleep 0.02; done";
    let mut command = w.command(&["--", "env", "API_TOKEN=hunter2", "/bin/sh", "-c", script]);
    command.env("HORCH_ROLE", "sonnet-7").stdin(Stdio::piped());
    let mut holder = Running::of(&mut command);
    assert_eq!(holder.line(), "ready\n");
    let mut waiting = w.start_in_line("true");
    waiting.assert_waits();

    std::fs::write(w.file("go"), "").unwrap();

    let said = waiting.assert_exits(0);
    let pid = holder.child.id();
    assert_eq!(said.lines().count(), 1, "{said}");
    assert!(
        said.contains(&format!("held by pid {pid} (sonnet-7) for ")),
        "{said}"
    );
    assert!(
        said.contains("env API_TOKEN=... /bin/sh -c echo ready"),
        "{said}"
    );
    assert!(!said.contains("hunter2"), "{said}");
}

#[test]
fn a_waiting_command_names_the_caller_of_a_hold() {
    let w = World::new();
    let mut command = w.command(&["--hold"]);
    command.env("HORCH_ROLE", "sonnet-7").stdin(Stdio::piped());
    let mut holder = Running::of(&mut command);
    assert_eq!(holder.line(), "ACQUIRED\n");
    let mut waiting = w.start_in_line("true");
    waiting.assert_waits();

    holder.close_stdin();

    let said = waiting.assert_exits(0);
    let held_by = format!("held by pid {} (sonnet-7) for ", holder.child.id());
    let caller = format!("--hold for pid {}", std::process::id());
    assert!(said.contains(&held_by), "{said}");
    assert!(said.contains(&caller), "{said}");
}
