use std::path::Path;
use std::process::{Command, Output};

use horch_e2e::harness::Harness;
use serde_json::Value;

fn fake(h: &Harness, name: &str, args: &[&str]) -> Output {
    let exe = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let mut cmd = Command::new(h.bin.join(exe));
    cmd.args(args);
    h.seal(&mut cmd);
    cmd.output().expect("running a fake")
}

fn json(o: &Output) -> Value {
    serde_json::from_slice(&o.stdout)
        .unwrap_or_else(|e| panic!("not JSON ({e}): {}", String::from_utf8_lossy(&o.stdout)))
}

fn utc_offset_date(text: &str) -> String {
    let word = |w: &str| match w.strip_suffix('Z') {
        Some(time) if time.len() == 19 && time.as_bytes()[10] == b'T' => format!("{time}+00:00"),
        _ => w.to_string(),
    };
    text.split(' ').map(word).collect::<Vec<_>>().join(" ")
}

#[test]
fn harness_with_git_makes_repo() {
    let h = Harness::new("fakes-git").with_git();
    let Some(git) = h.git_bin().map(|p| p.to_path_buf()) else {
        return;
    };
    assert!(git.is_absolute());
    let git_out = |h: &Harness, args: &[&str]| {
        let out = h.git_cmd(args).output().unwrap();
        assert!(out.status.success(), "git {args:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };

    assert_eq!(git_out(&h, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
    assert_eq!(git_out(&h, &["rev-list", "--count", "HEAD"]), "1");
    assert_eq!(
        git_out(&h, &["ls-files"]).lines().collect::<Vec<_>>(),
        ["README.md", "notes.txt"]
    );
    assert_eq!(git_out(&h, &["status", "--porcelain"]), "");
    let sha = h.head_sha().unwrap();
    assert_eq!(sha.len(), 40);
    assert_eq!(sha, git_out(&h, &["rev-parse", "HEAD"]));
    assert_eq!(
        utc_offset_date(&git_out(&h, &["log", "-1", "--format=%an <%ae> %aI"])),
        "Horch Fixture <fixture@horch.invalid> 2026-09-28T12:00:00+00:00"
    );

    let other = Harness::new("fakes-git-2").with_git();
    assert_eq!(other.head_sha(), Some(sha));

    let mut cmd = Command::new("/bin/sh");
    cmd.arg("-c").arg("/usr/bin/env");
    h.seal(&mut cmd);
    let env = String::from_utf8_lossy(&cmd.output().unwrap().stdout).into_owned();
    let has = |line: String| env.lines().any(|l| l == line);
    assert!(has("GIT_CONFIG_NOSYSTEM=1".into()), "{env}");
    assert!(has(format!("HORCH_GIT_BIN={}", git.display())), "{env}");
    let config = h.root.join("gitconfig");
    assert!(
        has(format!("GIT_CONFIG_GLOBAL={}", config.display())),
        "{env}"
    );
    assert_eq!(std::fs::read_to_string(&config).unwrap(), "");
    assert!(!env.lines().any(|l| l.starts_with("ANTHROPIC_API_KEY=")));

    assert!(h.allows_program(&h.bin.join("claude")));
    assert!(h.allows_program(&git));
    assert!(!h.allows_program(Path::new("/usr/bin/sh")));
    assert!(!h.allows_program(&git.with_file_name("git-other")));
    let mut cmd = Command::new("/bin/sh");
    cmd.arg("-c").arg("command -v git");
    h.seal(&mut cmd);
    assert!(String::from_utf8_lossy(&cmd.output().unwrap().stdout)
        .trim()
        .is_empty());
    let plain = Harness::new("fakes-nogit");
    assert!(plain.git_bin().is_none() && plain.head_sha().is_none());
    assert!(!plain.allows_program(&git));
}

fn wait_up_to(child: &mut std::process::Child, secs: u64) -> Option<std::process::ExitStatus> {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(secs);
    while std::time::Instant::now() < until {
        if let Some(status) = child.try_wait().unwrap() {
            return Some(status);
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    None
}

#[cfg(unix)]
fn runs(pid: &str) -> bool {
    Command::new("/bin/sh")
        .args(["-c", &format!("kill -0 {} 2>/dev/null", pid.trim())])
        .status()
        .unwrap()
        .success()
}

#[cfg(unix)]
fn pid_in(file: &Path) -> String {
    let started = std::time::Instant::now();
    loop {
        let pid = std::fs::read_to_string(file).unwrap_or_default();
        if !pid.trim().is_empty() {
            return pid.trim().to_string();
        }
        assert!(
            started.elapsed().as_secs() < 10,
            "no pid in {}",
            file.display()
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[cfg(unix)]
#[test]
fn teardown_kills_the_open_panes() {
    let mut h = Harness::new("teardown-pane");
    h.set("HORCH_FAKE_SCENARIO", "exec");
    let created = json(&fake(&h, "herdr", &["workspace", "create", "--label", "t"]));
    let root = created["result"]["root_pane"]["pane_id"]
        .as_str()
        .unwrap()
        .to_string();
    let pidfile = std::env::temp_dir().join(format!("teardown-pane-{}", std::process::id()));
    let command = format!("echo $$ > {}; /bin/sleep 60", pidfile.display());
    assert!(fake(&h, "herdr", &["pane", "run", &root, &command])
        .status
        .success());
    let pid = pid_in(&pidfile);
    let _ = std::fs::remove_file(&pidfile);
    assert!(runs(&pid));
    drop(h);
    assert!(!runs(&pid), "teardown kills the pane command");
}

#[cfg(unix)]
#[test]
fn teardown_stops_the_mail_courier_of_its_state() {
    let h = Harness::new("teardown-courier");
    horch_core::messaging::mail::Mail::under(&h.state, "w1")
        .enqueue("sonnet-1", "DONE: x")
        .unwrap();
    let mut cmd = Command::new("/bin/sh");
    h.seal(&mut cmd);
    cmd.args([
        "-c",
        "\"$0\" mail courier --workspace w1 </dev/null >/dev/null 2>&1 &",
    ])
    .arg(Harness::horch_bin());
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    assert!(cmd.status().unwrap().success());
    let lock = h.state.join("mail/w1/courier.lock");
    let started = std::time::Instant::now();
    let pid = loop {
        let holders = Command::new("lsof").arg("-t").arg(&lock).output().unwrap();
        let pid = String::from_utf8_lossy(&holders.stdout).trim().to_string();
        if !pid.is_empty() {
            break pid;
        }
        assert!(
            started.elapsed().as_secs() < 10,
            "the courier did not start"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    };

    drop(h);
    let stopped = !runs(&pid);
    if !stopped {
        let _ = Command::new("/bin/kill").args(["-9", &pid]).status();
    }
    assert!(stopped, "teardown stops the courier {pid}");
}

#[cfg(unix)]
#[test]
fn teardown_stops_a_process_that_starts_after_its_first_signal() {
    let h = Harness::new("teardown-late");
    let warm = "if [ \"$1\" = warm ]; then\n  exit 0\nfi\n";
    let late = h.write_warmed(
        "late",
        format!("#!/bin/sh\n{warm}while :; do /bin/sleep 1; done\n").as_bytes(),
    );
    let starter = h.write_warmed(
        "starter",
        format!(
            "#!/bin/sh\n{warm}trap ': > \"$3\"; \"$2\" & exit 0' TERM\n: > \"$1\"\nwhile :; do /bin/sleep 1; done\n"
        )
        .as_bytes(),
    );
    let ready = h.tmp.join("starter.ready");
    let outside = tempfile::tempdir().unwrap();
    let late_started = outside.path().join("late.started");
    let mut cmd = Command::new("/bin/sh");
    cmd.args([
        "-c",
        "\"$0\" \"$1\" \"$2\" \"$3\" </dev/null >/dev/null 2>&1 &",
    ])
    .arg(&starter)
    .arg(&ready)
    .arg(&late)
    .arg(&late_started);
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    assert!(cmd.status().unwrap().success());
    let started = std::time::Instant::now();
    while !ready.exists() {
        assert!(
            started.elapsed().as_secs() < 10,
            "the starter did not start"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let root = h.root.clone();

    let teardown = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(h)));
    let still: Vec<String> = horch_e2e::process::processes()
        .into_iter()
        .filter(|p| p.command.contains(&*late.to_string_lossy()))
        .map(|p| p.pid.to_string())
        .collect();
    for pid in &still {
        let _ = Command::new("/bin/kill").args(["-9", pid]).status();
    }
    let was_started = late_started.exists();
    let _ = std::fs::remove_dir_all(&root);
    assert!(was_started, "the late process started during teardown");
    assert!(
        still.is_empty(),
        "teardown stops the late process {still:?}"
    );
    if let Err(panic) = teardown {
        let message = panic.downcast_ref::<String>().cloned().unwrap_or_default();
        panic!("a late process that teardown stopped is no leak: {message}");
    }
}

#[cfg(unix)]
#[test]
fn teardown_stops_a_process_that_leaves_its_group_before_the_signal() {
    let h = Harness::new("teardown-mover");
    let mover = h.write_warmed(
        "mover",
        b"#!/usr/bin/perl\nuse POSIX ();\nexit 0 if $ARGV[0] eq 'warm';\n\
          $SIG{TERM} = sub { POSIX::setsid(); $SIG{TERM} = 'DEFAULT' };\n\
          open(my $f, '>', $ARGV[0]) or die; print $f $$; close $f;\n\
          sleep 1 while 1;\n",
    );
    let pidfile = h.tmp.join("mover.pid");
    let mut cmd = Command::new("/bin/sh");
    cmd.args(["-c", "\"$0\" \"$1\" </dev/null >/dev/null 2>&1 &"])
        .arg(&mover)
        .arg(&pidfile);
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    assert!(cmd.status().unwrap().success());
    let pid = pid_in(&pidfile);

    let teardown = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(h)));
    let stopped = !runs(&pid);
    if !stopped {
        let _ = Command::new("/bin/kill").args(["-9", &pid]).status();
    }
    assert!(stopped, "teardown stops the process {pid}");
    if let Err(panic) = teardown {
        let message = panic.downcast_ref::<String>().cloned().unwrap_or_default();
        panic!("a process that teardown stopped is no leak: {message}");
    }
}

#[cfg(unix)]
#[test]
fn teardown_fails_a_test_that_leaks_a_process() {
    let h = Harness::new("teardown-leak");
    let stubborn = h.write_warmed(
        "stubborn",
        b"#!/bin/sh\nif [ \"$1\" = warm ]; then\n  exit 0\nfi\ntrap '' TERM\necho $$ > \"$1\"\nwhile :; do /bin/sleep 1; done\n",
    );
    let pidfile = h.tmp.join("stubborn.pid");
    let mut cmd = Command::new(&stubborn);
    cmd.arg(&pidfile)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let mut child = cmd.spawn().unwrap();
    let pid = pid_in(&pidfile);

    let teardown = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(h)));
    let ended = wait_up_to(&mut child, 2).is_some();
    if !ended {
        let _ = child.kill();
        let _ = child.wait();
    }
    assert!(ended, "teardown killed pid {pid}");
    let panic = teardown.expect_err("a leaked process fails the test");
    let message = panic.downcast_ref::<String>().cloned().unwrap_or_default();
    assert!(message.contains("the test leaked"), "{message}");
    assert!(message.contains("stubborn"), "{message}");
}

fn record(h: &Harness, line: Value) {
    use std::io::Write;
    let mut log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&h.log)
        .unwrap();
    writeln!(log, "{line}").unwrap();
}

#[test]
fn calls_of_keeps_two_calls_that_share_a_pid() {
    let h = Harness::new("fakes-pid-reuse");
    record(
        &h,
        serde_json::json!({"fake": "claude", "pid": 4242, "call_id": "4242-1", "argv": ["first"]}),
    );
    record(
        &h,
        serde_json::json!({"fake": "claude", "pid": 4242, "call_id": "4242-2", "argv": ["second"]}),
    );
    let calls = h.calls_of("claude");
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert_eq!(calls[0]["argv"][0], "first");
    assert_eq!(calls[1]["argv"][0], "second");
}

#[test]
fn calls_of_merges_the_lines_of_one_call() {
    let h = Harness::new("fakes-call-lines");
    for (id, stdin) in [("7-1", 0), ("7-1", 1)] {
        record(
            &h,
            serde_json::json!({"fake": "claude", "pid": 7, "call_id": id, "stdin": vec!["x"; stdin]}),
        );
    }
    record(&h, serde_json::json!({"fake": "herdr", "pid": 8, "n": 1}));
    record(&h, serde_json::json!({"fake": "herdr", "pid": 8, "n": 2}));
    let claude = h.calls_of("claude");
    assert_eq!(claude.len(), 1);
    assert_eq!(claude[0]["stdin"].as_array().unwrap().len(), 1);
    let herdr = h.calls_of("herdr");
    assert_eq!(herdr.len(), 1);
    assert_eq!(herdr[0]["n"], 2);
}
